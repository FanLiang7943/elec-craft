//! Dialect-neutral SQL storage logic shared by the `ec-store-*` implementations.
//!
//! Implementations provide an [`Executor`] over one database transaction plus
//! their dialect's migration scripts; table mapping, revision checks and the
//! command journal live here. Only portable SQL is generated: `?` placeholders,
//! no upserts, no auto-increment keys, no dialect-specific quoting.

mod mapping;

use ec_command::{Change, Entry, History, JournalOp, UnitOfWork};
use ec_model::{Model, ObjectKind, ObjectRef, Project, ProjectId};
use ec_store::{Result, StoreError, UserRecord};

pub use mapping::{TableDef, decode, encode, table};

/// A SQL value as exchanged with a database driver.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Bytes(Vec<u8>),
}

#[derive(Debug)]
pub enum SqlError {
    /// A primary-key or unique constraint was violated.
    UniqueViolation,
    Other(String),
}

impl From<SqlError> for StoreError {
    fn from(e: SqlError) -> Self {
        match e {
            SqlError::UniqueViolation => StoreError::Backend("unique constraint violated".into()),
            SqlError::Other(detail) => StoreError::Backend(detail),
        }
    }
}

/// Executes statements inside one open transaction.
pub trait Executor {
    /// Executes a statement and returns the number of affected rows.
    fn execute(&mut self, sql: &str, params: &[Value]) -> std::result::Result<u64, SqlError>;

    fn query(
        &mut self,
        sql: &str,
        params: &[Value],
    ) -> std::result::Result<Vec<Vec<Value>>, SqlError>;
}

/// A versioned schema script of one dialect.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub version: i64,
    pub script: &'static str,
}

const STATE_DONE: &str = "done";
const STATE_UNDONE: &str = "undone";

pub(crate) fn corrupt(detail: impl ToString) -> StoreError {
    StoreError::Corrupt(detail.to_string())
}

fn uuid_param(id: ec_core::Uuid) -> Value {
    Value::Bytes(id.as_bytes().to_vec())
}

fn int(v: &Value) -> Result<Option<i64>> {
    match v {
        Value::Null => Ok(None),
        Value::Int(i) => Ok(Some(*i)),
        Value::Text(t) => t.parse().map(Some).map_err(corrupt),
        Value::Bytes(b) => std::str::from_utf8(b)
            .map_err(corrupt)?
            .parse()
            .map(Some)
            .map_err(corrupt),
        Value::Real(r) => Err(corrupt(format!("expected integer, found {r}"))),
    }
}

