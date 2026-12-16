//! The default export projects stored events into a shareable payload.

use diagnostic_model::RouteInfo;
use serde_json::{Value, json};

pub(super) fn redact(kind: String, value: Value, target_count: usize) -> (String, Value) {
    let payload = match kind.as_str() {
        "route" => route(value, target_count),
        "clock_anchor" => clock_anchor(&value),
        "capability" => capability(&value),
        "route_change_notification" => notification(&value),
        "anomaly" => anomaly(&value, target_count),
        "skipped_range" | "session_end" | "storage_policy" => Some(value),
        _ => None,
    };
    match payload {
        Some(payload) => (kind, payload),
        None => ("redacted_event".into(), json!({"details_redacted":true})),
    }
}

fn target(value: &Value, target_count: usize) -> Option<&str> {
    let target_id = value.as_str()?;
    let [b't', digit] = target_id.as_bytes() else {
        return None;
    };
    (digit.is_ascii_digit() && usize::from(*digit - b'0') < target_count).then_some(target_id)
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
