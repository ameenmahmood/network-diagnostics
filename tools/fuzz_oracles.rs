//! Engine-neutral preparation: no coverage engine, filesystem or collectors.
use diagnostic_core::{replay::analyze, statistics::Summary};
use diagnostic_model::{
    Provenance,
    recording::{MAX_PATH_GROUPS, Recording},
};
use std::io::{self, Read};

pub const MAX_INPUT_BYTES: usize = 1024 * 1024;
pub const PRIVATE_CANARY: &str = "FUZZ_ORACLE_PRIVATE_CANARY";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Rejected,
    SkippedByCampaignLimit,
}

struct Fragmented<'a> {
    bytes: &'a [u8],
    interrupt: bool,
}
impl Read for Fragmented<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.interrupt {
            self.interrupt = false;
            return Err(io::ErrorKind::Interrupted.into());
        }
        let size = out.len().min(17).min(self.bytes.len());
        out[..size].copy_from_slice(&self.bytes[..size]);
        self.bytes = &self.bytes[size..];
        Ok(size)
    }
}
fn error_contract(error: &diagnostic_model::recording::RecordingError) {
    let text = error.to_string();
    assert!(text.len() < 192, "unbounded parser diagnostic");
    assert!(
        !text.contains(PRIVATE_CANARY),
        "parser diagnostic exposed source canary"
    );
}
pub fn parse_input(data: &[u8]) -> Verdict {
    if data.len() > MAX_INPUT_BYTES {
        return Verdict::SkippedByCampaignLimit;
    }
    let first = Recording::from_reader(data);
    let second = if data.len() <= 64 * 1024 {
        Recording::from_reader(Fragmented {
            bytes: data,
            interrupt: true,
        })
    } else {
        Recording::from_reader(data)
    };
    match (first, second) {
        (Ok(first), Ok(second)) => {
            let a = first.config();
            let b = second.config();
            assert!(
                (
                    a.target_count,
                    a.interval_ms,
                    a.timeout_ms,
                    a.duration_seconds
                ) == (
                    b.target_count,
                    b.interval_ms,
                    b.timeout_ms,
                    b.duration_seconds
                ),
                "parser configuration is nondeterministic"
            );
            // Fixed assertion messages never dump imported observations/text.
            assert!(
                serde_json::to_vec(first.observations()).unwrap()
                    == serde_json::to_vec(second.observations()).unwrap(),
                "parser observations are nondeterministic"
            );
            assert!(
                first.event_count() == second.event_count(),
                "parser event count is nondeterministic"
            );
            Verdict::Accepted
        }
        (Err(a), Err(b)) => {
            error_contract(&a);
            error_contract(&b);
            assert!(
                a.to_string() == b.to_string(),
                "parser diagnostic is nondeterministic"
            );
            Verdict::Rejected
        }
        _ => panic!("parser acceptance depends on read fragmentation"),
    }
}
fn summary_contract(value: &Summary) {
    assert!(
        value.other
            == value.unreachable
                + value.local_errors
                + value.skipped
                + value.cancelled
                + value.unavailable,
        "summary outcome counts do not reconcile"
    );
    let metrics = [
        value.min_ms,
        value.mean_ms,
        value.median_ms,
        value.p95_ms,
        value.p99_ms,
        value.max_ms,
    ];
    assert!(
        metrics.iter().all(|v| v.is_some() == (value.replies > 0)),
        "missing RTT metrics are not explicit"
    );
    for metric in metrics.into_iter().flatten().chain(value.jitter_ms) {
        assert!(
            metric.is_finite() && (-1e-6..=60000.0 + 1e-6).contains(&metric),
            "summary metric exceeds numeric envelope"
        );
    }
    if let (Some(min), Some(mean), Some(median), Some(p95), Some(p99), Some(max)) = (
        value.min_ms,
        value.mean_ms,
        value.median_ms,
        value.p95_ms,
        value.p99_ms,
        value.max_ms,
    ) {
        let tolerance = 1e-9 * max.max(1.0);
        assert!(
            min <= median + tolerance
                && median <= p95 + tolerance
                && p95 <= p99 + tolerance
                && p99 <= max + tolerance
                && min <= mean + tolerance
                && mean <= max + tolerance,
            "summary order/envelope is inconsistent"
        );
    }
    assert!(
        value.jitter_ms.is_some() == (value.jitter_pairs > 0)
            && value.jitter_pairs <= value.replies.saturating_sub(1),
        "jitter pairing is inconsistent"
    );
    let network = value.replies + value.timeouts;
    match (network, value.timeout_rate) {
        (0, None) => {}
        (count, Some(rate)) if count > 0 => assert!(
            rate.is_finite()
                && (0.0..=1.0).contains(&rate)
                && (rate - value.timeouts as f64 / count as f64).abs() < 1e-12,
            "timeout denominator is inconsistent"
        ),
        _ => panic!("missing timeout denominator is not explicit"),
    }
}
pub fn replay_input(data: &[u8]) -> Verdict {
    if data.len() > MAX_INPUT_BYTES {
        return Verdict::SkippedByCampaignLimit;
    }
    let recording = match Recording::from_reader(data) {
        Ok(value) => value,
        Err(error) => {
            error_contract(&error);
            return Verdict::Rejected;
        }
    };
    let report = analyze(&recording);
    assert!(
        matches!(report.provenance, Provenance::Replay),
        "replay provenance is missing"
    );
    assert!(
        report.groups.len() <= MAX_PATH_GROUPS
            && report.observation_count == recording.observations().len()
            && report.recorded_event_count == recording.event_count()
            && report.target_count == recording.config().target_count,
        "replay cardinality is inconsistent"
    );
    let mut total = 0;
    for group in &report.groups {
        summary_contract(&group.raw);
        summary_contract(&group.quality_filtered);
        let raw = &group.raw;
        let filtered = &group.quality_filtered;
        total += raw.replies + raw.timeouts + raw.other;
        assert!(
            filtered.replies <= raw.replies
                && filtered.timeouts <= raw.timeouts
                && filtered.other <= raw.other,
            "filtering increased outcome counts"
        );
    }
    assert!(
        total == recording.observations().len() as u64,
        "replay groups lost observations"
    );
    let output = serde_json::to_vec(&report).unwrap();
    assert!(
        output.len() <= 8 * 1024 * 1024,
        "campaign report budget exceeded"
    );
    assert!(
        !String::from_utf8_lossy(&output).contains(PRIVATE_CANARY),
        "replay exposed source canary"
    );
    assert!(
        output == serde_json::to_vec(&analyze(&recording)).unwrap(),
        "replay is nondeterministic"
    );
    Verdict::Accepted
}
