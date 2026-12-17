//! L5 client of the multi-user server, independent of the user interface.
//!
//! [`Connection`] logs in and lists projects; [`RemoteProject`] keeps a
//! replica of one project model, updated only from the server's change
//! events (applied strictly in sequence order). Calls are synchronous; a
//! background thread receives the events.

use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use reqwest::blocking::Client as Http;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;

use ec_command::{Command, apply_changes};
use ec_core::{Localizable, Message};
use ec_model::{Model, ObjectRef, ProjectId};
use ec_protocol::{
    CreateProject, Event, LockInfo, LockRequest, LoginRequest, LoginResponse, ProjectInfo, Role,
    Snapshot, SubmitCommand, SubmitUndo, Submitted, WireError,
};

pub const CLIENT_RESOURCES: &[ec_i18n::Resource] = &[ec_i18n::Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/client.ftl"),
}];

/// How long an operation waits for its own change event.
const EVENT_TIMEOUT: Duration = Duration::from_secs(15);
/// How often the event thread checks whether it should stop.
const READ_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ClientError {
    /// An error reported by the server.
    #[error(transparent)]
    Server(#[from] WireError),
    /// The server could not be reached or answered unexpectedly.
    #[error("network error: {0}")]
    Network(String),
}

impl Localizable for ClientError {
    fn message(&self) -> Message {
        match self {
            ClientError::Server(e) => e.message(),
            ClientError::Network(detail) => {
                Message::new("client-network").arg("detail", detail.as_str())
            }
        }
    }
}

pub type Result<T> = std::result::Result<T, ClientError>;

fn network(e: impl ToString) -> ClientError {
    ClientError::Network(e.to_string())
}

/// A logged-in session.
#[derive(Clone)]
pub struct Connection {
    base: String,
    http: Http,
    token: String,
    pub user: String,
    pub role: Role,
}

fn decode<T: DeserializeOwned>(response: reqwest::blocking::Response) -> Result<T> {
    if response.status().is_success() {
        return response.json().map_err(network);
    }
    let status = response.status();
    let body = response.text().map_err(network)?;
    Err(match serde_json::from_str::<WireError>(&body) {
        Ok(e) => ClientError::Server(e),
        Err(_) => ClientError::Server(WireError::BadRequest {
            detail: format!("{status}: {body}"),
        }),
    })
}

fn check(response: reqwest::blocking::Response) -> Result<()> {
    if response.status().is_success() {
        Ok(())
    } else {
        decode::<serde_json::Value>(response).map(|_| ())
    }
}

impl Connection {
    /// Logs in at `base` (for example `http://server:7878`).
    pub fn login(base: &str, user: &str, password: &str) -> Result<Self> {
        let base = base.trim_end_matches('/').to_owned();
        let http = Http::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(network)?;
        let response: LoginResponse = decode(
            http.post(format!("{base}/api/login"))
                .json(&LoginRequest {
                    user: user.to_owned(),
                    password: password.to_owned(),
                })
                .send()
                .map_err(network)?,
        )?;
        Ok(Self {
            base,
            http,
            token: response.token,
            user: response.user,
            role: response.role,
        })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        decode(
            self.http
                .get(format!("{}{path}", self.base))
                .bearer_auth(&self.token)
                .send()
                .map_err(network)?,
        )
    }

    fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        decode(self.post_raw(path, body)?)
    }

    fn post_raw<B: Serialize>(&self, path: &str, body: &B) -> Result<reqwest::blocking::Response> {
        self.http
            .post(format!("{}{path}", self.base))
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .map_err(network)
    }

    pub fn projects(&self) -> Result<Vec<ProjectInfo>> {
        self.get("/api/projects")
    }

    pub fn create_project(&self, code: &str, name: &str) -> Result<ProjectInfo> {
        self.post(
            "/api/projects",
            &CreateProject {
                code: code.to_owned(),
                name: name.to_owned(),
            },
        )
    }

    pub fn logout(&self) -> Result<()> {
        check(self.post_raw("/api/logout", &())?)
    }

    /// Opens a project: subscribes to its events, then loads the snapshot.
    pub fn open(&self, project: ProjectId) -> Result<RemoteProject> {
        let events = EventThread::start(self, project)?;
        let (model, seq, locks) = load_snapshot(self, project)?;
        Ok(RemoteProject {
            conn: self.clone(),
            project,
            model,
            seq,
            locks,
            events,
            version: 0,
        })
    }
}

fn load_snapshot(conn: &Connection, project: ProjectId) -> Result<(Model, u64, Vec<LockInfo>)> {
    let snapshot: Snapshot = conn.get(&format!("/api/projects/{project}/snapshot"))?;
    let mut model = Model::new(snapshot.project);
    for object in snapshot.objects {
        model.put(object);
    }
    Ok((model, snapshot.seq, snapshot.locks))
}

enum Incoming {
    Event(Event),
    Closed(String),
}

