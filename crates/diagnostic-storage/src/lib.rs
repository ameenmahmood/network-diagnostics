//! Local single-writer storage with transactional batches and explicit status.
use diagnostic_model::recording::{
    EndCoverage, MAX_EVENT_BYTES, MAX_EVENTS, MAX_RECORDING_BYTES, RecordedState, Recording,
    RecordingError,
};
use diagnostic_model::{ClockAnchor, ProbeObservation, RouteInfo, SessionHeader};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use thiserror::Error;

mod maintenance;
pub use maintenance::{MaintenanceReport, StorageStatus};
mod backups;
mod export_events;
mod space;
mod validation;
pub use backups::{
    BackupEntry, BackupInventory, BackupPrunePolicy, BackupPruneReport, BackupValidation,
    backup_inventory_at,
};
pub use space::{SPACE_FLOOR_BYTES, SpaceStatus};
pub use validation::{CheckReason, CheckStatus, ValidationReport, check_database};
pub const DATABASE_SCHEMA_VERSION: u32 = 2;
const MAX_EVENT_KIND_BYTES: usize = 64;
const MAX_OBSERVATION_BYTES: usize = 4096;
const MAX_SESSION_HEADER_BYTES: usize = 4096;
const OBSERVATION_READ_COLUMNS: &str = "CASE WHEN octet_length(json) <= ?1 THEN json END, target_id, segment, epoch, sequence, completed_ns";
const BASE_SCHEMA:&str="CREATE TABLE sessions(id TEXT PRIMARY KEY, created_ns INTEGER NOT NULL, state TEXT NOT NULL, header TEXT NOT NULL);
CREATE TABLE observations(session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE, target_id TEXT NOT NULL, segment INTEGER NOT NULL, epoch INTEGER NOT NULL, sequence INTEGER NOT NULL, completed_ns INTEGER NOT NULL, json TEXT NOT NULL, PRIMARY KEY(session_id,target_id,segment,sequence));
CREATE TABLE events(id INTEGER PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE, monotonic_ns INTEGER NOT NULL, kind TEXT NOT NULL, json TEXT NOT NULL);
CREATE INDEX observation_window ON observations(session_id,target_id,segment,epoch,sequence);";

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("database operation failed: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("session data is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("filesystem operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("export failed replay validation: {0}")]
    ReplayValidation(#[from] RecordingError),
    #[error("session was not found")]
    SessionNotFound,
    #[error("session has expired and retention cleanup is in progress")]
    SessionPurging,
    #[error("{0}")]
    Invalid(String),
    #[error("storage validation did not establish readability: {0:?}")]
    Validation(ValidationReport),
    #[error(
        "available volume space {available_bytes} bytes is below the required reserve {required_bytes} bytes; persistence paused"
    )]
    LowSpace {
        available_bytes: u64,
        required_bytes: u64,
    },
    #[error(
        "available volume space is unavailable ({reason:?}, native error {native_error:?}); guarded operation refused"
    )]
    SpaceUnavailable {
        reason: diagnostic_model::SpaceFailure,
        native_error: Option<u32>,
    },
}
type Result<T> = std::result::Result<T, StorageError>;

#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
#[path = "../../../tools/test_temp.rs"]
mod test_temp;

pub enum FileFormat {
    Json,
    VerifiedJson,
    Csv,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FinalCheckpoint {
    Complete,
    Deferred,
    Failed { sqlite_code: Option<i32> },
}

#[derive(Debug, serde::Serialize)]
pub struct SessionInspection {
    pub format_version: u8,
    pub state: RecordedState,
    pub target_count: usize,
    pub observation_count: usize,
    pub event_count: usize,
    pub end_coverage: Option<EndCoverage>,
}

#[derive(Debug, serde::Serialize)]
pub struct StoredClockAnchor {
    pub segment_id: u64,
    pub monotonic_ns: u64,
    pub utc_unix_ns: u64,
    pub uncertainty_ns: u64,
}

#[derive(serde::Serialize)]
struct ExportEvent<'a, T> {
    data: T,
    kind: &'a str,
    monotonic_ns: u64,
}

struct ExportByteLimit<'a> {
    writer: &'a mut dyn Write,
    remaining: usize,
    exceeded: bool,
}

impl Write for ExportByteLimit<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.remaining {
            self.exceeded = true;
            return Err(std::io::Error::other("replay byte limit exceeded"));
        }
        let written = self.writer.write(bytes)?;
        self.remaining -= written;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}

#[derive(Default)]
struct RecordingBuffer(Vec<u8>);

