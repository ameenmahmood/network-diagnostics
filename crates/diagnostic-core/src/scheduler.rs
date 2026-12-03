#[derive(Debug, PartialEq)]
pub struct Due {
    pub target: usize,
    pub sequence: u64,
    pub due_ns: u64,
    pub missed: u64,
    pub first_missed_sequence: u64,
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
}

pub struct LaunchBudget {
    tokens: f64,
    updated_ns: u64,
}
impl Default for LaunchBudget {
    fn default() -> Self {
        Self {
            tokens: 4.0,
            updated_ns: 0,
        }
    }
}
impl LaunchBudget {
    pub fn take(&mut self, now_ns: u64) -> bool {
        self.tokens = (self.tokens
            + now_ns.saturating_sub(self.updated_ns) as f64 * 4.0 / 1_000_000_000.0)
            .min(4.0);
        self.updated_ns = now_ns;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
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
}
