use crate::ValidationError;
use serde::{Deserialize, Serialize};

/// A point-in-time read for the caller's usable volume space, never a reservation.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SpaceReading {
    Available {
        available_bytes: u64,
    },
    Unavailable {
        reason: SpaceFailure,
        native_error: Option<u32>,
    },
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SpaceFailure {
    NotConfigured,
    Unsupported,
    InvalidPath,
    Denied,
    Io,
}
pub trait SpaceProbe: Send + Sync {
    fn sample(&self, directory: &std::path::Path) -> SpaceReading;
}

/// User-local retention policy. Session wire-schema version is independent of
/// the database schema used to persist these settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoragePolicy {
    pub retention_days: u32,
    pub max_storage_mib: u32,
}
impl Default for StoragePolicy {
    fn default() -> Self {
        Self {
            retention_days: 7,
            max_storage_mib: 512,
        }
    }
}
impl StoragePolicy {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=365).contains(&self.retention_days) {
            return Err(ValidationError(
                "retention must be between 1 and 365 days".into(),
            ));
        }
        if !(16..=8192).contains(&self.max_storage_mib) {
            return Err(ValidationError(
                "storage limit must be between 16 and 8192 MiB".into(),
            ));
        }
        Ok(())
    }
    pub fn budget_bytes(&self) -> u64 {
        u64::from(self.max_storage_mib) * 1024 * 1024
    }
    pub fn cutoff_ns(&self, utc_ns: u64) -> u64 {
        utc_ns.saturating_sub(u64::from(self.retention_days) * 86_400 * 1_000_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_policy_and_clock_underflow_are_explicit() {
        assert!(StoragePolicy::default().validate().is_ok());
        for retention_days in [0, 366, u32::MAX] {
            assert!(
                StoragePolicy {
                    retention_days,
                    ..Default::default()
                }
                .validate()
                .is_err()
            );
        }
        for max_storage_mib in [0, 15, 8193, u32::MAX] {
            assert!(
                StoragePolicy {
                    max_storage_mib,
                    ..Default::default()
                }
                .validate()
                .is_err()
            );
        }
        assert_eq!(StoragePolicy::default().cutoff_ns(1), 0);
        assert_eq!(
            StoragePolicy {
                retention_days: 1,
                max_storage_mib: 16
            }
            .budget_bytes(),
            16 * 1024 * 1024
        );
    }
}
