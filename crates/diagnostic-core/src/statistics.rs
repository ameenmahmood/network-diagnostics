use diagnostic_model::{
    ECHO_LAUNCH_BUDGET_REASON, Outcome, ProbeObservation, SendState, WORKER_CAPACITY_REASON,
};

use crate::scheduler::SCHEDULING_LAG_THRESHOLD_NS;

#[derive(Debug, Default)]
pub struct SubmissionCounts {
    pub submitted: usize,
    pub submission_failed: usize,
    pub not_attempted: usize,
    pub skipped_reasons: Option<SkippedObservationReasons>,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct SkippedObservationReasons {
    pub echo_launch_budget: usize,
    pub worker_capacity: usize,
    pub unknown_reason: usize,
}

/// Count recorded send states even when an invocation timestamp is unavailable.
pub fn submission_counts(observations: &[ProbeObservation]) -> SubmissionCounts {
    let mut counts = SubmissionCounts::default();
    for observation in observations {
        match observation.send_state {
            SendState::ApiSubmitted => counts.submitted += 1,
            SendState::SubmissionFailed => counts.submission_failed += 1,
            SendState::NotAttempted => {
                counts.not_attempted += 1;
                if observation.outcome == Outcome::Skipped {
                    let reasons = counts.skipped_reasons.get_or_insert_with(Default::default);
                    match observation.reason.as_deref() {
                        Some(ECHO_LAUNCH_BUDGET_REASON) => reasons.echo_launch_budget += 1,
                        Some(WORKER_CAPACITY_REASON) => reasons.worker_capacity += 1,
                        _ => reasons.unknown_reason += 1,
                    }
                }
            }
        }
    }
    counts
}

#[derive(Debug, PartialEq)]
pub struct DispatchTiming {
    pub timed_echo_invocations: usize,
    pub dispatch_lateness_p95_ms: Option<f64>,
    pub late_dispatches: Option<LateDispatchCounts>,
}

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct LateDispatchCounts {
    pub invocations: usize,
    pub without_recorded_impairment_flag: usize,
}

/// Scheduler lateness for one target, including timed submissions the echo API rejected.
pub fn dispatch_timing(observations: &[ProbeObservation]) -> DispatchTiming {
    let mut late = LateDispatchCounts::default();
    let mut lateness_ns: Vec<_> = observations
        .iter()
        .filter(|item| item.send_state != SendState::NotAttempted)
        .filter_map(|item| {
            let dispatch = item.dispatched_ns.filter(|&ns| ns <= item.completed_ns)?;
            let lateness = dispatch.checked_sub(item.scheduled_due_ns)?;
            if lateness >= SCHEDULING_LAG_THRESHOLD_NS {
                late.invocations += 1;
                late.without_recorded_impairment_flag += usize::from(!item.scheduling_impaired);
            }
            Some(lateness)
        })
        .collect();
    let timed_echo_invocations = lateness_ns.len();
    let dispatch_lateness_p95_ms = p95_ns_to_ms(&mut lateness_ns);
    DispatchTiming {
        timed_echo_invocations,
        dispatch_lateness_p95_ms,
        late_dispatches: (timed_echo_invocations > 0).then_some(late),
    }
}

pub(crate) fn p95_ns_to_ms(samples: &mut [u64]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let rank = (95 * samples.len()).div_ceil(100) - 1;
    let (_, ns, _) = samples.select_nth_unstable(rank);
    Some(*ns as f64 / 1_000_000.0)
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TimeoutStreakWindow {
    pub first_scheduled_due_ns: u64,
    pub last_scheduled_due_ns: u64,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct TimeoutRunBoundaries {
    pub runs: u64,
    pub preceded_by_adjacent_reply: u64,
    pub followed_by_adjacent_reply: u64,
}

#[derive(Debug, serde::Serialize)]
pub struct TimeoutRunViews {
    pub raw: Option<TimeoutRunBoundaries>,
    pub quality_filtered: Option<TimeoutRunBoundaries>,
}

/// Count consecutive timeout runs and their directly observed reply boundaries.
/// Input is one target in scheduled order, including any path or clock changes.
pub fn timeout_run_views(observations: &[ProbeObservation]) -> TimeoutRunViews {
    let count = |quality_filtered: bool| {
        let mut previous: Option<&ProbeObservation> = None;
        let mut result: Option<TimeoutRunBoundaries> = None;
        for item in observations {
            if (quality_filtered && item.scheduling_impaired)
                || !matches!(item.outcome, Outcome::Reply | Outcome::Timeout)
            {
                previous = None;
                continue;
            }
            let counts = result.get_or_insert_with(Default::default);
            let preceding = previous
                .filter(|prior| is_consecutive(prior, item))
                .map(|prior| prior.outcome);
            match (preceding, item.outcome) {
                (Some(Outcome::Timeout), Outcome::Reply) => counts.followed_by_adjacent_reply += 1,
                (prior, Outcome::Timeout) if prior != Some(Outcome::Timeout) => {
                    counts.runs += 1;
                    counts.preceded_by_adjacent_reply += u64::from(prior == Some(Outcome::Reply));
                }
                _ => {}
            }
            previous = Some(item);
        }
        result
    };
    TimeoutRunViews {
        raw: count(false),
        quality_filtered: count(true),
    }
}

fn is_consecutive(previous: &ProbeObservation, item: &ProbeObservation) -> bool {
    previous.target_id == item.target_id
        && previous.segment_id == item.segment_id
        && previous.route_epoch == item.route_epoch
        && previous.sequence.checked_add(1) == Some(item.sequence)
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Summary {
    pub replies: u64,
    pub timeouts: u64,
    pub other: u64,
    pub unreachable: u64,
    pub local_errors: u64,
    pub skipped: u64,
    pub cancelled: u64,
    pub unavailable: u64,
    pub impaired: u64,
    pub min_ms: Option<f64>,
    pub mean_ms: Option<f64>,
    pub median_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub timeout_rate: Option<f64>,
    pub longest_timeout_streak: Option<u64>,
    pub longest_timeout_streak_window: Option<TimeoutStreakWindow>,
    pub jitter_ms: Option<f64>,
    pub jitter_pairs: u64,
}

/// Return the raw and quality-filtered views for one ordered observation group.
pub fn summarize_quality_views(observations: &[ProbeObservation]) -> (Summary, Summary) {
    let raw = summarize(observations, false);
    let filtered = if raw.impaired == 0 {
        raw.clone()
    } else {
        summarize(observations, true)
    };
    (raw, filtered)
}

/// Input must belong to one target/path/segment, in scheduled sequence order.
/// Filtering excludes impaired observations but never joins across those gaps.
pub fn summarize(observations: &[ProbeObservation], quality_filtered: bool) -> Summary {
    let mut result = Summary::default();
    let mut values = Vec::new();
    let mut prior: Option<&ProbeObservation> = None;
    let mut jitter_sum = 0.0;
    let mut timeout_streak = 0;
    let mut timeout_streak_start_ns = 0;
    let mut longest_timeout_streak = 0;
    for item in observations {
        if item.scheduling_impaired {
            result.impaired += 1;
        }
        if quality_filtered && item.scheduling_impaired {
            prior = None;
            continue;
        }
        let previous = prior.filter(|p| is_consecutive(p, item));
        prior = None;
        match item.outcome {
            Outcome::Reply => {
                if let Some(rtt) = item.api_rtt_ms.filter(|v| v.is_finite() && *v >= 0.0) {
                    result.replies += 1;
                    values.push(rtt);
                    if let Some(previous_rtt) = previous
                        .filter(|p| p.outcome == Outcome::Reply)
                        .and_then(|p| p.api_rtt_ms)
                    {
                        jitter_sum += (rtt - previous_rtt).abs();
                        result.jitter_pairs += 1;
                    }
                    prior = Some(item);
                } else {
                    result.other += 1;
                }
            }
            Outcome::Timeout => {
                result.timeouts += 1;
                if previous.is_some_and(|p| p.outcome == Outcome::Timeout) {
                    timeout_streak += 1;
                } else {
                    timeout_streak = 1;
                    timeout_streak_start_ns = item.scheduled_due_ns;
                }
                if timeout_streak > longest_timeout_streak {
                    longest_timeout_streak = timeout_streak;
                    result.longest_timeout_streak_window = Some(TimeoutStreakWindow {
                        first_scheduled_due_ns: timeout_streak_start_ns,
                        last_scheduled_due_ns: item.scheduled_due_ns,
                    });
                }
                prior = Some(item);
            }
            _ => {
                result.other += 1;
                match item.outcome {
                    Outcome::Unreachable => result.unreachable += 1,
                    Outcome::LocalError => result.local_errors += 1,
                    Outcome::Skipped => result.skipped += 1,
                    Outcome::Cancelled => result.cancelled += 1,
                    Outcome::TargetUnavailable => result.unavailable += 1,
                    _ => {}
                }
            }
        }
    }
    let denominator = result.replies + result.timeouts;
    if denominator > 0 {
        result.timeout_rate = Some(result.timeouts as f64 / denominator as f64);
        result.longest_timeout_streak = Some(longest_timeout_streak);
    }
    if !values.is_empty() {
        values.sort_unstable_by(f64::total_cmp);
        result.min_ms = values.first().copied();
        result.max_ms = values.last().copied();
        result.mean_ms = Some(values.iter().sum::<f64>() / values.len() as f64);
        result.median_ms = Some(median(&values));
        result.p95_ms = Some(values[(95 * values.len()).div_ceil(100) - 1]);
        result.p99_ms = Some(values[(99 * values.len()).div_ceil(100) - 1]);
    }
    if result.jitter_pairs > 0 {
        result.jitter_ms = Some(jitter_sum / result.jitter_pairs as f64);
    }
    result
}

pub fn median(sorted: &[f64]) -> f64 {
    let midpoint = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[midpoint - 1] + sorted[midpoint]) / 2.0
    } else {
        sorted[midpoint]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn observation(sequence: u64, value: Option<f64>) -> ProbeObservation {
        ProbeObservation {
            target_id: "t0".into(),
            sequence,
            segment_id: 0,
            route_epoch: 0,
            scheduled_due_ns: sequence * 1_000_000_000,
            dispatched_ns: Some(sequence * 1_000_000_000),
            completed_ns: sequence * 1_000_000_000 + 100,
            outcome: if value.is_some() {
                Outcome::Reply
            } else {
                Outcome::Timeout
            },
            api_rtt_ms: value,
            send_state: SendState::ApiSubmitted,
            scheduling_impaired: false,
            native_error: None,
            reason: None,
        }
    }
    #[test]
    fn ignores_absent_and_inconsistent_dispatch_times() {
        let mut untimed = observation(1, Some(12.0));
        untimed.dispatched_ns = None;
        let mut premature = observation(2, Some(12.0));
        premature.dispatched_ns = Some(premature.scheduled_due_ns - 1);
        let mut after_completion = observation(3, Some(12.0));
        after_completion.dispatched_ns = Some(after_completion.completed_ns + 1);
        let mut skipped = observation(4, None);
        skipped.outcome = Outcome::Skipped;
        skipped.send_state = SendState::NotAttempted;
        let mut samples = vec![untimed, premature, after_completion, skipped];
        assert_eq!(
            dispatch_timing(&samples),
            DispatchTiming {
                timed_echo_invocations: 0,
                dispatch_lateness_p95_ms: None,
                late_dispatches: None,
            }
        );
        samples.push(observation(0, Some(10.0)));
        assert_eq!(
            dispatch_timing(&samples),
            DispatchTiming {
                timed_echo_invocations: 1,
                dispatch_lateness_p95_ms: Some(0.0),
                late_dispatches: Some(LateDispatchCounts::default()),
            }
        );
    }
    #[test]
    fn timeout_streaks_break_at_missing_filtered_and_changed_slots() {
        let first = observation(0, None);
        let mut impaired = observation(1, None);
        impaired.scheduling_impaired = true;
        let consecutive = [first.clone(), impaired, observation(2, None)];
        assert_eq!(
            summarize(&consecutive, false).longest_timeout_streak,
            Some(3)
        );
        assert_eq!(
            summarize(&consecutive, true).longest_timeout_streak,
            Some(1)
        );

        let mut changed_route = observation(1, None);
        changed_route.route_epoch = 1;
        let mut changed_clock = observation(1, None);
        changed_clock.segment_id = 1;
        let mut changed_target = observation(1, None);
        changed_target.target_id = "t1".into();
        for second in [
            observation(2, None),
            changed_route,
            changed_clock,
            changed_target,
        ] {
            assert_eq!(
                summarize(&[first.clone(), second], false).longest_timeout_streak,
                Some(1)
            );
        }
        let reply = observation(1, Some(10.0));
        assert_eq!(
            summarize(std::slice::from_ref(&reply), false).longest_timeout_streak,
            Some(0)
        );
        assert_eq!(
            summarize(&[first.clone(), reply, observation(2, None)], false).longest_timeout_streak,
            Some(1)
        );
        let mut unavailable = observation(1, None);
        unavailable.outcome = Outcome::TargetUnavailable;
        unavailable.send_state = SendState::NotAttempted;
        assert_eq!(
            summarize(std::slice::from_ref(&unavailable), false).longest_timeout_streak,
            None
        );
        assert_eq!(
            summarize(&[first, unavailable, observation(2, None)], false).longest_timeout_streak,
            Some(1)
        );
    }

    #[test]
    fn timeout_window_uses_scheduled_times_for_the_first_equal_length_streak() {
        let mut late = observation(1, None);
        late.completed_ns = 4_000_000_000;
        let samples = [
            observation(0, None),
            late,
            observation(2, Some(10.0)),
            observation(3, None),
            observation(4, None),
        ];
        let report = summarize(&samples, false);
        assert_eq!(report.longest_timeout_streak, Some(2));
        assert_eq!(
            report.longest_timeout_streak_window,
            Some(TimeoutStreakWindow {
                first_scheduled_due_ns: 0,
                last_scheduled_due_ns: 1_000_000_000,
            })
        );
        assert_eq!(
            summarize(&samples[2..3], false).longest_timeout_streak_window,
            None
        );
        assert_eq!(summarize(&[], false).longest_timeout_streak_window, None);
    }

    #[test]
    fn golden_denominators_percentiles_and_gap_jitter() {
        let samples: Vec<_> = [Some(10.0), Some(20.0), None, Some(40.0), Some(50.0)]
            .into_iter()
            .enumerate()
            .map(|(i, v)| observation(i as u64, v))
            .collect();
        let s = summarize(&samples, false);
        assert_eq!(
            (s.replies, s.timeouts, s.mean_ms, s.median_ms, s.p95_ms),
            (4, 1, Some(30.0), Some(30.0), Some(50.0))
        );
        assert_eq!(
            (s.timeout_rate, s.jitter_ms, s.jitter_pairs),
            (Some(0.2), Some(10.0), 2)
        );
    }
    #[test]
    fn missing_is_not_zero_or_a_timeout_and_epochs_break_pairs() {
        assert_eq!(summarize(&[], false).mean_ms, None);
        let mut samples = vec![
            observation(0, None),
            observation(1, Some(0.0)),
            observation(2, Some(10.0)),
        ];
        samples[0].outcome = Outcome::Skipped;
        samples[2].route_epoch = 1;
        let s = summarize(&samples, false);
        assert_eq!(
            (s.timeouts, s.other, s.timeout_rate, s.jitter_pairs),
            (0, 1, Some(0.0), 0)
        );
        samples[1].scheduling_impaired = true;
        assert_eq!(summarize(&samples, true).replies, 1);
    }
}
