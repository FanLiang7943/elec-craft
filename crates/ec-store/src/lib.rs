//! L4 storage abstraction. Business code depends only on [`Store`]; SQL lives
//! in the `ec-store-*` implementations, each of which must pass
//! [`conformance::run_all`].

pub mod conformance;

use ec_command::{History, UnitOfWork};
use ec_core::{Localizable, Message, kind_message_id};
use ec_model::{Model, Project, ProjectId};

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("project not found: {0}")]
    ProjectNotFound(String),
    #[error("a project with code {0} already exists")]
    DuplicateProject(String),
    /// The stored revision differs from the expected one (concurrent modification).
    #[error("{kind} {id} was modified concurrently")]
    Conflict { kind: &'static str, id: String },
    #[error("stored data is invalid: {0}")]
    Corrupt(String),
    #[error("storage error: {0}")]
    Backend(String),
}

impl Localizable for StoreError {
    fn message(&self) -> Message {
        match self {
            StoreError::ProjectNotFound(code) => {
                Message::new("store-project-not-found").arg("code", code.as_str())
            }
            StoreError::DuplicateProject(code) => {
                Message::new("store-duplicate-project").arg("code", code.as_str())
            }
            StoreError::Conflict { kind, id } => Message::new("store-conflict")
                .term("kind", kind_message_id(kind))
                .arg("id", id.as_str()),
            StoreError::Corrupt(detail) => {
                Message::new("store-corrupt").arg("detail", detail.as_str())
            }
            StoreError::Backend(detail) => {
                Message::new("store-backend").arg("detail", detail.as_str())
            }
        }
    }
}

/// A user account of the multi-user server. `role` is a stable key
/// (`admin`, `editor`, `viewer`); the password is stored only as a hash.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UserRecord {
    pub name: String,
    pub password_hash: String,
    pub role: String,
}

/// Persistent storage of projects, their objects and their command journal.
pub trait Store {
    /// Creates an empty project. Project codes are unique.
    fn create_project(&mut self, project: &Project) -> Result<()>;

    /// All projects ordered by code.
    fn projects(&self) -> Result<Vec<Project>>;

    fn project_by_code(&self, code: &str) -> Result<Project> {
        self.projects()?
            .into_iter()
            .find(|p| p.code == code)
            .ok_or_else(|| StoreError::ProjectNotFound(code.to_owned()))
    }

    /// Loads the model and undo/redo history of a project.
    fn load(&self, project: ProjectId) -> Result<(Model, History)>;

    /// Creates the project of `model` with all of its objects in one
    /// transaction, without journal entries (bulk import and migration).
    fn import(&mut self, model: &Model) -> Result<()>;

    /// Persists a unit of work atomically. Fails with [`StoreError::Conflict`]
    /// (and writes nothing) if any stored revision differs from the expected one.
    fn commit(&mut self, project: ProjectId, work: &UnitOfWork) -> Result<()>;

    /// All user accounts ordered by name.
    fn users(&self) -> Result<Vec<UserRecord>>;

    /// Creates a user account or replaces the one with the same name.
    fn put_user(&mut self, user: &UserRecord) -> Result<()>;

    /// Deletes a user account; returns whether it existed.
    fn delete_user(&mut self, name: &str) -> Result<bool>;
}
