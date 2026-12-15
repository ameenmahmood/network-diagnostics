use diagnostic_model::ClockAnchor;

const MAX_WALL_DEVIATION_NS: u128 = 100_000_000;

/// UTC is metadata only. Monotonic elapsed time is never corrected by UTC.
#[derive(Default)]
pub struct ClockTracker {
    last: Option<(u64, u64)>,
    anchor: (u64, u64),
    pub segment: u64,
}
impl ClockTracker {
    pub fn sample(
        &mut self,
        monotonic_ns: u64,
        utc_ns: u64,
        uncertainty_ns: u64,
    ) -> Option<ClockAnchor> {
        let current = (monotonic_ns, utc_ns);
        let mut reason = "periodic";
        let mut changed = false;
        if let Some(previous) = self.last {
            let mono_delta = monotonic_ns.saturating_sub(previous.0);
            // Small adjustments can accumulate since the emitted anchor, and
            // a sudden jump can reverse prior drift.
            if monotonic_ns < previous.0 || mono_delta > 5_000_000_000 {
                self.segment += 1;
                reason = "collection_gap_or_resume";
                changed = true;
            } else if wall_deviation(current, previous) > MAX_WALL_DEVIATION_NS
                || wall_deviation(current, self.anchor) > MAX_WALL_DEVIATION_NS
            {
                self.segment += 1;
                reason = "wall_clock_discontinuity";
                changed = true;
            }
        } else {
            reason = "session_start";
            changed = true;
        }
        self.last = Some(current);
        if changed || monotonic_ns.saturating_sub(self.anchor.0) >= 60_000_000_000 {
            self.anchor = current;
            Some(ClockAnchor {
                segment_id: self.segment,
                monotonic_ns,
                utc_unix_ns: utc_ns,
                uncertainty_ns,
                reason: reason.into(),
            })
        } else {
            None
        }
    }
}

fn wall_deviation(
    (monotonic_ns, utc_ns): (u64, u64),
    (anchor_mono, anchor_utc): (u64, u64),
) -> u128 {
    let wall_delta = i128::from(utc_ns) - i128::from(anchor_utc);
    let monotonic_delta = i128::from(monotonic_ns) - i128::from(anchor_mono);
    (wall_delta - monotonic_delta).unsigned_abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 1_000_000_000;
    const MILLISECOND: u64 = 1_000_000;
    const START_UTC: u64 = 100 * SECOND;

    #[test]
    fn wall_adjustment_and_collection_gaps_segment_without_rewriting_elapsed_time() {
        let mut clock = ClockTracker::default();
        assert_eq!(clock.sample(0, 10_000_000_000, 1).unwrap().segment_id, 0);
        assert!(clock.sample(1_000_000_000, 11_000_000_000, 1).is_none());
        let anchor = clock.sample(2_000_000_000, 9_000_000_000, 1).unwrap();
        assert_eq!(anchor.monotonic_ns, 2_000_000_000);
        assert_eq!(anchor.segment_id, 1);
        assert_eq!(
            clock
                .sample(62_000_000_000, 69_000_000_000, 1)
                .unwrap()
                .segment_id,
            2
        );
    }

    #[test]
    fn accumulated_wall_deviation_starts_a_new_segment_at_the_strict_bound() {
        for direction in [-1i64, 1] {
            let mut clock = ClockTracker::default();
            clock.sample(0, START_UTC, 1).unwrap();
            for index in 1..=2 {
                let elapsed = index * SECOND;
                let utc = (START_UTC + elapsed)
                    .saturating_add_signed(direction * (index * 50 * MILLISECOND) as i64);
                assert!(clock.sample(elapsed, utc, 1).is_none());
            }
            let elapsed = 3 * SECOND;
            let utc =
                (START_UTC + elapsed).saturating_add_signed(direction * (150 * MILLISECOND) as i64);
            let anchor = clock.sample(elapsed, utc, 7).unwrap();
            assert_eq!(anchor.segment_id, 1);
            assert_eq!(anchor.reason, "wall_clock_discontinuity");
            assert_eq!(
                (
                    anchor.monotonic_ns,
                    anchor.utc_unix_ns,
                    anchor.uncertainty_ns
                ),
                (elapsed, utc, 7)
            );
            assert!(clock.sample(elapsed + SECOND, utc + SECOND, 1).is_none());
        }
    }

    #[test]
    fn sudden_wall_change_is_detected_when_it_reverses_prior_drift() {
        let mut clock = ClockTracker::default();
        clock.sample(0, START_UTC, 1).unwrap();
        assert!(
            clock
                .sample(SECOND, START_UTC + SECOND + 90 * MILLISECOND, 1)
                .is_none()
        );
        let changed = clock
            .sample(2 * SECOND, START_UTC + 2 * SECOND - 30 * MILLISECOND, 1)
            .unwrap();
        assert_eq!(changed.segment_id, 1);
        assert_eq!(changed.reason, "wall_clock_discontinuity");
    }

    #[test]
    fn periodic_anchor_refreshes_the_mapping_without_opening_a_segment() {
        let mut clock = ClockTracker::default();
        clock.sample(0, START_UTC, 1).unwrap();
        for index in 1..60 {
            assert!(
                clock
                    .sample(index * SECOND, START_UTC + index * (SECOND + 1_500_000), 1)
                    .is_none()
            );
        }
        let periodic = clock
            .sample(60 * SECOND, START_UTC + 60 * (SECOND + 1_500_000), 1)
            .unwrap();
        assert_eq!(periodic.segment_id, 0);
        assert_eq!(periodic.reason, "periodic");
        assert!(
            clock
                .sample(61 * SECOND, START_UTC + 61 * SECOND + 120 * MILLISECOND, 1)
                .is_none()
        );
    }
}
