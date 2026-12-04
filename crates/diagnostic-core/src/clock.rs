use diagnostic_model::ClockAnchor;

/// UTC is metadata only. Monotonic elapsed time is never corrected by UTC.
#[derive(Default)]
pub struct ClockTracker {
    last: Option<(u64, u64)>,
    anchor_ns: u64,
    pub segment: u64,
}
impl ClockTracker {
    pub fn sample(
        &mut self,
        monotonic_ns: u64,
        utc_ns: u64,
        uncertainty_ns: u64,
    ) -> Option<ClockAnchor> {
        let mut reason = "periodic";
        let mut changed = false;
        if let Some((previous_mono, previous_utc)) = self.last {
            let mono_delta = monotonic_ns.saturating_sub(previous_mono);
            let wall_delta = utc_ns as i128 - previous_utc as i128;
            if monotonic_ns < previous_mono || mono_delta > 5_000_000_000 {
                self.segment += 1;
                reason = "collection_gap_or_resume";
                changed = true;
            } else if (wall_delta - mono_delta as i128).abs() > 100_000_000 {
                self.segment += 1;
                reason = "wall_clock_discontinuity";
                changed = true;
            }
        } else {
            reason = "session_start";
            changed = true;
        }
        self.last = Some((monotonic_ns, utc_ns));
        if changed || monotonic_ns.saturating_sub(self.anchor_ns) >= 60_000_000_000 {
            self.anchor_ns = monotonic_ns;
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
#[cfg(test)]
mod tests {
    use super::*;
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
}
