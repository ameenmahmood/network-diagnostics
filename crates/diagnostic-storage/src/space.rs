use super::*;
use diagnostic_model::{SpaceFailure, SpaceReading};
use serde::Serialize;

pub const SPACE_FLOOR_BYTES: u64 = 256 * 1024 * 1024;
#[derive(Debug, Serialize)]
pub struct SpaceStatus {
    pub guard_enabled: bool,
    pub observation: SpaceReading,
    pub collection_required_bytes: u64,
}
impl Store {
    pub fn space_status(&self) -> SpaceStatus {
        SpaceStatus {
            guard_enabled: self.space_probe.is_some(),
            observation: self.sample_space(),
            collection_required_bytes: SPACE_FLOOR_BYTES + maintenance::RESERVE,
        }
    }
    fn sample_space(&self) -> SpaceReading {
        match (&self.space_probe, &self.path) {
            (Some(probe), Some(path)) => {
                probe.sample(path.parent().unwrap_or_else(|| Path::new(".")))
            }
            _ => SpaceReading::Unavailable {
                reason: SpaceFailure::NotConfigured,
                native_error: None,
            },
        }
    }
    pub(super) fn require_space(&self, working: u64, floor: u64) -> Result<()> {
        if self.path.is_none() || self.space_probe.is_none() {
            return Ok(());
        }
        let required = working.checked_add(floor).ok_or_else(|| {
            StorageError::Invalid("free-space forecast exceeds supported range".into())
        })?;
        match self.sample_space() {
            SpaceReading::Available { available_bytes } if available_bytes >= required => Ok(()),
            SpaceReading::Available { available_bytes } => Err(StorageError::LowSpace {
                available_bytes,
                required_bytes: required,
            }),
            SpaceReading::Unavailable {
                reason,
                native_error,
            } => Err(StorageError::SpaceUnavailable {
                reason,
                native_error,
            }),
        }
    }
}
