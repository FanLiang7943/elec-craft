//! SQLite implementation of [`ec_store::Store`], used for local single-user
//! mode, development and tests.

use std::path::Path;

use rusqlite::types::{Value as SqliteValue, ValueRef};
use rusqlite::{ErrorCode, Transaction, params_from_iter};

use ec_command::{History, UnitOfWork};
use ec_model::{Model, Project, ProjectId};
use ec_store::{Result, Store, StoreError, UserRecord};
use ec_store_sql::{Executor, Migration, SqlError, Value};

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        script: include_str!("../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        script: include_str!("../migrations/0002_schematic.sql"),
    },
    Migration {
        version: 3,
        script: include_str!("../migrations/0003_symbols.sql"),
    },
    Migration {
        version: 4,
        script: include_str!("../migrations/0004_users.sql"),
    },
];

fn backend(e: rusqlite::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

fn sql_error(e: rusqlite::Error) -> SqlError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == ErrorCode::ConstraintViolation
                && (f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                    || f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE) =>
        {
            SqlError::UniqueViolation
        }
        _ => SqlError::Other(e.to_string()),
    }
}

fn to_sqlite(v: &Value) -> SqliteValue {
    match v {
        Value::Null => SqliteValue::Null,
        Value::Int(i) => SqliteValue::Integer(*i),
        Value::Real(r) => SqliteValue::Real(*r),
        Value::Text(t) => SqliteValue::Text(t.clone()),
        Value::Bytes(b) => SqliteValue::Blob(b.clone()),
    }
}

fn from_sqlite(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::Int(i),
        ValueRef::Real(r) => Value::Real(r),
        ValueRef::Text(t) => Value::Text(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::Bytes(b.to_vec()),
    }
}

struct Exec<'a, 'c>(&'a Transaction<'c>);

impl Executor for Exec<'_, '_> {
    fn execute(&mut self, sql: &str, params: &[Value]) -> std::result::Result<u64, SqlError> {
        self.0
            .execute(sql, params_from_iter(params.iter().map(to_sqlite)))
            .map(|n| n as u64)
            .map_err(sql_error)
    }

    fn query(
        &mut self,
        sql: &str,
        params: &[Value],
    ) -> std::result::Result<Vec<Vec<Value>>, SqlError> {
        let mut stmt = self.0.prepare(sql).map_err(sql_error)?;
        let columns = stmt.column_count();
        let rows = stmt
            .query_map(params_from_iter(params.iter().map(to_sqlite)), |row| {
                (0..columns)
                    .map(|i| row.get_ref(i).map(from_sqlite))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)
    }
}

/// A project store in one SQLite database file.
pub struct SqliteStore {
    db: rusqlite::Connection,
}

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::init(rusqlite::Connection::open(path).map_err(backend)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(rusqlite::Connection::open_in_memory().map_err(backend)?)
    }

    fn init(db: rusqlite::Connection) -> Result<Self> {
        let store = Self { db };
        store.transaction(|x| {
            x.execute(ec_store_sql::CREATE_MIGRATIONS_TABLE, &[])?;
            for migration in ec_store_sql::pending(x, MIGRATIONS)? {
                ec_store_sql::apply_migration(x, &migration)?;
            }
            Ok(())
        })?;
        Ok(store)
    }

    /// Runs `f` in a transaction that is committed on success and rolled back otherwise.
    fn transaction<T>(&self, f: impl FnOnce(&mut Exec<'_, '_>) -> Result<T>) -> Result<T> {
        let tx = self.db.unchecked_transaction().map_err(backend)?;
        let value = f(&mut Exec(&tx))?;
        tx.commit().map_err(backend)?;
        Ok(value)
    }
}

impl Store for SqliteStore {
    fn create_project(&mut self, project: &Project) -> Result<()> {
        self.transaction(|x| ec_store_sql::create_project(x, project))
    }

    fn projects(&self) -> Result<Vec<Project>> {
        self.transaction(|x| ec_store_sql::projects(x))
    }

    fn load(&self, project: ProjectId) -> Result<(Model, History)> {
        self.transaction(|x| ec_store_sql::load(x, project))
    }

    fn import(&mut self, model: &Model) -> Result<()> {
        self.transaction(|x| ec_store_sql::import(x, model))
    }

    fn commit(&mut self, project: ProjectId, work: &UnitOfWork) -> Result<()> {
        self.transaction(|x| ec_store_sql::commit(x, project, work))
    }

    fn users(&self) -> Result<Vec<UserRecord>> {
        self.transaction(|x| ec_store_sql::users(x))
    }

    fn put_user(&mut self, user: &UserRecord) -> Result<()> {
        self.transaction(|x| ec_store_sql::put_user(x, user))
    }

    fn delete_user(&mut self, name: &str) -> Result<bool> {
        self.transaction(|x| ec_store_sql::delete_user(x, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conformance_in_memory() {
        ec_store::conformance::run_all(|| SqliteStore::open_in_memory().unwrap());
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.ecdb");
        let project = Project {
            id: ProjectId::generate(),
            rev: 1,
            code: "P1".into(),
            name: "Plant".into(),
        };
        SqliteStore::open(&path)
            .unwrap()
            .create_project(&project)
            .unwrap();
        let reopened = SqliteStore::open(&path).unwrap();
        assert_eq!(reopened.projects().unwrap(), vec![project]);
    }
}
