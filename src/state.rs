//! Odiseus's memory of what it installed (spec: state-and-steps, R10 to R13).

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::lock::RunLock;
use crate::update::{Request, Verified};

/// Current schema version. Each entry of `MIGRATIONS` moves the schema up by one.
pub const SCHEMA_VERSION: i64 = 5;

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
    // 4: updates of one app (#9). At most one is unfinished. AUTOINCREMENT, because ids
    // name folders with copies and must never be used twice.
    "CREATE TABLE updates (
        id              INTEGER PRIMARY KEY AUTOINCREMENT,
        service         TEXT NOT NULL REFERENCES services(name),
        package         TEXT NOT NULL REFERENCES packages(name),
        package_version TEXT NOT NULL,
        old_image       TEXT NOT NULL,
        new_image       TEXT NOT NULL,
        stage           TEXT NOT NULL CHECK (stage IN ('copying', 'switching', 'rolling_back',
                        'updated', 'rolled_back', 'cancelled')),
        error           TEXT,
        started_at      INTEGER NOT NULL,
        ended_at        INTEGER
     );
     CREATE UNIQUE INDEX one_unfinished_update ON updates ((1)) WHERE ended_at IS NULL;",
    // 5: what the home chose, by name.
    "CREATE TABLE settings (name TEXT PRIMARY KEY, value TEXT NOT NULL);",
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

/// Where an unfinished update is. Recorded before the stage begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The new version has never started.
    Copying,
    /// The copy is complete; the new version may have started.
    Switching,
    RollingBack,
}

impl Stage {
    fn as_str(self) -> &'static str {
        match self {
            Stage::Copying => "copying",
            Stage::Switching => "switching",
            Stage::RollingBack => "rolling_back",
        }
    }
}

/// An unfinished update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub id: i64,
    pub service: String,
    pub package: String,
    pub package_version: String,
    pub old_image: String,
    pub new_image: String,
    pub stage: Stage,
    pub error: Option<String>,
}

/// What the state remembers about one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpRecord {
    pub state: OpState,
    pub resource_id: Option<String>,
    pub fingerprint: Option<String>,
    pub last_error: Option<String>,
    /// Odiseus finished it, also if it was left to the user later.
    pub finished: bool,
}

/// While a login that somebody changed is looked at it is `applying`, and it has the fingerprint
/// of when it was right.
const FINISHED: &str = "IFNULL((state = 'done' OR (state = 'manual' AND (manual_from = 'done' OR (manual_from = 'applying' AND fingerprint IS NOT NULL)))), 0)";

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

