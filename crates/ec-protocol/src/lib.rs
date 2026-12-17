//! L5 client/server interface: request and response bodies of the HTTP API
//! and the events pushed over WebSocket. All bodies are JSON.
//!
//! Endpoints (all except `login` need `Authorization: Bearer <token>`):
//!
//! | Method | Path | Body | Response |
//! |---|---|---|---|
//! | POST | `/api/login` | [`LoginRequest`] | [`LoginResponse`] |
//! | POST | `/api/logout` | – | – |
//! | GET | `/api/projects` | – | `Vec<ProjectInfo>` |
//! | POST | `/api/projects` | [`CreateProject`] | [`ProjectInfo`] |
//! | GET | `/api/projects/{id}/snapshot` | – | [`Snapshot`] |
//! | POST | `/api/projects/{id}/commands` | [`SubmitCommand`] | [`Submitted`] |
//! | POST | `/api/projects/{id}/undo` and `/redo` | [`SubmitUndo`] | [`Submitted`] |
//! | POST | `/api/projects/{id}/lock` and `/unlock` | [`LockRequest`] | – |
//! | GET | `/api/projects/{id}/events` | WebSocket upgrade | [`Event`] messages |
//!
//! Errors are returned with a 4xx/5xx status and a [`WireError`] body.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use ec_command::{Change, Command};
use ec_core::{Localizable, Message};
use ec_i18n::Resource;
use ec_model::{Object, ObjectRef, Project, ProjectId};
use ec_store::StoreError;

pub const PROTOCOL_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/protocol.ftl"),
}];

/// What a user may do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Read projects only.
    Viewer,
    /// Read and edit projects.
    Editor,
    /// Edit projects, create projects.
    Admin,
}

impl Role {
    pub const ALL: [Role; 3] = [Self::Viewer, Self::Editor, Self::Admin];

    pub fn key(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Editor => "editor",
            Self::Admin => "admin",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }

    pub fn can_edit(self) -> bool {
        self >= Self::Editor
    }

    pub fn can_admin(self) -> bool {
        self == Self::Admin
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub user: String,
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: String,
    pub role: Role,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub id: ProjectId,
    pub code: String,
    pub name: String,
}

impl From<&Project> for ProjectInfo {
    fn from(p: &Project) -> Self {
        Self {
            id: p.id,
            code: p.code.clone(),
            name: p.name.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateProject {
    pub code: String,
    pub name: String,
}

/// An object lock: while held, only its holder may change the object and
/// the objects belonging to it (pins of a device, terminals of a strip,
/// cores of a cable, symbols and wires of a sheet).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct LockInfo {
    pub target: ObjectRef,
    pub user: String,
}

/// The full state of a project at event sequence number `seq`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub project: Project,
    pub objects: Vec<Object>,
    pub seq: u64,
    pub locks: Vec<LockInfo>,
}

/// A command based on the state after event `seen_seq`. The server rejects
/// it if it changes an object another user changed after `seen_seq`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubmitCommand {
    pub seen_seq: u64,
    pub command: Command,
}

/// Undo or redo of the user's own most recent operation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubmitUndo {
    pub seen_seq: u64,
}

/// The sequence number of the event that carries the resulting changes.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Submitted {
    pub seq: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LockRequest {
    pub target: ObjectRef,
}

/// A message pushed to every client of a project, in sequence order.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Changes of one operation. `label` is the message ID of the command.
    Applied {
        seq: u64,
        user: String,
        label: String,
        changes: Vec<Change>,
    },
    /// The complete current list of locks.
    Locks { locks: Vec<LockInfo> },
    /// The client must reload the snapshot (for example after it fell behind).
    Reset,
}

/// An error as transmitted to clients.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum WireError {
    #[error("{kind} not found: {id}")]
    NotFound { kind: String, id: String },
    #[error("duplicate {kind}: {value}")]
    Duplicate { kind: String, value: String },
    #[error("invalid {field}: {value}")]
    InvalidValue { field: String, value: String },
    #[error("{kind} {id} is still in use")]
    InUse { kind: String, id: String },
    #[error("attribute {key} expects {expected}")]
    TypeMismatch { key: String, expected: String },
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("connection {connection} is drawn")]
    ConnectionDrawn { connection: String },
    #[error("{kind} {id} is locked by {user}")]
    Locked {
        kind: String,
        id: String,
        user: String,
    },
    #[error("{kind} {id} was changed by another user")]
    Stale { kind: String, id: String },
    #[error("project not found: {code}")]
    ProjectNotFound { code: String },
    #[error("duplicate project: {code}")]
    DuplicateProject { code: String },
    #[error("{kind} {id} was modified concurrently")]
    Conflict { kind: String, id: String },
    #[error("storage error: {detail}")]
    Storage { detail: String },
    #[error("wrong user name or password")]
    LoginFailed,
    #[error("not logged in")]
    Unauthorized,
    #[error("permission denied")]
    Forbidden,
    #[error("bad request: {detail}")]
    BadRequest { detail: String },
}

