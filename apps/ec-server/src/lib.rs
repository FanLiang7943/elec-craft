//! `ec-server`: the multi-user server. The server is the authority: it
//! executes all commands with the shared core, persists them in the store and
//! pushes the changes to every connected client.

pub mod http;
pub mod hub;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};

use ec_i18n::Resource;
use ec_model::{Project, ProjectId};
use ec_protocol::{CreateProject, LoginResponse, ProjectInfo, Role, WireError};
use ec_store::{Store, StoreError, UserRecord};
use ec_store_mysql::MySqlStore;
use ec_store_sqlite::SqliteStore;

pub use hub::{Account, Hub, Op, SharedStore};

pub const SERVER_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/server.ftl"),
}];

/// `--db` value selecting the MySQL store.
pub const MYSQL_DB: &str = "mysql";

/// Opens the SQLite file `db`, or the MySQL database when `db` is `mysql`.
/// The MySQL URL comes from `EC_MYSQL_URL` or the file `mysql.url`.
pub fn open_store(db: &str) -> Result<Box<dyn Store + Send>, StoreError> {
    if db != MYSQL_DB {
        return Ok(Box::new(SqliteStore::open(db)?));
    }
    let url = std::env::var("EC_MYSQL_URL")
        .ok()
        .or_else(|| {
            std::fs::read_to_string("mysql.url")
                .ok()
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .ok_or_else(|| StoreError::Backend("no MySQL connection configured".into()))?;
    Ok(Box::new(MySqlStore::connect(&url)?))
}

pub fn hash_password(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .unwrap_or_default()
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}

/// A random session token (256 bits from the operating system's generator).
fn new_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Server {
    store: SharedStore,
    hubs: Mutex<HashMap<ProjectId, Arc<Hub>>>,
    sessions: Mutex<HashMap<String, Account>>,
}

impl Server {
    pub fn new(store: Box<dyn Store + Send>) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(Mutex::new(store)),
            hubs: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
        })
    }

    pub fn login(&self, user: &str, password: &str) -> Result<LoginResponse, WireError> {
        let record: Option<UserRecord> = lock(&self.store)
            .users()
            .map_err(|e| WireError::from(&e))?
            .into_iter()
            .find(|u| u.name == user);
        let role = record.as_ref().and_then(|r| Role::from_key(&r.role));
        let valid = match &record {
            Some(r) => verify_password(&r.password_hash, password),
            None => {
                // Spend the same time as for an existing user.
                verify_password(&hash_password("unused"), password);
                false
            }
        };
        let (true, Some(role)) = (valid, role) else {
            tracing::info!(user, "login failed");
            return Err(WireError::LoginFailed);
        };
        let token = new_token();
        lock(&self.sessions).insert(
            token.clone(),
            Account {
                name: user.to_owned(),
                role,
            },
        );
        tracing::info!(user, role = role.key(), "login");
        Ok(LoginResponse {
            token,
            user: user.to_owned(),
            role,
        })
    }

    pub fn logout(&self, token: &str) {
        if let Some(account) = lock(&self.sessions).remove(token) {
            tracing::info!(user = %account.name, "logout");
        }
        let hubs: Vec<Arc<Hub>> = lock(&self.hubs).values().cloned().collect();
        for hub in hubs {
            hub.release(token);
        }
    }

    pub fn account(&self, token: &str) -> Result<Account, WireError> {
        lock(&self.sessions)
            .get(token)
            .cloned()
            .ok_or(WireError::Unauthorized)
    }

    pub fn projects(&self) -> Result<Vec<ProjectInfo>, WireError> {
        Ok(lock(&self.store)
            .projects()
            .map_err(|e| WireError::from(&e))?
            .iter()
            .map(ProjectInfo::from)
            .collect())
    }

    pub fn create_project(
        &self,
        account: &Account,
        request: CreateProject,
    ) -> Result<ProjectInfo, WireError> {
        if !account.role.can_admin() {
            return Err(WireError::Forbidden);
        }
        let code = request.code.trim().to_owned();
        if !ec_rules::designation::is_valid_code(&code) {
            return Err(WireError::InvalidValue {
                field: "code".into(),
                value: code,
            });
        }
        let project = Project {
            id: ProjectId::generate(),
            rev: 1,
            code,
            name: request.name.trim().to_owned(),
        };
        lock(&self.store)
            .create_project(&project)
            .map_err(|e| WireError::from(&e))?;
        tracing::info!(user = %account.name, code = %project.code, "project created");
        Ok(ProjectInfo::from(&project))
    }

    /// The open project, loading it from the store on first use.
    pub fn hub(&self, id: ProjectId) -> Result<Arc<Hub>, WireError> {
        if let Some(hub) = lock(&self.hubs).get(&id) {
            return Ok(hub.clone());
        }
        let exists = self.projects()?.iter().any(|p| p.id == id);
        if !exists {
            return Err(WireError::ProjectNotFound {
                code: id.to_string(),
            });
        }
        let hub = Arc::new(Hub::load(self.store.clone(), id)?);
        Ok(lock(&self.hubs).entry(id).or_insert(hub).clone())
    }

    /// Creates or replaces a user account (server administration).
    pub fn put_user(&self, name: &str, password: &str, role: Role) -> Result<(), StoreError> {
        lock(&self.store).put_user(&UserRecord {
            name: name.to_owned(),
            password_hash: hash_password(password),
            role: role.key().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_hashed_and_verified() {
        let hash = hash_password("correct horse");
        assert!(hash.starts_with("$argon2"));
        assert!(!hash.contains("correct horse"));
        assert!(verify_password(&hash, "correct horse"));
        assert!(!verify_password(&hash, "wrong"));
        assert!(!verify_password("not a hash", "correct horse"));
        assert_ne!(hash, hash_password("correct horse"), "salted");
    }

    #[test]
    fn tokens_are_random() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