/// Splits a migration script into statements; `--` comment lines are dropped.
pub fn statements(script: &str) -> Vec<String> {
    let without_comments: String = script
        .lines()
        .filter(|l| !l.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    without_comments
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Statement creating the migration bookkeeping table (portable DDL).
pub const CREATE_MIGRATIONS_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS schema_migrations (version BIGINT NOT NULL PRIMARY KEY)";

/// Versions of `migrations` that are not yet recorded as applied.
pub fn pending(x: &mut impl Executor, migrations: &[Migration]) -> Result<Vec<Migration>> {
    let applied: Vec<i64> = x
        .query("SELECT version FROM schema_migrations", &[])?
        .iter()
        .filter_map(|row| row.first().and_then(|v| int(v).ok().flatten()))
        .collect();
    Ok(migrations
        .iter()
        .filter(|m| !applied.contains(&m.version))
        .copied()
        .collect())
}

/// Applies one migration and records it.
pub fn apply_migration(x: &mut impl Executor, migration: &Migration) -> Result<()> {
    for statement in statements(migration.script) {
        x.execute(&statement, &[])?;
    }
    x.execute(
        "INSERT INTO schema_migrations (version) VALUES (?)",
        &[Value::Int(migration.version)],
    )?;
    Ok(())
}

fn project_from_row(row: Vec<Value>) -> Result<Project> {
    let mut r = mapping::Row::new(row);
    Ok(Project {
        id: ProjectId(r.uuid()?),
        rev: r.rev()?,
        code: r.text()?,
        name: r.text()?,
    })
}

pub fn create_project(x: &mut impl Executor, project: &Project) -> Result<()> {
    let existing = x.query(
        "SELECT id FROM projects WHERE code = ?",
        &[Value::Text(project.code.clone())],
    )?;
    if !existing.is_empty() {
        return Err(StoreError::DuplicateProject(project.code.clone()));
    }
    let rev = i64::try_from(project.rev).map_err(corrupt)?;
    match x.execute(
        "INSERT INTO projects (id, rev, code, name) VALUES (?, ?, ?, ?)",
        &[
            uuid_param(project.id.as_uuid()),
            Value::Int(rev),
            Value::Text(project.code.clone()),
            Value::Text(project.name.clone()),
        ],
    ) {
        Ok(_) => Ok(()),
        Err(SqlError::UniqueViolation) => Err(StoreError::DuplicateProject(project.code.clone())),
        Err(e) => Err(e.into()),
    }
}

pub fn projects(x: &mut impl Executor) -> Result<Vec<Project>> {
    x.query(
        "SELECT id, rev, code, name FROM projects ORDER BY code",
        &[],
    )?
    .into_iter()
    .map(project_from_row)
    .collect()
}

pub fn users(x: &mut impl Executor) -> Result<Vec<UserRecord>> {
    x.query(
        "SELECT name, password_hash, role FROM users ORDER BY name",
        &[],
    )?
    .into_iter()
    .map(|row| {
        let mut r = mapping::Row::new(row);
        Ok(UserRecord {
            name: r.text()?,
            password_hash: r.text()?,
            role: r.text()?,
        })
    })
    .collect()
}

pub fn put_user(x: &mut impl Executor, user: &UserRecord) -> Result<()> {
    x.execute(
        "DELETE FROM users WHERE name = ?",
        &[Value::Text(user.name.clone())],
    )?;
    x.execute(
        "INSERT INTO users (name, password_hash, role) VALUES (?, ?, ?)",
        &[
            Value::Text(user.name.clone()),
            Value::Text(user.password_hash.clone()),
            Value::Text(user.role.clone()),
        ],
    )?;
    Ok(())
}

pub fn delete_user(x: &mut impl Executor, name: &str) -> Result<bool> {
    Ok(x.execute(
        "DELETE FROM users WHERE name = ?",
        &[Value::Text(name.into())],
    )? > 0)
}

pub fn load(x: &mut impl Executor, project: ProjectId) -> Result<(Model, History)> {
    let pid = uuid_param(project.as_uuid());
    let found = x.query(
        "SELECT id, rev, code, name FROM projects WHERE id = ?",
        std::slice::from_ref(&pid),
    )?;
    let row = found
        .into_iter()
        .next()
        .ok_or_else(|| StoreError::ProjectNotFound(project.to_string()))?;
    let mut model = Model::new(project_from_row(row)?);
    for kind in ObjectKind::ALL {
        let def = table(kind);
        let sql = format!(
            "SELECT {} FROM {} WHERE project_id = ? ORDER BY id",
            def.columns.join(", "),
            def.name
        );
        for row in x.query(&sql, std::slice::from_ref(&pid))? {
            model.put(decode(kind, row)?);
        }
    }
    Ok((model, load_history(x, &pid)?))
}

fn load_history(x: &mut impl Executor, pid: &Value) -> Result<History> {
    let rows = x.query(
        "SELECT state, entry FROM journal WHERE project_id = ? ORDER BY seq",
        std::slice::from_ref(pid),
    )?;
    let mut history = History::default();
    for row in rows {
        let mut r = mapping::Row::new(row);
        let state = r.text()?;
        let entry: Entry = serde_json::from_str(&r.text()?).map_err(corrupt)?;
        match state.as_str() {
            STATE_DONE => history.done.push(entry),
            STATE_UNDONE => history.undone.push(entry),
            other => return Err(corrupt(format!("journal state {other}"))),
        }
    }
    history.undone.reverse();
    Ok(history)
}

fn conflict(target: ObjectRef) -> StoreError {
    StoreError::Conflict {
        kind: target.kind.key(),
        id: target.id.to_string(),
    }
}

/// Deletes a row only if it still has the expected revision.
fn delete_if_rev(x: &mut impl Executor, pid: &Value, target: ObjectRef, rev: u64) -> Result<()> {
    let sql = format!(
        "DELETE FROM {} WHERE id = ? AND project_id = ? AND rev = ?",
        table(target.kind).name
    );
    let rev = i64::try_from(rev).map_err(corrupt)?;
    let deleted = x.execute(&sql, &[uuid_param(target.id), pid.clone(), Value::Int(rev)])?;
    if deleted == 1 {
        Ok(())
    } else {
        Err(conflict(target))
    }
}

fn insert(x: &mut impl Executor, pid: &Value, object: &ec_model::Object) -> Result<()> {
    let def = table(object.kind());
    let sql = format!(
        "INSERT INTO {} (project_id, {}) VALUES (?{})",
        def.name,
        def.columns.join(", "),
        ", ?".repeat(def.columns.len())
    );
    let mut params = vec![pid.clone()];
    params.extend(encode(object)?);
    match x.execute(&sql, &params) {
        Ok(_) => Ok(()),
        Err(SqlError::UniqueViolation) => Err(conflict(object.obj_ref())),
        Err(e) => Err(e.into()),
    }
}

/// Rows per multi-row `INSERT` during import.
const IMPORT_BATCH_ROWS: usize = 200;

/// Creates the project of `model` and inserts all of its objects as they are,
/// without journal entries. The caller runs this inside one transaction.
pub fn import(x: &mut impl Executor, model: &Model) -> Result<()> {
    create_project(x, &model.project)?;
    let pid = uuid_param(model.project.id.as_uuid());
    let objects = model.objects();
    for kind in ObjectKind::ALL {
        let def = table(kind);
        let rows: Vec<&ec_model::Object> = objects.iter().filter(|o| o.kind() == kind).collect();
        let row = format!("(?{})", ", ?".repeat(def.columns.len()));
        for chunk in rows.chunks(IMPORT_BATCH_ROWS) {
            let sql = format!(
                "INSERT INTO {} (project_id, {}) VALUES {}",
                def.name,
                def.columns.join(", "),
                vec![row.as_str(); chunk.len()].join(", ")
            );
            let mut params = Vec::with_capacity(chunk.len() * (def.columns.len() + 1));
            for object in chunk {
                params.push(pid.clone());
                params.extend(encode(object)?);
            }
            match x.execute(&sql, &params) {
                Ok(_) => {}
                Err(SqlError::UniqueViolation) => {
                    return Err(StoreError::Conflict {
                        kind: kind.key(),
                        id: model.project.code.clone(),
                    });
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

/// Persists a unit of work. The caller runs this inside one transaction and
/// rolls back on error.
pub fn commit(x: &mut impl Executor, project: ProjectId, work: &UnitOfWork) -> Result<()> {
    let pid = uuid_param(project.as_uuid());
    let exists = x.query(
        "SELECT id FROM projects WHERE id = ?",
        std::slice::from_ref(&pid),
    )?;
    if exists.is_empty() {
        return Err(StoreError::ProjectNotFound(project.to_string()));
    }
    for change in &work.changes {
        match change {
            Change::Put { object } => {
                if object.rev() > 1 {
                    delete_if_rev(x, &pid, object.obj_ref(), object.rev() - 1)?;
                }
                insert(x, &pid, object)?;
            }
            Change::Delete { target, rev } => delete_if_rev(x, &pid, *target, *rev)?,
        }
    }
    apply_journal(x, &pid, &work.journal)
}

fn journal_seq(x: &mut impl Executor, sql: &str, pid: &Value) -> Result<Option<i64>> {
    let rows = x.query(sql, std::slice::from_ref(pid))?;
    match rows.first().and_then(|r| r.first()) {
        Some(v) => int(v),
        None => Ok(None),
    }
}

fn set_state(x: &mut impl Executor, pid: &Value, seq: Option<i64>, state: &str) -> Result<()> {
    let seq = seq.ok_or_else(|| corrupt("journal out of sync"))?;
    x.execute(
        "UPDATE journal SET state = ? WHERE project_id = ? AND seq = ?",
        &[Value::Text(state.into()), pid.clone(), Value::Int(seq)],
    )?;
    Ok(())
}

fn apply_journal(x: &mut impl Executor, pid: &Value, op: &JournalOp) -> Result<()> {
    match op {
        JournalOp::Push(entry) => {
            x.execute(
                "DELETE FROM journal WHERE project_id = ? AND state = ?",
                &[pid.clone(), Value::Text(STATE_UNDONE.into())],
            )?;
            let last = journal_seq(x, "SELECT MAX(seq) FROM journal WHERE project_id = ?", pid)?;
            let entry = serde_json::to_string(entry).map_err(corrupt)?;
            let inserted = x.execute(
                "INSERT INTO journal (project_id, seq, state, entry) VALUES (?, ?, ?, ?)",
                &[
                    pid.clone(),
                    Value::Int(last.unwrap_or(0) + 1),
                    Value::Text(STATE_DONE.into()),
                    Value::Text(entry),
                ],
            );
            match inserted {
                Ok(_) => Ok(()),
                Err(SqlError::UniqueViolation) => Err(StoreError::Conflict {
                    kind: "project",
                    id: "journal".into(),
                }),
                Err(e) => Err(e.into()),
            }
        }
        JournalOp::Undo => {
            let seq = journal_seq(
                x,
                "SELECT MAX(seq) FROM journal WHERE project_id = ? AND state = 'done'",
                pid,
            )?;
            set_state(x, pid, seq, STATE_UNDONE)
        }
        JournalOp::Redo => {
            let seq = journal_seq(
                x,
                "SELECT MIN(seq) FROM journal WHERE project_id = ? AND state = 'undone'",
                pid,
            )?;
            set_state(x, pid, seq, STATE_DONE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_scripts_into_statements() {
        let script =
            "-- comment; with semicolon\nCREATE TABLE a (x INT);\n\nCREATE TABLE b (y INT);\n";
        assert_eq!(
            statements(script),
            vec!["CREATE TABLE a (x INT)", "CREATE TABLE b (y INT)"]
        );
    }
}
