use super::*;
use serde_json::{Value, json};

#[test]
fn patched_json_rejects_raw_map_injection_and_handles_hostile_keys() {
    // Small synthetic probes for RUSTSEC-2026-0649/0650/0659. Never run an
    // unbounded stack-exhaustion payload on the development host.
    let map: serde_json::Map<String, Value> =
        serde_json::from_str(r#"{"$serde_json::private::RawValue":"1,\"role\":\"admin\""}"#)
            .unwrap();
    assert!(<Box<RawValue> as serde::Deserialize>::deserialize(&map).is_err());
    let mut nested = "1".to_owned();
    for _ in 0..2 {
        let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120))
            .replace('\\', "\\u005c")
            .replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    assert!(serde_json::from_str::<Value>(&nested).is_err());
    let error = serde_json::from_str::<std::collections::HashMap<bool, u8>>(r#"{"éx":1}"#)
        .unwrap_err()
        .to_string();
    assert!(std::str::from_utf8(error.as_bytes()).is_ok());
}

fn sample(sequence: u64) -> Value {
    json!({"target_id":"t0","sequence":sequence,"segment_id":0,"route_epoch":0,"scheduled_due_ns":sequence*1_000_000_000,"dispatched_ns":sequence*1_000_000_000,"completed_ns":sequence*1_000_000_000+100,"outcome":"reply","api_rtt_ms":10.0,"send_state":"api_submitted","scheduling_impaired":false,"native_error":null,"reason":null})
}
fn fixture() -> Value {
    json!({"redacted":true,"state":"completed","header":{"schema_version":1,"session_id":"synthetic-recording","provenance":"synthetic","collector_version":"test","platform":"synthetic","target_count":1,"interval_ms":1000,"timeout_ms":1000,"duration_seconds":5},"observations":[sample(0),sample(1),sample(2),sample(3),sample(4)],"events":[{"monotonic_ns":5_000_000_000u64,"kind":"session_end","data":{"stop_reason":"duration","stop_horizon_ns":5_000_000_000u64,"actual_end_ns":5_000_000_000u64,"expected_slots_per_target":5,"missing_due_slots":0,"coverage_complete":true}}]})
}
fn decode(value: &Value) -> Result<Recording> {
    Recording::from_reader(serde_json::to_vec(value).unwrap().as_slice())
}
fn invalid(mutator: impl FnOnce(&mut Value)) {
    let mut value = fixture();
    mutator(&mut value);
    assert!(decode(&value).is_err(), "mutation should be rejected");
}

#[test]
fn legacy_and_partial_windows_are_not_full_duration_claims() {
    let mut value = fixture();
    assert!(decode(&value).unwrap().end().unwrap().coverage_complete);
    value["events"] = json!([]);
    assert!(decode(&value).unwrap().end().is_none());
    value = fixture();
    value["state"] = json!("interrupted");
    value["observations"].as_array_mut().unwrap().truncate(3);
    value["events"][0]["data"]["stop_reason"] = json!("user_stop");
    value["events"][0]["data"]["stop_horizon_ns"] = json!(3_000_000_000u64);
    value["events"][0]["data"]["expected_slots_per_target"] = json!(3);
    assert_eq!(decode(&value).unwrap().observations().len(), 3);
    value = fixture();
    value["state"] = json!("interrupted");
    value["observations"].as_array_mut().unwrap().truncate(3);
    value["events"][0]["data"]["missing_due_slots"] = json!(2);
    value["events"][0]["data"]["coverage_complete"] = json!(false);
    value["events"].as_array_mut().unwrap().insert(0,json!({"monotonic_ns":5_000_000_000u64,"kind":"skipped_range","data":{"target_id":"t0","first_sequence":3,"count":2,"reason":"session_end_collection_gap"}}));
    assert_eq!(decode(&value).unwrap().gaps()[0].count, 2);
}

#[test]
fn contradictory_coverage_duplicates_and_schedule_forgery_are_rejected() {
    invalid(|v| v["events"][0]["data"]["expected_slots_per_target"] = json!(4));
    invalid(|v| v["events"][0]["data"]["missing_due_slots"] = json!(1));
    invalid(|v| v["events"][0]["data"]["coverage_complete"] = json!(false));
    invalid(|v| {
        v["observations"].as_array_mut().unwrap().remove(2);
    });
    invalid(|v| v["observations"][1] = v["observations"][0].clone());
    invalid(|v| v["observations"][1]["scheduled_due_ns"] = json!(0));
    invalid(|v| v["observations"][0]["target_id"] = json!("t3"));
    invalid(|v| v["observations"][0]["send_state"] = json!("not_attempted"));
    invalid(|v| v["observations"][0]["completed_ns"] = json!(u64::MAX));
    invalid(|v| v["observations"][1]["dispatched_ns"] = json!(0));
    invalid(|v| {
        v["observations"][0]["route_epoch"] = json!(2);
        v["observations"][1]["route_epoch"] = json!(1);
    });
    invalid(|v| v["state"] = json!("running"));
    invalid(|v| v["observations"][0]["api_rtt_ms"] = json!(1e308));
    invalid(|v| {
        let event = v["events"][0].clone();
        v["events"].as_array_mut().unwrap().push(event);
    });
    invalid(|v| {
        v["events"].as_array_mut().unwrap().insert(0,json!({"monotonic_ns":5_000_000_000u64,"kind":"skipped_range","data":{"target_id":"t0","first_sequence":1,"count":1,"reason":"collector_wake_gap"}}))
    });
}

#[test]
fn strict_schema_and_nested_duplicate_fields_are_rejected_without_echoing_text() {
    invalid(|v| v["execute"] = json!("untrusted-secret"));
    invalid(|v| v["header"]["schema_version"] = json!(99));
    invalid(|v| v["header"]["provenance"] = json!("verified"));
    invalid(|v| v["events"][0]["kind"] = json!("run_shell"));
    let valid = serde_json::to_string(&fixture()).unwrap();
    for bad in [
        valid.replacen(
            "\"redacted\":true",
            "\"redacted\":true,\"redacted\":false",
            1,
        ),
        valid.replacen(
            "\"missing_due_slots\":0",
            "\"missing_due_slots\":0,\"missing_due_slots\":1",
            1,
        ),
        format!("{valid} {{}}"),
        valid.replacen(
            "\"state\":\"completed\"",
            "\"state\":\"untrusted-secret\"",
            1,
        ),
    ] {
        let error = Recording::from_reader(bad.as_bytes())
            .err()
            .unwrap()
            .to_string();
        assert!(!error.contains("untrusted-secret"));
    }
    invalid(|v| v["events"][0]["data"]["external_path"] = json!("../../private"));
}

#[test]
fn redacted_metadata_never_requires_invented_addresses() {
    let value = fixture();
    let parsed = decode(&value).unwrap();
    assert_eq!(parsed.config().target_count, 1);
    assert!(parsed.wire.header.config.is_none());
    invalid(|v| v["observations"][0]["reason"] = json!("private endpoint"));
    invalid(
        |v| v["header"]["config"] = json!({"targets":["192.0.2.99"],"interval_ms":1000,"timeout_ms":1000,"duration_seconds":5}),
    );
    invalid(|v| {
        v["events"].as_array_mut().unwrap().insert(0,json!({"monotonic_ns":0,"kind":"route","data":{"target_id":"t0","epoch":0,"route_available":true,"route":{"source":"192.0.2.99","next_hop":"192.0.2.1","interface_index":1,"interface_luid":1,"route_metric":0,"source_scope_id":0}}}))
    });
    invalid(|v| {
        v["events"].as_array_mut().unwrap().insert(0,json!({"monotonic_ns":0,"kind":"capability","data":{"route_notifications":"unavailable","fallback":"lookup","reason":"private adapter"}}))
    });
    let mut sensitive = fixture();
    sensitive["redacted"] = json!(false);
    let header = sensitive["header"].as_object_mut().unwrap();
    for key in [
        "target_count",
        "interval_ms",
        "timeout_ms",
        "duration_seconds",
    ] {
        header.remove(key);
    }
    header.insert(
        "config".into(),
        json!({"targets":["192.0.2.99"],"interval_ms":1000,"timeout_ms":1000,"duration_seconds":5}),
    );
    assert!(!decode(&sensitive).unwrap().redacted());
}

#[test]
fn byte_record_depth_and_event_limits_fail_closed() {
    let mut source = std::io::Cursor::new(vec![b' '; 128]);
    assert!(matches!(
        Recording::read_bounded(&mut source, 32),
        Err(RecordingError::TooLarge)
    ));
    assert_eq!(source.position(), 33);
    let mut value = fixture();
    value["events"][0]["data"] = json!({"oversized":"x".repeat(MAX_EVENT_BYTES)});
    assert!(decode(&value).is_err());
    value = fixture();
    value["events"] = Value::Array(vec![
        json!({"monotonic_ns":0,"kind":"redacted_event","data":{"details_redacted":true}});
        MAX_EVENTS + 1
    ]);
    assert!(decode(&value).is_err());
    let nested = format!("{}0{}", "[".repeat(256), "]".repeat(256));
    assert!(matches!(
        Recording::from_reader(nested.as_bytes()),
        Err(RecordingError::Invalid("JSON nesting exceeds 32 levels"))
    ));
    assert!(preflight(br#""escaped quote \" and braces {{{{ and slash \\""#).is_ok());
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("private read detail"))
        }
    }
    assert_eq!(
        Recording::from_reader(Broken).err().unwrap().to_string(),
        "recording read failed"
    );
    #[derive(Deserialize)]
    struct Small(#[serde(deserialize_with = "two")] Vec<u64>);
    fn two<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<u64>, D::Error> {
        bounded::<_, _, 2>(d)
    }
    assert_eq!(serde_json::from_str::<Small>("[1,2]").unwrap().0.len(), 2);
    assert!(serde_json::from_str::<Small>("[1,2,3]").is_err());
}

#[test]
fn exact_byte_boundary_retries_sentinel_interruptions_without_consuming_the_tail() {
    // Exercise power-of-two and non-power-of-two full buffers independently of
    // JSON. This catches speculative EOF growth on the tested allocators.
    for limit in [0, 1, 32 * 1024, 32 * 1024 + 7, 128 * 1024] {
        let source = vec![b' '; limit];
        let bytes = read_input(source.as_slice(), limit).unwrap();
        assert_eq!(bytes, source);
        assert!(bytes.capacity() <= limit);
    }
    struct BoundaryReader {
        source: std::io::Cursor<Vec<u8>>,
        boundary: u64,
        interrupted: bool,
        fail: bool,
    }
    impl Read for BoundaryReader {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            if self.source.position() == self.boundary {
                if !self.interrupted {
                    self.interrupted = true;
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                if self.fail {
                    return Err(std::io::Error::other("SENTINEL_PRIVATE_CANARY"));
                }
            }
            self.source.read(output)
        }
    }
    let bytes = serde_json::to_vec(&fixture()).unwrap();
    let limit = bytes.len();
    for extra in [false, true] {
        let mut data = bytes.clone();
        if extra {
            data.extend_from_slice(b" SECRET_TAIL");
        }
        let mut reader = BoundaryReader {
            source: std::io::Cursor::new(data),
            boundary: limit as u64,
            interrupted: false,
            fail: false,
        };
        let result = Recording::read_bounded(&mut reader, limit);
        assert!(reader.interrupted);
        if extra {
            assert!(matches!(result, Err(RecordingError::TooLarge)));
            assert_eq!(reader.source.position(), limit as u64 + 1);
        } else {
            assert!(result.is_ok());
            assert_eq!(reader.source.position(), limit as u64);
        }
    }
    let reader = BoundaryReader {
        source: std::io::Cursor::new(bytes),
        boundary: limit as u64,
        interrupted: false,
        fail: true,
    };
    assert_eq!(
        Recording::read_bounded(reader, limit)
            .err()
            .unwrap()
            .to_string(),
        "recording read failed"
    );
}

#[test]
fn group_limit_bounds_replay_output_and_unsent_outcomes_remain_explicit() {
    let mut value = fixture();
    value["events"] = json!([]);
    value["header"]["duration_seconds"] = json!(5000);
    value["observations"] = Value::Array(
        (0..=MAX_PATH_GROUPS)
            .map(|index| {
                let mut item = sample(index as u64);
                item["route_epoch"] = json!(index);
                item
            })
            .collect(),
    );
    assert!(matches!(
        decode(&value),
        Err(RecordingError::Invalid("too many clock/route groups"))
    ));
    value = fixture();
    value["observations"][0]["outcome"] = json!("skipped");
    value["observations"][0]["api_rtt_ms"] = Value::Null;
    assert!(decode(&value).is_err());
    value["observations"][0]["send_state"] = json!("not_attempted");
    value["observations"][0]["dispatched_ns"] = Value::Null;
    assert!(decode(&value).is_ok());
}