/// The app that this operation says is off.
pub fn off(id: &str, record: &OpRecord) -> Option<String> {
    let app = id.strip_suffix(".start")?;
    (record.state == OpState::Manual).then(|| app.to_owned())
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

    /// For what only looks. The file is not changed, not even to bring it up to date: an
    /// older Odiseus, which may be the one installed, can still open it afterwards. What is
    /// read is a copy in memory, brought up to date there, so nothing written to it is kept.
    pub fn open_to_look(path: &Path, _lock: &RunLock) -> Result<Self, StateError> {
        let file = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut db = Connection::open_in_memory()?;
        // All at once, and no waiting for ever: only a program from outside can hold it.
        if Backup::new(&file, &mut db)?.step(-1)? != StepResult::Done {
            return Err(StateError::Db("another program has it locked".into()));
        }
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
        let unused: bool = tx.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM package_services WHERE service = ?1)",
            params![service],
            |r| r.get(0),
        )?;
        let result = match existing {
            Some((existing_app, _)) if existing_app != app => {
                return Err(StateError::NameClash {
                    service: service.into(),
                    existing_app,
                    new_app: app.into(),
                });
            }
            // Nobody had it any more: it comes back, perhaps newer.
            Some((_, existing_image)) if existing_image != image && unused => {
                tx.execute(
                    "UPDATE services SET image = ?2 WHERE name = ?1",
                    params![service, image],
                )?;
                ServiceUse::Installed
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
                &format!("SELECT state, resource_id, fingerprint, last_error, {FINISHED} FROM operations WHERE id = ?1"),
                params![id],
                |r| {
                    Ok(OpRecord {
                        state: OpState::parse(&r.get::<_, String>(0)?),
                        resource_id: r.get(1)?,
                        fingerprint: r.get(2)?,
                        last_error: r.get(3)?,
                        finished: r.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    /// All recorded operations, including steps not yet attempted, in stable order.
    pub fn operations(&self) -> Result<Vec<(String, OpRecord)>, StateError> {
        let mut st = self.db.prepare(
            &format!("SELECT id, state, resource_id, fingerprint, last_error, {FINISHED} FROM operations ORDER BY id"),
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get(0)?,
                OpRecord {
                    state: OpState::parse(&r.get::<_, String>(1)?),
                    resource_id: r.get(2)?,
                    fingerprint: r.get(3)?,
                    last_error: r.get(4)?,
                    finished: r.get(5)?,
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

    /// The operations that Odiseus finished, also those that were left to the user later.
    pub fn finished(&self) -> Result<BTreeSet<String>, StateError> {
        let all = self.operations()?.into_iter();
        Ok(all.filter(|(_, r)| r.finished).map(|(id, _)| id).collect())
    }

    /// The apps that are off, or that somebody else starts: their container is manual.
    pub fn off(&self) -> Result<BTreeSet<String>, StateError> {
        let all = self.operations()?;
        Ok(all.iter().filter_map(|(id, r)| off(id, r)).collect())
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

    /// The version of an installed package. None once it is removed.
    pub fn package_version(&self, name: &str) -> Result<Option<String>, StateError> {
        Ok(self
            .db
            .query_row(
                "SELECT version FROM packages WHERE name = ?1
                 AND EXISTS (SELECT 1 FROM package_services WHERE package = ?1)",
                params![name],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// A new image for an app that this server does not run, so there is nothing to update.
    pub fn set_image(&self, name: &str, image: &str) -> Result<(), StateError> {
        self.db.execute(
            "UPDATE services SET image = ?2 WHERE name = ?1",
            params![name, image],
        )?;
        Ok(())
    }

    /// The image of an app that some package has.
    pub fn service_image(&self, name: &str) -> Result<Option<String>, StateError> {
        match self.is_removable(name)? {
            true => Ok(None),
            false => self.last_image(name),
        }
    }

    /// The same, also of an app that was removed: its data is still of that version.
    pub fn last_image(&self, name: &str) -> Result<Option<String>, StateError> {
        Ok(self
            .db
            .query_row(
                "SELECT image FROM services WHERE name = ?1",
                params![name],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The installed packages.
    pub fn packages(&self) -> Result<Vec<String>, StateError> {
        let mut st = self
            .db
            .prepare("SELECT DISTINCT package FROM package_services ORDER BY package")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Takes a package away. What was done in its apps stays written down, because their data
    /// stays too.
    pub fn remove_package(&mut self, name: &str) -> Result<(), StateError> {
        self.db.execute(
            "DELETE FROM package_services WHERE package = ?1",
            params![name],
        )?;
        Ok(())
    }

    /// Takes away all that is written of an app whose data is deleted: nothing was made inside
    /// it, and it may be installed in any version.
    pub fn forget_app(&mut self, service: &str) -> Result<(), StateError> {
        let prefix = format!("{service}.");
        let tx = self.db.transaction()?;
        tx.execute(
            "DELETE FROM operations WHERE substr(id, 1, ?2) = ?1",
            params![prefix, prefix.len() as i64],
        )?;
        // What was updated once has a record that points at it.
        tx.execute(
            "DELETE FROM updates WHERE service = ?1 AND ended_at IS NOT NULL
             AND service NOT IN (SELECT service FROM package_services)",
            [service],
        )?;
        tx.execute(
            "DELETE FROM services WHERE name = ?1
             AND name NOT IN (SELECT service FROM package_services)",
            [service],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn forget_setting(&mut self, name: &str) -> Result<(), StateError> {
        self.db
            .execute("DELETE FROM settings WHERE name = ?1", [name])?;
        Ok(())
    }

    pub fn unfinished_update(&self) -> Result<Option<Update>, StateError> {
        let row = self
            .db
            .query_row(
                "SELECT id, service, package, package_version, old_image, new_image, stage, error
                 FROM updates WHERE ended_at IS NULL",
                [],
                |r| {
                    let stage: String = r.get(6)?;
                    Ok((
                        stage.clone(),
                        Update {
                            id: r.get(0)?,
                            service: r.get(1)?,
                            package: r.get(2)?,
                            package_version: r.get(3)?,
                            old_image: r.get(4)?,
                            new_image: r.get(5)?,
                            stage: match stage.as_str() {
                                "copying" => Stage::Copying,
                                "switching" => Stage::Switching,
                                _ => Stage::RollingBack,
                            },
                            error: r.get(7)?,
                        },
                    ))
                },
            )
            .optional()?;
        match row {
            Some((s, u)) if s != u.stage.as_str() => {
                Err(StateError::Db(format!("unfinished update in stage {s}")))
            }
            row => Ok(row.map(|(_, u)| u)),
        }
    }

    pub fn begin_update(&mut self, r: &Request) -> Result<i64, StateError> {
        self.db.execute(
            "INSERT INTO updates
                (service, package, package_version, old_image, new_image, stage, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'copying', ?6)",
            params![
                r.service,
                r.package,
                r.package_version,
                r.old_image,
                r.new_image,
                now()
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Changes exactly one unfinished update, or fails.
    fn change_update(&self, changed: usize, id: i64) -> Result<(), StateError> {
        match changed {
            1 => Ok(()),
            _ => Err(StateError::Db(format!("update {id} is not in progress"))),
        }
    }

    pub fn set_update_stage(
        &mut self,
        id: i64,
        stage: Stage,
        error: Option<&str>,
    ) -> Result<(), StateError> {
        let n = self.db.execute(
            "UPDATE updates SET stage = ?2, error = ?3 WHERE id = ?1 AND ended_at IS NULL",
            params![id, stage.as_str(), error],
        )?;
        self.change_update(n, id)
    }

    /// Ends an update that left the old version in place.
    pub fn end_update(&mut self, id: i64, result: &str, error: &str) -> Result<(), StateError> {
        let n = self.db.execute(
            "UPDATE updates SET stage = ?2, error = ?3, ended_at = ?4
             WHERE id = ?1 AND ended_at IS NULL",
            params![id, result, error, now()],
        )?;
        self.change_update(n, id)
    }

    /// The new version is accepted: image, package version, fingerprints and the end of
    /// the update are recorded together or not at all.
    pub fn finish_update(&mut self, id: i64, verified: &[Verified]) -> Result<(), StateError> {
        let tx = self.db.transaction()?;
        let (service, package, version, image): (String, String, String, String) = tx.query_row(
            "SELECT service, package, package_version, new_image FROM updates
             WHERE id = ?1 AND ended_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        tx.execute(
            "UPDATE services SET image = ?2 WHERE name = ?1",
            params![service, image],
        )?;
        tx.execute(
            "UPDATE packages SET version = ?2 WHERE name = ?1",
            params![package, version],
        )?;
        for v in verified {
            tx.execute(
                "UPDATE operations SET state = 'done', fingerprint = ?2,
                    resource_id = COALESCE(?3, resource_id), last_error = NULL, changed_at = ?4
                 WHERE id = ?1 AND state <> 'manual'",
                params![v.operation, v.fingerprint, v.resource_id, now()],
            )?;
        }
        tx.execute(
            "UPDATE updates SET stage = 'updated', error = NULL, ended_at = ?2 WHERE id = ?1",
            params![id, now()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_service(&self, id: i64) -> Result<String, StateError> {
        Ok(self.db.query_row(
            "SELECT service FROM updates WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?)
    }

    /// Finished updates of a service before `id`: their copies can go.
    pub fn earlier_updates(&self, service: &str, id: i64) -> Result<Vec<i64>, StateError> {
        let mut st = self.db.prepare(
            "SELECT id FROM updates
             WHERE service = ?1 AND id < ?2 AND ended_at IS NOT NULL ORDER BY id",
        )?;
        let rows = st.query_map(params![service, id], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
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

    /// What the home chose under this name, if it did.
    pub fn setting(&self, name: &str) -> Result<Option<String>, StateError> {
        Ok(self
            .db
            .query_row("SELECT value FROM settings WHERE name = ?1", [name], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&mut self, name: &str, value: &str) -> Result<(), StateError> {
        self.db.execute(
            "INSERT INTO settings (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = ?2",
            params![name, value],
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
            "updates",
            "settings",
        ] {
            let since = match table {
                "updates" => 4,
                "settings" => 5,
                _ => 1,
            };
            if self.schema_version()? < since {
                continue;
            }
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
    fn who_only_looks_does_not_change_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("odiseus.db");
        let lock = crate::lock::acquire(&dir.path().join("lock")).unwrap();
        assert!(State::open_to_look(&path, &lock).is_err());
        assert!(!path.exists(), "looking makes no database");
        // As the version before left it, with something still only in the WAL.
        let old = Connection::open(&path).unwrap();
        old.pragma_update(None, "journal_mode", "WAL").unwrap();
        for sql in &MIGRATIONS[..MIGRATIONS.len() - 1] {
            old.execute_batch(sql).unwrap();
        }
        let before = SCHEMA_VERSION - 1;
        old.pragma_update(None, "user_version", before).unwrap();
        old.execute_batch(
            "INSERT INTO operations (id, state, changed_at) VALUES ('a.b', 'done', 1)",
        )
        .unwrap();
        for open_elsewhere in [true, false] {
            let s = State::open_to_look(&path, &lock).unwrap();
            assert_eq!(s.operation("a.b").unwrap().unwrap().state, OpState::Done);
            // What this version has and that one did not is there, and empty.
            assert_eq!(s.setting("x").unwrap(), None);
            let file = Connection::open(&path).unwrap();
            let version: i64 = file
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(version, before, "{open_elsewhere}");
        }
        drop(old);
        let kept = std::fs::read(&path).unwrap();
        State::open_to_look(&path, &lock).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), kept);
        // A newer one is still refused.
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert_eq!(
            State::open_to_look(&path, &lock).err(),
            Some(StateError::TooNew(SCHEMA_VERSION + 1))
        );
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
            // It has a fingerprint, so an `applying` one was right before.
            let finished = matches!(state, OpState::Done | OpState::Applying);
            assert_eq!(s.finished().unwrap().contains("a"), finished);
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

    fn request() -> Request {
        Request {
            service: "sonarr".into(),
            package: "multimedia".into(),
            package_version: "0.2.0".into(),
            old_image: "old".into(),
            new_image: "new".into(),
        }
    }

    #[test]
    fn finishing_an_update_records_everything_or_nothing() {
        let (_d, mut s) = fresh();
        s.add_service_use("multimedia", "0.1.0", "sonarr", "sonarr", "old")
            .unwrap();
        s.set_operation("sonarr.start", OpState::Done, Some("7"), Some("a"), None)
            .unwrap();
        let id = s.begin_update(&request()).unwrap();
        assert!(s.begin_update(&request()).is_err(), "one at a time");
        s.set_update_stage(id, Stage::Switching, None).unwrap();
        let verified = [Verified {
            operation: "sonarr.start",
            resource_id: None,
            fingerprint: "b".into(),
        }];
        s.db.execute_batch(
            "CREATE TRIGGER boom BEFORE UPDATE ON updates
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
        assert!(s.finish_update(id, &verified).is_err());
        assert_eq!(s.service_image("sonarr").unwrap().unwrap(), "old");
        assert_eq!(s.package_version("multimedia").unwrap().unwrap(), "0.1.0");
        let op = |s: &State| s.operation("sonarr.start").unwrap().unwrap();
        assert_eq!(op(&s).fingerprint.unwrap(), "a");
        assert_eq!(
            s.unfinished_update().unwrap().unwrap().stage,
            Stage::Switching
        );

        s.db.execute_batch("DROP TRIGGER boom").unwrap();
        s.finish_update(id, &verified).unwrap();
        assert_eq!(s.service_image("sonarr").unwrap().unwrap(), "new");
        assert_eq!(s.package_version("multimedia").unwrap().unwrap(), "0.2.0");
        assert_eq!(op(&s).fingerprint.unwrap(), "b");
        assert_eq!(op(&s).resource_id.unwrap(), "7");
        assert_eq!(s.unfinished_update().unwrap(), None);
        assert!(s.set_update_stage(id, Stage::RollingBack, None).is_err());
        assert!(s.end_update(id, "rolled_back", "late").is_err());
        let next = s.begin_update(&request()).unwrap();
        assert_eq!(s.earlier_updates("sonarr", next).unwrap(), [id]);
    }

    #[test]
    fn a_deleted_app_is_written_nowhere_and_the_others_stay() {
        let (_d, mut s) = fresh();
        s.add_service_use("a", "1", "immich", "immich", "i:2")
            .unwrap();
        s.add_service_use("b", "1", "files", "files", "f:1")
            .unwrap();
        s.register_operations(&["immich.start", "immich-db.start", "files.start"])
            .unwrap();
        let id = s
            .begin_update(&Request {
                service: "immich".into(),
                package: "a".into(),
                package_version: "2".into(),
                old_image: "i:1".into(),
                new_image: "i:2".into(),
            })
            .unwrap();
        s.end_update(id, "cancelled", "").unwrap();
        s.remove_package("a").unwrap();
        s.set_setting("language", "x").unwrap();
        s.forget_app("immich").unwrap();
        s.forget_setting("language").unwrap();
        let ids: Vec<String> = s.operations().unwrap().into_iter().map(|o| o.0).collect();
        assert_eq!(ids, ["files.start", "immich-db.start"]);
        assert_eq!(s.last_image("immich").unwrap(), None);
        assert_eq!(s.setting("language").unwrap(), None);
    }

    #[test]
    fn a_removed_package_leaves_what_the_others_use() {
        let (_d, mut s) = fresh();
        s.add_service_use("a", "1.0.0", "shared", "shared", "i:1")
            .unwrap();
        s.add_service_use("a", "1.0.0", "own", "own", "i:1")
            .unwrap();
        s.add_service_use("b", "1.0.0", "shared", "shared", "i:1")
            .unwrap();
        s.set_operation("own.login", OpState::Done, None, None, None)
            .unwrap();
        assert_eq!(s.packages().unwrap(), ["a", "b"]);
        s.remove_package("a").unwrap();
        assert_eq!(s.packages().unwrap(), ["b"]);
        assert_eq!(s.package_version("a").unwrap(), None);
        assert_eq!(s.package_version("b").unwrap().as_deref(), Some("1.0.0"));
        assert_eq!(s.service_image("shared").unwrap().as_deref(), Some("i:1"));
        assert_eq!(s.service_image("own").unwrap(), None);
        assert_eq!(s.last_image("own").unwrap().as_deref(), Some("i:1"));
        assert!(
            s.operation("own.login").unwrap().is_some(),
            "its data is there"
        );
        // It comes back with a newer version.
        s.add_service_use("a", "2.0.0", "own", "own", "i:2")
            .unwrap();
        assert_eq!(s.service_image("own").unwrap().as_deref(), Some("i:2"));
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
