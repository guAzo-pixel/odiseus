//! Odiseus's memory of what it installed (spec: state-and-steps, R10 to R13).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::lock::RunLock;

/// Current schema version. Each entry of `MIGRATIONS` moves the schema up by one.
pub const SCHEMA_VERSION: i64 = 3;

const MIGRATIONS: &[&str] = &[
    // 1: first schema.
    "CREATE TABLE services (
        name  TEXT PRIMARY KEY,
        app   TEXT NOT NULL,
        image TEXT NOT NULL
     );
     CREATE TABLE packages (
        name    TEXT PRIMARY KEY,
        version TEXT NOT NULL
     );
     CREATE TABLE package_services (
        package TEXT NOT NULL REFERENCES packages(name),
        service TEXT NOT NULL REFERENCES services(name),
        PRIMARY KEY (package, service)
     );
     CREATE TABLE operations (
        id          TEXT PRIMARY KEY,
        state       TEXT NOT NULL CHECK (state IN ('pending', 'applying', 'done', 'failed')),
        resource_id TEXT,
        fingerprint TEXT,
        last_error  TEXT,
        changed_at  INTEGER NOT NULL
     );
     CREATE TABLE runs (
        id         INTEGER PRIMARY KEY,
        command    TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        ended_at   INTEGER,
        result     TEXT
     );",
    // 2: drift and manual mode. Rebuild to extend SQLite's state CHECK constraint.
    "CREATE TABLE operations_v2 (
        id          TEXT PRIMARY KEY,
        state       TEXT NOT NULL CHECK (state IN
                    ('pending', 'applying', 'done', 'failed', 'changed', 'manual')),
        resource_id TEXT,
        fingerprint TEXT,
        last_error  TEXT,
        changed_at  INTEGER NOT NULL,
        manual_from TEXT
     );
     INSERT INTO operations_v2 (id, state, resource_id, fingerprint, last_error, changed_at)
        SELECT id, state, resource_id, fingerprint, last_error, changed_at FROM operations;
     DROP TABLE operations;
     ALTER TABLE operations_v2 RENAME TO operations;",
    // 3: v1 recorded drift only in last_error. Also fix databases already on v2,
    // including the state that a manual operation will return to.
    "UPDATE operations SET state = 'changed'
        WHERE state <> 'manual' AND last_error GLOB 'Changed*';
     UPDATE operations SET manual_from = 'changed'
        WHERE state = 'manual' AND last_error GLOB 'Changed*';",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpState {
    Pending,
    Applying,
    Done,
    Failed,
    Changed,
    Manual,
}

impl OpState {
    pub fn as_str(self) -> &'static str {
        match self {
            OpState::Pending => "pending",
            OpState::Applying => "applying",
            OpState::Done => "done",
            OpState::Failed => "failed",
            OpState::Changed => "changed",
            OpState::Manual => "manual",
        }
    }
    fn parse(s: &str) -> OpState {
        match s {
            "applying" => OpState::Applying,
            "done" => OpState::Done,
            "failed" => OpState::Failed,
            "changed" => OpState::Changed,
            "manual" => OpState::Manual,
            _ => OpState::Pending,
        }
    }
}

/// What the state remembers about one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpRecord {
    pub state: OpState,
    pub resource_id: Option<String>,
    pub fingerprint: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StateError {
    /// The database was written by a newer Odiseus.
    TooNew(i64),
    UnknownOperation(String),
    /// A service name is already used by another app.
    NameClash {
        service: String,
        existing_app: String,
        new_app: String,
    },
    Db(String),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StateError::UnknownOperation(id) => {
                write!(f, "unknown operation `{id}`; see odiseus status")
            }
            StateError::TooNew(v) => write!(
                f,
                "the state was written by a newer Odiseus (schema {v}, this one knows {SCHEMA_VERSION})"
            ),
            StateError::NameClash {
                service,
                existing_app,
                new_app,
            } => write!(
                f,
                "service `{service}` already exists as `{existing_app}`, cannot reuse it for `{new_app}`"
            ),
            StateError::Db(e) => write!(f, "state database error: {e}"),
        }
    }
}

