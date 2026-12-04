//! Explicit bounded backup lifecycle. Caller holds the application writer lock
//! throughout pruning; filenames and SQLite contents are untrusted input.
use super::*;
use rusqlite::OpenFlags;
use serde::Serialize;
use std::time::{Instant, SystemTime};

const MAX_DIRECTORY_ENTRIES: usize = 1024;
const MAX_ARTIFACTS: usize = 256;
const MAX_VALIDATIONS: usize = 64;
const MAX_VALIDATION_BYTES: u64 = 512 * 1024 * 1024;
const MARKER: u32 = 1_313_098_049; // NDIA; recognizability, not authentication.

pub(super) struct Artifact {
    path: PathBuf,
    pub(super) bytes: u64,
    modified: Option<SystemTime>,
    id: Option<String>,
    created_ns: Option<u64>,
    incomplete: bool,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackupValidation {
    Managed,
    Legacy,
    Unrecognized,
    Incomplete,
    Invalid,
    NotChecked,
}
#[derive(Debug, Serialize)]
pub struct BackupEntry {
    pub id: Option<String>,
    pub created_ns: Option<u64>,
    pub bytes: u64,
    pub validation: BackupValidation,
}
#[derive(Debug, Serialize)]
pub struct BackupInventory {
    pub total_bytes: u64,
    pub entries: Vec<BackupEntry>,
    pub validation_limit: usize,
    pub max_validation_bytes: u64,
}
#[derive(Debug, Clone, Copy)]
pub struct BackupPrunePolicy {
    pub keep_latest: u16,
    pub older_than_days: u16,
    pub max_delete: u16,
    pub include_legacy: bool,
}
impl Default for BackupPrunePolicy {
    fn default() -> Self {
        Self {
            keep_latest: 2,
            older_than_days: 30,
            max_delete: 16,
            include_legacy: false,
        }
    }
}
impl BackupPrunePolicy {
    pub fn validate(&self) -> Result<()> {
        if !(1..=16).contains(&self.keep_latest)
            || !(1..=3650).contains(&self.older_than_days)
            || !(1..=16).contains(&self.max_delete)
        {
            return Err(StorageError::Invalid("backup policy requires keep-latest 1..16, older-than-days 1..3650, max-delete 1..16".into()));
        }
        Ok(())
    }
}
#[derive(Debug, Serialize)]
pub struct BackupPruneEntry {
    pub id: String,
    pub bytes: u64,
    pub outcome: &'static str,
}
#[derive(Debug, Serialize)]
pub struct BackupPruneReport {
    pub applied: bool,
    pub protected_healthy_copies: usize,
    pub deleted_bytes: u64,
    pub entries: Vec<BackupPruneEntry>,
    pub inventory: BackupInventory,
}

fn recognized(name: &str, prefix: &str) -> Option<(String, u64)> {
    let id = name.strip_prefix(prefix)?.strip_suffix(".sqlite")?;
    let (label, stamp) = id.split_once('-')?;
    if !matches!(label, "v2" | "compact")
        || stamp.is_empty()
        || stamp.len() > 16
        || !stamp.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let time = u64::from_str_radix(stamp, 16).ok()?;
    Some((id.to_owned(), time))
}
impl Store {
    pub(super) fn scan_backups(&self) -> Result<Vec<Artifact>> {
        let Some(path) = &self.path else {
            return Ok(Vec::new());
        };
        let prefix = format!(
            "{}.pre-",
            path.file_name()
                .ok_or_else(|| StorageError::Invalid("database has no filename".into()))?
                .to_string_lossy()
        );
        let mut result = Vec::new();
        for (index, entry) in
            std::fs::read_dir(path.parent().unwrap_or_else(|| Path::new(".")))?.enumerate()
        {
            if index >= MAX_DIRECTORY_ENTRIES {
                return Err(StorageError::Invalid(
                    "backup directory scan limit exceeded; accounting/pruning refused".into(),
                ));
            }
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with(&prefix)
                || ![
                    ".sqlite",
                    ".tmp",
                    ".sqlite-wal",
                    ".sqlite-shm",
                    ".sqlite-journal",
                    ".tmp-wal",
                    ".tmp-shm",
                    ".tmp-journal",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix))
            {
                continue;
            }
            if !entry.file_type()?.is_file() {
                continue;
            } // Never follow links or remove nonregular entries.
            if result.len() >= MAX_ARTIFACTS {
                return Err(StorageError::Invalid(
                    "backup artifact limit exceeded; accounting/pruning refused".into(),
                ));
            }
            let metadata = std::fs::symlink_metadata(entry.path())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                continue;
            }
            let recognized = recognized(&name, &prefix);
            result.push(Artifact {
                path: entry.path(),
                bytes: metadata.len(),
                modified: metadata.modified().ok(),
                id: recognized.as_ref().map(|v| v.0.clone()),
                created_ns: recognized.map(|v| v.1),
                incomplete: !name.ends_with(".sqlite"),
            });
        }
        result.sort_by(|a, b| {
            b.created_ns
                .cmp(&a.created_ns)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(result)
    }
    fn inspect_backups(&self) -> Result<(Vec<Artifact>, BackupInventory)> {
        let artifacts = self.scan_backups()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut count = 0;
        let entries = artifacts
            .iter()
            .map(|item| {
                let validation = if item.incomplete {
                    BackupValidation::Incomplete
                } else if item.id.is_none() {
                    BackupValidation::Unrecognized
                } else if count >= MAX_VALIDATIONS
                    || item.bytes > MAX_VALIDATION_BYTES
                    || Instant::now() >= deadline
                {
                    BackupValidation::NotChecked
                } else {
                    count += 1;
                    validate_backup(&item.path, deadline)
                };
                BackupEntry {
                    id: item.id.clone(),
                    created_ns: item.created_ns,
                    bytes: item.bytes,
                    validation,
                }
            })
            .collect();
        let inventory = BackupInventory {
            total_bytes: artifacts
                .iter()
                .fold(0u64, |sum, v| sum.saturating_add(v.bytes)),
            entries,
            validation_limit: MAX_VALIDATIONS,
            max_validation_bytes: MAX_VALIDATION_BYTES,
        };
        Ok((artifacts, inventory))
    }
    pub fn backup_inventory(&self) -> Result<BackupInventory> {
        Ok(self.inspect_backups()?.1)
    }

    /// Preview by default. Caller MUST hold the exclusive application writer
    /// lock even with a read-only Store; stored running flags are not a lock.
    /// Healthy current DB and newest healthy copies are protected. No repair.
    pub fn prune_backups(
        &self,
        policy: BackupPrunePolicy,
        utc_ns: u64,
        apply: bool,
    ) -> Result<BackupPruneReport> {
        policy.validate()?;
        let path = self.path.as_ref().ok_or_else(|| {
            StorageError::Invalid("backup pruning requires a file database".into())
        })?;
        let mut current = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        current.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
        quick_check(&mut current, Instant::now() + Duration::from_secs(5))?;
        let (artifacts, inventory) = self.inspect_backups()?;
        let healthy: Vec<usize> = inventory
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                (e.validation == BackupValidation::Managed
                    || (policy.include_legacy && e.validation == BackupValidation::Legacy))
                    .then_some(i)
            })
            .collect();
        let keep = usize::from(policy.keep_latest);
        let protected = healthy.len().min(keep);
        let cutoff = utc_ns.saturating_sub(u64::from(policy.older_than_days) * 86_400_000_000_000);
        let mut report = BackupPruneReport {
            applied: apply,
            protected_healthy_copies: protected,
            deleted_bytes: 0,
            entries: Vec::new(),
            inventory,
        };
        for &index in healthy
            .iter()
            .skip(keep)
            .rev()
            .filter(|&&i| artifacts[i].created_ns.is_some_and(|t| t < cutoff))
            .take(usize::from(policy.max_delete))
        {
            let item = &artifacts[index];
            let outcome = if !apply {
                "would_delete"
            } else {
                match remove_unchanged(item) {
                    Ok(()) => {
                        report.deleted_bytes = report.deleted_bytes.saturating_add(item.bytes);
                        "deleted"
                    }
                    Err(_) => "retained_changed_or_io_error",
                }
            };
            report.entries.push(BackupPruneEntry {
                id: item.id.clone().expect("recognized healthy backup"),
                bytes: item.bytes,
                outcome,
            });
        }
        Ok(report)
    }
}
fn remove_unchanged(item: &Artifact) -> Result<()> {
    let metadata = std::fs::symlink_metadata(&item.path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() != item.bytes
        || item.modified.is_none()
        || metadata.modified().ok() != item.modified
    {
        return Err(StorageError::Invalid(
            "backup changed during inspection".into(),
        ));
    }
    // Path comes exclusively from the bounded directory inventory, never a CLI
    // supplied filename. Same-user filesystem tampering is not a security boundary.
    std::fs::remove_file(&item.path)?;
    Ok(())
}
fn quick_check(connection: &mut Connection, deadline: Instant) -> Result<()> {
    connection.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
    let result = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0));
    connection.progress_handler(0, None::<fn() -> bool>)?;
    if result.is_ok_and(|s| s == "ok") {
        Ok(())
    } else {
        Err(StorageError::Invalid(
            "database integrity check failed or exceeded its VM budget; backups retained".into(),
        ))
    }
}
fn immutable_uri(path: &Path) -> Result<String> {
    let path = path.canonicalize()?;
    let value = path
        .to_str()
        .ok_or_else(|| StorageError::Invalid("backup path is not Unicode".into()))?;
    let value = value
        .strip_prefix("\\\\?\\")
        .unwrap_or(value)
        .replace('\\', "/");
    if value.starts_with("//") || value.starts_with("UNC/") {
        return Err(StorageError::Invalid(
            "network backup validation is unsupported".into(),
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
fn validate_backup(path: &Path, deadline: Instant) -> BackupValidation {
    let result = (|| -> Result<BackupValidation> {
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            match std::fs::symlink_metadata(PathBuf::from(name)) {
                Ok(_) => return Ok(BackupValidation::Incomplete),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        let mut connection = Connection::open_with_flags(
            immutable_uri(path)?,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?;
        connection.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
        quick_check(&mut connection, deadline)?;
        if Instant::now() >= deadline {
            return Ok(BackupValidation::NotChecked);
        }
        // Keep the same budget active for untrusted schema inspection too.
        connection.progress_handler(1000, Some(move || Instant::now() >= deadline))?;
        let version: u32 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let marker: u32 = connection.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        let tables:u32=connection.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('sessions','observations','events')",[],|r|r.get(0))?;
        if !(1..=DATABASE_SCHEMA_VERSION).contains(&version) || tables != 3 {
            return Ok(BackupValidation::Invalid);
        }
        // Fixed column checks reject superficially similar, unusable schemas.
        connection.prepare("SELECT id,created_ns,state,header FROM sessions LIMIT 0")?;
        connection.prepare("SELECT session_id,target_id,segment,epoch,sequence,completed_ns,json FROM observations LIMIT 0")?;
        connection.prepare("SELECT id,session_id,monotonic_ns,kind,json FROM events LIMIT 0")?;
        if version == 2 {
            connection
                .prepare("SELECT id,retention_days,max_storage_mib FROM storage_policy LIMIT 0")?;
        }
        Ok(match marker {
            MARKER => BackupValidation::Managed,
            0 => BackupValidation::Legacy,
            _ => BackupValidation::Invalid,
        })
    })();
    result.unwrap_or(BackupValidation::Invalid)
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
