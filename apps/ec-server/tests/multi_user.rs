//! M4 acceptance: several users edit one project concurrently through the
//! HTTP/WebSocket API without losing data.

use std::path::PathBuf;
use std::sync::Arc;

use ec_client::{ClientError, Connection, RemoteProject};
use ec_command::Command;
use ec_model::{
    ArticleId, DeviceId, Model, ObjectKind, ObjectRef, PinId, PinOwner, Placement, ProjectId,
};
use ec_protocol::{Role, WireError};
use ec_server::Server;
use ec_store::Store;
use ec_store_sqlite::SqliteStore;

const USERS: usize = 5;
const DEVICES_PER_USER: usize = 20;

struct Running {
    base: String,
    _server: Arc<Server>,
    db: PathBuf,
    _dir: tempfile::TempDir,
}

fn password(user: &str) -> String {
    format!("pw-{user}")
}

fn start() -> Running {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("server.ecdb");
    let server = Server::new(Box::new(SqliteStore::open(&db).unwrap()));
    server
        .put_user("admin", &password("admin"), Role::Admin)
        .unwrap();
    server
        .put_user("vera", &password("vera"), Role::Viewer)
        .unwrap();
    for i in 1..=USERS {
        let name = format!("u{i}");
        server
            .put_user(&name, &password(&name), Role::Editor)
            .unwrap();
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let router = ec_server::http::router(server.clone());
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            axum::serve(listener, router).await.unwrap();
        });
    });
    Running {
        base: format!("http://{addr}"),
        _server: server,
        db,
        _dir: dir,
    }
}

fn login(running: &Running, user: &str) -> Connection {
    Connection::login(&running.base, user, &password(user)).unwrap()
}

fn create_project(running: &Running) -> ProjectId {
    login(running, "admin")
        .create_project("P1", "Shared plant")
        .unwrap()
        .id
}

fn device_command(id: DeviceId, tag: &str, article: Option<ArticleId>) -> Command {
    Command::CreateDevice {
        id,
        tag: tag.into(),
        placement: Placement::default(),
        article,
        description: String::new(),
    }
}

fn pins(model: &Model, device: DeviceId) -> Vec<PinId> {
    model
        .pins_of(PinOwner::Device(device))
        .map(|p| p.id)
        .collect()
}

/// Executes a command, retrying while another user holds a lock or changed
/// the object first (the replica is up to date after each failure).
fn execute_retrying(project: &mut RemoteProject, make: impl Fn(&Model) -> Command) {
    for _ in 0..200 {
        let command = make(project.model());
        match project.execute(command) {
            Ok(()) => return,
            Err(ClientError::Server(WireError::Stale { .. } | WireError::Locked { .. })) => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("unexpected error: {e}"),
        }
    }
    panic!("gave up after repeated conflicts");
}