impl Write for RecordingBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let needed = self.0.len() + bytes.len();
        if needed > self.0.capacity() {
            let capacity = needed.next_power_of_two().max(4096);
            self.0
                .try_reserve_exact(capacity - self.0.len())
                .map_err(|_| std::io::Error::other("recording buffer allocation failed"))?;
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct TemporaryExport(PathBuf);
impl Drop for TemporaryExport {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn sql_integer(value: u64) -> Result<i64> {
    i64::try_from(value)
        .map_err(|_| StorageError::Invalid("integer exceeds SQLite signed range".into()))
}
fn read_integer(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<u64> {
    u64::try_from(row.get::<_, i64>(index)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })
}

fn read_observation(row: &rusqlite::Row<'_>) -> Result<ProbeObservation> {
    let invalid = || StorageError::Invalid("invalid stored observation payload".into());
    let json: Option<String> = row.get(0)?;
    let json =
        json.ok_or_else(|| StorageError::Invalid("stored observation exceeds size limit".into()))?;
    let value: ProbeObservation = serde_json::from_str(&json).map_err(|_| invalid())?;
    value.validate().map_err(|_| invalid())?;
    let target = row.get_ref(1)?;
    if target.as_str().map_err(|_| invalid())? != value.target_id
        || read_integer(row, 2)? != value.segment_id
        || read_integer(row, 3)? != value.route_epoch
        || read_integer(row, 4)? != value.sequence
        || read_integer(row, 5)? != value.completed_ns
    {
        return Err(StorageError::Invalid(
            "stored observation contradicts its index".into(),
        ));
    }
    Ok(value)
}

pub struct Store {
    connection: Connection,
    path: Option<PathBuf>,
    space_probe: Option<Arc<dyn diagnostic_model::SpaceProbe>>,
}

impl Store {
    /// Unguarded portable embedding API. Product writers use `open_guarded`;
    /// missing providers remain explicit in status, never fabricated zeroes.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_backup_budget(path, 512)
    }
    /// A deliberately increased configuration budget may make room for a
    /// consistent migration snapshot; policy is saved separately after opening.
    pub fn open_with_backup_budget(path: &Path, max_storage_mib: u32) -> Result<Self> {
        Self::open_options(path, max_storage_mib, None)
    }
    /// Product writers supply the platform probe before any migration backup.
    pub fn open_guarded(
        path: &Path,
        max_storage_mib: u32,
        probe: Arc<dyn diagnostic_model::SpaceProbe>,
    ) -> Result<Self> {
        Self::open_options(path, max_storage_mib, Some(probe))
    }
    pub fn with_space_probe(mut self, probe: Arc<dyn diagnostic_model::SpaceProbe>) -> Self {
        self.space_probe = Some(probe);
        self
    }
    fn open_options(
        path: &Path,
        max_storage_mib: u32,
        space_probe: Option<Arc<dyn diagnostic_model::SpaceProbe>>,
    ) -> Result<Self> {
        let policy = diagnostic_model::StoragePolicy {
            max_storage_mib,
            ..Default::default()
        };
        policy
            .validate()
            .map_err(|error| StorageError::Invalid(error.to_string()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        let mut result = Self {
            connection,
            path: Some(path.into()),
            space_probe,
        };
        result.initialize_with_budget(policy.budget_bytes())?;
        Ok(result)
    }
    #[cfg(test)]
    fn memory() -> Result<Self> {
        let mut value = Self {
            connection: Connection::open_in_memory()?,
            path: None,
            space_probe: None,
        };
        value.initialize()?;
        Ok(value)
    }
    #[cfg(test)]
    fn initialize(&mut self) -> Result<()> {
        self.initialize_with_budget(diagnostic_model::StoragePolicy::default().budget_bytes())
    }
    fn initialize_with_budget(&mut self, backup_budget: u64) -> Result<()> {
        self.connection.busy_timeout(Duration::from_secs(5))?;
        let version: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > DATABASE_SCHEMA_VERSION {
            return Err(StorageError::Invalid(
                "database schema is newer than this application".into(),
            ));
        }
        // Set incremental metadata before WAL initializes a new database header.
        if version == 0 {
            self.connection.pragma_update(None, "auto_vacuum", 2)?;
        }
        self.connection.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=256; PRAGMA journal_size_limit=4194304;")?;
        if version == 1 {
            self.migration_backup(backup_budget)?;
        }
        if version < DATABASE_SCHEMA_VERSION {
            let transaction = self.connection.transaction()?;
            if version == 0 {
                transaction.execute_batch(BASE_SCHEMA)?;
            }
            transaction.execute_batch("CREATE TABLE storage_policy(id INTEGER PRIMARY KEY CHECK(id=1),retention_days INTEGER NOT NULL CHECK(retention_days BETWEEN 1 AND 365),max_storage_mib INTEGER NOT NULL CHECK(max_storage_mib BETWEEN 16 AND 8192));
            INSERT INTO storage_policy VALUES(1,7,512);
            CREATE INDEX events_session ON events(session_id,id);
            PRAGMA user_version=2;")?;
            transaction.commit()?;
        }
        self.apply_page_limit()?;
        Ok(())
    }
    pub fn recover_interrupted(&self) -> Result<usize> {
        // Caller holds the exclusive monitoring lock before recovery.
        Ok(self.connection.execute(
            "UPDATE sessions SET state='interrupted' WHERE state='running'",
            [],
        )?)
    }
    pub fn create_session(&self, header: &SessionHeader, utc_ns: u64) -> Result<()> {
        self.enforce_quota()?;
        header
            .config
            .validate()
            .map_err(|e| StorageError::Invalid(e.to_string()))?;
        let json = serde_json::to_string(header)?;
        if json.len() > MAX_SESSION_HEADER_BYTES {
            return Err(StorageError::Invalid(
                "session header exceeds size limit".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO sessions VALUES(?1,?2,'running',?3)",
            params![header.session_id, sql_integer(utc_ns)?, json],
        )?;
        Ok(())
    }
    pub fn write_batch(&mut self, session: &str, items: &[ProbeObservation]) -> Result<()> {
        self.enforce_quota()?;
        let transaction = self.connection.transaction()?;
        Self::insert_observations(&transaction, session, items)?;
        transaction.commit()?;
        Ok(())
    }
    fn insert_observations(
        connection: &Connection,
        session: &str,
        items: &[ProbeObservation],
    ) -> Result<()> {
        if items.len() > 256 {
            return Err(StorageError::Invalid(
                "writer batch exceeds 256 rows".into(),
            ));
        }
        for item in items {
            item.validate()
                .map_err(|e| StorageError::Invalid(e.to_string()))?;
            let json = serde_json::to_string(item)?;
            if json.len() > MAX_OBSERVATION_BYTES {
                return Err(StorageError::Invalid(
                    "stored observation exceeds size limit".into(),
                ));
            }
            connection.execute(
                "INSERT INTO observations VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    session,
                    item.target_id,
                    sql_integer(item.segment_id)?,
                    sql_integer(item.route_epoch)?,
                    sql_integer(item.sequence)?,
                    sql_integer(item.completed_ns)?,
                    json
                ],
            )?;
        }
        Ok(())
    }
    pub fn event(
        &self,
        session: &str,
        ns: u64,
        kind: &str,
        value: &serde_json::Value,
    ) -> Result<()> {
        self.enforce_quota()?;
        Self::insert_event(&self.connection, session, ns, kind, value)
    }
    fn insert_event(
        connection: &Connection,
        session: &str,
        ns: u64,
        kind: &str,
        value: &impl serde::Serialize,
    ) -> Result<()> {
        let json = serde_json::to_string(value)?;
        if kind.len() > MAX_EVENT_KIND_BYTES || json.len() > MAX_EVENT_BYTES {
            return Err(StorageError::Invalid("event exceeds size limit".into()));
        }
        connection.execute(
            "INSERT INTO events(session_id,monotonic_ns,kind,json) VALUES(?1,?2,?3,?4)",
            params![session, sql_integer(ns)?, kind, json],
        )?;
        Ok(())
    }
    pub fn anchor(&self, session: &str, anchor: &ClockAnchor) -> Result<()> {
        self.event(
            session,
            anchor.monotonic_ns,
            "clock_anchor",
            &serde_json::to_value(anchor)?,
        )
    }
    pub fn route(
        &self,
        session: &str,
        ns: u64,
        target: &str,
        epoch: u64,
        route: Option<&RouteInfo>,
    ) -> Result<()> {
        self.event(
            session,
            ns,
            "route",
            &serde_json::json!({"target_id":target,"epoch":epoch,"route":route}),
        )
    }
    pub fn finish(&self, session: &str, state: &str) -> Result<()> {
        if !["completed", "interrupted"].contains(&state) {
            return Err(StorageError::Invalid(
                "invalid terminal session state".into(),
            ));
        }
        self.connection.execute(
            "UPDATE sessions SET state=?1 WHERE id=?2",
            params![state, session],
        )?;
        self.checkpoint_finished_session()
    }
    /// Commit the final observation batch, coverage and state as a single unit.
    /// Once committed, report the subsequent checkpoint separately.
    pub fn finish_collection(
        &mut self,
        session: &str,
        items: &[ProbeObservation],
        end: Option<&EndCoverage>,
        interrupted: bool,
    ) -> Result<FinalCheckpoint> {
        if !interrupted && !end.is_some_and(|coverage| coverage.coverage_complete) {
            return Err(StorageError::Invalid(
                "completed collection requires complete terminal coverage".into(),
            ));
        }
        if let Some(coverage) = end {
            let config = self.header(session)?.config;
            config
                .validate()
                .map_err(|e| StorageError::Invalid(e.to_string()))?;
            coverage
                .validate_window(
                    config.duration_seconds * 1_000_000_000,
                    config.interval_ms * 1_000_000,
                    config.targets.len(),
                )
                .map_err(|e| StorageError::Invalid(e.to_string()))?;
        }
        if !items.is_empty() || end.is_some() {
            self.enforce_quota()?;
        }
        let transaction = self.connection.transaction()?;
        Self::insert_observations(&transaction, session, items)?;
        if let Some(coverage) = end {
            Self::insert_event(
                &transaction,
                session,
                coverage.actual_end_ns,
                "session_end",
                coverage,
            )?;
        }
        let state = if interrupted {
            "interrupted"
        } else {
            "completed"
        };
        let updated = transaction.execute(
            "UPDATE sessions SET state=?1 WHERE id=?2 AND state='running'",
            params![state, session],
        )?;
        if updated != 1 {
            return Err(StorageError::Invalid("collection is not running".into()));
        }
        transaction.commit()?;
        Ok(match self.checkpoint_idle() {
            Ok(false) => FinalCheckpoint::Complete,
            Ok(true) => FinalCheckpoint::Deferred,
            Err(StorageError::Sql(rusqlite::Error::SqliteFailure(code, _))) => {
                FinalCheckpoint::Failed {
                    sqlite_code: Some(code.extended_code),
                }
            }
            Err(_) => FinalCheckpoint::Failed { sqlite_code: None },
        })
    }
    fn checkpoint_finished_session(&self) -> Result<()> {
        if self.checkpoint_idle()? {
            eprintln!(
                "storage: final checkpoint deferred by an active reader; committed data remains in WAL"
            );
        }
        Ok(())
    }
    pub fn history(&self) -> Result<Vec<(String, String, u64)>> {
        let mut statement = self.connection.prepare(
            "SELECT id,
                    CASE WHEN state IN ('running','completed','interrupted','purging')
                         THEN state ELSE 'unknown' END,
                    created_ns
             FROM sessions ORDER BY created_ns DESC LIMIT 100",
        )?;
        Ok(statement
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, read_integer(row, 2)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Keep multi-query consumers consistent with concurrent idle retention.
    pub fn read_snapshot<T, E>(
        &self,
        read: impl FnOnce(&Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<StorageError>,
    {
        let snapshot = self
            .connection
            .unchecked_transaction()
            .map_err(StorageError::from)?;
        let result = read(self)?;
        snapshot.commit().map_err(StorageError::from)?;
        Ok(result)
    }
    pub fn header(&self, session: &str) -> Result<SessionHeader> {
        self.header_with_state(session).map(|(header, _)| header)
    }
    fn header_with_state(&self, session: &str) -> Result<(SessionHeader, RecordedState)> {
        let (state, json): (Option<String>, Option<String>) = self.connection.query_row(
            "SELECT CASE WHEN state IN ('running','completed','interrupted','purging') THEN state END,
                    CASE WHEN state <> 'purging' AND octet_length(header) <= ?2 THEN header END
             FROM sessions WHERE id=?1",
            params![session, MAX_SESSION_HEADER_BYTES as i64],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?.ok_or(StorageError::SessionNotFound)?;
        let state = match state.as_deref() {
            Some("running") => RecordedState::Running,
            Some("completed") => RecordedState::Completed,
            Some("interrupted") => RecordedState::Interrupted,
            Some("purging") => return Err(StorageError::SessionPurging),
            _ => return Err(StorageError::Invalid("invalid stored session state".into())),
        };
        let json =
            json.ok_or_else(|| StorageError::Invalid("session header exceeds size limit".into()))?;
        let header: SessionHeader = serde_json::from_str(&json)
            .map_err(|_| StorageError::Invalid("invalid stored session header".into()))?;
        if header.session_id != session {
            return Err(StorageError::Invalid(
                "stored session header contradicts its index".into(),
            ));
        }
        Ok((header, state))
    }
    pub fn end_metadata(&self, session: &str) -> Result<Option<serde_json::Value>> {
        let value:Option<String>=self.connection.query_row("SELECT json FROM events WHERE session_id=?1 AND kind='session_end' ORDER BY id DESC LIMIT 1",[session],|row|row.get(0)).optional()?;
        Ok(value.map(|text| serde_json::from_str(&text)).transpose()?)
    }
    /// Read one bounded terminal record without including stored text in errors.
    pub fn recorded_end_coverage(
        &self,
        session: &str,
    ) -> Result<Option<diagnostic_model::recording::EndCoverage>> {
        let invalid = || StorageError::Invalid("invalid final coverage record".into());
        let mut statement = self.connection.prepare(
            "SELECT CASE WHEN sessions.state IN ('completed','interrupted')
                         THEN sessions.state = 'completed' END,
                    events.monotonic_ns,
                    CASE WHEN octet_length(events.json) <= ?2 THEN events.json END
             FROM events JOIN sessions ON sessions.id = events.session_id
             WHERE events.session_id = ?1 AND events.kind = 'session_end' LIMIT 2",
        )?;
        let mut rows = statement.query(params![session, MAX_EVENT_BYTES as i64])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let completed: Option<bool> = row.get(0)?;
        let timestamp: i64 = row.get(1)?;
        let data: Option<String> = row.get(2)?;
        let completed = completed.ok_or_else(invalid)?;
        if rows.next()?.is_some() {
            return Err(invalid());
        }
        let end: EndCoverage =
            serde_json::from_str(data.as_deref().ok_or_else(invalid)?).map_err(|_| invalid())?;
        if u64::try_from(timestamp).ok() != Some(end.actual_end_ns)
            || (completed && !end.coverage_complete)
        {
            return Err(invalid());
        }
        Ok(Some(end))
    }
    pub fn observations(&self, session: &str, target: &str) -> Result<Vec<ProbeObservation>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {OBSERVATION_READ_COLUMNS} FROM observations
             WHERE session_id=?2 AND target_id=?3 ORDER BY segment,epoch,sequence LIMIT 86401",
        ))?;
        let mut result = Vec::new();
        let mut rows = statement.query(params![MAX_OBSERVATION_BYTES as i64, session, target])?;
        while let Some(row) = rows.next()? {
            result.push(read_observation(row)?);
        }
        if result.len() > 86400 {
            return Err(StorageError::Invalid("observation limit exceeded".into()));
        }
        Ok(result)
    }

    /// Read bounded, typed anchor data from one stored session without reporting free text.
    pub fn clock_anchors(&self, session: &str) -> Result<Vec<StoredClockAnchor>> {
        self.read_snapshot(|store| {
            store.header(session)?;
            let mut statement = store.connection.prepare(
                "SELECT monotonic_ns,
                        CASE WHEN octet_length(json) <= ?2 THEN json END
                 FROM events WHERE session_id=?1 AND kind='clock_anchor'
                 ORDER BY monotonic_ns,id LIMIT ?3",
            )?;
            let mut rows = statement.query(params![
                session,
                MAX_EVENT_BYTES as i64,
                MAX_EVENTS as i64 + 1
            ])?;
            let invalid = || StorageError::Invalid("invalid stored clock anchor".into());
            let mut anchors = Vec::new();
            while let Some(row) = rows.next()? {
                if anchors.len() == MAX_EVENTS {
                    return Err(StorageError::Invalid(
                        "stored clock anchor count exceeds limit".into(),
                    ));
                }
                let event_ns = read_integer(row, 0).map_err(|_| invalid())?;
                let data: Option<String> = row.get(1).map_err(|_| invalid())?;
                let anchor: ClockAnchor =
                    serde_json::from_str(data.as_deref().ok_or_else(invalid)?)
                        .map_err(|_| invalid())?;
                anchor.validate_recorded(event_ns).map_err(|_| invalid())?;
                anchors.push(StoredClockAnchor {
                    segment_id: anchor.segment_id,
                    monotonic_ns: anchor.monotonic_ns,
                    utc_unix_ns: anchor.utc_unix_ns,
                    uncertainty_ns: anchor.uncertainty_ns,
                });
            }
            Ok(anchors)
        })
    }

    pub fn export_json(
        &self,
        session: &str,
        out: &mut dyn Write,
        include_sensitive: bool,
    ) -> Result<()> {
        let snapshot = self.connection.unchecked_transaction()?;
        let (header, state) = self.header_with_state(session)?;
        let metadata = if include_sensitive {
            serde_json::to_value(&header)?
        } else {
            redacted_header(&header)
        };
        write!(
            out,
            "{{\"redacted\":{},\"state\":{},\"header\":{},\"observations\":[",
            !include_sensitive,
            serde_json::to_string(&state)?,
            metadata
        )?;
        let mut first = true;
        let mut statement = self.connection.prepare(&format!(
            "SELECT {OBSERVATION_READ_COLUMNS} FROM observations
             WHERE session_id=?2 ORDER BY target_id,segment,sequence",
        ))?;
        let mut observations = statement.query(params![MAX_OBSERVATION_BYTES as i64, session])?;
        while let Some(row) = observations.next()? {
            let mut observation = read_observation(row)?;
            if !include_sensitive {
                observation.reason = None;
            }
            if !first {
                write!(out, ",")?;
            }
            first = false;
            serde_json::to_writer(&mut *out, &observation)?;
        }
        write!(out, "],\"events\":[")?;
        first = true;
        let mut statement = self.connection.prepare(
            "SELECT monotonic_ns,
                    CASE WHEN octet_length(kind) <= ?2 THEN kind END,
                    CASE WHEN octet_length(json) <= ?3 THEN json END
             FROM events WHERE session_id=?1 ORDER BY monotonic_ns,id",
        )?;
        let mut events = statement.query(params![
            session,
            MAX_EVENT_KIND_BYTES as i64,
            MAX_EVENT_BYTES as i64
        ])?;
        while let Some(row) = events.next()? {
            let ns = read_integer(row, 0)?;
            let (Some(kind), Some(json)) = (
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ) else {
                return Err(StorageError::Invalid(
                    "stored event exceeds export size limit".into(),
                ));
            };
            let data: &serde_json::value::RawValue = serde_json::from_str(&json)
                .map_err(|_| StorageError::Invalid("invalid stored event payload".into()))?;
            if !first {
                write!(out, ",")?;
            }
            first = false;
            if include_sensitive {
                // Keep the original object fields visible to strict replay.
                serde_json::to_writer(
                    &mut *out,
                    &ExportEvent {
                        data,
                        kind: &kind,
                        monotonic_ns: ns,
                    },
                )?;
            } else {
                let (kind, data) = export_events::redact(kind, data, ns, &header.config)?;
                serde_json::to_writer(
                    &mut *out,
                    &ExportEvent {
                        data,
                        kind: &kind,
                        monotonic_ns: ns,
                    },
                )?;
            }
        }
        writeln!(out, "]}}")?;
        snapshot.commit()?;
        Ok(())
    }

    /// Check one stored session using the original payloads and the bounded replay loader.
    pub fn inspect_session(&self, session: &str) -> Result<SessionInspection> {
        let mut buffer = RecordingBuffer::default();
        self.export_json_with_replay_limit(session, &mut buffer, true)?;
        let recording = Recording::from_bytes(&buffer.0)?;
        Ok(SessionInspection {
            format_version: 1,
            state: recording.reported_state(),
            target_count: recording.config().target_count,
            observation_count: recording.observations().len(),
            event_count: recording.event_count(),
            end_coverage: recording.end().cloned(),
        })
    }

    fn export_json_with_replay_limit(
        &self,
        session: &str,
        out: &mut dyn Write,
        include_sensitive: bool,
    ) -> Result<()> {
        let mut bounded = ExportByteLimit {
            writer: out,
            remaining: MAX_RECORDING_BYTES,
            exceeded: false,
        };
        let result = self.export_json(session, &mut bounded, include_sensitive);
        if bounded.exceeded {
            return Err(RecordingError::TooLarge.into());
        }
        result
    }

    /// Publish a fully written export atomically without replacing any existing
    /// path. A hard link provides no-clobber semantics on Windows and Unix.
    /// Filesystems without hard-link support return an explicit error.
    pub fn export_file(
        &self,
        session: &str,
        output: &Path,
        format: FileFormat,
        include_sensitive: bool,
    ) -> Result<()> {
        use std::{
            fs::OpenOptions,
            io::{BufWriter, Seek},
            sync::atomic::{AtomicU64, Ordering},
            time::{SystemTime, UNIX_EPOCH},
        };
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if include_sensitive && matches!(format, FileFormat::Csv) {
            return Err(StorageError::Invalid(
                "CSV exports never include sensitive fields".into(),
            ));
        }
        self.header(session)?;
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| StorageError::Invalid("system clock predates export epoch".into()))?
            .as_nanos();
        let temporary_path = parent.join(format!(
            ".network-diagnostic-export-{stamp:x}-{:x}.tmp",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let verify_replay = matches!(format, FileFormat::VerifiedJson);
        let file = OpenOptions::new()
            .read(verify_replay)
            .write(true)
            .create_new(true)
            .open(&temporary_path)?;
        let temporary = TemporaryExport(temporary_path);
        let mut writer = BufWriter::new(file);
        match format {
            FileFormat::Json => self.export_json(session, &mut writer, include_sensitive)?,
            FileFormat::VerifiedJson => {
                self.export_json_with_replay_limit(session, &mut writer, include_sensitive)?
            }
            FileFormat::Csv => self.export_csv(session, &mut writer)?,
        }
        writer.flush()?;
        if verify_replay {
            let file = writer.get_mut();
            file.rewind()?;
            Recording::from_reader(file)?;
        }
        writer.get_ref().sync_all()?;
        drop(writer);
        std::fs::hard_link(&temporary.0, output)?;
        // Only the exact temporary file created above is ever removed. If this
        // fails, the complete destination remains valid and Drop retries cleanup.
        std::fs::remove_file(&temporary.0)?;
        Ok(())
    }
    pub fn export_csv(&self, session: &str, out: &mut dyn Write) -> Result<()> {
        let snapshot = self.connection.unchecked_transaction()?;
        self.header(session)?;
        writeln!(
            out,
            "target_id,sequence,segment_id,route_epoch,due_ns,dispatch_ns,complete_ns,outcome,api_rtt_ms,scheduling_impaired"
        )?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT {OBSERVATION_READ_COLUMNS} FROM observations
             WHERE session_id=?2 ORDER BY target_id,segment,sequence",
        ))?;
        let mut observations = statement.query(params![MAX_OBSERVATION_BYTES as i64, session])?;
        while let Some(row) = observations.next()? {
            let value = read_observation(row)?;
            if !value.target_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(StorageError::Invalid("unsafe CSV target ID".into()));
            }
            writeln!(
                out,
                "{},{},{},{},{},{},{},{:?},{},{}",
                value.target_id,
                value.sequence,
                value.segment_id,
                value.route_epoch,
                value.scheduled_due_ns,
                value
                    .dispatched_ns
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                value.completed_ns,
                value.outcome,
                value.api_rtt_ms.map(|v| v.to_string()).unwrap_or_default(),
                value.scheduling_impaired
            )?;
        }
        snapshot.commit()?;
        Ok(())
    }
    pub fn enforce_quota(&self) -> Result<()> {
        if self.path.is_some()
            && self.disk_bytes()?.saturating_add(self.backup_bytes()?)
                >= self.policy()?.budget_bytes() - maintenance::RESERVE
        {
            return Err(StorageError::Invalid("storage quota reached; collection stopped. Run storage status/maintain or deliberately raise the limit; no live evidence was deleted".into()));
        }
        self.require_space(maintenance::RESERVE, SPACE_FLOOR_BYTES)
    }
    pub fn exists(&self, session: &str) -> Result<bool> {
        Ok(self
            .connection
            .query_row("SELECT 1 FROM sessions WHERE id=?1", [session], |_| Ok(()))
            .optional()?
            .is_some())
    }
}

fn redacted_header(header: &SessionHeader) -> serde_json::Value {
    let platform = match header.platform.as_str() {
        platform @ ("windows" | "linux" | "synthetic") => platform,
        _ => "unknown",
    };
    let version = &header.collector_version;
    let mut components = version.split('.');
    let numeric_version = (0..3).all(|_| {
        components.next().is_some_and(|component| {
            !component.is_empty()
                && component.len() <= 10
                && component.bytes().all(|byte| byte.is_ascii_digit())
        })
    }) && components.next().is_none();
    serde_json::json!({
        "schema_version": header.schema_version,
        "session_id": "redacted-session",
        "provenance": header.provenance,
        "platform": platform,
        "collector_version": if numeric_version { version.as_str() } else { "unknown" },
        "target_count": header.config.targets.len(),
        "interval_ms": header.config.interval_ms,
        "timeout_ms": header.config.timeout_ms,
        "duration_seconds": header.config.duration_seconds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use diagnostic_model::{MonitorConfig, Outcome, Provenance, SendState};
    pub(super) fn header() -> SessionHeader {
        SessionHeader {
            schema_version: 1,
            session_id: "synthetic-session".into(),
            provenance: Provenance::Synthetic,
            collector_version: "test".into(),
            platform: "synthetic".into(),
            config: MonitorConfig {
                targets: vec!["192.0.2.1".parse().unwrap()],
                interval_ms: 1000,
                timeout_ms: 1000,
                duration_seconds: 5,
            },
        }
    }
    pub(super) fn observation() -> ProbeObservation {
        ProbeObservation {
            target_id: "t0".into(),
            sequence: 0,
            segment_id: 0,
            route_epoch: 0,
            scheduled_due_ns: 0,
            dispatched_ns: Some(0),
            completed_ns: 10,
            outcome: Outcome::Reply,
            api_rtt_ms: Some(1.0),
            send_state: SendState::ApiSubmitted,
            scheduling_impaired: false,
            native_error: None,
            reason: None,
        }
    }
    #[test]
    fn invalid_batch_rolls_back_and_crash_recovery_marks_interrupted() {
        let mut store = Store::memory().unwrap();
        let h = header();
        store.create_session(&h, 1).unwrap();
        let valid = observation();
        let mut invalid = valid.clone();
        invalid.sequence = 1;
        invalid.api_rtt_ms = None;
        assert!(
            store
                .write_batch(&h.session_id, &[valid.clone(), invalid])
                .is_err()
        );
        assert!(store.observations(&h.session_id, "t0").unwrap().is_empty());
        store.write_batch(&h.session_id, &[valid]).unwrap();
        assert_eq!(store.recover_interrupted().unwrap(), 1);
        assert_eq!(store.history().unwrap()[0].1, "interrupted");
    }

    #[test]
    fn final_state_failure_rolls_back_the_tail_and_coverage() {
        let mut store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        store.write_batch(session, &[observation()]).unwrap();
        let tail = ProbeObservation {
            sequence: 1,
            scheduled_due_ns: 1_000_000_000,
            dispatched_ns: Some(1_000_000_000),
            completed_ns: 1_000_000_010,
            ..observation()
        };
        let coverage = EndCoverage {
            stop_reason: "user_stop".into(),
            stop_horizon_ns: 1_500_000_000,
            actual_end_ns: 1_500_000_001,
            expected_slots_per_target: 2,
            missing_due_slots: 0,
            coverage_complete: true,
        };
        store
            .connection
            .execute_batch(
                "CREATE TEMP TRIGGER fail_final_state BEFORE UPDATE OF state ON sessions
                 BEGIN SELECT RAISE(ABORT, 'synthetic final state failure'); END;",
            )
            .unwrap();
        assert!(
            store
                .finish_collection(session, std::slice::from_ref(&tail), Some(&coverage), false)
                .is_err()
        );
        assert_eq!(store.history().unwrap()[0].1, "running");
        assert_eq!(store.observations(session, "t0").unwrap().len(), 1);
        assert!(store.end_metadata(session).unwrap().is_none());

        store
            .connection
            .execute_batch("DROP TRIGGER fail_final_state")
            .unwrap();
        store
            .finish_collection(session, &[tail], Some(&coverage), false)
            .unwrap();
        assert!(store.finish_collection(session, &[], None, true).is_err());
        assert_eq!(store.history().unwrap()[0].1, "completed");
        assert_eq!(store.observations(session, "t0").unwrap().len(), 2);
        let mut export = Vec::new();
        store.export_json(session, &mut export, false).unwrap();
        diagnostic_model::recording::Recording::from_reader(export.as_slice()).unwrap();
    }

    #[test]
    fn exports_redact_addresses_and_do_not_execute_csv_formulas() {
        let mut store = Store::memory().unwrap();
        let mut h = header();
        h.platform = "windows".into();
        h.collector_version = "0.1.5".into();
        store.create_session(&h, 1).unwrap();
        let mut sample = observation();
        sample.reason = Some("=SUM(1+1) private endpoint 192.0.2.99".into());
        store.write_batch(&h.session_id, &[sample]).unwrap();
        let route = RouteInfo {
            source: "192.0.2.2".parse().unwrap(),
            next_hop: "192.0.2.3".parse().unwrap(),
            interface_index: 1,
            interface_luid: 42,
            route_metric: 0,
            source_scope_id: 0,
        };
        store
            .route(&h.session_id, 0, "t0", 0, Some(&route))
            .unwrap();
        let mut output = vec![];
        store
            .export_json(&h.session_id, &mut output, false)
            .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("192.0.2."));
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["redacted"], true);
        assert_eq!(parsed["header"]["session_id"], "redacted-session");
        assert_eq!(parsed["header"]["platform"], "windows");
        assert_eq!(parsed["header"]["collector_version"], "0.1.5");
        let mut csv = vec![];
        store.export_csv(&h.session_id, &mut csv).unwrap();
        assert!(!String::from_utf8(csv).unwrap().contains("SUM"));
    }

    #[test]
    fn future_schema_is_rejected_before_journal_changes() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .pragma_update(None, "user_version", DATABASE_SCHEMA_VERSION + 1)
            .unwrap();
        let mut store = Store {
            connection,
            path: None,
            space_probe: None,
        };
        assert!(matches!(store.initialize(), Err(StorageError::Invalid(_))));
        let version: u32 = store
            .connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, DATABASE_SCHEMA_VERSION + 1);
    }

    #[test]
    fn failed_migration_does_not_leave_partial_schema() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute("CREATE TABLE sessions(existing_column TEXT)", [])
            .unwrap();
        let mut store = Store {
            connection,
            path: None,
            space_probe: None,
        };
        assert!(store.initialize().is_err());
        let count: i64 = store
            .connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='observations'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let version: u32 = store
            .connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!((count, version), (0, 0));
    }

    #[test]
    fn page_limit_simulates_disk_full_without_stressing_host() {
        let mut store = Store::memory().unwrap();
        let mut h = header();
        h.config.duration_seconds = 256;
        store.create_session(&h, 1).unwrap();
        let pages: i64 = store
            .connection
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        store
            .connection
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let batch: Vec<_> = (0..256)
            .map(|sequence| {
                let mut value = observation();
                value.sequence = sequence;
                value.scheduled_due_ns = sequence * 1_000_000_000;
                value.dispatched_ns = Some(value.scheduled_due_ns);
                value.completed_ns = value.scheduled_due_ns + 10;
                value.reason = Some("x".repeat(256));
                value
            })
            .collect();
        assert!(matches!(
            store.write_batch(&h.session_id, &batch),
            Err(StorageError::Sql(_))
        ));
        assert!(store.observations(&h.session_id, "t0").unwrap().is_empty());
        let coverage = EndCoverage {
            stop_reason: "duration".into(),
            stop_horizon_ns: 256_000_000_000,
            actual_end_ns: 256_000_000_001,
            expected_slots_per_target: 256,
            missing_due_slots: 0,
            coverage_complete: true,
        };
        assert!(matches!(
            store.finish_collection(&h.session_id, &batch, Some(&coverage), false),
            Err(StorageError::Sql(error))
                if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull)
        ));
        assert_eq!(store.history().unwrap()[0].1, "running");
        assert!(store.observations(&h.session_id, "t0").unwrap().is_empty());
        assert!(store.end_metadata(&h.session_id).unwrap().is_none());
    }

    #[test]
    fn sqlite_integer_overflow_is_explicit_and_atomic() {
        assert!(sql_integer(u64::MAX).is_err());
        let mut store = Store::memory().unwrap();
        let h = header();
        store.create_session(&h, 1).unwrap();
        let mut value = observation();
        value.completed_ns = u64::MAX;
        assert!(matches!(
            store.write_batch(&h.session_id, &[value]),
            Err(StorageError::Invalid(_))
        ));
        assert!(store.observations(&h.session_id, "t0").unwrap().is_empty());
    }

    #[test]
    fn session_header_checks_size_shape_and_identity_before_use() {
        let store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        let mut exact = serde_json::to_string(&h).unwrap();
        exact.push_str(&" ".repeat(MAX_SESSION_HEADER_BYTES - exact.len()));
        store
            .connection
            .execute("UPDATE sessions SET header=?1", [&exact])
            .unwrap();
        assert_eq!(store.header(session).unwrap().session_id, *session);

        let mut wrong_id = h.clone();
        wrong_id.session_id = "private-test-canary".into();
        for (payload, expected) in [
            (format!("{exact} "), "session header exceeds size limit"),
            (
                r#"{"private-test-canary":false}"#.into(),
                "invalid stored session header",
            ),
            (
                serde_json::to_string(&wrong_id).unwrap(),
                "stored session header contradicts its index",
            ),
        ] {
            store
                .connection
                .execute("UPDATE sessions SET header=?1", [&payload])
                .unwrap();
            assert_eq!(store.header(session).unwrap_err().to_string(), expected);
        }

        let mut too_large = h;
        too_large.session_id = "too-large".into();
        too_large.collector_version = "x".repeat(MAX_SESSION_HEADER_BYTES);
        assert!(store.create_session(&too_large, 2).is_err());
        assert!(!store.exists(&too_large.session_id).unwrap());
    }

    #[test]
    fn observation_reads_refuse_large_malformed_or_misindexed_rows() {
        let mut store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        let sample = observation();
        store
            .write_batch(session, std::slice::from_ref(&sample))
            .unwrap();
        let mut exact = serde_json::to_string(&sample).unwrap();
        exact.push_str(&" ".repeat(MAX_OBSERVATION_BYTES - exact.len()));
        store
            .connection
            .execute("UPDATE observations SET json=?1", [&exact])
            .unwrap();
        assert_eq!(store.observations(session, "t0").unwrap().len(), 1);
        store.export_json(session, &mut Vec::new(), false).unwrap();
        store.export_csv(session, &mut Vec::new()).unwrap();

        let mut wrong_target = sample;
        wrong_target.target_id = "t1".into();
        for (payload, expected) in [
            (format!("{exact} "), "stored observation exceeds size limit"),
            (
                r#"{"private-test-canary":true}"#.into(),
                "invalid stored observation payload",
            ),
            (
                serde_json::to_string(&wrong_target).unwrap(),
                "stored observation contradicts its index",
            ),
        ] {
            store
                .connection
                .execute("UPDATE observations SET json=?1", [&payload])
                .unwrap();
            for result in [
                store.observations(session, "t0").map(|_| ()),
                store.export_json(session, &mut Vec::new(), false),
                store.export_csv(session, &mut Vec::new()),
            ] {
                assert_eq!(result.unwrap_err().to_string(), expected);
            }
        }
    }

    #[test]
    fn stored_session_states_are_allowlisted_before_reading_or_export() {
        let mut store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        store.write_batch(session, &[observation()]).unwrap();

        for (state, expected) in [
            ("running", RecordedState::Running),
            ("completed", RecordedState::Completed),
            ("interrupted", RecordedState::Interrupted),
        ] {
            store
                .connection
                .execute("UPDATE sessions SET state=?1", [state])
                .unwrap();
            assert_eq!(store.inspect_session(session).unwrap().state, expected);
            assert_eq!(store.history().unwrap()[0].1, state);
        }

        let canary = "private-state-test".repeat(65_536);
        store
            .connection
            .execute("UPDATE sessions SET state=?1", [&canary])
            .unwrap();
        assert!(
            store.history().unwrap()[0].1 == "unknown",
            "unexpected stored state appeared in history"
        );
        for sensitive in [false, true] {
            let mut bytes = Vec::new();
            let error = store
                .export_json(session, &mut bytes, sensitive)
                .unwrap_err();
            assert!(bytes.is_empty());
            assert_eq!(error.to_string(), "invalid stored session state");
        }
        assert_eq!(
            store.inspect_session(session).unwrap_err().to_string(),
            "invalid stored session state"
        );
        store
            .connection
            .execute("UPDATE sessions SET state='purging'", [])
            .unwrap();
        assert_eq!(store.history().unwrap()[0].1, "purging");
        assert_eq!(
            store.header(session).unwrap_err().to_string(),
            "session has expired and retention cleanup is in progress"
        );
    }

    #[test]
    fn stored_session_check_rejects_duplicate_fields_in_original_event() {
        let store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        store
            .event(
                session,
                0,
                "capability",
                &serde_json::json!({
                    "route_notifications":"unavailable",
                    "fallback":"per-destination lookup"
                }),
            )
            .unwrap();
        assert_eq!(store.inspect_session(session).unwrap().event_count, 1);

        let stored = r#"{"route_notifications":"unavailable","fallback":"untrusted-canary","fallback":"per-destination lookup"}"#;
        store
            .connection
            .execute("UPDATE events SET json=?1", [stored])
            .unwrap();
        let result = store.inspect_session(session);
        assert!(
            matches!(
                result,
                Err(StorageError::ReplayValidation(RecordingError::Invalid(
                    "invalid event payload"
                )))
            ),
            "the strict inspection must see the original duplicate fields"
        );

        let mut ordinary = Vec::new();
        store.export_json(session, &mut ordinary, true).unwrap();
        assert!(std::str::from_utf8(&ordinary).unwrap().contains(stored));
        assert!(Recording::from_bytes(&ordinary).is_err());

        let directory = test_temp::directory(
            &std::env::temp_dir().canonicalize().unwrap(),
            "nd-event-verification-",
        )
        .unwrap();
        let output = directory.join("refused.json");
        let result = store.export_file(session, &output, FileFormat::VerifiedJson, true);
        let entries = std::fs::read_dir(&directory).unwrap().count();
        std::fs::remove_dir(&directory).unwrap();
        assert!(matches!(result, Err(StorageError::ReplayValidation(_))));
        assert_eq!(entries, 0);
    }

    #[test]
    fn redacted_export_rejects_duplicate_coverage_fields() {
        let store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        let cases = [
            (
                "skipped_range",
                r#"{"target_id":"t0","first_sequence":0,"count":2,"co\u0075nt":1,"reason":"collector_wake_gap"}"#,
                "invalid stored skipped range for redacted export",
            ),
            (
                "session_end",
                r#"{"stop_reason":"user_stop","stop_horizon_ns":1000000000,"actual_end_ns":1000000000,"expected_slots_per_target":1,"missing_due_slots":0,"missing_due_slots":1,"coverage_complete":false}"#,
                "invalid stored session end for redacted export",
            ),
        ];
        for (kind, payload, expected) in cases {
            store
                .connection
                .execute(
                    "INSERT OR REPLACE INTO events VALUES(1,?1,1000000000,?2,?3)",
                    params![session, kind, payload],
                )
                .unwrap();
            let result = store.export_json(session, &mut Vec::new(), false);
            assert_eq!(result.unwrap_err().to_string(), expected);
        }
    }

    #[test]
    fn stored_event_export_bounds_utf8_bytes_before_parsing() {
        let store = Store::memory().unwrap();
        let h = header();
        let session = &h.session_id;
        store.create_session(&h, 1).unwrap();
        store.finish(session, "interrupted").unwrap();
        let exact = "é".repeat((MAX_EVENT_BYTES - 2) / 2);
        let kind = "x".repeat(MAX_EVENT_KIND_BYTES);
        store
            .event(session, 0, &kind, &serde_json::Value::String(exact.clone()))
            .unwrap();
        let mut valid = Vec::new();
        store.export_json(session, &mut valid, false).unwrap();
        Recording::from_reader(valid.as_slice()).unwrap();

        for (kind, payload) in [
            (kind.clone(), format!("\"{exact}x\"")),
            (format!("{kind}x"), "{}".to_owned()),
        ] {
            store
                .connection
                .execute("UPDATE events SET kind=?1, json=?2", params![kind, payload])
                .unwrap();
            for sensitive in [false, true] {
                let error = store
                    .export_json(session, &mut Vec::new(), sensitive)
                    .unwrap_err();
                assert_eq!(error.to_string(), "stored event exceeds export size limit");
            }
        }
    }

    #[test]
    fn verified_export_writer_refuses_the_first_byte_beyond_its_limit() {
        let mut output = Vec::new();
        {
            let mut bounded = ExportByteLimit {
                writer: &mut output,
                remaining: 4,
                exceeded: false,
            };
            bounded.write_all(b"12").unwrap();
            bounded.write_all(b"34").unwrap();
            assert!(!bounded.exceeded);
            assert!(bounded.write_all(b"5").is_err());
            assert!(bounded.exceeded);
        }
        assert_eq!(output, b"1234");
    }

    #[test]
    fn atomic_export_never_overwrites_and_removes_failed_temporary_files() {
        let root = crate::test_temp::directory(
            &std::env::temp_dir().canonicalize().unwrap(),
            "nd-export-test-",
        )
        .unwrap();
        let output = root.join("export.json");
        let mut store = Store::memory().unwrap();
        let h = header();
        store.create_session(&h, 1).unwrap();
        store.write_batch(&h.session_id, &[observation()]).unwrap();
        store
            .export_file(&h.session_id, &output, FileFormat::Json, false)
            .unwrap();
        let original = std::fs::read(&output).unwrap();
        assert!(
            store
                .export_file(&h.session_id, &output, FileFormat::Json, false)
                .is_err()
        );
        assert_eq!(std::fs::read(&output).unwrap(), original);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        assert!(
            store
                .export_file(
                    "unknown",
                    &root.join("absent.json"),
                    FileFormat::Json,
                    false
                )
                .is_err()
        );
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        store
            .connection
            .execute("UPDATE observations SET json='{}'", [])
            .unwrap();
        let failed_output = root.join("incomplete.json");
        assert!(
            store
                .export_file(&h.session_id, &failed_output, FileFormat::Json, false)
                .is_err()
        );
        assert!(!failed_output.exists());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
