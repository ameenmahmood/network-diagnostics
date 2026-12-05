use super::*;
use diagnostic_model::StoragePolicy;
use rusqlite::{
    OpenFlags,
    backup::{Backup, StepResult},
};
use serde::Serialize;
use std::{
    fs::OpenOptions,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
#[cfg(test)]
#[path = "maintenance_tests.rs"]
pub(crate) mod tests;

const DATA_ROWS_PER_STEP: usize = 256;
const VACUUM_PAGES_PER_STEP: u32 = 64;
pub(super) const RESERVE: u64 = 2 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct StorageStatus {
    pub database_schema_version: u32,
    pub policy: StoragePolicy,
    pub database_and_wal_bytes: u64,
    pub retained_backup_bytes: u64,
    pub reusable_database_bytes: u64,
    pub incremental_reclamation: bool,
    pub quota_reached: bool,
    pub expired_sessions: u64,
    pub purging_sessions: u64,
    pub running_sessions: u64,
    pub free_space: SpaceStatus,
}

#[derive(Debug, Default, Serialize)]
pub struct MaintenanceReport {
    pub data_rows_deleted: u64,
    pub sessions_deleted: u64,
    pub pages_reclaimed: u64,
    pub checkpoint_deferred: bool,
    pub more_expired_data: bool,
    pub legacy_compaction_required: bool,
}

impl Store {
    /// Queries/export must not create, migrate, recover, or change journal mode.
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        let version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(1..=DATABASE_SCHEMA_VERSION).contains(&version) {
            return Err(StorageError::Invalid(
                "unsupported database schema; read-only access did not modify it".into(),
            ));
        }
        Ok(Self {
            connection,
            path: Some(path.into()),
            space_probe: None,
        })
    }

    pub fn policy(&self) -> Result<StoragePolicy> {
        let version: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let policy = if version < 2 {
            StoragePolicy::default()
        } else {
            self.connection.query_row(
                "SELECT retention_days,max_storage_mib FROM storage_policy WHERE id=1",
                [],
                |row| {
                    Ok(StoragePolicy {
                        retention_days: row.get(0)?,
                        max_storage_mib: row.get(1)?,
                    })
                },
            )?
        };
        policy
            .validate()
            .map_err(|error| StorageError::Invalid(error.to_string()))?;
        Ok(policy)
    }

    /// Caller holds the exclusive application writer lock. Changes apply on
    /// the next monitor start; lowering a limit never silently deletes evidence.
    pub fn configure_policy(&self, policy: StoragePolicy) -> Result<()> {
        policy
            .validate()
            .map_err(|error| StorageError::Invalid(error.to_string()))?;
        self.ensure_idle()?;
        let transaction = self.connection.unchecked_transaction()?;
        self.connection.execute(
            "UPDATE storage_policy SET retention_days=?1,max_storage_mib=?2 WHERE id=1",
            params![policy.retention_days, policy.max_storage_mib],
        )?;
        self.apply_page_limit()?;
        transaction.commit()?;
        Ok(())
    }

    pub fn storage_status(&self, utc_ns: u64) -> Result<StorageStatus> {
        let policy = self.policy()?;
        let disk = self.disk_bytes()?;
        let backups = self.backup_bytes()?;
        let page_size = self.pragma_u64("page_size")?;
        Ok(StorageStatus {
            free_space: self.space_status(),
            database_schema_version: self.pragma_u64("user_version")? as u32,
            policy,
            database_and_wal_bytes: disk,
            retained_backup_bytes: backups,
            reusable_database_bytes: self.pragma_u64("freelist_count")? * page_size,
            incremental_reclamation: self.pragma_u64("auto_vacuum")? == 2,
            quota_reached: disk.saturating_add(backups) >= policy.budget_bytes() - RESERVE,
            expired_sessions: self.connection.query_row(
                "SELECT count(*) FROM sessions WHERE state IN ('completed','interrupted') AND created_ns < ?1",
                [sql_integer(policy.cutoff_ns(utc_ns))?], |row| read_integer(row, 0),
            )?,
            purging_sessions: self.connection.query_row(
                "SELECT count(*) FROM sessions WHERE state='purging'", [], |row| read_integer(row, 0),
            )?,
            running_sessions: self.connection.query_row(
                "SELECT count(*) FROM sessions WHERE state='running'", [], |row| read_integer(row, 0),
            )?,
        })
    }

    fn pragma_u64(&self, name: &str) -> Result<u64> {
        // All callers pass internal constant pragma names, never CLI/import text.
        Ok(self
            .connection
            .query_row(&format!("PRAGMA {name}"), [], |row| read_integer(row, 0))?)
    }
    fn ensure_idle(&self) -> Result<()> {
        let running: u64 = self.connection.query_row(
            "SELECT count(*) FROM sessions WHERE state='running'",
            [],
            |row| read_integer(row, 0),
        )?;
        if running > 0 {
            return Err(StorageError::Invalid("storage maintenance/configuration requires idle monitoring; recover abandoned sessions only under the application writer lock".into()));
        }
        Ok(())
    }
    pub(super) fn apply_page_limit(&self) -> Result<()> {
        let page_size = self.pragma_u64("page_size")?;
        let pages = (self.policy()?.budget_bytes() - RESERVE) / page_size;
        // SQLite may clamp to the existing allocation after a deliberate budget
        // decrease. Physical accounting still prevents starting more collection.
        self.connection
            .pragma_update(None, "max_page_count", pages as i64)?;
        Ok(())
    }
    pub(super) fn disk_bytes(&self) -> Result<u64> {
        let Some(path) = &self.path else {
            return Ok(0);
        };
        let mut total = 0u64;
        for suffix in ["", "-wal", "-shm"] {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            match std::fs::metadata(PathBuf::from(name)) {
                Ok(metadata) => total = total.saturating_add(metadata.len()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(total)
    }
    pub(super) fn backup_bytes(&self) -> Result<u64> {
        Ok(self
            .scan_backups()?
            .iter()
            .fold(0u64, |sum, item| sum.saturating_add(item.bytes)))
    }

    pub(super) fn migration_backup(&self, budget: u64) -> Result<()> {
        self.snapshot_backup("v2", RESERVE, budget).map(|_| ())
    }
    fn snapshot_backup(
        &self,
        label: &str,
        extra_working_bytes: u64,
        budget: u64,
    ) -> Result<Option<PathBuf>> {
        let Some(path) = &self.path else {
            return Ok(None);
        };
        let db_bytes = self.pragma_u64("page_count")? * self.pragma_u64("page_size")?;
        self.require_space(
            db_bytes.saturating_add(extra_working_bytes),
            SPACE_FLOOR_BYTES,
        )?;
        if self
            .disk_bytes()?
            .saturating_add(self.backup_bytes()?)
            .saturating_add(db_bytes)
            .saturating_add(extra_working_bytes)
            > budget
        {
            return Err(StorageError::Invalid("consistent safety backup plus working space would exceed the storage budget; original database was preserved (read-only history/export remains available)".into()));
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| StorageError::Invalid("system clock predates backup epoch".into()))?
            .as_nanos();
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".pre-{label}-{stamp:x}.sqlite"));
        let destination = PathBuf::from(name);
        let temporary_path = destination.with_extension("tmp");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)?;
        let temporary = TemporaryExport(temporary_path);
        let mut target = Connection::open(&temporary.0)?;
        let start = Instant::now();
        {
            let backup = Backup::new(&self.connection, &mut target)?;
            loop {
                self.require_space(RESERVE, SPACE_FLOOR_BYTES)?;
                if start.elapsed() > Duration::from_secs(5) {
                    return Err(StorageError::Invalid(
                        "safety backup time budget exceeded; original database was preserved"
                            .into(),
                    ));
                }
                match backup.step(128)? {
                    StepResult::Done => break,
                    StepResult::More => {}
                    _ => {
                        return Err(StorageError::Invalid(
                            "safety backup is busy; original database was preserved".into(),
                        ));
                    }
                }
            }
        }
        // Only the closed standalone destination receives the recognizable marker.
        target.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA application_id=1313098049;")?;
        target
            .close()
            .map_err(|(_, error)| StorageError::Sql(error))?;
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&temporary.0)?
            .sync_all()?;
        self.require_space(RESERVE, SPACE_FLOOR_BYTES)?;
        std::fs::hard_link(&temporary.0, &destination)?;
        std::fs::remove_file(&temporary.0)?;
        Ok(Some(destination))
    }

    /// Bounded idle work: at most 256 observation/event rows and one session
    /// header per step, plus at most 64 reclaimed pages. Purging is resumable.
    pub fn maintenance_step(&mut self, utc_ns: u64) -> Result<MaintenanceReport> {
        self.ensure_idle()?;
        self.require_space(RESERVE, 0)?;
        let cutoff = sql_integer(self.policy()?.cutoff_ns(utc_ns))?;
        let transaction = self.connection.transaction()?;
        let candidate: Option<String> = transaction.query_row(
            "SELECT id FROM sessions WHERE state='purging' OR (state IN ('completed','interrupted') AND created_ns < ?1) ORDER BY CASE WHEN state='purging' THEN 0 ELSE 1 END,created_ns,id LIMIT 1",
            [cutoff], |row| row.get(0),
        ).optional()?;
        let mut report = MaintenanceReport::default();
        if let Some(session) = candidate {
            transaction.execute(
                "UPDATE sessions SET state='purging' WHERE id=?1",
                [&session],
            )?;
            let observations = transaction.execute(
                "DELETE FROM observations WHERE rowid IN (SELECT rowid FROM observations WHERE session_id=?1 LIMIT ?2)",
                params![session, DATA_ROWS_PER_STEP as i64],
            )?;
            let events = transaction.execute(
                "DELETE FROM events WHERE id IN (SELECT id FROM events WHERE session_id=?1 LIMIT ?2)",
                params![session, (DATA_ROWS_PER_STEP - observations) as i64],
            )?;
            report.data_rows_deleted = (observations + events) as u64;
            report.sessions_deleted = transaction.execute(
                "DELETE FROM sessions WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM observations WHERE session_id=?1) AND NOT EXISTS(SELECT 1 FROM events WHERE session_id=?1)",
                [&session],
            )? as u64;
        }
        transaction.commit()?;
        let before = self.pragma_u64("page_count")?;
        let mode = self.pragma_u64("auto_vacuum")?;
        report.legacy_compaction_required = mode != 2;
        if mode == 2 {
            self.connection.execute_batch(&format!(
                "PRAGMA incremental_vacuum({VACUUM_PAGES_PER_STEP})"
            ))?;
        }
        report.pages_reclaimed = before.saturating_sub(self.pragma_u64("page_count")?);
        report.checkpoint_deferred = self.checkpoint_idle()?;
        let status = self.storage_status(utc_ns)?;
        report.more_expired_data = status.expired_sessions + status.purging_sessions > 0;
        Ok(report)
    }

    pub(super) fn checkpoint_idle(&self) -> Result<bool> {
        self.connection.busy_timeout(Duration::ZERO)?;
        let result = self
            .connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                row.get::<_, i64>(0)
            });
        self.connection.busy_timeout(Duration::from_secs(5))?;
        Ok(result? != 0)
    }

    /// Explicit idle-only conversion for old DBs without incremental metadata.
    /// SQLite owns atomic rebuild/rollback; backup and working space count toward
    /// the policy. The VM progress hook cancels long rebuilds; no OS APIs here.
    pub fn compact_legacy(&mut self) -> Result<MaintenanceReport> {
        self.compact_with_timeout(Duration::from_secs(10))
    }
    fn compact_with_timeout(&mut self, timeout: Duration) -> Result<MaintenanceReport> {
        self.ensure_idle()?;
        if self.pragma_u64("auto_vacuum")? == 2 {
            return Err(StorageError::Invalid(
                "incremental reclamation is already enabled; use bounded maintenance".into(),
            ));
        }
        if self.checkpoint_idle()? {
            return Err(StorageError::Invalid(
                "checkpoint is blocked by a reader; compaction deferred".into(),
            ));
        }
        let original_mode = self.pragma_u64("auto_vacuum")?;
        let original_pages = self.pragma_u64("page_count")?;
        let working = original_pages * self.pragma_u64("page_size")? * 2 + RESERVE;
        self.snapshot_backup("compact", working, self.policy()?.budget_bytes())?;
        self.require_space(working, SPACE_FLOOR_BYTES)?;
        self.connection.pragma_update(None, "auto_vacuum", 2)?;
        let start = Instant::now();
        self.connection
            .progress_handler(1000, Some(move || start.elapsed() >= timeout))?;
        let result = self.connection.execute_batch("VACUUM");
        self.connection.progress_handler(0, None::<fn() -> bool>)?;
        if let Err(error) = result {
            self.connection
                .pragma_update(None, "auto_vacuum", original_mode as i64)?;
            return Err(StorageError::Sql(error));
        }
        self.apply_page_limit()?;
        Ok(MaintenanceReport {
            pages_reclaimed: original_pages.saturating_sub(self.pragma_u64("page_count")?),
            checkpoint_deferred: self.checkpoint_idle()?,
            ..Default::default()
        })
    }
}
