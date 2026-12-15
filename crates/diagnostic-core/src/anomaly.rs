use diagnostic_model::{Outcome, ProbeObservation};
use serde::Serialize;
use std::collections::VecDeque;

pub const SPIKE_DETECTION_VERSION: &str = "icmp-median-mad-v1";

const BASELINE_CAPACITY: usize = 300;
const BASELINE_WARMUP: usize = 120;
const BASELINE_MAX_AGE_NS: u64 = 600_000_000_000;
const CROSSING_CLUSTER_GAP_NS: u64 = 3_000_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Anomaly {
    ProbeTimeout,
    SchedulingImpaired,
    LatencySpike {
        threshold_ms: f64,
        provisional: bool,
    },
}

#[derive(Default)]
pub struct Detector {
    history: VecDeque<(u64, f64)>,
    baseline_threshold_ms: Option<f64>,
    epoch: Option<(u64, u64)>,
    active: bool,
    below: u8,
}

struct LatencyEvaluation {
    rtt_ms: f64,
    threshold_ms: f64,
    provisional: bool,
    crossed: bool,
}

impl Detector {
    /// Observe a completion for this target. Segment and route IDs advance as
    /// probes are admitted, while completions can arrive out of order.
    pub fn observe(&mut self, observation: &ProbeObservation) -> Vec<Anomaly> {
        let mut result = Vec::new();
        if observation.scheduling_impaired {
            result.push(Anomaly::SchedulingImpaired);
        }
        if observation.outcome == Outcome::Timeout {
            result.push(Anomaly::ProbeTimeout);
        }
        if let Some(eval) = self
            .evaluate_latency(observation)
            .filter(|eval| eval.crossed)
        {
            result.push(Anomaly::LatencySpike {
                threshold_ms: eval.threshold_ms,
                provisional: eval.provisional,
            });
        }
        result
    }

