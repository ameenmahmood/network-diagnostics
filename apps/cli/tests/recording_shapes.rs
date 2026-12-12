//! Fixed synthetic path/event boundary corpus; no collectors or filesystem.
#[path = "../../../tools/recording_shape.rs"]
mod recording_shape;

use diagnostic_core::replay::{Coverage, analyze};
use diagnostic_model::recording::{MAX_EVENTS, MAX_PATH_GROUPS, Recording, RecordingError};
use serde_json::json;

fn bytes() -> Vec<u8> {
    assert_eq!(recording_shape::GROUPS, MAX_PATH_GROUPS);
    assert_eq!(recording_shape::EVENTS, MAX_EVENTS);
    let mut bytes = Vec::new();
    recording_shape::write_dense(&mut bytes).unwrap();
    bytes
}

#[test]
fn maximum_paths_and_events_preserve_metrics_gaps_and_permutation_invariance() {
    let source = bytes();
    let recording = Recording::from_reader(source.as_slice()).unwrap();
    let report = analyze(&recording);
    assert_eq!(report.observation_count, recording_shape::ROWS);
    assert_eq!(report.recorded_event_count, recording_shape::EVENTS);
    assert_eq!(report.groups.len(), recording_shape::GROUPS);
    assert_eq!(report.target_coverage.len(), 4);
    for (index, target) in report.target_coverage.iter().enumerate() {
        assert_eq!(target.target_id, format!("t{index}"));
        assert_eq!(target.expected_due_slots, Some(4096));
        assert_eq!(target.recorded_observations, 4096);
        assert_eq!(target.api_submitted_observations, 4096);
        assert_eq!(target.explicit_gap_slots, 0);
    }
    assert!(matches!(
        report.coverage,
        Coverage::RecordedWindow {
            complete_within_window: true,
            full_configured_duration: true,
            ..
        }
    ));
    for group in &report.groups {
        assert_eq!(
            (group.raw.replies, group.raw.timeouts, group.raw.other),
            (3, 1, 0)
        );
        assert_eq!(group.raw.mean_ms, Some(20.0));
        assert_eq!(group.raw.timeout_rate, Some(0.25));
        assert_eq!(group.raw.jitter_pairs, 1);
        assert_eq!(group.raw.jitter_ms, Some(10.0));
        assert_eq!(
            (
                group.quality_filtered.replies,
                group.quality_filtered.timeouts
            ),
            (2, 1)
        );
        assert_eq!(group.quality_filtered.mean_ms, Some(20.0));
        assert_eq!(group.quality_filtered.timeout_rate, Some(1.0 / 3.0));
        assert_eq!(group.quality_filtered.jitter_pairs, 0);
        assert_eq!(group.quality_filtered.jitter_ms, None);
    }
    let expected = serde_json::to_vec(&report).unwrap();
    assert!(!String::from_utf8_lossy(&expected).contains("DENSE_SHAPE_PRIVATE_CANARY"));
    let mut value: serde_json::Value = serde_json::from_slice(&source).unwrap();
    value["observations"].as_array_mut().unwrap().reverse();
    let permuted = serde_json::to_vec(&value).unwrap();
    let loaded = Recording::from_reader(permuted.as_slice()).unwrap();
    assert_eq!(serde_json::to_vec(&analyze(&loaded)).unwrap(), expected);
}

#[test]
fn one_extra_group_or_event_and_event_ordering_fail_closed() {
    let mut value: serde_json::Value = serde_json::from_slice(&bytes()).unwrap();
    let observations = value["observations"].as_array_mut().unwrap();
    observations.last_mut().unwrap()["route_epoch"] = json!(1024);
    let source = serde_json::to_vec(&value).unwrap();
    assert!(matches!(
        Recording::from_reader(source.as_slice()),
        Err(RecordingError::Invalid("too many clock/route groups"))
    ));
    value["observations"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["route_epoch"] = json!(1023);
    let events = value["events"].as_array_mut().unwrap();
    let marker = events[events.len() - 2].clone();
    events.insert(events.len() - 1, marker);
    let source = serde_json::to_vec(&value).unwrap();
    let error = Recording::from_reader(source.as_slice()).err().unwrap();
    assert!(matches!(error, RecordingError::Json { .. }));
    assert!(!error.to_string().contains("DENSE_SHAPE_PRIVATE_CANARY"));
    let events = value["events"].as_array_mut().unwrap();
    events.remove(events.len() - 2);
    events[1]["monotonic_ns"] = json!(1);
    let source = serde_json::to_vec(&value).unwrap();
    assert!(matches!(
        Recording::from_reader(source.as_slice()),
        Err(RecordingError::Invalid(
            "event ordering or timestamp is invalid"
        ))
    ));
}
