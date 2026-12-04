use diagnostic_model::{SpaceFailure, SpaceProbe, SpaceReading};
use std::{os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, GetLastError},
    Storage::FileSystem::GetDiskFreeSpaceExW,
};

pub struct WindowsSpaceProbe;
impl SpaceProbe for WindowsSpaceProbe {
    fn sample(&self, directory: &Path) -> SpaceReading {
        if !directory.is_absolute() {
            return unavailable(SpaceFailure::InvalidPath, None);
        }
        // Only ascend on NotFound. Denial must not silently sample another path.
        let mut path = directory;
        loop {
            match std::fs::metadata(path) {
                Ok(metadata) if metadata.is_dir() => break,
                Ok(_) => return unavailable(SpaceFailure::InvalidPath, None),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let Some(parent) = path.parent() else {
                        return unavailable(SpaceFailure::InvalidPath, None);
                    };
                    path = parent;
                }
                Err(error) => {
                    return unavailable(
                        if error.kind() == std::io::ErrorKind::PermissionDenied {
                            SpaceFailure::Denied
                        } else {
                            SpaceFailure::Io
                        },
                        error
                            .raw_os_error()
                            .and_then(|code| u32::try_from(code).ok()),
                    );
                }
            }
        }
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        if wide.contains(&0) || wide.len() > 32765 {
            return unavailable(SpaceFailure::InvalidPath, None);
        }
        if !matches!(wide.last(), Some(47 | 92)) {
            wide.push(92);
        }
        wide.push(0);
        let mut available = 0u64;
        // SAFETY: owned NUL-terminated UTF-16 directory and writable u64 output
        // outlive this synchronous call. Optional total-volume outputs are null.
        let success = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if success == 0 {
            // SAFETY: immediate thread-local error retrieval after failed call.
            let code = unsafe { GetLastError() };
            unavailable(
                if code == ERROR_ACCESS_DENIED {
                    SpaceFailure::Denied
                } else {
                    SpaceFailure::Io
                },
                Some(code),
            )
        } else {
            SpaceReading::Available {
                available_bytes: available,
            }
        }
    }
}
fn unavailable(reason: SpaceFailure, native_error: Option<u32>) -> SpaceReading {
    SpaceReading::Unavailable {
        reason,
        native_error,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn volume_read_is_available_or_explicitly_unavailable_without_zero_fallback() {
        let reading = WindowsSpaceProbe.sample(&std::env::temp_dir());
        assert!(
            matches!(reading, SpaceReading::Available { .. }),
            "temporary volume space unavailable"
        );
        assert!(matches!(
            WindowsSpaceProbe.sample(Path::new("relative")),
            SpaceReading::Unavailable {
                reason: SpaceFailure::InvalidPath,
                ..
            }
        ));
    }
}
