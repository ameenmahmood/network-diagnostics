//! Pure deterministic summaries of validated recordings; never launches probes.
use crate::{
    anomaly::{LatencySpikes, SPIKE_DETECTION_VERSION, summarize_latency_spikes},
    scheduler::SCHEDULING_LAG_THRESHOLD_NS,
    statistics::{
        LateDispatchCounts, SkippedObservationReasons, Summary, TimeoutRunViews, p95_ns_to_ms,
        summarize_quality_views, timeout_run_views,
    },
};
use diagnostic_model::{
    Outcome, ProbeObservation, Provenance, SendState,
    recording::{ClockEvidence, Gap, GapReason, RecordedState, Recording, RouteEvidence},
};
use serde::Serialize;
use std::cmp::Ordering;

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
    pub clock_evidence: &'a ClockEvidence,
    pub route_evidence: &'a RouteEvidence,
    pub sampling: Sampling,
    pub coverage: Coverage,
    pub target_coverage: Vec<TargetCoverage>,
    pub timeout_comparisons: Vec<TimeoutComparison>,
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
    pub api_submission_failed_observations: usize,
    pub api_not_attempted_observations: usize,
    pub skipped_observation_reasons: Option<SkippedObservationReasons>,
    pub explicit_gap_slots: u64,
    pub gap_evidence: Option<GapEvidence>,
    pub timed_echo_invocations: usize,
    pub dispatch_lateness_p95_ms: Option<f64>,
    pub late_dispatches: Option<LateDispatchCounts>,
    pub timeout_run_boundaries: TimeoutRunViews,
}

#[derive(Debug, Serialize)]
pub struct GapEvidence {
    pub collector_wake_gap_slots: u64,
    pub route_lookup_pending_slots: u64,
    pub session_end_collection_gap_slots: u64,
    pub longest_range: RecordedGapRange,
}

#[derive(Debug, Serialize)]
pub struct RecordedGapRange {
    pub reason: GapReason,
    pub slots: u64,
    pub first_scheduled_due_ns: u64,
    pub last_scheduled_due_ns: u64,
}

#[derive(Debug, Serialize)]
pub struct TimeoutComparison {
    pub first_target_id: String,
    pub second_target_id: String,
    pub joint_eligible_slots: u64,
    pub excluded_slots: ExcludedPairSlots,
    pub outcomes: Option<PairedOutcomes>,
    pub dispatch_separation: PairDispatchSeparation,
}

#[derive(Debug, Serialize)]
pub struct PairDispatchSeparation {
    pub p95_ms: Option<f64>,
    pub both_timeouts_p95_ms: Option<f64>,
    pub joint_slots_with_late_invocation: Option<u64>,
    pub both_timeout_windows_without_overlap: Option<u64>,
}

