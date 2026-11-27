//! Host introspection. Pure, deterministic, no I/O beyond reading
//! compile-time constants and a monotonic boot timestamp.

use serde::Serialize;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static BOOT: OnceLock<(Instant, u64)> = OnceLock::new();

/// Records the boot instant. Idempotent: the first call wins.
pub fn mark_boot() {
    BOOT.get_or_init(|| {
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        (Instant::now(), wall)
    });
}

/// Snapshot of the host the shell is running on.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    pub core_version: String,
    pub os: String,
    pub arch: String,
    pub family: String,
    /// Unix epoch millis at which the core booted.
    pub booted_at_ms: u64,
    /// Milliseconds since the core booted.
    pub uptime_ms: u64,
}

/// Returns the current host snapshot. Calls [`mark_boot`] if it has not run.
pub fn boot_info() -> BootInfo {
    mark_boot();
    let (instant, wall) = BOOT.get().copied().unwrap_or((Instant::now(), 0));
    BootInfo {
        core_version: crate::CORE_VERSION.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        family: std::env::consts::FAMILY.to_string(),
        booted_at_ms: wall,
        uptime_ms: instant.elapsed().as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_info_is_stable_across_calls() {
        let a = boot_info();
        let b = boot_info();
        assert_eq!(a.booted_at_ms, b.booted_at_ms);
        assert!(b.uptime_ms >= a.uptime_ms);
        assert_eq!(a.core_version, crate::CORE_VERSION);
    }
}