impl From<rusqlite::Error> for StateError {
    fn from(e: rusqlite::Error) -> Self {
        StateError::Db(e.to_string())
    }
}

/// Result of adding a package's service.
#[derive(Debug, PartialEq, Eq)]
pub enum ServiceUse {
    /// The service was new on this server.
    Installed,
    /// It already existed; this package now uses it too.
    Shared,
    /// It already existed with another image (updates come in #9).
    SharedDifferentImage { existing: String },
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub struct State {
    db: Connection,
}

impl State {
    /// Opens the database, creating it and running migrations as needed.
    /// Needs the run lock, so migrations and every change happen under it (R14).
    pub fn open(path: &Path, _lock: &RunLock) -> Result<Self, StateError> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let mut s = State { db };
        s.migrate()?;
        Ok(s)
    }

    fn migrate(&mut self) -> Result<(), StateError> {
        let version: i64 = self
            .db
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StateError::TooNew(version));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = self.db.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64, StateError> {
        Ok(self
            .db
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Records a package and that it uses `service`, installing the service record if
    /// it is new. One transaction (decision 0015).
    pub fn add_service_use(
        &mut self,
        package: &str,
        package_version: &str,
        service: &str,
        app: &str,
        image: &str,
    ) -> Result<ServiceUse, StateError> {
        let tx = self.db.transaction()?;
        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT app, image FROM services WHERE name = ?1",
                params![service],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let result = match existing {
            Some((existing_app, _)) if existing_app != app => {
                return Err(StateError::NameClash {
                    service: service.into(),
                    existing_app,
                    new_app: app.into(),
                });
            }
            Some((_, existing_image)) if existing_image != image => {
                ServiceUse::SharedDifferentImage {
                    existing: existing_image,
                }
            }
            Some(_) => ServiceUse::Shared,
            None => {
                tx.execute(
                    "INSERT INTO services (name, app, image) VALUES (?1, ?2, ?3)",
                    params![service, app, image],
                )?;
                ServiceUse::Installed
            }
        };
        tx.execute(
            "INSERT INTO packages (name, version) VALUES (?1, ?2)
             ON CONFLICT(name) DO UPDATE SET version = excluded.version",
            params![package, package_version],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO package_services (package, service) VALUES (?1, ?2)",
            params![package, service],
        )?;
        tx.commit()?;
        Ok(result)
    }

    /// Packages that use a service, sorted.
    pub fn users_of(&self, service: &str) -> Result<Vec<String>, StateError> {
        let mut st = self
            .db
            .prepare("SELECT package FROM package_services WHERE service = ?1 ORDER BY package")?;
        let rows = st.query_map(params![service], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A service can be removed only when no package uses it.
    pub fn is_removable(&self, service: &str) -> Result<bool, StateError> {
        Ok(self.users_of(service)?.is_empty())
    }

    pub fn operation(&self, id: &str) -> Result<Option<OpRecord>, StateError> {
        Ok(self
            .db
            .query_row(
                "SELECT state, resource_id, fingerprint, last_error FROM operations WHERE id = ?1",
                params![id],
                |r| {
                    Ok(OpRecord {
                        state: OpState::parse(&r.get::<_, String>(0)?),
                        resource_id: r.get(1)?,
                        fingerprint: r.get(2)?,
                        last_error: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// All recorded operations, including steps not yet attempted, in stable order.
    pub fn operations(&self) -> Result<Vec<(String, OpRecord)>, StateError> {
        let mut st = self.db.prepare(
            "SELECT id, state, resource_id, fingerprint, last_error FROM operations ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get(0)?,
                OpRecord {
                    state: OpState::parse(&r.get::<_, String>(1)?),
                    resource_id: r.get(2)?,
                    fingerprint: r.get(3)?,
                    last_error: r.get(4)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Remember the whole plan without changing any existing operation.
    pub fn register_operations(&mut self, ids: &[&str]) -> Result<(), StateError> {
        let tx = self.db.transaction()?;
        for id in ids {
            tx.execute(
                "INSERT OR IGNORE INTO operations (id, state, changed_at) VALUES (?1, 'pending', ?2)",
                params![id, now()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Switch ownership without losing the previous state or resource identity.
    pub fn set_manual(&mut self, id: &str, enabled: bool) -> Result<(), StateError> {
        let record = self
            .operation(id)?
            .ok_or_else(|| StateError::UnknownOperation(id.into()))?;
        if (record.state == OpState::Manual) == enabled {
            return Ok(());
        }
        if enabled {
            self.db.execute(
                "UPDATE operations SET manual_from = state, state = 'manual', changed_at = ?2
                 WHERE id = ?1",
                params![id, now()],
            )?;
        } else {
            self.db.execute(
                "UPDATE operations SET state = COALESCE(manual_from, 'pending'),
                 manual_from = NULL, changed_at = ?2 WHERE id = ?1",
                params![id, now()],
            )?;
        }
        Ok(())
    }

    /// Sets an operation's state. Absent identity fields keep their stored value;
    /// an absent error clears it. Use `set_manual` to switch ownership.
    pub fn set_operation(
        &mut self,
        id: &str,
        state: OpState,
        resource_id: Option<&str>,
        fingerprint: Option<&str>,
        last_error: Option<&str>,
    ) -> Result<(), StateError> {
        self.db.execute(
            "INSERT INTO operations (id, state, resource_id, fingerprint, last_error, changed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                state = excluded.state,
                resource_id = COALESCE(excluded.resource_id, operations.resource_id),
                fingerprint = COALESCE(excluded.fingerprint, operations.fingerprint),
                last_error = excluded.last_error,
                changed_at = excluded.changed_at",
            params![
                id,
                state.as_str(),
                resource_id,
                fingerprint,
                last_error,
                now()
            ],
        )?;
        Ok(())
    }

    pub fn start_run(&mut self, command: &str) -> Result<i64, StateError> {
        self.db.execute(
            "INSERT INTO runs (command, started_at) VALUES (?1, ?2)",
            params![command, now()],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn end_run(&mut self, run: i64, result: &str) -> Result<(), StateError> {
        self.db.execute(
            "UPDATE runs SET ended_at = ?1, result = ?2 WHERE id = ?3",
            params![now(), result, run],
        )?;
        Ok(())
    }

    /// Everything stored as text, for tests that look for leaked secrets.
    pub fn dump(&self) -> Result<String, StateError> {
        let mut out = String::new();
        for table in [
            "services",
            "packages",
            "package_services",
            "operations",
            "runs",
        ] {
            let mut st = self.db.prepare(&format!("SELECT * FROM {table}"))?;
            let n = st.column_count();
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                for i in 0..n {
                    let v: rusqlite::types::Value = r.get(i)?;
                    out.push_str(&format!("{v:?} "));
                }
                out.push('\n');
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> (tempfile::TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::lock::acquire(&dir.path().join("lock")).unwrap();
        let s = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
        (dir, s)
    }

    fn open_at(path: &Path) -> Result<State, StateError> {
        let lock = crate::lock::acquire(&path.with_extension("lock")).unwrap();
        State::open(path, &lock)
    }

    #[test]
    fn new_database_gets_schema_and_reopen_is_noop() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        let mut s = open_at(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), SCHEMA_VERSION);
        s.set_operation("a.b", OpState::Done, Some("1"), Some("fp"), None)
            .unwrap();
        drop(s);
        let s = open_at(&path).unwrap();
        assert_eq!(s.operation("a.b").unwrap().unwrap().state, OpState::Done);
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert_eq!(
            open_at(&path).err(),
            Some(StateError::TooNew(SCHEMA_VERSION + 1))
        );
    }

    #[test]
    fn migration_preserves_v1_data_and_manual_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        db.execute_batch(
            "INSERT INTO services VALUES ('sonarr', 'sonarr', 'image');
             INSERT INTO packages VALUES ('multimedia', '0.1.0');
             INSERT INTO package_services VALUES ('multimedia', 'sonarr');
             INSERT INTO runs VALUES (1, 'install', 10, 20, 'stopped');
             INSERT INTO operations VALUES ('a', 'done', '42', 'fp', NULL, 123);
             INSERT INTO operations VALUES ('b', 'applying', NULL, NULL, 'uncertain', 124);
             INSERT INTO operations VALUES ('c', 'failed', NULL, NULL, 'failed', 125);
             INSERT INTO operations VALUES ('d', 'pending', NULL, NULL, NULL, 126);",
        )
        .unwrap();
        let before = State { db }.dump().unwrap();
        let mut s = open_at(&path).unwrap();
        assert_eq!(s.schema_version().unwrap(), SCHEMA_VERSION);
        // The only new column is NULL for every existing operation.
        assert_eq!(s.dump().unwrap().replace(" Null \n", " \n"), before);
        let record = s.operation("a").unwrap().unwrap();
        s.set_manual("a", true).unwrap();
        s.set_manual("a", true).unwrap();
        drop(s);
        let mut s = open_at(&path).unwrap();
        assert_eq!(s.operation("a").unwrap().unwrap().state, OpState::Manual);
        s.set_manual("a", false).unwrap();
        assert_eq!(s.operation("a").unwrap().unwrap(), record);
        assert_eq!(s.users_of("sonarr").unwrap(), ["multimedia"]);
    }

    #[test]
    fn migration_turns_v1_drift_into_changed_without_losing_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        for state in ["applying", "failed", "done"] {
            db.execute(
                "INSERT INTO operations VALUES (?1, ?1, '42', 'fp', 'Changed { field: old }', 123)",
                [state],
            )
            .unwrap();
        }
        drop(db);
        let s = open_at(&path).unwrap();
        for id in ["applying", "failed", "done"] {
            let record = s.operation(id).unwrap().unwrap();
            assert_eq!(record.state, OpState::Changed);
            assert_eq!(record.resource_id.as_deref(), Some("42"));
            assert_eq!(record.fingerprint.as_deref(), Some("fp"));
            let error = record.last_error.unwrap();
            assert_eq!(error, "Changed { field: old }");
        }
    }

    #[test]
    fn migration_keeps_v2_manual_drift_protected_when_manual_mode_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.execute_batch(MIGRATIONS[1]).unwrap();
        db.pragma_update(None, "user_version", 2).unwrap();
        db.execute_batch(
            "INSERT INTO operations VALUES
                ('a', 'manual', '42', 'fp', 'Changed { field: old }', 123, 'applying'),
                ('b', 'manual', NULL, NULL, 'uncertain', 124, 'applying');",
        )
        .unwrap();
        drop(db);

        let mut s = open_at(&path).unwrap();
        for id in ["a", "b"] {
            assert_eq!(s.operation(id).unwrap().unwrap().state, OpState::Manual);
            s.set_manual(id, false).unwrap();
        }
        let record = s.operation("a").unwrap().unwrap();
        assert_eq!(record.state, OpState::Changed);
        assert_eq!(record.resource_id.as_deref(), Some("42"));
        assert_eq!(record.fingerprint.as_deref(), Some("fp"));
        assert_eq!(s.operation("b").unwrap().unwrap().state, OpState::Applying);
    }

    #[test]
    fn manual_toggle_preserves_each_previous_state_and_rejects_unknown_ids() {
        let (_d, mut s) = fresh();
        for state in [
            OpState::Pending,
            OpState::Applying,
            OpState::Done,
            OpState::Changed,
            OpState::Failed,
        ] {
            s.set_operation("a", state, Some("42"), Some("fp"), Some("reason"))
                .unwrap();
            let record = s.operation("a").unwrap().unwrap();
            s.set_manual("a", true).unwrap();
            s.set_manual("a", true).unwrap();
            s.register_operations(&["a", "b"]).unwrap();
            assert_eq!(s.operation("a").unwrap().unwrap().state, OpState::Manual);
            s.set_manual("a", false).unwrap();
            s.set_manual("a", false).unwrap();
            assert_eq!(s.operation("a").unwrap().unwrap(), record);
        }
        assert_eq!(
            s.operations()
                .unwrap()
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        for enabled in [true, false] {
            assert_eq!(
                s.set_manual("unknown", enabled),
                Err(StateError::UnknownOperation("unknown".into()))
            );
        }
    }

    #[test]
    fn shared_service_is_recorded_once_with_two_users() {
        let (_d, mut s) = fresh();
        let q = "lscr.io/linuxserver/qbittorrent:x@sha256:1";
        assert_eq!(
            s.add_service_use("multimedia", "0.1.0", "qbittorrent", "qbittorrent", q)
                .unwrap(),
            ServiceUse::Installed
        );
        assert_eq!(
            s.add_service_use("books", "0.1.0", "qbittorrent", "qbittorrent", q)
                .unwrap(),
            ServiceUse::Shared
        );
        // Recording the same use twice changes nothing.
        s.add_service_use("books", "0.1.0", "qbittorrent", "qbittorrent", q)
            .unwrap();
        assert_eq!(s.users_of("qbittorrent").unwrap(), ["books", "multimedia"]);
        assert!(!s.is_removable("qbittorrent").unwrap());
    }

    #[test]
    fn same_name_other_app_is_an_error_and_changes_nothing() {
        let (_d, mut s) = fresh();
        s.add_service_use("multimedia", "0.1.0", "qbittorrent", "qbittorrent", "i")
            .unwrap();
        let err = s
            .add_service_use("other", "0.1.0", "qbittorrent", "transmission", "j")
            .unwrap_err();
        assert!(matches!(err, StateError::NameClash { .. }));
        assert_eq!(s.users_of("qbittorrent").unwrap(), ["multimedia"]);
    }

    #[test]
    fn same_app_other_image_is_reported() {
        let (_d, mut s) = fresh();
        s.add_service_use("a", "1.0.0", "sonarr", "sonarr", "old")
            .unwrap();
        assert_eq!(
            s.add_service_use("b", "1.0.0", "sonarr", "sonarr", "new")
                .unwrap(),
            ServiceUse::SharedDifferentImage {
                existing: "old".into()
            }
        );
    }

    #[test]
    fn set_operation_keeps_fields_not_given() {
        let (_d, mut s) = fresh();
        s.set_operation("x.y", OpState::Done, Some("42"), Some("fp1"), None)
            .unwrap();
        s.set_operation("x.y", OpState::Failed, None, None, Some("boom"))
            .unwrap();
        let r = s.operation("x.y").unwrap().unwrap();
        assert_eq!(r.state, OpState::Failed);
        assert_eq!(r.resource_id.as_deref(), Some("42"));
        assert_eq!(r.fingerprint.as_deref(), Some("fp1"));
        assert_eq!(r.last_error.as_deref(), Some("boom"));
    }

    #[test]
    fn failed_transaction_leaves_previous_state() {
        let (_d, mut s) = fresh();
        s.add_service_use("a", "1.0.0", "sonarr", "sonarr", "i")
            .unwrap();
        // A clash fails inside the transaction: nothing of it is kept.
        let _ = s.add_service_use("b", "1.0.0", "sonarr", "radarr", "i");
        assert_eq!(s.users_of("sonarr").unwrap(), ["a"]);
        let packages: i64 =
            s.db.query_row("SELECT COUNT(*) FROM packages", [], |r| r.get(0))
                .unwrap();
        assert_eq!(packages, 1);
    }

    #[test]
    fn failure_midway_through_a_change_rolls_it_back() {
        let (_d, mut s) = fresh();
        // Make the last insert of add_service_use fail, after the service row was written.
        s.db.execute_batch(
            "CREATE TRIGGER boom BEFORE INSERT ON package_services
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
        assert!(
            s.add_service_use("a", "1.0.0", "sonarr", "sonarr", "i")
                .is_err()
        );
        let services: i64 =
            s.db.query_row("SELECT COUNT(*) FROM services", [], |r| r.get(0))
                .unwrap();
        assert_eq!(services, 0, "the service row must be rolled back");
    }
}
