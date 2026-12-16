//! Bounded, untrusted v1 JSON loading for offline replay only. No OS collectors.
use crate::{
    MonitorConfig, Outcome, ProbeObservation, Provenance, SCHEMA_VERSION, SendState,
    validate_probe_timing,
};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{collections::BTreeMap, fmt, io::Read};
use thiserror::Error;

mod events;
pub use events::{EndCoverage, Gap, GapReason};
#[cfg(test)]
mod tests;

pub const MAX_RECORDING_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_OBSERVATIONS: usize = 4 * 86_400;
pub const MAX_EVENTS: usize = 65_536;
pub const MAX_EVENT_BYTES: usize = 65_536;
pub const MAX_PATH_GROUPS: usize = 4096;
// Long collection pauses may extend completion beyond the configured session.
const MAX_ELAPSED_NS: u64 = 7 * 86_400 * 1_000_000_000;

#[derive(Debug, Error)]
pub enum RecordingError {
    #[error("recording read failed")]
    Read,
    #[error("recording input allocation failed")]
    InputAllocation,
    #[error("recording exceeds the 64 MiB input limit")]
    TooLarge,
    // Do not reflect a Serde diagnostic containing an attacker's field/value.
    #[error("malformed recording JSON at line {line}, column {column}")]
    Json { line: usize, column: usize },
    #[error("invalid recording: {0}")]
    Invalid(&'static str),
}
type Result<T> = std::result::Result<T, RecordingError>;
fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(RecordingError::Invalid(reason))
    }
}

#[derive(Debug, Clone, Copy, Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecordedState {
    Running,
    Completed,
    Interrupted,
}

#[derive(Debug, Clone, Copy)]
pub struct RecordingConfig {
    pub target_count: usize,
    pub interval_ms: u64,
    pub timeout_ms: u32,
    pub duration_seconds: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema_version: u32,
    session_id: String,
    provenance: Provenance,
    collector_version: String,
    platform: String,
    config: Option<MonitorConfig>,
    target_count: Option<usize>,
    interval_ms: Option<u64>,
    timeout_ms: Option<u32>,
    duration_seconds: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRecording<'input> {
    redacted: bool,
    state: RecordedState,
    header: Header,
    #[serde(deserialize_with = "observations")]
    observations: Vec<ProbeObservation>,
    #[serde(borrow, deserialize_with = "events")]
    events: Vec<events::Event<'input>>,
}

