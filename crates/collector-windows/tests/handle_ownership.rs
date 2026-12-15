//! Optional measurements in a dedicated process, with loopback traffic only.
#![cfg(windows)]

use collector_windows::{RouteWatch, best_route, probe, probe_with_gate};
use diagnostic_core::launch::LaunchGate;
use diagnostic_model::{Outcome, SendState};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

fn process_handle_count() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo-handle identifies this process and needs no close.
    // Windows writes synchronously to the live DWORD output.
    let success = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) };
    assert_ne!(
        success,
        0,
        "GetProcessHandleCount failed: {}",
        std::io::Error::last_os_error()
    );
    count
}

fn measure_stage(label: &str, mut operation: impl FnMut()) {
    // First-use setup can also create Win32 process handles. Warm each operation
    // before taking a baseline, and measure after it returns or drops its owner.
    let cold = process_handle_count();
    operation();
    let before = process_handle_count();
    let after: [u32; 4] = std::array::from_fn(|_| {
        operation();
        process_handle_count()
    });
    println!("{label}: before_warmup={cold}, after_warmup={before}, after_each={after:?}");
}

fn audit_handle_ownership(ipv6_first: bool) {
    let ipv4 = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let ipv6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
    measure_stage("route lookups", || {
        let _ = best_route(ipv4).expect("IPv4 loopback route");
        let _ = best_route(ipv6).expect("IPv6 loopback route");
    });
    measure_stage("route watch registration and drop", || {
        drop(RouteWatch::new().expect("register Windows route watch"));
    });

    let mut families = [("IPv4", ipv4), ("IPv6", ipv6)];
    if ipv6_first {
        families.reverse();
    }
    for (label, target) in families {
        let route = best_route(target).expect("loopback route");
        let gate = LaunchGate::default();
        measure_stage(&format!("{label} deadline before submission"), || {
            let result = probe_with_gate(target, &route, 1000, &gate, Some(Instant::now()))
                .expect("expired request");
            assert_eq!(result.outcome, Outcome::Cancelled);
            assert_eq!(result.send_state, SendState::NotAttempted);
            assert!(result.api_invoked_at.is_none());
        });
        measure_stage(&format!("{label} echo"), || {
            // Keep actual echo starts at least one second apart across families.
            thread::sleep(Duration::from_secs(1));
            let result = probe(target, &route, 1000).expect("loopback echo");
            assert_eq!(result.outcome, Outcome::Reply);
            assert!(result.rtt_ms.is_some());
        });
    }
}

#[test]
#[ignore = "explicit Windows handle-count experiment; loopback only"]
fn native_handle_ownership() {
    audit_handle_ownership(false);
}

#[test]
#[ignore = "explicit Windows handle-count experiment; loopback only"]
fn native_handle_ownership_ipv6_first() {
    audit_handle_ownership(true);
}
