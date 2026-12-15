//! Pure deterministic summaries of validated recordings; never launches probes.
use crate::{
    anomaly::{Anomaly, Detector},
    statistics::{Summary, summarize},
};
use diagnostic_model::{
    Outcome, ProbeObservation, Provenance, SendState,
    recording::{RecordedState, Recording},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Group {
    pub target_id: String,
    pub segment_id: u64,
    pub route_epoch: u64,
    pub observation_window: ObservationWindow,
    pub raw: Summary,
    pub quality_filtered: Summary,
    pub latency_spikes: Option<LatencySpikes>,
}

#[derive(Debug, Serialize)]
pub struct LatencySpikes {
    pub evaluated_replies: usize,
    pub provisional_crossings: usize,
    pub baseline_crossings: usize,
    pub peak_crossing: Option<SpikeCrossing>,
}

#[derive(Debug, Serialize)]
pub struct SpikeCrossing {
    pub sequence: u64,
    pub completed_ns: u64,
    pub api_rtt_ms: f64,
    pub threshold_ms: f64,
    pub provisional: bool,
}

#[derive(Debug, Serialize)]
pub struct ObservationWindow {
    pub first_scheduled_due_ns: u64,
    pub last_scheduled_due_ns: u64,
    pub latest_completion_ns: u64,
}

#[derive(Debug, Serialize)]
pub struct Report<'a> {
    pub analysis_version: &'static str,
    pub spike_detection_version: &'static str,
    pub provenance: Provenance,
    pub reported_source_provenance: &'a Provenance,
    pub reported_source_state: RecordedState,
    pub redacted: bool,
    pub target_count: usize,
    pub observation_count: usize,
    pub recorded_event_count: usize,
    pub sampling: Sampling,
    pub coverage: Coverage,
    pub target_coverage: Vec<TargetCoverage>,
    pub groups: Vec<Group>,
    pub interpretation: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Sampling {
    pub planned_duration_seconds: u64,
    pub interval_ms: u64,
    pub timeout_ms: u32,
}

#[derive(Debug, Serialize)]
pub struct TargetCoverage {
    pub target_id: String,
    pub expected_due_slots: Option<u64>,
    pub recorded_observations: usize,
    pub api_submitted_observations: usize,
    pub explicit_gap_slots: u64,
    pub timed_echo_invocations: usize,
    pub dispatch_lateness_p95_ms: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Coverage {
    Unknown,
    RecordedWindow {
        stop_reason: String,
        horizon_ns: u64,
        actual_end_ns: u64,
        full_configured_duration: bool,
        expected_slots_per_target: u64,
        missing_due_slots: u64,
        complete_within_window: bool,
    },
}

fn latency_spikes(observations: &[ProbeObservation]) -> Option<LatencySpikes> {
    let mut replies: Vec<_> = observations
        .iter()
        .filter(|item| item.outcome == Outcome::Reply && !item.scheduling_impaired)
        .collect();
    if replies.is_empty() {
        return None;
    }
    replies.sort_unstable_by_key(|item| (item.completed_ns, item.sequence));
    let mut summary = LatencySpikes {
        evaluated_replies: replies.len(),
        provisional_crossings: 0,
        baseline_crossings: 0,
        peak_crossing: None,
    };
    let mut detector = Detector::default();
    for reply in replies {
        for anomaly in detector.observe(reply) {
            let Anomaly::LatencySpike {
                threshold_ms,
                provisional,
            } = anomaly
            else {
                continue;
            };
            if provisional {
                summary.provisional_crossings += 1;
            } else {
                summary.baseline_crossings += 1;
            }
            let api_rtt_ms = reply.api_rtt_ms.expect("validated reply has RTT");
            if summary
                .peak_crossing
                .as_ref()
                .is_none_or(|peak| api_rtt_ms > peak.api_rtt_ms)
            {
                summary.peak_crossing = Some(SpikeCrossing {
                    sequence: reply.sequence,
                    completed_ns: reply.completed_ns,
                    api_rtt_ms,
                    threshold_ms,
                    provisional,
                });
            }
        }
    }
    Some(summary)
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
            observation_window: ObservationWindow {
                // Recording validation orders each target by scheduled sequence.
                first_scheduled_due_ns: items[0].scheduled_due_ns,
                last_scheduled_due_ns: items[items.len() - 1].scheduled_due_ns,
                latest_completion_ns: items
                    .iter()
                    .map(|item| item.completed_ns)
                    .max()
                    .expect("replay groups are nonempty"),
            },
            raw: summarize(items, false),
            quality_filtered: summarize(items, true),
            latency_spikes: latency_spikes(items),
        })
        .collect();
    let config = recording.config();
    let coverage = recording
        .end()
        .map_or(Coverage::Unknown, |end| Coverage::RecordedWindow {
            stop_reason: end.stop_reason.clone(),
            horizon_ns: end.stop_horizon_ns,
            actual_end_ns: end.actual_end_ns,
            full_configured_duration: end.stop_horizon_ns
                == config.duration_seconds * 1_000_000_000,
            expected_slots_per_target: end.expected_slots_per_target,
            missing_due_slots: end.missing_due_slots,
            complete_within_window: end.coverage_complete,
        });
    // Recording validation sorts both slices by target. Advance through each
    // slice once and emit a row even for a target with no observation records.
    let mut observations = recording.observations();
    let mut gaps = recording.gaps();
    let expected_due_slots = recording.end().map(|end| end.expected_slots_per_target);
    let target_coverage = (0..config.target_count)
        .map(|index| {
            let target_id = format!("t{index}");
            let boundary = observations.partition_point(|item| item.target_id == target_id);
            let (target_observations, remaining) = observations.split_at(boundary);
            observations = remaining;
            let boundary = gaps.partition_point(|gap| gap.target_id == target_id);
            let (target_gaps, remaining) = gaps.split_at(boundary);
            gaps = remaining;
            let timing = crate::statistics::dispatch_timing(target_observations);
            TargetCoverage {
                target_id,
                expected_due_slots,
                recorded_observations: target_observations.len(),
                api_submitted_observations: target_observations
                    .iter()
                    .filter(|item| item.send_state == SendState::ApiSubmitted)
                    .count(),
                explicit_gap_slots: target_gaps.iter().map(|gap| gap.count).sum(),
                timed_echo_invocations: timing.timed_echo_invocations,
                dispatch_lateness_p95_ms: timing.dispatch_lateness_p95_ms,
            }
        })
        .collect();
    Report {
        analysis_version: "icmp-summary-v2",
        spike_detection_version: "icmp-median-mad-v1",
        provenance: Provenance::Replay,
        reported_source_provenance: recording.reported_provenance(),
        reported_source_state: recording.reported_state(),
        redacted: recording.redacted(),
        target_count: config.target_count,
        observation_count: recording.observations().len(),
        recorded_event_count: recording.event_count(),
        sampling: Sampling {
            planned_duration_seconds: config.duration_seconds,
            interval_ms: config.interval_ms,
            timeout_ms: config.timeout_ms,
        },
        coverage,
        target_coverage,
        groups,
        interpretation: "Untrusted recording with no authenticity verification. API submission alone does not establish wire transmission. ICMP timeouts alone do not establish application packet loss. Recorded anomalies are source claims. Root cause is inconclusive.",
    }
}
