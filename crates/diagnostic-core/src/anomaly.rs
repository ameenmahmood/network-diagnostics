use crate::statistics::median;
use diagnostic_model::{Outcome, ProbeObservation};
use std::collections::VecDeque;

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
    epoch: Option<(u64, u64)>,
    active: bool,
    below: u8,
}

impl Detector {
    pub fn observe(&mut self, observation: &ProbeObservation) -> Vec<Anomaly> {
        let epoch = (observation.segment_id, observation.route_epoch);
        if self.epoch != Some(epoch) {
            *self = Self::default();
            self.epoch = Some(epoch);
        }
        let mut result = Vec::new();
        if observation.scheduling_impaired {
            result.push(Anomaly::SchedulingImpaired);
        }
        if observation.outcome == Outcome::Timeout {
            result.push(Anomaly::ProbeTimeout);
        }
        if observation.scheduling_impaired {
            return result;
        }
        while self
            .history
            .front()
            .is_some_and(|(ns, _)| observation.completed_ns.saturating_sub(*ns) > 600_000_000_000)
        {
            self.history.pop_front();
        }
        let Some(rtt) = observation
            .api_rtt_ms
            .filter(|r| r.is_finite() && *r >= 0.0)
        else {
            return result;
        };
        let provisional = self.history.len() < 120;
        let threshold = if provisional {
            250.0
        } else {
            let mut values: Vec<_> = self.history.iter().map(|(_, v)| *v).collect();
            values.sort_by(f64::total_cmp);
            let center = median(&values);
            let mut deviations: Vec<_> = values.iter().map(|v| (v - center).abs()).collect();
            deviations.sort_by(f64::total_cmp);
            50.0_f64.max(center + 20.0_f64.max(6.0 * 1.4826 * median(&deviations)))
        };
        if rtt > threshold {
            self.active = true;
            self.below = 0;
            result.push(Anomaly::LatencySpike {
                threshold_ms: threshold,
                provisional,
            });
        } else if self.active {
            self.below += 1;
            if self.below >= 3 {
                self.active = false;
                self.below = 0;
            }
        }
        if !self.active {
            self.history.push_back((observation.completed_ns, rtt));
            if self.history.len() > 300 {
                self.history.pop_front();
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::statistics::tests::observation;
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
}
