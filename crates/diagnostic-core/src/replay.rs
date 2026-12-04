//! Pure deterministic summaries of validated recordings; never launches probes.
use crate::statistics::{Summary, summarize};
use diagnostic_model::{
    Provenance,
    recording::{RecordedState, Recording},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Group {
    pub target_id: String,
    pub segment_id: u64,
    pub route_epoch: u64,
    pub raw: Summary,
    pub quality_filtered: Summary,
}
#[derive(Debug, Serialize)]
pub struct Report<'a> {
    pub analysis_version: &'static str,
    pub provenance: Provenance,
    pub reported_source_provenance: &'a Provenance,
    pub reported_source_state: RecordedState,
    pub redacted: bool,
    pub target_count: usize,
    pub observation_count: usize,
    pub recorded_event_count: usize,
    pub coverage: Coverage,
    pub groups: Vec<Group>,
    pub interpretation: &'static str,
}
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Coverage {
    UnknownLegacy,
    RecordedWindow {
        horizon_ns: u64,
        full_configured_duration: bool,
        expected_slots_per_target: u64,
        missing_due_slots: u64,
        complete_within_window: bool,
    },
}
pub fn analyze(recording: &Recording) -> Report<'_> {
    let groups = recording
        .observations()
        .chunk_by(|a, b| {
            a.target_id == b.target_id
                && a.segment_id == b.segment_id
                && a.route_epoch == b.route_epoch
        })
        .map(|items| Group {
            target_id: items[0].target_id.clone(),
            segment_id: items[0].segment_id,
            route_epoch: items[0].route_epoch,
            raw: summarize(items, false),
            quality_filtered: summarize(items, true),
        })
        .collect();
    let config = recording.config();
    let coverage =
        recording
            .end()
            .map_or(Coverage::UnknownLegacy, |end| Coverage::RecordedWindow {
                horizon_ns: end.stop_horizon_ns,
                full_configured_duration: end.stop_horizon_ns
                    == config.duration_seconds * 1_000_000_000,
                expected_slots_per_target: end.expected_slots_per_target,
                missing_due_slots: end.missing_due_slots,
                complete_within_window: end.coverage_complete,
            });
    Report {
        analysis_version: "icmp-summary-v1",
        provenance: Provenance::Replay,
        reported_source_provenance: recording.reported_provenance(),
        reported_source_state: recording.reported_state(),
        redacted: recording.redacted(),
        target_count: config.target_count,
        observation_count: recording.observations().len(),
        recorded_event_count: recording.event_count(),
        coverage,
        groups,
        interpretation: "Untrusted recording; no authenticity verification. ICMP API RTT/timeout summaries only. Root cause inconclusive; system/game evidence unavailable. Recorded anomaly claims are not verified causes.",
    }
}
