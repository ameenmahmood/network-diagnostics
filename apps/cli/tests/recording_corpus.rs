//! Reproducible bounded mutation smoke corpus, not coverage-guided fuzzing.
//! All inputs are generated synthetic data; no filesystem or collectors used.
use diagnostic_model::recording::{MAX_PATH_GROUPS, Recording};
use serde_json::{Value, json};
use std::io::{self, Read};

const CANARY: &str = "MUTATION_CANARY_PRIVATE";
const MUTATIONS_PER_SEED: usize = 512;
fn sample(sequence: u64) -> Value {
    json!({"target_id":"t0","sequence":sequence,"segment_id":0,"route_epoch":0,
        "scheduled_due_ns":sequence*1_000_000_000,"dispatched_ns":sequence*1_000_000_000,
        "completed_ns":sequence*1_000_000_000+100,"outcome":"reply","api_rtt_ms":sequence as f64,
        "send_state":"api_submitted","scheduling_impaired":sequence==1,"native_error":null,"reason":null})
}
fn event(kind: &str, data: Value) -> Value {
    json!({"monotonic_ns":0,"kind":kind,"data":data})
}
fn seeds() -> Vec<Value> {
    let base = json!({"redacted":true,"state":"completed","header":{"schema_version":1,
        "session_id":CANARY,"provenance":"synthetic","collector_version":CANARY,"platform":"synthetic café",
        "target_count":1,"interval_ms":1000,"timeout_ms":1000,"duration_seconds":5},
        "observations":(0..5).map(sample).collect::<Vec<_>>(),"events":[
            event("clock_anchor",json!({"segment_id":0,"monotonic_ns":0,"utc_unix_ns":1,"uncertainty_ns":1,"reason":CANARY})),
            event("route",json!({"target_id":"t0","epoch":0,"route_available":true})),
            event("route_change_notification",json!({"refresh":CANARY})),
            event("capability",json!({"route_notifications":"unavailable","fallback":CANARY})),
            event("anomaly",json!({"target_id":"t0","sequence":0,"kind":CANARY,"confidence":"inconclusive"})),
            event("storage_policy",json!({"retention_days":7,"max_storage_mib":512})),
            event("redacted_event",json!({"details_redacted":true})),
            {"monotonic_ns":5_000_000_000u64,"kind":"session_end","data":{"stop_reason":"duration",
                "stop_horizon_ns":5_000_000_000u64,"actual_end_ns":5_000_000_000u64,"expected_slots_per_target":5,
                "missing_due_slots":0,"coverage_complete":true}}]});
    let mut sensitive = base.clone();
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
        json!({"targets":["192.0.2.42"],"interval_ms":1000,"timeout_ms":1000,"duration_seconds":5}),
    );
    for item in sensitive["observations"].as_array_mut().unwrap() {
        item["reason"] = json!(CANARY);
    }
    let events = sensitive["events"].as_array_mut().unwrap();
    events.retain(|e| e["kind"] != "redacted_event");
    events[1]["data"] = json!({"target_id":"t0","epoch":0,"route":{"source":"192.0.2.42","next_hop":"192.0.2.1","interface_index":1,"interface_luid":1,"route_metric":0,"source_scope_id":0}});
    events[3]["data"]["reason"] = json!(CANARY);
    let mut legacy = base.clone();
    legacy["events"] = json!([]);
    let mut gaps = base.clone();
    gaps["state"] = json!("interrupted");
    gaps["observations"].as_array_mut().unwrap().truncate(2);
    let events = gaps["events"].as_array_mut().unwrap();
    events.last_mut().unwrap()["data"]["missing_due_slots"] = json!(3);
    events.last_mut().unwrap()["data"]["coverage_complete"] = json!(false);
    let end = events.pop().unwrap();
    let mut gap = event(
        "skipped_range",
        json!({"target_id":"t0","first_sequence":2,"count":3,"reason":"route_lookup_pending"}),
    );
    gap["monotonic_ns"] = json!(5_000_000_000u64);
    events.push(gap);
    events.push(end);
    let mut early = base.clone();
    early["observations"].as_array_mut().unwrap().truncate(2);
    let end = early["events"].as_array_mut().unwrap().last_mut().unwrap();
    end["monotonic_ns"] = json!(3_000_000_000u64);
    end["data"] = json!({"stop_reason":"user_stop","stop_horizon_ns":2_000_000_000u64,"actual_end_ns":3_000_000_000u64,"expected_slots_per_target":2,"missing_due_slots":0,"coverage_complete":true});
    let mut paths = base.clone();
    paths["header"]["target_count"] = json!(2);
    let observations = paths["observations"].as_array_mut().unwrap();
    for item in observations.iter_mut().skip(3) {
        item["segment_id"] = json!(1);
        item["route_epoch"] = json!(1);
    }
    for sequence in 0..5 {
        let mut item = sample(sequence);
        item["target_id"] = json!("t1");
        item["outcome"] = json!("target_unavailable");
        item["api_rtt_ms"] = Value::Null;
        item["dispatched_ns"] = Value::Null;
        item["send_state"] = json!("not_attempted");
        observations.push(item);
    }
    vec![base, sensitive, legacy, gaps, early, paths]
}

