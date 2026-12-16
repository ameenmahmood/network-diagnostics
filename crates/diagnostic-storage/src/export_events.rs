//! The default export projects stored events into a shareable payload.

use crate::{Result, StorageError};
use diagnostic_model::{
    MonitorConfig, RouteInfo, StoragePolicy,
    recording::{EndCoverage, Gap},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub(super) fn redact(
    kind: String,
    value: Value,
    event_ns: u64,
    config: &MonitorConfig,
) -> Result<(String, Value)> {
    let target_count = config.targets.len();
    let payload = match kind.as_str() {
        "route" => route(value, target_count),
        "clock_anchor" => clock_anchor(&value),
        "capability" => capability(&value),
        "route_change_notification" => notification(&value),
        "anomaly" => anomaly(&value, target_count),
        "skipped_range" => {
            let gap = skipped_range(value, event_ns, config).ok_or_else(|| {
                StorageError::Invalid("invalid stored skipped range for redacted export".into())
            })?;
            Some(serde_json::to_value(gap)?)
        }
        "session_end" => {
            let end = session_end(value, event_ns, config).ok_or_else(|| {
                StorageError::Invalid("invalid stored session end for redacted export".into())
            })?;
            Some(serde_json::to_value(end)?)
        }
        "storage_policy" => storage_policy(value),
        _ => None,
    };
    Ok(match payload {
        Some(payload) => (kind, payload),
        None => ("redacted_event".into(), json!({"details_redacted":true})),
    })
}

fn target(value: &Value, target_count: usize) -> Option<&str> {
    let target_id = value.as_str()?;
    valid_target(target_id, target_count).then_some(target_id)
}

fn valid_target(target_id: &str, target_count: usize) -> bool {
    let [b't', digit] = target_id.as_bytes() else {
        return false;
    };
    digit.is_ascii_digit() && usize::from(*digit - b'0') < target_count
}

fn route(mut value: Value, target_count: usize) -> Option<Value> {
    let data = value.as_object_mut()?;
    let details = data.remove("route");
    let target_id = target(data.get("target_id")?, target_count)?;
    let epoch = data.get("epoch")?.as_u64()?;
    if epoch > i64::MAX as u64 {
        return None;
    }
    let available = match details {
        Some(Value::Null) => Some(false),
        Some(details) => serde_json::from_value::<RouteInfo>(details)
            .ok()
            .map(|_| true),
        None => None,
    };
    let mut projected = json!({"target_id":target_id,"epoch":epoch});
    if let Some(available) = available {
        projected["route_available"] = Value::Bool(available);
    }
    Some(projected)
}

fn clock_anchor(value: &Value) -> Option<Value> {
    let reason = value["reason"]
        .as_str()
        .filter(|reason| {
            matches!(
                *reason,
                "session_start"
                    | "periodic"
                    | "collection_gap_or_resume"
                    | "wall_clock_discontinuity"
            )
        })
        .unwrap_or("redacted");
    Some(json!({
        "segment_id": value["segment_id"].as_u64()?,
        "monotonic_ns": value["monotonic_ns"].as_u64()?,
        "utc_unix_ns": value["utc_unix_ns"].as_u64()?,
        "uncertainty_ns": value["uncertainty_ns"].as_u64()?,
        "reason": reason,
    }))
}

fn capability(value: &Value) -> Option<Value> {
    if value["route_notifications"].as_str()? != "unavailable" {
        return None;
    }
    let fallback = value["fallback"]
        .as_str()
        .filter(|fallback| {
            matches!(
                *fallback,
                "per-destination lookup" | "per-destination route lookup before probes"
            )
        })
        .unwrap_or("redacted");
    Some(json!({"route_notifications":"unavailable","fallback":fallback}))
}

fn notification(value: &Value) -> Option<Value> {
    const REFRESH: &str = "before next per-destination probe";
    (value["refresh"].as_str()? == REFRESH).then(|| json!({"refresh": REFRESH}))
}

fn anomaly(value: &Value, target_count: usize) -> Option<Value> {
    let sequence = value["sequence"].as_u64()?;
    if sequence >= 86_400 || value["confidence"].as_str()? != "inconclusive" {
        return None;
    }
    let kind = match value["kind"].as_str()? {
        kind @ ("ProbeTimeout" | "SchedulingImpaired") => kind.to_owned(),
        kind => {
            let (threshold, provisional) = kind
                .strip_prefix("LatencySpike { threshold_ms: ")?
                .strip_suffix(" }")?
                .split_once(", provisional: ")?;
            let threshold: f64 = threshold.parse().ok()?;
            let provisional: bool = provisional.parse().ok()?;
            if !threshold.is_finite() || threshold < 0.0 {
                return None;
            }
            format!("LatencySpike {{ threshold_ms: {threshold:?}, provisional: {provisional} }}")
        }
    };
    Some(json!({
        "target_id": target(&value["target_id"], target_count)?,
        "sequence": sequence,
        "kind": kind,
        "confidence":"inconclusive",
    }))
}

fn skipped_range(value: Value, event_ns: u64, config: &MonitorConfig) -> Option<Gap> {
    let gap: Gap = fields(value, &["target_id", "first_sequence", "count", "reason"])?;
    let (duration, interval) = schedule_bounds(config)?;
    let end = gap.first_sequence.checked_add(gap.count)?;
    let last_due = end.checked_sub(1)?.checked_mul(interval)?;
    (valid_target(&gap.target_id, config.targets.len())
        && gap.count > 0
        && end <= duration.div_ceil(interval)
        && last_due <= event_ns)
        .then_some(gap)
}

fn session_end(value: Value, event_ns: u64, config: &MonitorConfig) -> Option<EndCoverage> {
    let end: EndCoverage = fields(
        value,
        &[
            "stop_reason",
            "stop_horizon_ns",
            "actual_end_ns",
            "expected_slots_per_target",
            "missing_due_slots",
            "coverage_complete",
        ],
    )?;
    if end.actual_end_ns != event_ns {
        return None;
    }
    let (duration, interval) = schedule_bounds(config)?;
    end.validate_window(duration, interval, config.targets.len())
        .ok()?;
    Some(end)
}

fn schedule_bounds(config: &MonitorConfig) -> Option<(u64, u64)> {
    let duration = config.duration_seconds.checked_mul(1_000_000_000)?;
    let interval = config.interval_ms.checked_mul(1_000_000)?;
    (interval > 0).then_some((duration, interval))
}

fn storage_policy(value: Value) -> Option<Value> {
    let policy: StoragePolicy = fields(value, &["retention_days", "max_storage_mib"])?;
    policy.validate().ok()?;
    serde_json::to_value(policy).ok()
}

fn fields<T: DeserializeOwned>(mut value: Value, keys: &[&str]) -> Option<T> {
    value
        .as_object_mut()?
        .retain(|name, _| keys.contains(&name.as_str()));
    serde_json::from_value(value).ok()
}
