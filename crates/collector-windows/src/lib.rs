//! Native Windows collection. No game hooks, packet captures, or system changes.
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::*;