fn inspect(bytes: &[u8]) -> bool {
    match Recording::from_reader(bytes) {
        Ok(recording) => {
            let report = diagnostic_core::replay::analyze(&recording);
            assert!(report.groups.len() <= MAX_PATH_GROUPS);
            let mut total = 0;
            for group in &report.groups {
                let raw = &group.raw;
                let filtered = &group.quality_filtered;
                total += raw.replies + raw.timeouts + raw.other;
                assert!(
                    filtered.replies + filtered.timeouts + filtered.other
                        <= raw.replies + raw.timeouts + raw.other
                );
                for summary in [raw, filtered] {
                    for value in [
                        summary.min_ms,
                        summary.mean_ms,
                        summary.median_ms,
                        summary.p95_ms,
                        summary.p99_ms,
                        summary.max_ms,
                        summary.timeout_rate,
                        summary.jitter_ms,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        assert!(value.is_finite() && value >= 0.0);
                    }
                    assert!(
                        summary
                            .timeout_rate
                            .is_none_or(|r| (0.0..=1.0).contains(&r))
                    );
                    if summary.replies == 0 {
                        assert!(summary.mean_ms.is_none());
                    }
                }
            }
            assert_eq!(total, recording.observations().len() as u64);
            let first = serde_json::to_vec(&report).unwrap();
            assert_eq!(
                first,
                serde_json::to_vec(&diagnostic_core::replay::analyze(&recording)).unwrap()
            );
            let text = String::from_utf8(first).unwrap();
            assert!(!text.contains(CANARY));
            assert!(!text.contains("192.0.2."));
            true
        }
        Err(error) => {
            let message = error.to_string();
            assert!(message.len() < 192);
            assert!(!message.contains(CANARY));
            false
        }
    }
}
struct Random(u64);
impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        // Defined across pointer widths; corpus revision fixes the low 32 bits.
        (self.0 as u32) as usize
    }
}
fn mutate(source: &[u8], random: &mut Random, kind: usize) -> Vec<u8> {
    let mut bytes = source.to_vec();
    let index = random.next() % bytes.len();
    match kind {
        0 => bytes[index] ^= 0xff,
        1 => {
            let end = (index + 1 + random.next() % 32).min(bytes.len());
            bytes.drain(index..end);
        }
        2 => {
            let tokens: [&[u8]; 8] = [
                b"\xff",
                b"\0",
                b"{}",
                br#""MUTATION_CANARY_PRIVATE""#,
                b"\\uD800",
                b"[[[[",
                b"1e999",
                b"-1",
            ];
            bytes.splice(
                index..index,
                tokens[random.next() % tokens.len()].iter().copied(),
            );
        }
        3 => bytes.truncate(index),
        4 => {
            let end = (index + 1 + random.next() % 32).min(bytes.len());
            let fragment = bytes[index..end].to_vec();
            bytes.splice(index..index, fragment);
        }
        5 => {
            let index = bytes.iter().position(u8::is_ascii_digit).unwrap();
            let end = bytes[index..]
                .iter()
                .position(|b| !b.is_ascii_digit())
                .map_or(bytes.len(), |n| index + n);
            bytes.splice(index..end, b"18446744073709551615".iter().copied());
        }
        6 => {
            bytes.insert(0, b' ');
            bytes.extend_from_slice(b"\r\n\t ");
        }
        7 => bytes.extend_from_slice(br#"{"MUTATION_CANARY_PRIVATE":null}"#),
        _ => unreachable!(),
    }
    assert!(bytes.len() < 16 * 1024);
    bytes
}

#[test]
fn recording_mutation_corpus_v1_preserves_safety_privacy_and_replay_invariants() {
    let mut accepted = 0;
    let mut rejected = 0;
    for (seed, value) in seeds().iter().enumerate() {
        let source = serde_json::to_vec(value).unwrap();
        assert!(inspect(&source), "seed {seed}");
        let mut random = Random(0x4e44_4352_0000_0001u64 + seed as u64);
        for case in 0..MUTATIONS_PER_SEED {
            let bytes = mutate(&source, &mut random, case % 8);
            let valid = std::panic::catch_unwind(|| inspect(&bytes)).unwrap_or_else(|_| {
                panic!("mutation corpus v1 invariant failed at seed {seed}, case {case}")
            });
            if valid {
                accepted += 1;
            } else {
                rejected += 1;
            }
        }
    }
    assert!(accepted >= 6 * MUTATIONS_PER_SEED / 8);
    assert!(rejected > 0);
    assert_eq!(accepted + rejected, 3072);
}

#[test]
fn structured_adversarial_corpus_rejects_known_invalid_contracts() {
    let base = seeds().remove(0);
    let mut cases = Vec::new();
    for (pointer, replacement) in [
        ("/header/schema_version", json!(u64::MAX)),
        ("/header/target_count", json!(0)),
        ("/observations/0/sequence", json!(u64::MAX)),
        ("/observations/0/dispatched_ns", Value::Null),
        ("/observations/0/completed_ns", json!(u64::MAX)),
        ("/events/0/data/utc_unix_ns", json!(u64::MAX)),
        ("/events/1/data/route_available", Value::Null),
        ("/events/4/data/confidence", json!("confirmed")),
        ("/state", json!("running")),
        ("/events/7/data/expected_slots_per_target", json!(u64::MAX)),
    ] {
        let mut value = base.clone();
        *value.pointer_mut(pointer).unwrap() = replacement;
        cases.push(serde_json::to_vec(&value).unwrap());
    }
    let text = serde_json::to_string(&base).unwrap();
    for (from, to) in [
        (
            "\"native_error\":null",
            "\"native_error\":null,\"native_error\":null",
        ),
        ("\"reason\":null", "\"reason\":null,\"reason\":null"),
        ("\"redacted\":true", "\"redacted\":true,\"redacted\":true"),
        (
            "\"schema_version\":1",
            "\"schema_version\":1,\"schema_version\":1",
        ),
        (
            "\"missing_due_slots\":0",
            "\"missing_due_slots\":0,\"missing_due_slots\":0",
        ),
    ] {
        assert!(text.contains(from));
        cases.push(text.replacen(from, to, 1).into_bytes());
    }
    for nested in ["header", "observations", "events"] {
        let mut value = base.clone();
        let container = match nested {
            "header" => &mut value["header"],
            "observations" => &mut value["observations"][0],
            _ => &mut value["events"][0]["data"],
        };
        container[CANARY] = json!("../../synthetic-only");
        cases.push(serde_json::to_vec(&value).unwrap());
    }
    for invalid in [
        b"\xff".as_slice(),
        br#""\uD800""#,
        b"\xef\xbb\xbf{}",
        b"{}\0",
        br#"{"MUTATION_CANARY_PRIVATE":1e999}"#,
    ] {
        cases.push(invalid.to_vec());
    }
    for (case, bytes) in cases.iter().enumerate() {
        assert!(!inspect(bytes), "adversarial case {case}");
    }
    assert_eq!(cases.len(), 23);
}

struct Fragmented<'a> {
    bytes: &'a [u8],
    stride: usize,
    interrupted: bool,
}
impl Read for Fragmented<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if !self.interrupted {
            self.interrupted = true;
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = output.len().min(self.stride).min(self.bytes.len());
        output[..count].copy_from_slice(&self.bytes[..count]);
        self.bytes = &self.bytes[count..];
        Ok(count)
    }
}
#[test]
fn fragmented_reads_and_observation_permutations_produce_identical_summaries() {
    for mut value in seeds() {
        let bytes = serde_json::to_vec(&value).unwrap();
        let original = Recording::from_reader(bytes.as_slice()).unwrap();
        let expected = serde_json::to_vec(&diagnostic_core::replay::analyze(&original)).unwrap();
        for stride in 1..=7 {
            let loaded = Recording::from_reader(Fragmented {
                bytes: &bytes,
                stride,
                interrupted: false,
            })
            .unwrap();
            assert_eq!(
                serde_json::to_vec(&diagnostic_core::replay::analyze(&loaded)).unwrap(),
                expected
            );
        }
        value["observations"].as_array_mut().unwrap().reverse();
        let bytes = serde_json::to_vec(&value).unwrap();
        let loaded = Recording::from_reader(bytes.as_slice()).unwrap();
        assert_eq!(
            serde_json::to_vec(&diagnostic_core::replay::analyze(&loaded)).unwrap(),
            expected
        );
    }
}
