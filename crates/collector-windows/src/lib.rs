//! Native Windows collection. No game hooks, packet captures, or system changes.
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::*;
#[cfg(windows)]
mod disk;
#[cfg(windows)]
pub use disk::WindowsSpaceProbe;