impl From<&ec_core::Error> for WireError {
    fn from(e: &ec_core::Error) -> Self {
        use ec_core::Error as E;
        match e.clone() {
            E::NotFound { kind, id } => Self::NotFound {
                kind: kind.into(),
                id,
            },
            E::Duplicate { kind, value } => Self::Duplicate {
                kind: kind.into(),
                value,
            },
            E::InvalidValue { field, value } => Self::InvalidValue {
                field: field.into(),
                value,
            },
            E::InUse { kind, id } => Self::InUse {
                kind: kind.into(),
                id,
            },
            E::TypeMismatch { key, expected } => Self::TypeMismatch {
                key,
                expected: expected.into(),
            },
            E::NothingToUndo => Self::NothingToUndo,
            E::NothingToRedo => Self::NothingToRedo,
            E::ConnectionDrawn { connection } => Self::ConnectionDrawn { connection },
            E::Locked { kind, id, user } => Self::Locked {
                kind: kind.into(),
                id,
                user,
            },
            E::Stale { kind, id } => Self::Stale {
                kind: kind.into(),
                id,
            },
        }
    }
}

impl From<&StoreError> for WireError {
    fn from(e: &StoreError) -> Self {
        match e {
            StoreError::ProjectNotFound(code) => Self::ProjectNotFound { code: code.clone() },
            StoreError::DuplicateProject(code) => Self::DuplicateProject { code: code.clone() },
            StoreError::Conflict { kind, id } => Self::Conflict {
                kind: (*kind).into(),
                id: id.clone(),
            },
            StoreError::Corrupt(detail) | StoreError::Backend(detail) => Self::Storage {
                detail: detail.clone(),
            },
        }
    }
}

impl WireError {
    /// The domain error this wire error was made from, if any.
    pub fn to_core(&self) -> Option<ec_core::Error> {
        use ec_core::{Error as E, intern_field, intern_kind, intern_type};
        Some(match self.clone() {
            Self::NotFound { kind, id } => E::NotFound {
                kind: intern_kind(&kind),
                id,
            },
            Self::Duplicate { kind, value } => E::Duplicate {
                kind: intern_kind(&kind),
                value,
            },
            Self::InvalidValue { field, value } => E::InvalidValue {
                field: intern_field(&field),
                value,
            },
            Self::InUse { kind, id } => E::InUse {
                kind: intern_kind(&kind),
                id,
            },
            Self::TypeMismatch { key, expected } => E::TypeMismatch {
                key,
                expected: intern_type(&expected),
            },
            Self::NothingToUndo => E::NothingToUndo,
            Self::NothingToRedo => E::NothingToRedo,
            Self::ConnectionDrawn { connection } => E::ConnectionDrawn { connection },
            Self::Locked { kind, id, user } => E::Locked {
                kind: intern_kind(&kind),
                id,
                user,
            },
            Self::Stale { kind, id } => E::Stale {
                kind: intern_kind(&kind),
                id,
            },
            _ => return None,
        })
    }

    fn to_store(&self) -> Option<StoreError> {
        Some(match self.clone() {
            Self::ProjectNotFound { code } => StoreError::ProjectNotFound(code),
            Self::DuplicateProject { code } => StoreError::DuplicateProject(code),
            Self::Conflict { kind, id } => StoreError::Conflict {
                kind: ec_core::intern_kind(&kind),
                id,
            },
            Self::Storage { detail } => StoreError::Backend(detail),
            _ => return None,
        })
    }
}

impl Localizable for WireError {
    fn message(&self) -> Message {
        if let Some(e) = self.to_core() {
            return e.message();
        }
        if let Some(e) = self.to_store() {
            return e.message();
        }
        match self {
            Self::LoginFailed => Message::new("protocol-login-failed"),
            Self::Unauthorized => Message::new("protocol-unauthorized"),
            Self::Forbidden => Message::new("protocol-forbidden"),
            Self::BadRequest { detail } => {
                Message::new("protocol-bad-request").arg("detail", detail.as_str())
            }
            _ => Message::new("protocol-bad-request").arg("detail", self.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_errors_survive_the_round_trip() {
        let errors = [
            ec_core::Error::Locked {
                kind: "sheet",
                id: "/1".into(),
                user: "anna".into(),
            },
            ec_core::Error::InvalidValue {
                field: "position",
                value: "0".into(),
            },
            ec_core::Error::Stale {
                kind: "device",
                id: "-K1".into(),
            },
        ];
        for e in errors {
            let json = serde_json::to_string(&WireError::from(&e)).unwrap();
            let wire: WireError = serde_json::from_str(&json).unwrap();
            assert_eq!(wire.to_core(), Some(e.clone()), "{json}");
            assert_eq!(wire.message(), e.message());
        }
        assert_eq!(
            WireError::from(&StoreError::Conflict {
                kind: "device",
                id: "x".into()
            })
            .message()
            .id,
            "store-conflict"
        );
    }

    #[test]
    fn roles_are_ordered_by_rights() {
        assert!(!Role::Viewer.can_edit());
        assert!(Role::Editor.can_edit() && !Role::Editor.can_admin());
        assert!(Role::Admin.can_edit() && Role::Admin.can_admin());
        assert_eq!(Role::from_key("editor"), Some(Role::Editor));
    }
}