/// Construction is private so consumers cannot bypass cross-record validation.
pub struct Recording {
    redacted: bool,
    state: RecordedState,
    provenance: Provenance,
    observations: Vec<ProbeObservation>,
    event_count: usize,
    config: RecordingConfig,
    end: Option<EndCoverage>,
    gaps: Vec<Gap>,
    clock_evidence: ClockEvidence,
    route_evidence: RouteEvidence,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct ClockEvidence {
    pub observed_segments: Vec<ClockSegmentEvidence>,
    pub anchors_without_observations: usize,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct ClockSegmentEvidence {
    pub segment_id: u64,
    pub anchor_count: usize,
    pub first_anchor_ns: Option<u64>,
    pub last_anchor_ns: Option<u64>,
    pub max_anchor_uncertainty_ns: Option<u64>,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct RouteEvidence {
    pub observed_epochs: Vec<RouteEpochEvidence>,
    pub reports_without_observations: usize,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct RouteEpochEvidence {
    pub target_id: String,
    pub route_epoch: u64,
    pub availability: RouteAvailability,
    pub first_report_ns: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteAvailability {
    #[default]
    Unknown,
    Available,
    Unavailable,
    Conflicting,
}

impl RouteEpochEvidence {
    fn record_report(&mut self, elapsed_ns: u64, available: Option<bool>) {
        self.first_report_ns.get_or_insert(elapsed_ns);
        self.availability = match (self.availability, available) {
            (RouteAvailability::Unknown, Some(true)) => RouteAvailability::Available,
            (RouteAvailability::Unknown, Some(false)) => RouteAvailability::Unavailable,
            (RouteAvailability::Available, Some(false))
            | (RouteAvailability::Unavailable, Some(true)) => RouteAvailability::Conflicting,
            (status, _) => status,
        };
    }
}

impl Recording {
    pub fn from_reader(reader: impl Read) -> Result<Self> {
        Self::read_bounded(reader, MAX_RECORDING_BYTES)
    }
    fn read_bounded(reader: impl Read, limit: usize) -> Result<Self> {
        let bytes = read_input(reader, limit)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_RECORDING_BYTES {
            return Err(RecordingError::TooLarge);
        }
        preflight(bytes)?;
        let wire: WireRecording<'_> =
            serde_json::from_slice(bytes).map_err(|error| RecordingError::Json {
                line: error.line(),
                column: error.column(),
            })?;
        let header = &wire.header;
        require(
            header.schema_version == SCHEMA_VERSION,
            "unsupported telemetry schema",
        )?;
        require(
            token(&header.session_id, 96)
                && text(&header.platform, 128)
                && text(&header.collector_version, 128),
            "invalid header text",
        )?;
        let config = if wire.redacted {
            require(
                header.config.is_none(),
                "redacted header contains configuration identities",
            )?;
            RecordingConfig {
                target_count: header
                    .target_count
                    .ok_or(RecordingError::Invalid("missing target count"))?,
                interval_ms: header
                    .interval_ms
                    .ok_or(RecordingError::Invalid("missing interval"))?,
                timeout_ms: header
                    .timeout_ms
                    .ok_or(RecordingError::Invalid("missing timeout"))?,
                duration_seconds: header
                    .duration_seconds
                    .ok_or(RecordingError::Invalid("missing duration"))?,
            }
        } else {
            require(
                header.target_count.is_none()
                    && header.interval_ms.is_none()
                    && header.timeout_ms.is_none()
                    && header.duration_seconds.is_none(),
                "mixed header representations",
            )?;
            let config = header
                .config
                .as_ref()
                .ok_or(RecordingError::Invalid("missing sensitive configuration"))?;
            config
                .validate()
                .map_err(|_| RecordingError::Invalid("invalid probe configuration"))?;
            RecordingConfig {
                target_count: config.targets.len(),
                interval_ms: config.interval_ms,
                timeout_ms: config.timeout_ms,
                duration_seconds: config.duration_seconds,
            }
        };
        require(
            (1..=4).contains(&config.target_count),
            "invalid target count",
        )?;
        validate_probe_timing(
            config.interval_ms,
            config.timeout_ms,
            config.duration_seconds,
        )
        .map_err(|_| RecordingError::Invalid("invalid probe timing"))?;
        let mut recording = Self {
            redacted: wire.redacted,
            state: wire.state,
            provenance: wire.header.provenance,
            observations: wire.observations,
            event_count: wire.events.len(),
            config,
            end: None,
            gaps: Vec::new(),
            clock_evidence: ClockEvidence::default(),
            route_evidence: RouteEvidence::default(),
        };
        recording.validate(wire.events)?;
        Ok(recording)
    }
    pub fn observations(&self) -> &[ProbeObservation] {
        &self.observations
    }
    pub fn config(&self) -> RecordingConfig {
        self.config
    }
    pub fn reported_provenance(&self) -> &Provenance {
        &self.provenance
    }
    pub fn reported_state(&self) -> RecordedState {
        self.state
    }
    pub fn redacted(&self) -> bool {
        self.redacted
    }
    pub fn end(&self) -> Option<&EndCoverage> {
        self.end.as_ref()
    }
    pub fn gaps(&self) -> &[Gap] {
        &self.gaps
    }
    pub fn event_count(&self) -> usize {
        self.event_count
    }
    pub fn clock_evidence(&self) -> &ClockEvidence {
        &self.clock_evidence
    }
    pub fn route_evidence(&self) -> &RouteEvidence {
        &self.route_evidence
    }

    fn validate(&mut self, events: Vec<events::Event<'_>>) -> Result<()> {
        let interval = self.config.interval_ms * 1_000_000;
        let duration = self.config.duration_seconds * 1_000_000_000;
        for observation in &self.observations {
            observation
                .validate()
                .map_err(|_| RecordingError::Invalid("invalid observation"))?;
            require(
                target(&observation.target_id, self.config.target_count),
                "observation references unknown target",
            )?;
            require(
                observation.sequence < duration.div_ceil(interval)
                    && observation.scheduled_due_ns == observation.sequence * interval,
                "observation is outside its schedule",
            )?;
            require(
                observation.completed_ns >= observation.scheduled_due_ns
                    && observation.completed_ns <= MAX_ELAPSED_NS
                    && observation
                        .dispatched_ns
                        .is_none_or(|ns| ns >= observation.scheduled_due_ns),
                "invalid observation timing",
            )?;
            require(
                observation.api_rtt_ms.is_none_or(|value| value <= 60_000.0),
                "RTT exceeds replay numeric limit",
            )?;
            if matches!(
                observation.outcome,
                Outcome::Reply | Outcome::Timeout | Outcome::Unreachable
            ) {
                require(
                    observation.send_state == SendState::ApiSubmitted
                        && observation.dispatched_ns.is_some(),
                    "network outcome lacks API submission",
                )?;
            }
            require(
                match observation.send_state {
                    SendState::NotAttempted => observation.dispatched_ns.is_none(),
                    SendState::ApiSubmitted => observation.dispatched_ns.is_some(),
                    SendState::SubmissionFailed => {
                        observation.outcome == Outcome::LocalError
                            && observation.dispatched_ns.is_some()
                    }
                },
                "send state contradicts dispatch",
            )?;
            if matches!(
                observation.outcome,
                Outcome::Skipped | Outcome::TargetUnavailable
            ) {
                require(
                    observation.send_state == SendState::NotAttempted,
                    "unsent outcome claims submission",
                )?;
            }
            require(
                !self.redacted || observation.reason.is_none(),
                "redacted observation contains free text",
            )?;
        }
        // Ordering is normalized, never dependent on file arrival order.
        self.observations
            .sort_by(|a, b| (&a.target_id, a.sequence).cmp(&(&b.target_id, b.sequence)));
        for pair in self.observations.windows(2) {
            if pair[0].target_id == pair[1].target_id {
                require(
                    pair[0].sequence < pair[1].sequence,
                    "duplicate target sequence",
                )?;
                require(
                    pair[0].segment_id <= pair[1].segment_id
                        && pair[0].route_epoch <= pair[1].route_epoch,
                    "clock or route ordering regressed",
                )?;
            }
        }
        let mut clock_segments = BTreeMap::new();
        let mut route_epochs = BTreeMap::new();
        let groups = self.observations.chunk_by(|a, b| {
            a.target_id == b.target_id
                && a.segment_id == b.segment_id
                && a.route_epoch == b.route_epoch
        });
        for (index, group) in groups.enumerate() {
            require(index < MAX_PATH_GROUPS, "too many clock/route groups")?;
            let first = &group[0];
            let segment_id = first.segment_id;
            clock_segments
                .entry(segment_id)
                .or_insert_with(|| ClockSegmentEvidence {
                    segment_id,
                    ..Default::default()
                });
            route_epochs
                .entry((first.target_id.clone(), first.route_epoch))
                .or_insert_with(|| RouteEpochEvidence {
                    target_id: first.target_id.clone(),
                    route_epoch: first.route_epoch,
                    ..Default::default()
                });
        }
        let mut last_event = 0;
        // Keep the derived coverage and gaps without retaining the event payloads.
        for event in events {
            require(
                event.monotonic_ns >= last_event && event.monotonic_ns <= MAX_ELAPSED_NS,
                "event ordering or timestamp is invalid",
            )?;
            last_event = event.monotonic_ns;
            match event.validate(self.redacted, self.config.target_count)? {
                events::ValidatedEvent::SessionEnd(end) => {
                    require(self.end.is_none(), "duplicate session end")?;
                    self.end = Some(end);
                }
                events::ValidatedEvent::Gap(gap) => {
                    let last_due = gap
                        .first_sequence
                        .checked_add(gap.count)
                        .and_then(|end| end.checked_sub(1))
                        .and_then(|last| last.checked_mul(interval));
                    require(
                        gap.count > 0 && last_due.is_some_and(|due| due <= event.monotonic_ns),
                        "gap extends beyond event time",
                    )?;
                    self.gaps.push(gap);
                }
                events::ValidatedEvent::ClockAnchor {
                    segment_id,
                    uncertainty_ns,
                } => {
                    if let Some(evidence) = clock_segments.get_mut(&segment_id) {
                        evidence.anchor_count += 1;
                        evidence.first_anchor_ns.get_or_insert(event.monotonic_ns);
                        evidence.last_anchor_ns = Some(event.monotonic_ns);
                        evidence.max_anchor_uncertainty_ns =
                            evidence.max_anchor_uncertainty_ns.max(Some(uncertainty_ns));
                    } else {
                        self.clock_evidence.anchors_without_observations += 1;
                    }
                }
                events::ValidatedEvent::Route {
                    target_id,
                    epoch,
                    available,
                } => {
                    if let Some(evidence) = route_epochs.get_mut(&(target_id, epoch)) {
                        evidence.record_report(event.monotonic_ns, available);
                    } else {
                        self.route_evidence.reports_without_observations += 1;
                    }
                }
                events::ValidatedEvent::Other => {}
            }
        }
        self.clock_evidence.observed_segments = clock_segments.into_values().collect();
        self.route_evidence.observed_epochs = route_epochs.into_values().collect();
        self.gaps.sort_by(|a, b| {
            (&a.target_id, a.first_sequence).cmp(&(&b.target_id, b.first_sequence))
        });
        // Both slices are sorted by target. Advance past each target as it is reconciled.
        let mut observations = self.observations.as_slice();
        let mut gaps = self.gaps.as_slice();
        let mut total_gaps = 0u64;
        for index in 0..self.config.target_count {
            let id = format!("t{index}");
            let (items, remaining) =
                observations.split_at(observations.partition_point(|v| v.target_id == id));
            observations = remaining;
            let (target_gaps, remaining) =
                gaps.split_at(gaps.partition_point(|v| v.target_id == id));
            gaps = remaining;
            let mut previous_end = 0;
            let mut missing = 0;
            for gap in target_gaps {
                let end = gap
                    .first_sequence
                    .checked_add(gap.count)
                    .ok_or(RecordingError::Invalid("gap overflow"))?;
                require(
                    gap.count > 0
                        && gap.first_sequence >= previous_end
                        && end <= duration.div_ceil(interval),
                    "overlapping or out-of-window gaps",
                )?;
                let next = items.partition_point(|v| v.sequence < gap.first_sequence);
                require(
                    items.get(next).is_none_or(|v| v.sequence >= end),
                    "gap overlaps an observation",
                )?;
                missing += gap.count;
                previous_end = end;
            }
            total_gaps += missing;
            if let Some(end) = &self.end {
                let expected = end.stop_horizon_ns.div_ceil(interval);
                require(
                    items.last().is_none_or(|v| v.sequence < expected) && previous_end <= expected,
                    "records exceed stop horizon",
                )?;
                require(
                    items.len() as u64 + missing == expected,
                    "end coverage does not account for every due slot",
                )?;
            }
        }
        if let Some(end) = &self.end {
            end.validate_window(duration, interval, self.config.target_count)?;
            require(
                end.missing_due_slots == total_gaps,
                "inconsistent end coverage",
            )?;
            require(
                self.observations()
                    .iter()
                    .all(|v| v.completed_ns <= end.actual_end_ns)
                    && last_event <= end.actual_end_ns,
                "records extend beyond session end",
            )?;
            require(
                self.state != RecordedState::Completed || end.coverage_complete,
                "completed state contradicts missing coverage",
            )?;
            require(
                self.state != RecordedState::Running,
                "running state contains a terminal end record",
            )?;
        }
        Ok(())
    }
}

// Bound requested input-buffer growth as well as bytes consumed. read_to_end
// may speculatively grow a full Vec to discover EOF, even behind Read::take.
// Allocator overhead, typed records and analysis allocations remain separate.
fn read_input(mut reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    while bytes.len() < limit {
        let wanted = chunk.len().min(limit - bytes.len());
        let count = match reader.read(&mut chunk[..wanted]) {
            Ok(0) => return Ok(bytes),
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(RecordingError::Read),
        };
        let required = bytes.len() + count;
        if required > bytes.capacity() {
            let capacity = required
                .checked_next_power_of_two()
                .unwrap_or(limit)
                .min(limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| RecordingError::InputAllocation)?;
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    // Keep the overflow sentinel outside the full Vec; consume at most one
    // extra byte, retaining Interrupted retry and fixed-message I/O failures.
    let mut sentinel = [0u8; 1];
    loop {
        match reader.read(&mut sentinel) {
            Ok(0) => return Ok(bytes),
            Ok(_) => return Err(RecordingError::TooLarge),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(RecordingError::Read),
        }
    }
}
fn target(value: &str, count: usize) -> bool {
    matches!(value.as_bytes(), [b't', digit] if *digit >= b'0' && usize::from(*digit-b'0') < count)
}
fn text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}
fn token(value: &str, max: usize) -> bool {
    text(value, max)
        && value
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_'))
}
fn parse<T: DeserializeOwned>(raw: &RawValue) -> Result<T> {
    require(raw.get().len() <= MAX_EVENT_BYTES, "event exceeds 64 KiB")?;
    serde_json::from_str(raw.get()).map_err(|_| RecordingError::Invalid("invalid event payload"))
}
// RawValue deliberately defers parsing event payloads. Bound nesting first so
// neither that deferred path nor later JSON operations can bypass a depth cap.
fn preflight(bytes: &[u8]) -> Result<()> {
    let (mut string, mut escape, mut depth) = (false, false, 0u32);
    for byte in bytes {
        if string {
            if escape {
                escape = false;
            } else if *byte == b'\\' {
                escape = true;
            } else if *byte == b'"' {
                string = false;
            }
        } else {
            match byte {
                b'"' => string = true,
                b'[' | b'{' => {
                    depth += 1;
                    require(depth <= 32, "JSON nesting exceeds 32 levels")?;
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    Ok(())
}
pub(crate) fn targets<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<std::net::IpAddr>, D::Error> {
    bounded::<_, _, 4>(d)
}
fn bounded<'de, D, T, const MAX: usize>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Bounded<T, const MAX: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Bounded<T, MAX> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("bounded recording records")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut values = Vec::new();
            while let Some(value) = seq.next_element()? {
                if values.len() == MAX {
                    return Err(serde::de::Error::custom("record count exceeds limit"));
                }
                values.push(value);
            }
            Ok(values)
        }
    }
    deserializer.deserialize_seq(Bounded::<T, MAX>(std::marker::PhantomData))
}
fn observations<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<ProbeObservation>, D::Error> {
    bounded::<_, _, MAX_OBSERVATIONS>(d)
}
fn events<'de: 'input, 'input, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<events::Event<'input>>, D::Error> {
    bounded::<_, _, MAX_EVENTS>(d)
}
