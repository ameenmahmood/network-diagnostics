//! Streaming synthetic shape v1 shared by tests and the explicit fixture tool.
//! Does not access files, collectors, clocks, runtime databases or the network.
use diagnostic_model::{Outcome, ProbeObservation, SendState};
use serde_json::{Value, json};
use std::{error::Error, io::Write};

pub const NAME: &str = "dense_paths_events_v1";
pub const ROWS: usize = 16_384;
pub const GROUPS: usize = 4_096;
pub const EVENTS: usize = 65_536;
const SLOTS: usize = ROWS / 4;
const CANARY: &str = "DENSE_SHAPE_PRIVATE_CANARY";

fn event(out: &mut impl Write, first: &mut bool, value: &Value) -> Result<(), Box<dyn Error>> {
    if !*first {
        out.write_all(b",")?;
    }
    *first = false;
    serde_json::to_writer(out, value)?;
    Ok(())
}

pub fn write_dense(out: &mut impl Write) -> Result<(), Box<dyn Error>> {
    out.write_all(b"{\"redacted\":true,\"state\":\"completed\",\"header\":")?;
    serde_json::to_writer(
        &mut *out,
        &json!({
            "schema_version":1,"session_id":CANARY,"provenance":"synthetic",
            "collector_version":CANARY,"platform":NAME,"target_count":4,
            "interval_ms":1000,"timeout_ms":1000,"duration_seconds":SLOTS
        }),
    )?;
    out.write_all(b",\"observations\":[")?;
    for target in 0..4 {
        for sequence in 0..SLOTS {
            if target != 0 || sequence != 0 {
                out.write_all(b",")?;
            }
            let position = sequence % 4;
            let due = sequence as u64 * 1_000_000_000;
            let item = ProbeObservation {
                target_id: format!("t{target}"),
                sequence: sequence as u64,
                segment_id: (sequence / 1024) as u64,
                route_epoch: (sequence / 4) as u64,
                scheduled_due_ns: due,
                dispatched_ns: Some(due),
                completed_ns: due
                    + if position == 2 {
                        1_000_000_000
                    } else {
                        30_000_000
                    },
                outcome: if position == 2 {
                    Outcome::Timeout
                } else {
                    Outcome::Reply
                },
                api_rtt_ms: match position {
                    0 => Some(10.0),
                    1 => Some(20.0),
                    3 => Some(30.0),
                    _ => None,
                },
                send_state: SendState::ApiSubmitted,
                scheduling_impaired: position == 1,
                native_error: None,
                reason: None,
            };
            serde_json::to_writer(&mut *out, &item)?;
        }
    }
    out.write_all(b"],\"events\":[")?;
    let mut first = true;
    let mut count = 0;
    for sequence in (0..SLOTS).step_by(4) {
        let ns = sequence as u64 * 1_000_000_000;
        if sequence % 1024 == 0 {
            event(
                out,
                &mut first,
                &json!({"monotonic_ns":ns,"kind":"clock_anchor","data":{
                    "segment_id":sequence/1024,"monotonic_ns":ns,"utc_unix_ns":ns+1,
                    "uncertainty_ns":1,"reason":CANARY
                }}),
            )?;
            count += 1;
        }
        for target in 0..4 {
            event(
                out,
                &mut first,
                &json!({"monotonic_ns":ns,"kind":"route","data":{
                    "target_id":format!("t{target}"),"epoch":sequence/4,"route_available":true
                }}),
            )?;
            count += 1;
        }
    }
    let marker = json!({"monotonic_ns":(SLOTS as u64-1)*1_000_000_000,"kind":"redacted_event","data":{"details_redacted":true}});
    for _ in count..EVENTS - 1 {
        event(out, &mut first, &marker)?;
    }
    let horizon = SLOTS as u64 * 1_000_000_000;
    event(
        out,
        &mut first,
        &json!({"monotonic_ns":horizon,"kind":"session_end","data":{
            "stop_reason":"duration","stop_horizon_ns":horizon,"actual_end_ns":horizon,
            "expected_slots_per_target":SLOTS,"missing_due_slots":0,"coverage_complete":true
        }}),
    )?;
    out.write_all(b"]}")?;
    Ok(())
}
