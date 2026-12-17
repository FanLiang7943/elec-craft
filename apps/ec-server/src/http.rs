//! HTTP API and WebSocket event stream (see `ec_protocol` for the endpoints).

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use tokio::sync::broadcast::error::RecvError;

use ec_model::ProjectId;
use ec_protocol::{
    CreateProject, Event, LockRequest, LoginRequest, LoginResponse, ProjectInfo, Snapshot,
    SubmitCommand, SubmitUndo, Submitted, WireError,
};

use crate::{Account, Op, Server};

/// A [`WireError`] as an HTTP response.
pub struct ApiError(pub WireError);

impl From<WireError> for ApiError {
    fn from(e: WireError) -> Self {
        Self(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            WireError::LoginFailed | WireError::Unauthorized => StatusCode::UNAUTHORIZED,
            WireError::Forbidden => StatusCode::FORBIDDEN,
            WireError::NotFound { .. } | WireError::ProjectNotFound { .. } => StatusCode::NOT_FOUND,
            WireError::Locked { .. }
            | WireError::Stale { .. }
            | WireError::Conflict { .. }
            | WireError::Duplicate { .. }
            | WireError::DuplicateProject { .. }
            | WireError::InUse { .. } => StatusCode::CONFLICT,
            WireError::Storage { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        (status, Json(self.0)).into_response()
    }
}

/// The session of the request's bearer token.
pub struct Auth {
    pub token: String,
    pub account: Account,
}

impl FromRequestParts<Arc<Server>> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        server: &Arc<Server>,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(WireError::Unauthorized)?
            .to_owned();
        let account = server.account(&token)?;
        Ok(Self { token, account })
    }
}

/// Runs blocking work (store access, command execution) off the async threads.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, WireError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| {
            ApiError(WireError::Storage {
                detail: e.to_string(),
            })
        })?
        .map_err(ApiError)
}

pub fn router(server: Arc<Server>) -> Router {
    Router::new()
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/projects", get(projects).post(create_project))
        .route("/api/projects/{id}/snapshot", get(snapshot))
        .route("/api/projects/{id}/commands", post(command))
        .route("/api/projects/{id}/undo", post(undo))
        .route("/api/projects/{id}/redo", post(redo))
        .route("/api/projects/{id}/lock", post(lock))
        .route("/api/projects/{id}/unlock", post(unlock))
        .route("/api/projects/{id}/events", get(events))
        .with_state(server)
}

async fn login(
    State(server): State<Arc<Server>>,
    Json(request): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    blocking(move || server.login(&request.user, &request.password))
        .await
        .map(Json)
}

async fn logout(State(server): State<Arc<Server>>, auth: Auth) -> StatusCode {
    server.logout(&auth.token);
    StatusCode::NO_CONTENT
}

async fn projects(
    State(server): State<Arc<Server>>,
    _auth: Auth,
) -> Result<Json<Vec<ProjectInfo>>, ApiError> {
    blocking(move || server.projects()).await.map(Json)
}

async fn create_project(
    State(server): State<Arc<Server>>,
    auth: Auth,
    Json(request): Json<CreateProject>,
) -> Result<Json<ProjectInfo>, ApiError> {
    blocking(move || server.create_project(&auth.account, request))
        .await
        .map(Json)
}

async fn snapshot(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    _auth: Auth,
) -> Result<Json<Snapshot>, ApiError> {
    blocking(move || Ok(server.hub(id)?.snapshot()))
        .await
        .map(Json)
}

async fn submit(
    server: Arc<Server>,
    id: ProjectId,
    auth: Auth,
    seen_seq: u64,
    op: Op,
) -> Result<Json<Submitted>, ApiError> {
    blocking(move || {
        let seq = server
            .hub(id)?
            .submit(&auth.account, &auth.token, seen_seq, op)?;
        Ok(Submitted { seq })
    })
    .await
    .map(Json)
}

async fn command(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    Json(request): Json<SubmitCommand>,
) -> Result<Json<Submitted>, ApiError> {
    submit(
        server,
        id,
        auth,
        request.seen_seq,
        Op::Command(request.command),
    )
    .await
}

async fn undo(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    Json(request): Json<SubmitUndo>,
) -> Result<Json<Submitted>, ApiError> {
    submit(server, id, auth, request.seen_seq, Op::Undo).await
}

async fn redo(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    Json(request): Json<SubmitUndo>,
) -> Result<Json<Submitted>, ApiError> {
    submit(server, id, auth, request.seen_seq, Op::Redo).await
}

async fn lock(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    Json(request): Json<LockRequest>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        server
            .hub(id)?
            .lock(&auth.account, &auth.token, request.target)
    })
    .await
    .map(|()| StatusCode::NO_CONTENT)
}

async fn unlock(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    Json(request): Json<LockRequest>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        server.hub(id)?.unlock(&auth.token, request.target);
        Ok(())
    })
    .await
    .map(|()| StatusCode::NO_CONTENT)
}

async fn events(
    State(server): State<Arc<Server>>,
    Path(id): Path<ProjectId>,
    auth: Auth,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let hub = blocking(move || server.hub(id)).await?;
    // Subscribe before the upgrade so that no event after the client's next
    // snapshot can be missed.
    let receiver = hub.subscribe();
    Ok(upgrade.on_upgrade(move |socket| async move {
        hub.socket_opened(&auth.token);
        stream(socket, receiver, hub.locks()).await;
        hub.socket_closed(&auth.token);
    }))
}

async fn send(socket: &mut WebSocket, event: &Event) -> bool {
    match serde_json::to_string(event) {
        Ok(json) => socket.send(Message::Text(json.into())).await.is_ok(),
        Err(_) => true,
    }
}

async fn stream(
    mut socket: WebSocket,
    mut receiver: tokio::sync::broadcast::Receiver<Arc<Event>>,
    locks: Vec<ec_protocol::LockInfo>,
) {
    if !send(&mut socket, &Event::Locks { locks }).await {
        return;
    }
    loop {
        tokio::select! {
            event = receiver.recv() => {
                let ok = match event {
                    Ok(event) => send(&mut socket, &event).await,
                    Err(RecvError::Lagged(_)) => send(&mut socket, &Event::Reset).await,
                    Err(RecvError::Closed) => false,
                };
                if !ok {
                    break;
                }
            }
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
