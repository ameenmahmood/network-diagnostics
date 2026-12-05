//! Shared test-only directory allocation; never reuses an existing directory.
use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn directory(parent: &Path, prefix: &str) -> io::Result<PathBuf> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    directory_at(parent, prefix, stamp, &SERIAL)
}
// Explicit clock/counter inputs let regression tests force coarse-clock and
// pre-existing-path collisions without changing the host clock or environment.
pub(crate) fn directory_at(
    parent: &Path,
    prefix: &str,
    stamp: u128,
    serial: &AtomicU64,
) -> io::Result<PathBuf> {
    if !parent.is_absolute()
        || prefix.is_empty()
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid synthetic fixture namespace",
        ));
    }
    for _ in 0..32 {
        let sequence = serial.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!("{prefix}{}-{stamp}-{sequence}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "synthetic fixture allocation collision limit exceeded",
    ))
}