/// Receives events on a background thread until dropped.
struct EventThread {
    receiver: Receiver<Incoming>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl EventThread {
    fn start(conn: &Connection, project: ProjectId) -> Result<Self> {
        let url = format!(
            "{}/api/projects/{project}/events",
            conn.base.replacen("http", "ws", 1)
        );
        let mut request = url.into_client_request().map_err(network)?;
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {}", conn.token).parse().map_err(network)?,
        );
        let (mut socket, _) = tungstenite::connect(request).map_err(|e| match e {
            tungstenite::Error::Http(r) if r.status() == 401 => {
                ClientError::Server(WireError::Unauthorized)
            }
            e => network(e),
        })?;
        if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream
                .set_read_timeout(Some(READ_TIMEOUT))
                .map_err(network)?;
        }
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match socket.read() {
                    Ok(tungstenite::Message::Text(text)) => {
                        let item = match serde_json::from_str::<Event>(&text) {
                            Ok(event) => Incoming::Event(event),
                            Err(e) => Incoming::Closed(e.to_string()),
                        };
                        if sender.send(item).is_err() {
                            break;
                        }
                    }
                    Ok(tungstenite::Message::Close(_)) => {
                        let _ = sender.send(Incoming::Closed("closed by the server".into()));
                        break;
                    }
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e))
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(e) => {
                        let _ = sender.send(Incoming::Closed(e.to_string()));
                        break;
                    }
                }
            }
            let _ = socket.close(None);
            let _ = socket.flush();
            if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            drop::<tungstenite::WebSocket<MaybeTlsStream<TcpStream>>>(socket);
        });
        Ok(Self {
            receiver,
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for EventThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// A replica of one project, kept in sync with the server.
pub struct RemoteProject {
    conn: Connection,
    project: ProjectId,
    model: Model,
    seq: u64,
    locks: Vec<LockInfo>,
    events: EventThread,
    /// Incremented whenever the model or the locks change.
    version: u64,
}

impl RemoteProject {
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Sequence number of the last applied change event.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn locks(&self) -> &[LockInfo] {
        &self.locks
    }

    /// The user holding the lock on `target`, if any.
    pub fn lock_holder(&self, target: ObjectRef) -> Option<&str> {
        self.locks
            .iter()
            .find(|l| l.target == target)
            .map(|l| l.user.as_str())
    }

    fn path(&self, action: &str) -> String {
        format!("/api/projects/{}/{action}", self.project)
    }

    /// Reloads the complete project state.
    pub fn resync(&mut self) -> Result<()> {
        let (model, seq, locks) = load_snapshot(&self.conn, self.project)?;
        self.model = model;
        self.seq = seq;
        self.locks = locks;
        self.version += 1;
        Ok(())
    }

    fn handle(&mut self, incoming: Incoming) -> Result<()> {
        match incoming {
            Incoming::Event(Event::Applied { seq, changes, .. }) => {
                if seq <= self.seq {
                    return Ok(());
                }
                if seq != self.seq + 1 {
                    return self.resync();
                }
                apply_changes(&mut self.model, &changes);
                self.seq = seq;
            }
            Incoming::Event(Event::Locks { locks }) => self.locks = locks,
            Incoming::Event(Event::Reset) => return self.resync(),
            Incoming::Closed(detail) => return Err(ClientError::Network(detail)),
        }
        self.version += 1;
        Ok(())
    }

    /// Applies all events received so far; returns whether anything changed.
    pub fn poll(&mut self) -> Result<bool> {
        let before = self.version;
        while let Ok(incoming) = self.events.receiver.try_recv() {
            self.handle(incoming)?;
        }
        Ok(self.version != before)
    }

    /// Waits until the change event `seq` has been applied.
    fn wait_for(&mut self, seq: u64) -> Result<()> {
        let deadline = Instant::now() + EVENT_TIMEOUT;
        while self.seq < seq {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.receiver.recv_timeout(left) {
                Ok(incoming) => self.handle(incoming)?,
                Err(RecvTimeoutError::Timeout) => {
                    self.resync()?;
                    if self.seq < seq {
                        return Err(network("timed out waiting for the server"));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(network("the event connection was closed"));
                }
            }
        }
        Ok(())
    }

    fn submit(&mut self, action: &str, body: &impl Serialize) -> Result<()> {
        self.poll()?;
        let result: Result<Submitted> = self.conn.post(&self.path(action), body);
        match result {
            Ok(submitted) => self.wait_for(submitted.seq),
            Err(e) => {
                // Bring the replica up to date so that the user sees why.
                self.poll()?;
                Err(e)
            }
        }
    }

    /// Executes a command on the server; on success the replica contains
    /// its changes.
    pub fn execute(&mut self, command: Command) -> Result<()> {
        let body = SubmitCommand {
            seen_seq: self.seq,
            command,
        };
        self.submit("commands", &body)
    }

    /// Undoes the user's own most recent operation.
    pub fn undo(&mut self) -> Result<()> {
        let body = SubmitUndo { seen_seq: self.seq };
        self.submit("undo", &body)
    }

    pub fn redo(&mut self) -> Result<()> {
        let body = SubmitUndo { seen_seq: self.seq };
        self.submit("redo", &body)
    }

    pub fn lock(&mut self, target: ObjectRef) -> Result<()> {
        check(
            self.conn
                .post_raw(&self.path("lock"), &LockRequest { target })?,
        )
    }

    pub fn unlock(&mut self, target: ObjectRef) -> Result<()> {
        check(
            self.conn
                .post_raw(&self.path("unlock"), &LockRequest { target })?,
        )
    }
}