#[derive(Debug, Default, Serialize)]
pub struct ExcludedPairSlots {
    pub first_only_recorded: u64,
    pub second_only_recorded: u64,
    pub neither_recorded: Option<u64>,
    pub clock_mismatch: u64,
    pub scheduling_impaired: u64,
    pub other_outcome: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct PairedOutcomes {
    pub both_replied: u64,
    pub first_only_timed_out: u64,
    pub second_only_timed_out: u64,
    pub both_timed_out: u64,
    pub longest_joint_timeout_streak: Option<JointTimeoutStreak>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct JointTimeoutStreak {
    pub slots: u64,
    pub first_scheduled_due_ns: u64,
    pub last_scheduled_due_ns: u64,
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

fn summarize_gaps(gaps: &[Gap], interval_ns: u64) -> Option<GapEvidence> {
    let mut longest = gaps.first()?;
    let mut collector_wake_gap_slots = 0;
    let mut route_lookup_pending_slots = 0;
    let mut session_end_collection_gap_slots = 0;
    for gap in gaps {
        match gap.reason {
            GapReason::CollectorWakeGap => collector_wake_gap_slots += gap.count,
            GapReason::RouteLookupPending => route_lookup_pending_slots += gap.count,
            GapReason::SessionEndCollectionGap => session_end_collection_gap_slots += gap.count,
        }
        if gap.count > longest.count {
            longest = gap;
        }
    }
    Some(GapEvidence {
        collector_wake_gap_slots,
        route_lookup_pending_slots,
        session_end_collection_gap_slots,
        longest_range: RecordedGapRange {
            reason: longest.reason,
            slots: longest.count,
            first_scheduled_due_ns: longest.first_sequence * interval_ns,
            last_scheduled_due_ns: (longest.first_sequence + longest.count - 1) * interval_ns,
        },
    })
}

fn eligible_invocation(observation: &ProbeObservation) -> Option<(bool, u64)> {
    if observation.send_state != SendState::ApiSubmitted {
        return None;
    }
    let timed_out = match observation.outcome {
        Outcome::Reply => false,
        Outcome::Timeout => true,
        _ => return None,
    };
    Some((timed_out, observation.dispatched_ns?))
}

fn paired_outcomes(
    first: &[ProbeObservation],
    second: &[ProbeObservation],
    expected_due_slots: Option<u64>,
) -> (PairedOutcomes, ExcludedPairSlots, PairDispatchSeparation) {
    let first_count = first.len() as u64;
    let mut first = first.iter().peekable();
    let mut second = second.iter().peekable();
    let mut outcomes = PairedOutcomes::default();
    let mut excluded = ExcludedPairSlots::default();
    let mut separation_ns = Vec::new();
    let mut joint_timeout_separation_ns = Vec::new();
    let mut late_joint_slots = 0;
    let mut nonoverlapping_timeout_windows = 0;
    let mut previous_timeout: Option<(&ProbeObservation, &ProbeObservation)> = None;
    let mut streak = JointTimeoutStreak::default();
    while let (Some(&a), Some(&b)) = (first.peek(), second.peek()) {
        match a.sequence.cmp(&b.sequence) {
            Ordering::Less => {
                excluded.first_only_recorded += 1;
                first.next();
            }
            Ordering::Greater => {
                excluded.second_only_recorded += 1;
                second.next();
            }
            Ordering::Equal => {
                first.next();
                second.next();
                if a.segment_id != b.segment_id {
                    excluded.clock_mismatch += 1;
                    continue;
                }
                if a.scheduling_impaired || b.scheduling_impaired {
                    excluded.scheduling_impaired += 1;
                    continue;
                }
                let (Some((a_timed_out, a_dispatch)), Some((b_timed_out, b_dispatch))) =
                    (eligible_invocation(a), eligible_invocation(b))
                else {
                    excluded.other_outcome += 1;
                    continue;
                };
                let separation = a_dispatch.abs_diff(b_dispatch);
                separation_ns.push(separation);
                if a_dispatch - a.scheduled_due_ns >= SCHEDULING_LAG_THRESHOLD_NS
                    || b_dispatch - b.scheduled_due_ns >= SCHEDULING_LAG_THRESHOLD_NS
                {
                    late_joint_slots += 1;
                }
                match (a_timed_out, b_timed_out) {
                    (false, false) => outcomes.both_replied += 1,
                    (true, false) => outcomes.first_only_timed_out += 1,
                    (false, true) => outcomes.second_only_timed_out += 1,
                    (true, true) => {
                        outcomes.both_timed_out += 1;
                        joint_timeout_separation_ns.push(separation);
                        if a_dispatch.max(b_dispatch) >= a.completed_ns.min(b.completed_ns) {
                            nonoverlapping_timeout_windows += 1;
                        }
                        let contiguous = previous_timeout.is_some_and(|(prior_a, prior_b)| {
                            prior_a.sequence + 1 == a.sequence
                                && prior_a.segment_id == a.segment_id
                                && prior_a.route_epoch == a.route_epoch
                                && prior_b.route_epoch == b.route_epoch
                        });
                        if !contiguous {
                            streak.slots = 0;
                            streak.first_scheduled_due_ns = a.scheduled_due_ns;
                        }
                        streak.slots += 1;
                        streak.last_scheduled_due_ns = a.scheduled_due_ns;
                        if outcomes
                            .longest_joint_timeout_streak
                            .is_none_or(|longest| streak.slots > longest.slots)
                        {
                            outcomes.longest_joint_timeout_streak = Some(streak);
                        }
                        previous_timeout = Some((a, b));
                    }
                }
            }
        }
    }
    excluded.first_only_recorded += first.len() as u64;
    excluded.second_only_recorded += second.len() as u64;
    // Reconciled coverage bounds the union of the two targets' recorded slots.
    excluded.neither_recorded =
        expected_due_slots.map(|slots| slots - first_count - excluded.second_only_recorded);
    let separation = PairDispatchSeparation {
        p95_ms: p95_ns_to_ms(&mut separation_ns),
        both_timeouts_p95_ms: p95_ns_to_ms(&mut joint_timeout_separation_ns),
        joint_slots_with_late_invocation: (!separation_ns.is_empty()).then_some(late_joint_slots),
        both_timeout_windows_without_overlap: (!joint_timeout_separation_ns.is_empty())
            .then_some(nonoverlapping_timeout_windows),
    };
    (outcomes, excluded, separation)
}

pub fn analyze(recording: &Recording) -> Report<'_> {
    let groups = recording
        .observations()
        .chunk_by(|a, b| {
            a.target_id == b.target_id
                && a.segment_id == b.segment_id
                && a.route_epoch == b.route_epoch
        })
        .map(|items| {
            let (raw, quality_filtered) = summarize_quality_views(items);
            Group {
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
                raw,
                quality_filtered,
                latency_spikes: summarize_latency_spikes(items),
            }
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
    let targets: Vec<_> = (0..config.target_count)
        .map(|index| {
            let target_id = format!("t{index}");
            let boundary = observations.partition_point(|item| item.target_id == target_id);
            let (target_observations, remaining) = observations.split_at(boundary);
            observations = remaining;
            let boundary = gaps.partition_point(|gap| gap.target_id == target_id);
            let (target_gaps, remaining) = gaps.split_at(boundary);
            gaps = remaining;
            (target_id, target_observations, target_gaps)
        })
        .collect();
    let target_coverage = targets
        .iter()
        .map(|(target_id, target_observations, target_gaps)| {
            let timing = crate::statistics::dispatch_timing(target_observations);
            let submissions = crate::statistics::submission_counts(target_observations);
            let gap_evidence = summarize_gaps(target_gaps, config.interval_ms * 1_000_000);
            let explicit_gap_slots = gap_evidence.as_ref().map_or(0, |evidence| {
                evidence.collector_wake_gap_slots
                    + evidence.route_lookup_pending_slots
                    + evidence.session_end_collection_gap_slots
            });
            TargetCoverage {
                target_id: target_id.clone(),
                expected_due_slots,
                recorded_observations: target_observations.len(),
                api_submitted_observations: submissions.submitted,
                api_submission_failed_observations: submissions.submission_failed,
                api_not_attempted_observations: submissions.not_attempted,
                skipped_observation_reasons: submissions.skipped_reasons,
                explicit_gap_slots,
                gap_evidence,
                timed_echo_invocations: timing.timed_echo_invocations,
                dispatch_lateness_p95_ms: timing.dispatch_lateness_p95_ms,
                late_dispatches: timing.late_dispatches,
                timeout_run_boundaries: timeout_run_views(target_observations),
            }
        })
        .collect();
    let mut timeout_comparisons = Vec::new();
    for (index, (first_id, first, _)) in targets.iter().enumerate() {
        for (second_id, second, _) in &targets[index + 1..] {
            let (outcomes, excluded_slots, dispatch_separation) =
                paired_outcomes(first, second, expected_due_slots);
            let joint_eligible_slots = outcomes.both_replied
                + outcomes.first_only_timed_out
                + outcomes.second_only_timed_out
                + outcomes.both_timed_out;
            timeout_comparisons.push(TimeoutComparison {
                first_target_id: first_id.clone(),
                second_target_id: second_id.clone(),
                joint_eligible_slots,
                excluded_slots,
                outcomes: (joint_eligible_slots > 0).then_some(outcomes),
                dispatch_separation,
            });
        }
    }
    Report {
        analysis_version: "icmp-summary-v2",
        spike_detection_version: SPIKE_DETECTION_VERSION,
        provenance: Provenance::Replay,
        reported_source_provenance: recording.reported_provenance(),
        reported_source_state: recording.reported_state(),
        redacted: recording.redacted(),
        target_count: config.target_count,
        observation_count: recording.observations().len(),
        recorded_event_count: recording.event_count(),
        clock_evidence: recording.clock_evidence(),
        route_evidence: recording.route_evidence(),
        sampling: Sampling {
            planned_duration_seconds: config.duration_seconds,
            interval_ms: config.interval_ms,
            timeout_ms: config.timeout_ms,
        },
        coverage,
        target_coverage,
        timeout_comparisons,
        groups,
        interpretation: "Untrusted recording with no authenticity verification. API submission alone does not establish wire transmission. ICMP timeouts alone do not establish application packet loss. Recorded anomalies are source claims. Root cause is inconclusive.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::statistics::tests::observation;

    #[test]
    fn joint_timeout_streak_breaks_at_gaps_routes_and_clock_segments() {
        let first: Vec<_> = [0, 1, 3, 4, 5]
            .map(|sequence| observation(sequence, None))
            .into();
        let mut second = first.clone();
        let (outcomes, _, _) = paired_outcomes(&first, &second, None);
        let longest = outcomes.longest_joint_timeout_streak.unwrap();
        assert_eq!(longest.slots, 3);
        assert_eq!(longest.first_scheduled_due_ns, 3_000_000_000);
        assert_eq!(longest.last_scheduled_due_ns, 5_000_000_000);

        for item in &mut second[3..] {
            item.route_epoch = 1;
        }
        let (outcomes, _, _) = paired_outcomes(&first, &second, None);
        let longest = outcomes.longest_joint_timeout_streak.unwrap();
        assert_eq!(longest.slots, 2);
        assert_eq!(longest.first_scheduled_due_ns, 0);
        assert_eq!(longest.last_scheduled_due_ns, 1_000_000_000);

        let mut first = first;
        first[1].segment_id = 1;
        second[1].segment_id = 1;
        for item in &mut second[3..] {
            item.scheduling_impaired = true;
        }
        let (outcomes, _, _) = paired_outcomes(&first[..2], &second[..2], None);
        assert_eq!(outcomes.longest_joint_timeout_streak.unwrap().slots, 1);
        let (outcomes, _, _) = paired_outcomes(&first[3..], &second[3..], None);
        assert!(outcomes.longest_joint_timeout_streak.is_none());
    }
}
