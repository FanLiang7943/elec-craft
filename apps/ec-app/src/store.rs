//! Opening the project store selected on the command line.

use ec_store::{Store, StoreError};
use ec_store_mysql::MySqlStore;
use ec_store_sqlite::SqliteStore;

pub const DEFAULT_DB: &str = "elec-craft.ecdb";
pub const MYSQL_DB: &str = "mysql";

pub enum OpenError {
    /// `--db mysql` was given but no connection URL is configured.
    NoMySqlUrl,
    Store(StoreError),
}

impl From<StoreError> for OpenError {
    fn from(e: StoreError) -> Self {
        OpenError::Store(e)
    }
}

/// Opens the SQLite file `db`, or the MySQL database when `db` is `mysql`.
///
/// The MySQL connection URL comes from `EC_MYSQL_URL` or the file `mysql.url`
/// in the current directory, so that credentials never appear on the command line.
pub fn open(db: &str) -> Result<Box<dyn Store>, OpenError> {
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
        .ok_or(OpenError::NoMySqlUrl)?;
    Ok(Box::new(MySqlStore::connect(&url)?))
}
