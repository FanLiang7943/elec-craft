//! MySQL 8.0 implementation of [`ec_store::Store`].
//!
//! The connection URL (`mysql://user:password@host:3306/database`) is supplied
//! by the caller; it is never logged or included in error messages.

use mysql::prelude::Queryable;
use mysql::{Opts, Params, Pool, TxOpts, Value as MyValue};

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

/// MySQL server error for duplicate primary or unique keys.
const ER_DUP_ENTRY: u16 = 1062;

fn sql_error(e: mysql::Error) -> SqlError {
    match &e {
        mysql::Error::MySqlError(server) if server.code == ER_DUP_ENTRY => {
            SqlError::UniqueViolation
        }
        _ => SqlError::Other(e.to_string()),
    }
}

fn backend(e: mysql::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

fn to_mysql(v: &Value) -> MyValue {
    match v {
        Value::Null => MyValue::NULL,
        Value::Int(i) => MyValue::Int(*i),
        Value::Real(r) => MyValue::Double(*r),
        Value::Text(t) => MyValue::Bytes(t.as_bytes().to_vec()),
        Value::Bytes(b) => MyValue::Bytes(b.clone()),
    }
}

fn from_mysql(v: MyValue) -> std::result::Result<Value, SqlError> {
    Ok(match v {
        MyValue::NULL => Value::Null,
        MyValue::Bytes(b) => Value::Bytes(b),
        MyValue::Int(i) => Value::Int(i),
        MyValue::UInt(u) => Value::Int(
            i64::try_from(u).map_err(|_| SqlError::Other(format!("integer {u} out of range")))?,
        ),
        MyValue::Float(f) => Value::Real(f64::from(f)),
        MyValue::Double(d) => Value::Real(d),
        other => Value::Text(other.as_sql(true)),
    })
}

fn params(values: &[Value]) -> Params {
    Params::Positional(values.iter().map(to_mysql).collect())
}

struct Exec<'a, 'c>(&'a mut mysql::Transaction<'c>);

impl Executor for Exec<'_, '_> {
    fn execute(&mut self, sql: &str, values: &[Value]) -> std::result::Result<u64, SqlError> {
        if values.is_empty() {
            self.0.query_drop(sql).map_err(sql_error)?;
        } else {
            self.0.exec_drop(sql, params(values)).map_err(sql_error)?;
        }
        Ok(self.0.affected_rows())
    }

    fn query(
        &mut self,
        sql: &str,
        values: &[Value],
    ) -> std::result::Result<Vec<Vec<Value>>, SqlError> {
        let rows: Vec<mysql::Row> = if values.is_empty() {
            self.0.query(sql).map_err(sql_error)?
        } else {
            self.0.exec(sql, params(values)).map_err(sql_error)?
        };
        rows.into_iter()
            .map(|row| row.unwrap().into_iter().map(from_mysql).collect())
            .collect()
    }
}

/// A project store in one MySQL database.
pub struct MySqlStore {
    pool: Pool,
}

impl MySqlStore {
    /// Connects and applies pending schema migrations.
    pub fn connect(url: &str) -> Result<Self> {
        let opts = Opts::from_url(url)
            .map_err(|_| StoreError::Backend("invalid MySQL connection URL".into()))?;
        let store = Self {
            pool: Pool::new(opts).map_err(backend)?,
        };
        store.transaction(|x| {
            x.execute(ec_store_sql::CREATE_MIGRATIONS_TABLE, &[])?;
            for migration in ec_store_sql::pending(x, MIGRATIONS)? {
                ec_store_sql::apply_migration(x, &migration)?;
            }
            Ok(())
        })?;
        Ok(store)
    }

    /// Name of the connected database.
    pub fn database_name(&self) -> Result<String> {
        let mut conn = self.pool.get_conn().map_err(backend)?;
        let name: Option<Option<String>> =
            conn.query_first("SELECT DATABASE()").map_err(backend)?;
        Ok(name.flatten().unwrap_or_default())
    }

    /// Runs `f` in a transaction that is committed on success and rolled back otherwise.
    fn transaction<T>(&self, f: impl FnOnce(&mut Exec<'_, '_>) -> Result<T>) -> Result<T> {
        let mut conn = self.pool.get_conn().map_err(backend)?;
        let mut tx = conn.start_transaction(TxOpts::default()).map_err(backend)?;
        let value = f(&mut Exec(&mut tx))?;
        tx.commit().map_err(backend)?;
        Ok(value)
    }
}

impl Store for MySqlStore {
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

    /// Test database URL from `EC_MYSQL_TEST_URL` or the git-ignored file
    /// `mysql-test.url` in the workspace root.
    fn test_url() -> Option<String> {
        std::env::var("EC_MYSQL_TEST_URL").ok().or_else(|| {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../mysql-test.url");
            std::fs::read_to_string(path)
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        })
    }

    /// Connects and empties all tables; refuses databases not named `*_test`.
    fn fresh_store(url: &str) -> MySqlStore {
        let store = MySqlStore::connect(url).expect("connect to the MySQL test database");
        let name = store.database_name().unwrap();
        assert!(
            name.ends_with("_test"),
            "refusing to wipe database {name:?}: test database names must end with _test"
        );
        store
            .transaction(|x| {
                for kind in ec_model::ObjectKind::ALL {
                    x.execute(
                        &format!("DELETE FROM {}", ec_store_sql::table(kind).name),
                        &[],
                    )?;
                }
                x.execute("DELETE FROM journal", &[])?;
                x.execute("DELETE FROM projects", &[])?;
                x.execute("DELETE FROM users", &[])?;
                Ok(())
            })
            .unwrap();
        store
    }

    #[test]
    fn conformance_mysql() {
        let Some(url) = test_url() else {
            eprintln!("skipped: no MySQL test database configured");
            return;
        };
        ec_store::conformance::run_all(|| fresh_store(&url));
    }
}
