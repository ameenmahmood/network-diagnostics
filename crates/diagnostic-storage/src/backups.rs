//! Explicit bounded backup lifecycle. Caller holds the application writer lock
//! throughout pruning; filenames and SQLite contents are untrusted input.
use super::validation::{self, BackupKind, Budget};
use super::*;
use serde::Serialize;
use std::time::SystemTime;

const MAX_DIRECTORY_ENTRIES: usize = 1024;
const MAX_ARTIFACTS: usize = 256;
const MAX_VALIDATIONS: usize = 64;
const MAX_VALIDATION_BYTES: u64 = validation::MAX_CHECK_BYTES;
#[cfg(test)]
const MARKER: u32 = validation::BACKUP_MARKER;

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
    Corrupt,
    Inconsistent,
    Unsupported,
    Unavailable,
    NotChecked,
}
#[derive(Debug, Serialize)]
pub struct BackupEntry {
    pub id: Option<String>,
    pub created_ns: Option<u64>,
    pub bytes: u64,
    pub validation: BackupValidation,
    pub inspection: ValidationReport,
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
        scan_backups_at(self.path.as_deref())
    }
    fn inspect_backups(&self) -> Result<(Vec<Artifact>, BackupInventory)> {
        inspect_artifacts(self.scan_backups()?)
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
        let report = check_database(path);
        if report.status != CheckStatus::Passed {
            return Err(StorageError::Validation(report));
        }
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
fn scan_backups_at(path: Option<&Path>) -> Result<Vec<Artifact>> {
    scan_metadata(path).map_err(|error| match error {
        StorageError::Io(error) => StorageError::Validation(validation::io_failure(&error)),
        other => other,
    })
}
fn scan_metadata(path: Option<&Path>) -> Result<Vec<Artifact>> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let prefix = format!(
        "{}.pre-",
        path.file_name()
            .ok_or_else(|| StorageError::Invalid("database has no filename".into()))?
            .to_string_lossy()
    );
    let mut result = Vec::new();
    let directory = match std::fs::read_dir(path.parent().unwrap_or_else(|| Path::new("."))) {
        Ok(directory) => directory,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(StorageError::Validation(validation::io_failure(&error))),
    };
    for (index, entry) in directory.enumerate() {
        if index >= MAX_DIRECTORY_ENTRIES {
            return Err(StorageError::Validation(ValidationReport::inconclusive(
                CheckReason::InspectionLimit,
            )));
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
            return Err(StorageError::Validation(ValidationReport::inconclusive(
                CheckReason::InspectionLimit,
            )));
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

/// Inspect sibling backups independently of main database readability.
pub fn backup_inventory_at(path: &Path) -> Result<BackupInventory> {
    Ok(inspect_artifacts(scan_backups_at(Some(path))?)?.1)
}
fn inspect_artifacts(artifacts: Vec<Artifact>) -> Result<(Vec<Artifact>, BackupInventory)> {
    inspect_artifacts_with_budget(artifacts, &Budget::new())
}
fn inspect_artifacts_with_budget(
    artifacts: Vec<Artifact>,
    budget: &Budget,
) -> Result<(Vec<Artifact>, BackupInventory)> {
    let mut count = 0;
    let entries = artifacts
        .iter()
        .map(|item| {
            let inspection = if item.incomplete {
                ValidationReport::inconclusive(CheckReason::IncompleteCopy)
            } else if item.id.is_none() {
                ValidationReport::new(CheckStatus::Unsupported, CheckReason::UnrecognizedName)
            } else if item.bytes > MAX_VALIDATION_BYTES {
                ValidationReport::inconclusive(CheckReason::SizeLimit)
            } else if count >= MAX_VALIDATIONS {
                ValidationReport::inconclusive(CheckReason::InspectionLimit)
            } else if budget.exhausted() {
                ValidationReport::inconclusive(CheckReason::BudgetExhausted)
            } else {
                count += 1;
                validation::check_path(&item.path, true, budget)
            };
            let validation = match inspection.status {
                CheckStatus::Passed => match inspection.backup_kind {
                    Some(BackupKind::Managed) => BackupValidation::Managed,
                    Some(BackupKind::Legacy) => BackupValidation::Legacy,
                    None => BackupValidation::NotChecked,
                },
                CheckStatus::Corrupt => BackupValidation::Corrupt,
                CheckStatus::Inconsistent => BackupValidation::Inconsistent,
                CheckStatus::Unsupported if inspection.reason == CheckReason::UnrecognizedName => {
                    BackupValidation::Unrecognized
                }
                CheckStatus::Unsupported => BackupValidation::Unsupported,
                CheckStatus::Inconclusive if inspection.reason == CheckReason::IncompleteCopy => {
                    BackupValidation::Incomplete
                }
                CheckStatus::Inconclusive => BackupValidation::NotChecked,
                CheckStatus::Missing | CheckStatus::Unavailable => BackupValidation::Unavailable,
            };
            BackupEntry {
                id: item.id.clone(),
                created_ns: item.created_ns,
                bytes: item.bytes,
                validation,
                inspection,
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
#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
