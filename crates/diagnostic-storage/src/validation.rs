//! Bounded read-only SQLite/schema inspection. No imported text in diagnostics.
use super::*;
use rusqlite::{ErrorCode, OpenFlags};
use serde::Serialize;
use std::{
    io,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Instant,
};

pub(super) const MAX_CHECK_BYTES: u64 = 512 * 1024 * 1024;
pub(super) const BACKUP_MARKER: u32 = 1_313_098_049;
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Passed,
    Missing,
    Unsupported,
    Corrupt,
    Inconsistent,
    Unavailable,
    Inconclusive,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckReason {
    ChecksPassed,
    MissingFile,
    NotRegularFile,
    SymbolicLink,
    UnsupportedPath,
    NotDatabase,
    SchemaVersion,
    SchemaShape,
    BackupMarker,
    SqliteCorrupt,
    QuickCheckFailed,
    ForeignKeyViolation,
    StoragePolicyInvalid,
    PermissionDenied,
    Busy,
    ReadOnly,
    IoFailure,
    OpenFailed,
    SqlFailure,
    Interrupted,
    BudgetExhausted,
    SizeLimit,
    InspectionLimit,
    IncompleteCopy,
    UnrecognizedName,
    ChangedDuringCheck,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum BackupKind {
    Managed,
    Legacy,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ValidationReport {
    pub format_version: u32,
    pub status: CheckStatus,
    pub reason: CheckReason,
    pub schema_version: Option<u32>,
    pub sqlite_code: Option<i32>,
    pub native_code: Option<i32>,
    #[serde(skip_serializing)]
    pub(super) backup_kind: Option<BackupKind>,
}
impl ValidationReport {
    pub(super) fn new(status: CheckStatus, reason: CheckReason) -> Self {
        Self {
            format_version: 1,
            status,
            reason,
            schema_version: None,
            sqlite_code: None,
            native_code: None,
            backup_kind: None,
        }
    }
    pub(super) fn inconclusive(reason: CheckReason) -> Self {
        Self::new(CheckStatus::Inconclusive, reason)
    }
}

pub(super) struct Budget {
    deadline: Instant,
    max_bytes: u64,
    interval: i32,
    max_callbacks: u64,
    callbacks: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
}
impl Budget {
    pub(super) fn new() -> Self {
        Self {
            deadline: Instant::now() + Duration::from_secs(5),
            max_bytes: MAX_CHECK_BYTES,
            interval: 1000,
            max_callbacks: 10_000,
            callbacks: Arc::new(AtomicU64::new(0)),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    pub(super) fn exhausted(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed) || Instant::now() >= self.deadline
    }
    #[cfg(test)]
    pub(super) fn test_callbacks(max_callbacks: u64) -> Self {
        Self {
            deadline: Instant::now() + Duration::from_secs(60),
            interval: 1,
            max_callbacks,
            ..Self::new()
        }
    }
    #[cfg(test)]
    pub(super) fn used_callbacks(&self) -> u64 {
        self.callbacks.load(Ordering::Relaxed)
    }
}
/// Read-only inspection of the configured live database, including its WAL.
/// No creation/migration/recovery, repair or authenticity/application-data proof.
pub fn check_database(path: &Path) -> ValidationReport {
    check_path(path, false, &Budget::new())
}

pub(super) fn io_failure(error: &io::Error) -> ValidationReport {
    let (status, reason) = match error.kind() {
        io::ErrorKind::NotFound => (CheckStatus::Missing, CheckReason::MissingFile),
        io::ErrorKind::PermissionDenied => {
            (CheckStatus::Unavailable, CheckReason::PermissionDenied)
        }
        _ => (CheckStatus::Unavailable, CheckReason::IoFailure),
    };
    let mut report = ValidationReport::new(status, reason);
    report.native_code = error.raw_os_error();
    report
}
fn sql_failure(error: &rusqlite::Error, budget: &Budget) -> ValidationReport {
    let mut report = ValidationReport::new(CheckStatus::Unavailable, CheckReason::SqlFailure);
    if let rusqlite::Error::SqliteFailure(code, _) = error {
        report.sqlite_code = Some(code.extended_code);
        (report.status, report.reason) = match code.code {
            ErrorCode::DatabaseCorrupt => (CheckStatus::Corrupt, CheckReason::SqliteCorrupt),
            ErrorCode::NotADatabase => (CheckStatus::Unsupported, CheckReason::NotDatabase),
            ErrorCode::PermissionDenied | ErrorCode::AuthorizationForStatementDenied => {
                (CheckStatus::Unavailable, CheckReason::PermissionDenied)
            }
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => {
                (CheckStatus::Unavailable, CheckReason::Busy)
            }
            ErrorCode::ReadOnly => (CheckStatus::Unavailable, CheckReason::ReadOnly),
            ErrorCode::SystemIoFailure | ErrorCode::DiskFull => {
                (CheckStatus::Unavailable, CheckReason::IoFailure)
            }
            ErrorCode::CannotOpen => (CheckStatus::Unavailable, CheckReason::OpenFailed),
            ErrorCode::OperationInterrupted | ErrorCode::OperationAborted if budget.exhausted() => {
                (CheckStatus::Inconclusive, CheckReason::BudgetExhausted)
            }
            ErrorCode::OperationInterrupted | ErrorCode::OperationAborted => {
                (CheckStatus::Unavailable, CheckReason::Interrupted)
            }
            _ => (CheckStatus::Unavailable, CheckReason::SqlFailure),
        };
    }
    report
}
fn schema_failure(error: &rusqlite::Error, budget: &Budget) -> ValidationReport {
    let mut report = sql_failure(error, budget);
    if matches!(error,rusqlite::Error::SqliteFailure(code,_) if code.code==ErrorCode::Unknown) {
        report.status = CheckStatus::Unsupported;
        report.reason = CheckReason::SchemaShape;
    }
    report
}
fn immutable_uri(path: &Path) -> std::result::Result<String, ValidationReport> {
    let path = path.canonicalize().map_err(|e| io_failure(&e))?;
    let value = path.to_str().ok_or_else(|| {
        ValidationReport::new(CheckStatus::Unsupported, CheckReason::UnsupportedPath)
    })?;
    let value = value
        .strip_prefix("\\\\?\\")
        .unwrap_or(value)
        .replace('\\', "/");
    if value.starts_with("//")
        || value
            .get(..4)
            .is_some_and(|v| v.eq_ignore_ascii_case("UNC/"))
    {
        return Err(ValidationReport::new(
            CheckStatus::Unsupported,
            CheckReason::UnsupportedPath,
        ));
    }
    let mut uri = String::from("file:");
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            use std::fmt::Write;
            write!(&mut uri, "%{byte:02X}").expect("String write");
        }
    }
    uri.push_str("?immutable=1&mode=ro");
    Ok(uri)
}
pub(super) fn check_path(path: &Path, backup: bool, budget: &Budget) -> ValidationReport {
    let result = (|| -> std::result::Result<ValidationReport, ValidationReport> {
        if budget.exhausted() {
            return Err(ValidationReport::inconclusive(CheckReason::BudgetExhausted));
        }
        let spelling = path
            .to_str()
            .unwrap_or_default()
            .strip_prefix("\\\\?\\")
            .unwrap_or(path.to_str().unwrap_or_default())
            .replace('\\', "/");
        if !path.is_absolute()
            || path.to_str().is_none()
            || spelling.starts_with("//")
            || spelling
                .get(..4)
                .is_some_and(|v| v.eq_ignore_ascii_case("UNC/"))
        {
            return Err(ValidationReport::new(
                CheckStatus::Unsupported,
                CheckReason::UnsupportedPath,
            ));
        }
        let before = std::fs::symlink_metadata(path).map_err(|e| io_failure(&e))?;
        if before.file_type().is_symlink() {
            return Err(ValidationReport::new(
                CheckStatus::Unsupported,
                CheckReason::SymbolicLink,
            ));
        }
        if !before.is_file() {
            return Err(ValidationReport::new(
                CheckStatus::Unsupported,
                CheckReason::NotRegularFile,
            ));
        }
        let mut bytes = before.len();
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            match std::fs::symlink_metadata(PathBuf::from(name)) {
                Ok(metadata) => {
                    if backup {
                        return Err(ValidationReport::inconclusive(CheckReason::IncompleteCopy));
                    }
                    if metadata.file_type().is_symlink() || !metadata.is_file() {
                        return Err(ValidationReport::new(
                            CheckStatus::Unsupported,
                            if metadata.file_type().is_symlink() {
                                CheckReason::SymbolicLink
                            } else {
                                CheckReason::NotRegularFile
                            },
                        ));
                    }
                    bytes = bytes.saturating_add(metadata.len());
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(io_failure(&error)),
            }
        }
        if bytes > budget.max_bytes {
            return Err(ValidationReport::inconclusive(CheckReason::SizeLimit));
        }
        let mut connection = if backup {
            Connection::open_with_flags(
                immutable_uri(path)?,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
            )
        } else {
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        }
        .map_err(|e| sql_failure(&e, budget))?;
        let report = check_connection(&mut connection, backup, budget);
        if backup {
            let after = std::fs::symlink_metadata(path).map_err(|e| io_failure(&e))?;
            if after.file_type().is_symlink()
                || after.len() != before.len()
                || after.modified().ok() != before.modified().ok()
            {
                return Err(ValidationReport::inconclusive(
                    CheckReason::ChangedDuringCheck,
                ));
            }
        }
        Ok(report)
    })();
    result.unwrap_or_else(|report| report)
}
fn check_connection(
    connection: &mut Connection,
    backup: bool,
    budget: &Budget,
) -> ValidationReport {
    let deadline = budget.deadline;
    let callbacks = budget.callbacks.clone();
    let cancelled = budget.cancelled.clone();
    let max = budget.max_callbacks;
    if let Err(error) = connection.progress_handler(
        budget.interval,
        Some(move || {
            let stop =
                Instant::now() >= deadline || callbacks.fetch_add(1, Ordering::Relaxed) >= max;
            if stop {
                cancelled.store(true, Ordering::Relaxed);
            }
            stop
        }),
    ) {
        return sql_failure(&error, budget);
    }
    let mut schema_version = None;
    let result = (|| -> std::result::Result<ValidationReport, ValidationReport> {
        if budget.exhausted() {
            return Err(ValidationReport::inconclusive(CheckReason::BudgetExhausted));
        }
        connection
            .busy_timeout(Duration::ZERO)
            .map_err(|e| sql_failure(&e, budget))?;
        connection
            .execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; BEGIN;")
            .map_err(|e| sql_failure(&e, budget))?;
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| sql_failure(&e, budget))?;
        schema_version = u32::try_from(version).ok();
        if !schema_version.is_some_and(|v| (1..=DATABASE_SCHEMA_VERSION).contains(&v)) {
            return Err(ValidationReport::new(
                CheckStatus::Unsupported,
                CheckReason::SchemaVersion,
            ));
        }
        let tables:u32=connection.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('sessions','observations','events')",[],|r|r.get(0)).map_err(|e|sql_failure(&e,budget))?;
        if tables != 3 {
            return Err(ValidationReport::new(
                CheckStatus::Unsupported,
                CheckReason::SchemaShape,
            ));
        }
        for sql in [
            "SELECT id,created_ns,state,header FROM sessions LIMIT 0",
            "SELECT session_id,target_id,segment,epoch,sequence,completed_ns,json FROM observations LIMIT 0",
            "SELECT id,session_id,monotonic_ns,kind,json FROM events LIMIT 0",
        ] {
            connection
                .prepare(sql)
                .map_err(|e| schema_failure(&e, budget))?;
        }
        if version == 2 {
            let policy_table:u32=connection.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name='storage_policy'",[],|r|r.get(0)).map_err(|e|sql_failure(&e,budget))?;
            if policy_table != 1 {
                return Err(ValidationReport::new(
                    CheckStatus::Unsupported,
                    CheckReason::SchemaShape,
                ));
            }
            connection
                .prepare("SELECT id,retention_days,max_storage_mib FROM storage_policy LIMIT 0")
                .map_err(|e| schema_failure(&e, budget))?;
            let policy = connection
                .query_row(
                    "SELECT retention_days,max_storage_mib FROM storage_policy WHERE id=1",
                    [],
                    |row| {
                        Ok(diagnostic_model::StoragePolicy {
                            retention_days: row.get(0)?,
                            max_storage_mib: row.get(1)?,
                        })
                    },
                )
                .optional();
            match policy {
                Ok(Some(policy)) if policy.validate().is_ok() => {}
                Ok(_) => {
                    return Err(ValidationReport::new(
                        CheckStatus::Inconsistent,
                        CheckReason::StoragePolicyInvalid,
                    ));
                }
                Err(error @ rusqlite::Error::SqliteFailure(..)) => {
                    return Err(sql_failure(&error, budget));
                }
                Err(_) => {
                    return Err(ValidationReport::new(
                        CheckStatus::Inconsistent,
                        CheckReason::StoragePolicyInvalid,
                    ));
                }
            }
        }
        let mut kind = None;
        if backup {
            let marker: i64 = connection
                .query_row("PRAGMA application_id", [], |r| r.get(0))
                .map_err(|e| sql_failure(&e, budget))?;
            kind = Some(match marker {
                value if value == i64::from(BACKUP_MARKER) => BackupKind::Managed,
                0 => BackupKind::Legacy,
                _ => {
                    return Err(ValidationReport::new(
                        CheckStatus::Unsupported,
                        CheckReason::BackupMarker,
                    ));
                }
            });
        }
        let check: String = connection
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(|e| sql_failure(&e, budget))?;
        if check != "ok" {
            return Err(ValidationReport::new(
                CheckStatus::Corrupt,
                CheckReason::QuickCheckFailed,
            ));
        }
        let violation = connection
            .query_row(
                "SELECT 1 FROM pragma_foreign_key_check() LIMIT 1",
                [],
                |_| Ok(()),
            )
            .optional()
            .map_err(|e| schema_failure(&e, budget))?;
        if violation.is_some() {
            return Err(ValidationReport::new(
                CheckStatus::Inconsistent,
                CheckReason::ForeignKeyViolation,
            ));
        }
        if budget.exhausted() {
            return Err(ValidationReport::inconclusive(CheckReason::BudgetExhausted));
        }
        let mut report = ValidationReport::new(CheckStatus::Passed, CheckReason::ChecksPassed);
        report.backup_kind = kind;
        Ok(report)
    })();
    let mut report = result.unwrap_or_else(|report| report);
    report.schema_version = schema_version;
    if let Err(error) = connection.progress_handler(0, None::<fn() -> bool>) {
        return sql_failure(&error, budget);
    }
    if !connection.is_autocommit()
        && let Err(error) = connection.execute_batch("ROLLBACK")
    {
        return sql_failure(&error, budget);
    }
    report
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod tests;