    fn evaluate_latency(&mut self, observation: &ProbeObservation) -> Option<LatencyEvaluation> {
        let epoch = (observation.segment_id, observation.route_epoch);
        if self.epoch.is_some_and(|current| epoch < current) {
            return None;
        }
        if self.epoch != Some(epoch) {
            *self = Self::default();
            self.epoch = Some(epoch);
        }
        if observation.scheduling_impaired {
            return None;
        }
        while self.history.front().is_some_and(|(ns, _)| {
            observation.completed_ns.saturating_sub(*ns) > BASELINE_MAX_AGE_NS
        }) {
            self.history.pop_front();
            self.baseline_threshold_ms = None;
        }
        let rtt = observation
            .api_rtt_ms
            .filter(|r| r.is_finite() && *r >= 0.0)?;
        let provisional = self.history.len() < BASELINE_WARMUP;
        let threshold = if provisional {
            250.0
        } else if let Some(cached) = self.baseline_threshold_ms {
            cached
        } else {
            let mut scratch = [0.0; BASELINE_CAPACITY];
            let values = &mut scratch[..self.history.len()];
            for (value, (_, rtt)) in values.iter_mut().zip(&self.history) {
                *value = *rtt;
            }
            let center = median_in_place(values);
            for value in values.iter_mut() {
                *value = (*value - center).abs();
            }
            let threshold =
                50.0_f64.max(center + 20.0_f64.max(6.0 * 1.4826 * median_in_place(values)));
            self.baseline_threshold_ms = Some(threshold);
            threshold
        };
        let crossed = rtt > threshold;
        if crossed {
            self.active = true;
            self.below = 0;
        } else if self.active {
            self.below += 1;
            if self.below >= 3 {
                self.active = false;
                self.below = 0;
            }
        }
        if !self.active {
            let evicted = if self.history.len() == BASELINE_CAPACITY {
                self.history.pop_front()
            } else {
                None
            };
            // An identical replacement advances time while leaving the RTT sample multiset intact.
            if evicted.is_none_or(|(_, old_rtt)| old_rtt.to_bits() != rtt.to_bits()) {
                self.baseline_threshold_ms = None;
            }
            self.history.push_back((observation.completed_ns, rtt));
        }
        Some(LatencyEvaluation {
            rtt_ms: rtt,
            threshold_ms: threshold,
            provisional,
            crossed,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct LatencySpikes {
    pub evaluated_replies: usize,
    pub baseline_evaluated_replies: usize,
    pub provisional_crossings: usize,
    pub baseline_crossings: usize,
    pub peak_crossing: Option<SpikeCrossing>,
    pub crossing_clusters: usize,
    pub largest_crossing_cluster: Option<SpikeCluster>,
}

#[derive(Debug, Serialize)]
pub struct SpikeCrossing {
    pub sequence: u64,
    pub completed_ns: u64,
    pub api_rtt_ms: f64,
    pub threshold_ms: f64,
    pub provisional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SpikeCluster {
    pub crossing_count: usize,
    pub first_crossing_completed_ns: u64,
    pub last_crossing_completed_ns: u64,
}

/// Summarize validated observations from one target, route epoch and clock segment.
pub fn summarize_latency_spikes(observations: &[ProbeObservation]) -> Option<LatencySpikes> {
    let mut replies: Vec<_> = observations
        .iter()
        .filter(|item| item.outcome == Outcome::Reply && !item.scheduling_impaired)
        .collect();
    replies.sort_unstable_by_key(|item| (item.completed_ns, item.sequence));
    let mut summary = LatencySpikes {
        evaluated_replies: 0,
        baseline_evaluated_replies: 0,
        provisional_crossings: 0,
        baseline_crossings: 0,
        peak_crossing: None,
        crossing_clusters: 0,
        largest_crossing_cluster: None,
    };
    let mut detector = Detector::default();
    let mut current_cluster: Option<SpikeCluster> = None;
    for reply in replies {
        let Some(eval) = detector.evaluate_latency(reply) else {
            continue;
        };
        summary.evaluated_replies += 1;
        if !eval.provisional {
            summary.baseline_evaluated_replies += 1;
        }
        if !detector.active {
            current_cluster = None;
        }
        if eval.crossed {
            if eval.provisional {
                summary.provisional_crossings += 1;
            } else {
                summary.baseline_crossings += 1;
            }
            let completed_ns = reply.completed_ns;
            let cluster = match &mut current_cluster {
                Some(cluster)
                    if completed_ns - cluster.last_crossing_completed_ns
                        <= CROSSING_CLUSTER_GAP_NS =>
                {
                    cluster
                }
                current => {
                    summary.crossing_clusters += 1;
                    current.insert(SpikeCluster {
                        crossing_count: 0,
                        first_crossing_completed_ns: completed_ns,
                        last_crossing_completed_ns: completed_ns,
                    })
                }
            };
            cluster.crossing_count += 1;
            cluster.last_crossing_completed_ns = completed_ns;
            if summary
                .largest_crossing_cluster
                .is_none_or(|largest| cluster.crossing_count > largest.crossing_count)
            {
                summary.largest_crossing_cluster = Some(*cluster);
            }
            if summary
                .peak_crossing
                .as_ref()
                .is_none_or(|peak| eval.rtt_ms > peak.api_rtt_ms)
            {
                summary.peak_crossing = Some(SpikeCrossing {
                    sequence: reply.sequence,
                    completed_ns: reply.completed_ns,
                    api_rtt_ms: eval.rtt_ms,
                    threshold_ms: eval.threshold_ms,
                    provisional: eval.provisional,
                });
            }
        }
    }
    (summary.evaluated_replies > 0).then_some(summary)
}

fn median_in_place(values: &mut [f64]) -> f64 {
    let middle = values.len() / 2;
    let even = values.len().is_multiple_of(2);
    let (lower, upper_middle, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
    if even {
        let lower_middle = lower
            .iter()
            .copied()
            .max_by(f64::total_cmp)
            .expect("a nonempty even sample has two middle values");
        (lower_middle + *upper_middle) / 2.0
    } else {
        *upper_middle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::statistics::tests::observation;

    fn spike(threshold_ms: f64, provisional: bool) -> Vec<Anomaly> {
        vec![Anomaly::LatencySpike {
            threshold_ms,
            provisional,
        }]
    }

    #[test]
    fn selection_matches_sorted_median_for_every_warmed_baseline_size() {
        use crate::statistics::median;

        for count in BASELINE_WARMUP..=BASELINE_CAPACITY {
            let mut expected: Vec<_> = (0..count)
                .map(|index| ((index * 593 + count * 63) % 97) as f64 / 8.0)
                .collect();
            expected[0] = -0.0;
            let mut actual = expected.clone();
            expected.sort_by(f64::total_cmp);
            let center = median(&expected);
            assert_eq!(median_in_place(&mut actual), center);
            for value in &mut actual {
                *value = (*value - center).abs();
            }
            for value in &mut expected {
                *value = (*value - center).abs();
            }
            expected.sort_by(f64::total_cmp);
            assert_eq!(median_in_place(&mut actual), median(&expected));
        }
    }

    #[test]
    fn baseline_excludes_current_spike_freezes_and_resets_on_route_change() {
        let mut detector = Detector::default();
        for i in 0..120 {
            assert!(detector.observe(&observation(i, Some(10.0))).is_empty());
        }
        assert_eq!(
            detector.observe(&observation(120, Some(100.0))),
            vec![Anomaly::LatencySpike {
                threshold_ms: 50.0,
                provisional: false
            }]
        );
        assert_eq!(detector.observe(&observation(121, Some(100.0))).len(), 1);
        let mut changed = observation(122, Some(100.0));
        changed.route_epoch = 1;
        assert!(detector.observe(&changed).is_empty());
        changed.outcome = Outcome::Timeout;
        changed.api_rtt_ms = None;
        changed.scheduling_impaired = true;
        assert_eq!(
            detector.observe(&changed),
            vec![Anomaly::SchedulingImpaired, Anomaly::ProbeTimeout]
        );
    }

    #[test]
    fn baseline_cache_survives_equal_replacements_and_invalidates_on_new_values_and_age() {
        let mut detector = Detector::default();
        for sequence in 0..=300 {
            assert!(
                detector
                    .observe(&observation(sequence, Some(100.0)))
                    .is_empty()
            );
        }
        assert_eq!(detector.baseline_threshold_ms, Some(120.0));
        assert_eq!(detector.history.front().unwrap().0, 1_000_000_100);

        assert!(detector.observe(&observation(301, Some(70.0))).is_empty());
        assert_eq!(detector.baseline_threshold_ms, None);
        for sequence in 302..=600 {
            assert!(
                detector
                    .observe(&observation(sequence, Some(70.0)))
                    .is_empty()
            );
        }
        assert_eq!(
            detector.observe(&observation(601, Some(100.0))),
            spike(90.0, false)
        );
        assert_eq!(
            detector.observe(&observation(602, Some(150.0))),
            spike(90.0, false)
        );
        assert_eq!(detector.baseline_threshold_ms, Some(90.0));

        assert!(detector.observe(&observation(1300, Some(200.0))).is_empty());
        assert_eq!(detector.baseline_threshold_ms, None);
        assert!(detector.history.is_empty());
    }

    #[test]
    fn clusters_end_after_a_gap_or_observed_recovery_and_keep_the_first_tie() {
        let mut delayed_crossing = observation(7, Some(320.0));
        delayed_crossing.completed_ns = 8_500_000_000;
        let mut delayed_recovery = observation(8, Some(10.0));
        delayed_recovery.completed_ns = 8_750_000_000;
        let mut impaired = observation(2, Some(900.0));
        impaired.scheduling_impaired = true;
        let samples = [
            observation(0, Some(300.0)),
            impaired,
            observation(3, Some(310.0)),
            observation(5, None),
            delayed_crossing,
            delayed_recovery,
            observation(9, Some(10.0)),
            observation(10, Some(10.0)),
            observation(11, Some(330.0)),
            observation(12, Some(340.0)),
        ];
        let summary = summarize_latency_spikes(&samples).unwrap();
        assert_eq!(summary.evaluated_replies, 8);
        assert_eq!(summary.provisional_crossings, 5);
        assert_eq!(summary.crossing_clusters, 3);
        assert_eq!(
            summary.largest_crossing_cluster,
            Some(SpikeCluster {
                crossing_count: 2,
                first_crossing_completed_ns: 100,
                last_crossing_completed_ns: 3_000_000_100,
            })
        );

        let healthy = summarize_latency_spikes(&[observation(0, Some(10.0))]).unwrap();
        assert_eq!(healthy.crossing_clusters, 0);
        assert_eq!(healthy.largest_crossing_cluster, None);
    }

    #[test]
    fn late_completion_does_not_replace_the_current_path_baseline() {
        for (segment, route, late_rtt) in [(0, 1, Some(300.0)), (1, 0, None)] {
            let mut detector = Detector::default();
            let current = |sequence, rtt| {
                let mut item = observation(sequence, Some(rtt));
                item.segment_id = segment;
                item.route_epoch = route;
                item
            };
            assert!(detector.observe(&current(1, 10.0)).is_empty());
            let mut late = observation(0, late_rtt);
            late.completed_ns = 1_500_000_000;
            late.scheduling_impaired = late_rtt.is_none();
            let expected = if late_rtt.is_some() {
                vec![]
            } else {
                vec![Anomaly::SchedulingImpaired, Anomaly::ProbeTimeout]
            };
            assert_eq!(detector.observe(&late), expected);
            for sequence in 2..=BASELINE_WARMUP as u64 {
                assert!(detector.observe(&current(sequence, 10.0)).is_empty());
            }
            assert_eq!(
                detector.observe(&current(BASELINE_WARMUP as u64 + 1, 100.0)),
                spike(50.0, false)
            );
        }
    }

    #[test]
    fn candidate_uses_preceding_replies_and_strict_thresholds() {
        let mut detector = Detector::default();
        for sequence in 0..119 {
            assert!(
                detector
                    .observe(&observation(sequence, Some(10.0)))
                    .is_empty()
            );
        }
        assert_eq!(
            detector.observe(&observation(119, Some(251.0))),
            spike(250.0, true)
        );
        assert!(detector.observe(&observation(120, Some(250.0))).is_empty());
        assert_eq!(detector.history.len(), 119);
        assert!(detector.observe(&observation(121, Some(10.0))).is_empty());
        assert!(detector.observe(&observation(122, Some(10.0))).is_empty());
        assert_eq!(detector.history.len(), 120);
        assert!(detector.observe(&observation(123, Some(50.0))).is_empty());
        assert_eq!(
            detector.observe(&observation(124, Some(50.01))),
            spike(50.0, false)
        );
    }

    #[test]
    fn nonzero_mad_uses_even_medians_and_excludes_the_current_candidate() {
        let mut detector = Detector::default();
        for sequence in 0..120 {
            let rtt = if sequence % 2 == 0 { 30.0 } else { 50.0 };
            assert!(
                detector
                    .observe(&observation(sequence, Some(rtt)))
                    .is_empty()
            );
        }
        // Median RTT 40 ms, median absolute deviation 10 ms.
        let expected = 128.956_f64;
        let result = detector.observe(&observation(120, Some(expected + 0.01)));
        let [
            Anomaly::LatencySpike {
                threshold_ms,
                provisional: false,
            },
        ] = result.as_slice()
        else {
            panic!("expected a mature MAD spike, got {result:?}");
        };
        assert!((threshold_ms - expected).abs() < 0.000_001);
        assert!(
            detector
                .observe(&observation(121, Some(expected - 0.01)))
                .is_empty()
        );
        assert_eq!(detector.history.len(), 120);
    }

    #[test]
    fn recovery_counts_three_eligible_samples_and_a_new_crossing_resets_progress() {
        let mut detector = Detector::default();
        for sequence in 0..120 {
            detector.observe(&observation(sequence, Some(10.0)));
        }
        assert_eq!(
            detector.observe(&observation(120, Some(80.0))),
            spike(50.0, false)
        );
        assert!(detector.observe(&observation(121, Some(40.0))).is_empty());
        assert_eq!(
            detector.observe(&observation(122, None)),
            vec![Anomaly::ProbeTimeout]
        );
        let mut impaired = observation(123, Some(40.0));
        impaired.scheduling_impaired = true;
        assert_eq!(
            detector.observe(&impaired),
            vec![Anomaly::SchedulingImpaired]
        );
        assert_eq!(detector.below, 1);
        assert!(detector.observe(&observation(124, Some(40.0))).is_empty());
        assert_eq!(detector.below, 2);
        assert_eq!(
            detector.observe(&observation(125, Some(80.0))),
            spike(50.0, false)
        );
        assert_eq!(detector.below, 0);
        for sequence in 126..128 {
            assert!(
                detector
                    .observe(&observation(sequence, Some(45.0)))
                    .is_empty()
            );
            assert!(detector.active);
            assert_eq!(detector.history.len(), 120);
        }
        assert!(detector.observe(&observation(128, Some(35.0))).is_empty());
        assert!(!detector.active);
        assert_eq!(detector.history.back(), Some(&(128_000_000_100, 35.0)));
        assert_eq!(detector.history.len(), 121);
    }

    #[test]
    fn age_limit_keeps_exactly_ten_minutes_and_segment_changes_reset_the_baseline() {
        let mut detector = Detector::default();
        for sequence in 0..120 {
            detector.observe(&observation(sequence, Some(10.0)));
        }
        assert_eq!(
            detector.observe(&observation(600, Some(100.0))),
            spike(50.0, false)
        );
        assert_eq!(
            detector.observe(&observation(601, Some(251.0))),
            spike(250.0, true)
        );
        let mut next_segment = observation(602, Some(100.0));
        next_segment.segment_id = 1;
        assert!(detector.observe(&next_segment).is_empty());
        assert_eq!(detector.history.len(), 1);
        assert!(!detector.active);
    }

    #[test]
    fn history_capacity_keeps_only_the_latest_three_hundred_eligible_replies() {
        let mut detector = Detector::default();
        for sequence in 0..325 {
            assert!(
                detector
                    .observe(&observation(sequence, Some(10.0)))
                    .is_empty()
            );
        }
        assert_eq!(detector.history.len(), 300);
        assert_eq!(detector.history.front(), Some(&(25_000_000_100, 10.0)));
        assert_eq!(detector.history.back(), Some(&(324_000_000_100, 10.0)));
    }
}
