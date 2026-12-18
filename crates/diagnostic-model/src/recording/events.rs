use super::*;
use crate::{ClockAnchor, RouteInfo, StoragePolicy};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Event<'input> {
    pub monotonic_ns: u64,
    kind: Kind,
    #[serde(borrow)]
    data: &'input RawValue,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    ClockAnchor,
    Route,
    RouteChangeNotification,
    Capability,
    Anomaly,
    SkippedRange,
    SessionEnd,
    StoragePolicy,
    RedactedEvent,
}

impl ClockAnchor {
    /// Validate a stored anchor against the enclosing elapsed event timestamp.
    pub fn validate_recorded(&self, event_ns: u64) -> Result<()> {
        require(
            self.monotonic_ns == event_ns
                && event_ns <= MAX_ELAPSED_NS
                && self.utc_unix_ns <= i64::MAX as u64
                && self.uncertainty_ns <= MAX_ELAPSED_NS
                && text(&self.reason, 128),
            "invalid clock anchor",
        )
    }
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct EndCoverage {
    pub stop_reason: String,
    pub stop_horizon_ns: u64,
    pub actual_end_ns: u64,
    pub expected_slots_per_target: u64,
    pub missing_due_slots: u64,
    pub coverage_complete: bool,
}
impl EndCoverage {
    /// Validate the reported window and slot totals. Replay separately reconciles
    /// these totals against the observations and skipped ranges.
    pub fn validate_window(
        &self,
        duration_ns: u64,
        interval_ns: u64,
        targets: usize,
    ) -> Result<()> {
        require(
            self.stop_horizon_ns <= duration_ns
                && self.actual_end_ns >= self.stop_horizon_ns
                && self.actual_end_ns <= MAX_ELAPSED_NS,
            "invalid end window",
        )?;
        require(
            matches!(
                self.stop_reason.as_str(),
                "duration" | "user_stop" | "collector_error"
            ),
            "invalid session end",
        )?;
        require(
            self.stop_reason != "duration" || self.stop_horizon_ns == duration_ns,
            "duration stop has partial horizon",
        )?;
        require(
            interval_ns > 0
                && self.expected_slots_per_target == self.stop_horizon_ns.div_ceil(interval_ns)
                && self
                    .expected_slots_per_target
                    .checked_mul(targets as u64)
                    .is_some_and(|total| self.missing_due_slots <= total)
                && self.coverage_complete == (self.missing_due_slots == 0),
            "inconsistent end coverage",
        )
    }
}
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    pub target_id: String,
    pub first_sequence: u64,
    pub count: u64,
    pub reason: GapReason,
}

#[derive(Debug, Clone, Copy, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapReason {
    CollectorWakeGap,
    SessionEndCollectionGap,
    RouteLookupPending,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    target_id: String,
    epoch: u64,
    #[serde(default, deserialize_with = "present_route")]
    route: Option<Option<RouteInfo>>,
    #[serde(default, deserialize_with = "present_availability")]
    route_available: Option<bool>,
}

fn present_route<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Option<RouteInfo>>, D::Error> {
    Option::<RouteInfo>::deserialize(deserializer).map(Some)
}
fn present_availability<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<bool>, D::Error> {
    bool::deserialize(deserializer).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Notification {
    refresh: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    route_notifications: String,
    reason: Option<String>,
    fallback: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anomaly {
    target_id: String,
    sequence: u64,
    kind: String,
    confidence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Redacted {
    details_redacted: bool,
}

pub(super) enum ValidatedEvent {
    ClockAnchor {
        segment_id: u64,
        uncertainty_ns: u64,
    },
    Route {
        target_id: String,
        epoch: u64,
        available: Option<bool>,
    },
    Gap(Gap),
    SessionEnd(EndCoverage),
    Other,
}

impl Event<'_> {
    pub(super) fn validate(&self, redacted: bool, targets: usize) -> Result<ValidatedEvent> {
        // Parse into strict DTOs directly from raw JSON. Duplicate/unknown fields
        // remain detectable, including inside nested data; no Value intermediary.
        match self.kind {
            Kind::ClockAnchor => {
                let anchor: ClockAnchor = parse(self.data)?;
                anchor.validate_recorded(self.monotonic_ns)?;
                return Ok(ValidatedEvent::ClockAnchor {
                    segment_id: anchor.segment_id,
                    uncertainty_ns: anchor.uncertainty_ns,
                });
            }
            Kind::Route => {
                let route: Route = parse(self.data)?;
                require(
                    target(&route.target_id, targets) && route.epoch <= i64::MAX as u64,
                    "invalid route reference",
                )?;
                require(
                    if redacted {
                        route.route.as_ref().is_none_or(Option::is_none)
                    } else {
                        route.route_available.is_none()
                    },
                    "route redaction contradicts bundle",
                )?;
                let available = if redacted {
                    route.route_available
                } else {
                    route.route.map(|details| details.is_some())
                };
                return Ok(ValidatedEvent::Route {
                    target_id: route.target_id,
                    epoch: route.epoch,
                    available,
                });
            }
            Kind::RouteChangeNotification => {
                let notification: Notification = parse(self.data)?;
                require(
                    text(&notification.refresh, 128),
                    "invalid route notification",
                )?;
            }
            Kind::Capability => {
                let capability: Capability = parse(self.data)?;
                require(
                    capability.route_notifications == "unavailable"
                        && text(&capability.fallback, 256)
                        && capability.reason.as_ref().is_none_or(|v| text(v, 512)),
                    "invalid capability",
                )?;
                require(
                    !redacted || capability.reason.is_none(),
                    "redacted capability contains free text",
                )?;
            }
            Kind::Anomaly => {
                let anomaly: Anomaly = parse(self.data)?;
                require(
                    target(&anomaly.target_id, targets)
                        && anomaly.sequence < 86_400
                        && text(&anomaly.kind, 128)
                        && anomaly.confidence == "inconclusive",
                    "invalid recorded anomaly",
                )?;
            }
            Kind::SkippedRange => {
                let gap: Gap = parse(self.data)?;
                require(
                    target(&gap.target_id, targets)
                        && gap.first_sequence <= self.monotonic_ns / 1_000_000_000,
                    "invalid skipped range",
                )?;
                return Ok(ValidatedEvent::Gap(gap));
            }
            Kind::SessionEnd => {
                let end: EndCoverage = parse(self.data)?;
                require(
                    end.actual_end_ns == self.monotonic_ns,
                    "invalid session end",
                )?;
                return Ok(ValidatedEvent::SessionEnd(end));
            }
            Kind::StoragePolicy => {
                let policy: StoragePolicy = parse(self.data)?;
                policy
                    .validate()
                    .map_err(|_| RecordingError::Invalid("invalid recorded storage policy"))?;
            }
            Kind::RedactedEvent => {
                let data: Redacted = parse(self.data)?;
                require(
                    redacted && data.details_redacted,
                    "invalid redacted event marker",
                )?;
            }
        }
        Ok(ValidatedEvent::Other)
    }
}
