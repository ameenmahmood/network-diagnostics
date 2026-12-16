//! Portable Phase 1 contracts. API submission never implies wire transmission.
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use thiserror::Error;
pub mod recording;
mod storage;
pub use storage::{SpaceFailure, SpaceProbe, SpaceReading, StoragePolicy};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_TARGETS: usize = 4;
pub const MAX_SESSION_SECONDS: u64 = 86_400;

#[derive(Debug, Error)]
#[error("{0}")]
pub struct ValidationError(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonitorConfig {
    #[serde(deserialize_with = "recording::targets")]
    pub targets: Vec<IpAddr>,
    pub interval_ms: u64,
    pub timeout_ms: u32,
    pub duration_seconds: u64,
}

impl MonitorConfig {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let fail = |message: &str| Err(ValidationError(message.into()));
        if self.targets.is_empty() || self.targets.len() > MAX_TARGETS {
            return fail("supply one to four explicit IP targets");
        }
        validate_probe_timing(self.interval_ms, self.timeout_ms, self.duration_seconds)?;
        for (index, target) in self.targets.iter().enumerate() {
            if target.is_unspecified() || target.is_multicast() {
                return fail("unspecified and multicast destinations are not diagnostic targets");
            }
            if let IpAddr::V4(address) = target
                && address.is_broadcast()
            {
                return fail("broadcast targets are not permitted");
            }
            if let IpAddr::V6(address) = target
                && address.is_unicast_link_local()
            {
                return fail(
                    "link-local IPv6 targets require a scope; scoped CLI targets are not yet supported",
                );
            }
            if self.targets[..index].contains(target) {
                return fail("duplicate targets are not permitted");
            }
        }
        Ok(())
    }
}

pub fn validate_probe_timing(
    interval_ms: u64,
    timeout_ms: u32,
    duration_seconds: u64,
) -> Result<(), ValidationError> {
    if !(1_000..=60_000).contains(&interval_ms) {
        return Err(ValidationError(
            "interval must be between 1000 and 60000 ms".into(),
        ));
    }
    if !(100..=2_000).contains(&timeout_ms) {
        return Err(ValidationError(
            "timeout must be between 100 and 2000 ms".into(),
        ));
    }
    if !(1..=MAX_SESSION_SECONDS).contains(&duration_seconds) {
        return Err(ValidationError(
            "duration must be between 1 and 86400 seconds".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    Live,
    Synthetic,
    Replay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockAnchor {
    pub segment_id: u64,
    pub monotonic_ns: u64,
    pub utc_unix_ns: u64,
    pub uncertainty_ns: u64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteInfo {
    pub source: IpAddr,
    pub next_hop: IpAddr,
    pub interface_index: u32,
    pub interface_luid: u64,
    pub route_metric: u32,
    pub source_scope_id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceInfo {
    pub index: u32,
    pub ipv6_index: u32,
    pub luid: u64,
    pub name: String,
    pub interface_type: u32,
    pub operational_status: u32,
    pub addresses: Vec<String>,
    pub gateways: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Reply,
    Timeout,
    Unreachable,
    LocalError,
    Skipped,
    Cancelled,
    TargetUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendState {
    NotAttempted,
    ApiSubmitted,
    SubmissionFailed,
}

pub const ECHO_LAUNCH_BUDGET_REASON: &str = "echo_launch_budget";
pub const WORKER_CAPACITY_REASON: &str = "worker_capacity";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeObservation {
    pub target_id: String,
    pub sequence: u64,
    pub segment_id: u64,
    pub route_epoch: u64,
    pub scheduled_due_ns: u64,
    pub dispatched_ns: Option<u64>,
    pub completed_ns: u64,
    pub outcome: Outcome,
    pub api_rtt_ms: Option<f64>,
    pub send_state: SendState,
    pub scheduling_impaired: bool,
    pub native_error: Option<u32>,
    pub reason: Option<String>,
}

impl ProbeObservation {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !matches!(self.target_id.as_str(), "t0" | "t1" | "t2" | "t3") {
            return Err(ValidationError("invalid session-local target ID".into()));
        }
        if self.reason.as_ref().is_some_and(|s| s.len() > 256) {
            return Err(ValidationError("observation reason exceeds limit".into()));
        }
        match (self.outcome, self.api_rtt_ms) {
            (Outcome::Reply, Some(value)) if value.is_finite() && value >= 0.0 => {}
            (Outcome::Reply, _) => {
                return Err(ValidationError(
                    "reply requires finite nonnegative RTT".into(),
                ));
            }
            (_, Some(_)) => return Err(ValidationError("non-reply must not contain RTT".into())),
            _ => {}
        }
        if self.dispatched_ns.is_some_and(|ns| ns > self.completed_ns) {
            return Err(ValidationError("completion precedes dispatch".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionHeader {
    pub schema_version: u32,
    pub session_id: String,
    pub provenance: Provenance,
    pub collector_version: String,
    pub platform: String,
    pub config: MonitorConfig,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> MonitorConfig {
        MonitorConfig {
            targets: vec!["127.0.0.1".parse().unwrap()],
            interval_ms: 1_000,
            timeout_ms: 2_000,
            duration_seconds: 10,
        }
    }
    #[test]
    fn rejects_unsafe_and_unbounded_probe_configuration() {
        let mut c = config();
        assert!(c.validate().is_ok());
        c.interval_ms = 1;
        assert!(c.validate().is_err());
        c = config();
        c.targets.push(c.targets[0]);
        assert!(c.validate().is_err());
        for target in [
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "ff02::1",
            "fe80::1",
        ] {
            c = config();
            c.targets[0] = target.parse().unwrap();
            assert!(c.validate().is_err());
        }
    }
    #[test]
    fn unavailable_is_null_and_unknown_schema_fields_are_rejected() {
        let observation = ProbeObservation {
            target_id: "t0".into(),
            sequence: 0,
            segment_id: 0,
            route_epoch: 0,
            scheduled_due_ns: 0,
            dispatched_ns: None,
            completed_ns: 1,
            outcome: Outcome::TargetUnavailable,
            api_rtt_ms: None,
            send_state: SendState::NotAttempted,
            scheduling_impaired: false,
            native_error: None,
            reason: None,
        };
        let json = serde_json::to_string(&observation).unwrap();
        assert!(json.contains("\"api_rtt_ms\":null"));
        let decoded: ProbeObservation = serde_json::from_str(&json).unwrap();
        assert!(decoded.validate().is_ok());
        let mut invalid = observation;
        invalid.api_rtt_ms = Some(0.0);
        assert!(invalid.validate().is_err());
        invalid.outcome = Outcome::Reply;
        invalid.api_rtt_ms = Some(f64::NAN);
        assert!(invalid.validate().is_err());
        assert!(serde_json::from_str::<MonitorConfig>(r#"{"targets":[],"interval_ms":1000,"timeout_ms":2000,"duration_seconds":1,"extra":true}"#).is_err());
    }
}