fn wait_until(project: &mut RemoteProject, done: impl Fn(&RemoteProject) -> bool) {
    for _ in 0..500 {
        project.poll().unwrap();
        if done(project) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("condition not reached");
}

#[test]
fn five_users_edit_one_project_concurrently_without_losing_data() {
    let running = start();
    let project_id = create_project(&running);
    let mut admin = login(&running, "admin").open(project_id).unwrap();
    let article = ArticleId::generate();
    admin
        .execute(Command::CreateArticle {
            id: article,
            part_number: "R-24".into(),
            manufacturer: String::new(),
            description: String::new(),
            pin_names: vec!["1".into(), "2".into()],
        })
        .unwrap();
    let shared = DeviceId::generate();
    admin
        .execute(device_command(shared, "SHARED", Some(article)))
        .unwrap();

    let threads: Vec<_> = (1..=USERS)
        .map(|i| {
            let conn = login(&running, &format!("u{i}"));
            std::thread::spawn(move || {
                let mut project = conn.open(project_id).unwrap();
                let mut mine = Vec::new();
                for j in 0..DEVICES_PER_USER {
                    let id = DeviceId::generate();
                    project
                        .execute(device_command(id, &format!("U{i}D{j}"), Some(article)))
                        .unwrap();
                    if let Some(previous) = mine.last().copied() {
                        let model = project.model();
                        let (from, to) = (pins(model, previous)[1], pins(model, id)[0]);
                        project
                            .execute(Command::Connect {
                                id: ec_model::ConnectionId::generate(),
                                from,
                                to,
                                core: None,
                                cross_section_mm2: None,
                                color: None,
                            })
                            .unwrap();
                    }
                    mine.push(id);
                    if j % 4 == 0 {
                        let text = format!("u{i} step {j}");
                        execute_retrying(&mut project, |_| Command::SetDeviceDescription {
                            device: shared,
                            description: text.clone(),
                        });
                    }
                }
                project
            })
        })
        .collect();
    let mut replicas: Vec<RemoteProject> = threads.into_iter().map(|t| t.join().unwrap()).collect();

    let devices = 1 + USERS * DEVICES_PER_USER;
    let connections = USERS * (DEVICES_PER_USER - 1);
    wait_until(&mut admin, |p| p.model().devices.len() == devices);
    let final_seq = admin.seq();
    let model = admin.model().clone();
    assert_eq!(model.devices.len(), devices);
    assert_eq!(model.connections.len(), connections);
    for i in 1..=USERS {
        for j in 0..DEVICES_PER_USER {
            let tag = format!("U{i}D{j}");
            assert!(
                model.devices.values().any(|d| d.tag == tag),
                "{tag} is missing"
            );
        }
    }
    let description = &model.devices[&shared].description;
    assert!(description.starts_with('u') && description.contains("step"));

    for replica in &mut replicas {
        wait_until(replica, |p| p.seq() == final_seq);
        assert_eq!(replica.model(), &model, "replica differs from the server");
    }
    let (stored, _) = SqliteStore::open(&running.db)
        .unwrap()
        .load(project_id)
        .unwrap();
    assert_eq!(stored, model, "database differs from the server");
}

#[test]
fn locks_block_other_users_until_released_or_disconnected() {
    let running = start();
    let project_id = create_project(&running);
    let mut anna = login(&running, "u1").open(project_id).unwrap();
    let mut ben = login(&running, "u2").open(project_id).unwrap();
    let k1 = DeviceId::generate();
    anna.execute(device_command(k1, "K1", None)).unwrap();
    let target = ObjectRef::new(ObjectKind::Device, k1.as_uuid());

    anna.lock(target).unwrap();
    wait_until(&mut ben, |p| p.lock_holder(target) == Some("u1"));
    let rename = |tag: &str| Command::RenameDevice {
        device: k1,
        tag: tag.into(),
    };
    let err = ben.execute(rename("K2")).unwrap_err();
    assert_eq!(
        err,
        ClientError::Server(WireError::Locked {
            kind: "device".into(),
            id: "-K1".into(),
            user: "u1".into()
        })
    );
    assert!(ben.lock(target).is_err());
    anna.execute(rename("K10")).unwrap();

    anna.unlock(target).unwrap();
    wait_until(&mut ben, |p| p.locks().is_empty());
    ben.lock(target).unwrap();
    ben.execute(rename("K11")).unwrap();
    wait_until(&mut anna, |p| p.lock_holder(target) == Some("u2"));

    // Closing the project (and its event connection) releases the locks.
    drop(ben);
    wait_until(&mut anna, |p| p.locks().is_empty());
    anna.execute(rename("K12")).unwrap();
    assert_eq!(anna.model().devices[&k1].tag, "K12");
}

#[test]
fn undo_and_redo_act_on_the_users_own_operations() {
    let running = start();
    let project_id = create_project(&running);
    let mut anna = login(&running, "u1").open(project_id).unwrap();
    let mut ben = login(&running, "u2").open(project_id).unwrap();
    anna.execute(device_command(DeviceId::generate(), "A1", None))
        .unwrap();
    ben.execute(device_command(DeviceId::generate(), "B1", None))
        .unwrap();
    let tags = |p: &RemoteProject| -> Vec<String> {
        let mut tags: Vec<String> = p.model().devices.values().map(|d| d.tag.clone()).collect();
        tags.sort();
        tags
    };
    anna.undo().unwrap();
    assert_eq!(tags(&anna), ["B1"]);
    wait_until(&mut ben, |p| p.model().devices.len() == 1);
    anna.redo().unwrap();
    ben.undo().unwrap();
    assert_eq!(tags(&ben), ["A1"]);
    assert_eq!(
        ben.undo().unwrap_err(),
        ClientError::Server(WireError::NothingToUndo)
    );
}

#[test]
fn logins_and_roles_are_enforced() {
    let running = start();
    assert_eq!(
        Connection::login(&running.base, "u1", "wrong").err(),
        Some(ClientError::Server(WireError::LoginFailed))
    );
    assert_eq!(
        Connection::login(&running.base, "nobody", "x").err(),
        Some(ClientError::Server(WireError::LoginFailed))
    );
    let project_id = create_project(&running);
    let viewer = login(&running, "vera");
    assert_eq!(
        viewer.create_project("P2", "x").unwrap_err(),
        ClientError::Server(WireError::Forbidden)
    );
    let mut view = viewer.open(project_id).unwrap();
    assert_eq!(
        view.execute(device_command(DeviceId::generate(), "K1", None))
            .unwrap_err(),
        ClientError::Server(WireError::Forbidden)
    );
    let editor = login(&running, "u1");
    assert_eq!(
        editor.create_project("P2", "x").unwrap_err(),
        ClientError::Server(WireError::Forbidden)
    );
    editor.logout().unwrap();
    assert_eq!(
        editor.projects().unwrap_err(),
        ClientError::Server(WireError::Unauthorized)
    );
    assert_eq!(viewer.projects().unwrap().len(), 1);
}
