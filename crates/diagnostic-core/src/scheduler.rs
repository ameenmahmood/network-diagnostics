pub const SCHEDULING_LAG_THRESHOLD_NS: u64 = 100_000_000;
const LAUNCH_COST_NS: u64 = 250_000_000;
const LAUNCH_CAPACITY_NS: u64 = 4 * LAUNCH_COST_NS;
const HEALTH_SAMPLE_INTERVAL_NS: u64 = 1_000_000_000;

#[derive(Debug, PartialEq)]
pub struct Due {
    pub target: usize,
    pub sequence: u64,
    pub due_ns: u64,
    pub missed: u64,
    pub first_missed_sequence: u64,
}

#[derive(Debug, PartialEq)]
pub struct SkippedRange {
    pub target: usize,
    pub first_sequence: u64,
    pub count: u64,
}

pub struct Schedule {
    interval_ns: u64,
    next: Vec<u64>,
}

impl Schedule {
    pub fn new(target_count: usize, interval_ns: u64) -> Self {
        assert!(target_count <= 4 && interval_ns >= 1_000_000_000);
        Self {
            interval_ns,
            next: vec![0; target_count],
        }
    }
    /// Wake for the next scheduled probe, health sample or collection deadline.
    pub fn next_wake_ns(&self, now_ns: u64, stop_ns: u64) -> u64 {
        let next_due_ns = self
            .next
            .iter()
            .min()
            .and_then(|sequence| sequence.checked_mul(self.interval_ns))
            .unwrap_or(stop_ns);
        let health_ns =
            (now_ns / HEALTH_SAMPLE_INTERVAL_NS + 1).saturating_mul(HEALTH_SAMPLE_INTERVAL_NS);
        next_due_ns.min(health_ns).min(stop_ns)
    }
    /// Compress missed slots as a range rather than launching a catch-up burst.
    pub fn poll(&mut self, now_ns: u64) -> Vec<Due> {
        let current = now_ns / self.interval_ns;
        self.next
            .iter_mut()
            .enumerate()
            .filter_map(|(target, next)| {
                if *next > current {
                    return None;
                }
                let due = Due {
                    target,
                    sequence: current,
                    due_ns: current * self.interval_ns,
                    missed: current - *next,
                    first_missed_sequence: *next,
                };
                *next = current.saturating_add(1);
                Some(due)
            })
            .collect()
    }
    /// Account for every due slot strictly before the collection's stop horizon.
    /// This must run even when the first wake after a gap is past the deadline.
    pub fn finish(&mut self, end_ns: u64) -> Vec<SkippedRange> {
        let expected = end_ns.div_ceil(self.interval_ns);
        self.next
            .iter_mut()
            .enumerate()
            .filter_map(|(target, next)| {
                let count = expected.saturating_sub(*next);
                if count == 0 {
                    return None;
                }
                let range = SkippedRange {
                    target,
                    first_sequence: *next,
                    count,
                };
                *next = expected;
                Some(range)
            })
            .collect()
    }
}

pub struct LaunchBudget {
    credit_ns: u64,
    updated_ns: u64,
}
impl Default for LaunchBudget {
    fn default() -> Self {
        Self {
            credit_ns: LAUNCH_CAPACITY_NS,
            updated_ns: 0,
        }
    }
}
impl LaunchBudget {
    pub fn take(&mut self, now_ns: u64) -> bool {
        let elapsed_ns = now_ns.saturating_sub(self.updated_ns);
        self.credit_ns = self
            .credit_ns
            .saturating_add(elapsed_ns)
            .min(LAUNCH_CAPACITY_NS);
        self.updated_ns = self.updated_ns.max(now_ns);
        if self.credit_ns >= LAUNCH_COST_NS {
            self.credit_ns -= LAUNCH_COST_NS;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn freeze_is_compressed_without_catchup_and_targets_are_independent() {
        let mut schedule = Schedule::new(4, 1_000_000_000);
        assert_eq!(schedule.poll(0).len(), 4);
        assert!(schedule.poll(10_000_000).is_empty());
        let due = schedule.poll(60_000_000_000);
        assert_eq!(due.len(), 4);
        assert!(
            due.iter()
                .all(|d| d.missed == 59 && d.sequence == 60 && d.first_missed_sequence == 1)
        );
        assert!(schedule.poll(60_000_000_001).is_empty());
    }
    #[test]
    fn wake_deadline_tracks_probes_health_and_stop_without_extra_polls() {
        let mut schedule = Schedule::new(2, 2_500_000_000);
        let stop = 2_750_000_000;
        assert_eq!(schedule.next_wake_ns(0, stop), 0);
        assert_eq!(schedule.poll(0).len(), 2);
        assert_eq!(schedule.next_wake_ns(101_000_000, stop), 1_000_000_000);
        assert!(schedule.poll(1_000_000_000).is_empty());
        assert_eq!(schedule.next_wake_ns(1_000_000_000, stop), 2_000_000_000);
        assert!(schedule.poll(2_000_000_000).is_empty());
        assert_eq!(schedule.next_wake_ns(2_000_000_000, stop), 2_500_000_000);
        assert_eq!(schedule.poll(2_500_000_000).len(), 2);
        assert_eq!(schedule.next_wake_ns(2_500_000_000, stop), stop);
    }
    #[test]
    fn launch_budget_bounds_bursts_even_across_late_ticks() {
        let mut budget = LaunchBudget::default();
        for _ in 0..4 {
            assert!(budget.take(0));
        }
        assert!(!budget.take(0));
        assert!(!budget.take(249_000_000));
        assert!(budget.take(250_000_000));
        assert!(!budget.take(250_000_001));
        assert!(budget.take(60_000_000_000));
    }
    #[test]
    fn stale_elapsed_reads_do_not_refill_the_launch_budget_twice() {
        let mut budget = LaunchBudget::default();
        for _ in 0..4 {
            assert!(budget.take(0));
        }
        assert!(budget.take(250_000_000));
        assert!(!budget.take(100_000_000));
        assert!(!budget.take(499_999_999));
        assert!(budget.take(500_000_000));
        assert!(!budget.take(500_000_000));
    }
    #[test]
    fn polling_frequency_does_not_change_the_exact_refill_boundary() {
        let mut budget = LaunchBudget::default();
        for _ in 0..4 {
            assert!(budget.take(0));
        }
        for elapsed_ms in 1..250 {
            assert!(!budget.take(elapsed_ms * 1_000_000));
        }
        assert!(!budget.take(249_999_999));
        assert!(budget.take(250_000_000));
        for _ in 0..4 {
            assert!(budget.take(u64::MAX));
        }
        assert!(!budget.take(u64::MAX));
    }
    #[test]
    fn terminal_pause_accounts_for_unobserved_tail_without_sending_catchup() {
        let mut schedule = Schedule::new(3, 1_000_000_000);
        for second in 0..1678 {
            assert_eq!(schedule.poll(second * 1_000_000_000).len(), 3);
        }
        let ranges = schedule.finish(1800 * 1_000_000_000);
        assert_eq!(ranges.len(), 3);
        assert!(
            ranges
                .iter()
                .all(|range| range.first_sequence == 1678 && range.count == 122)
        );
        assert!(schedule.finish(1800 * 1_000_000_000).is_empty());
    }
    #[test]
    fn normal_stop_and_intentional_early_stop_have_no_invented_tail() {
        let mut schedule = Schedule::new(1, 1_000_000_000);
        schedule.poll(0);
        schedule.poll(1_000_000_000);
        assert!(schedule.finish(1_500_000_000).is_empty());
        assert!(schedule.finish(2_000_000_000).is_empty());
    }
}
