//! Typed, versioned events (us1-spec §7: "Events should be typed and
//! versioned").
//!
//! An [`Event`] is the unit of the event-driven runtime: it enters the
//! runtime, the runtime identifies affected contracts, and only relevant
//! contracts are evaluated. Events carry an idempotency [`Event::key`] so
//! replays of the same logical event collapse, a [`Priority`] for queue
//! ordering, and a monotonically assigned [`Event::seq`] for deterministic
//! tie-breaking and audit.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Delivery urgency. Higher priority dequeues first; within one priority,
/// sequence order (FIFO) holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Priority {
    Low,
    Normal,
    High,
    Critical,
}

/// One typed, versioned, idempotency-keyed runtime event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Dotted event type, e.g. `message.received` (the spec's example).
    pub event_type: String,
    /// Schema version of this event type's payload contract.
    pub schema_version: u32,
    /// Idempotency key: the queue rejects a second event with the same key.
    pub key: String,
    /// The typed payload (schema follows `event_type` + `schema_version`).
    pub payload: Value,
    /// Delivery urgency.
    pub priority: Priority,
    /// Monotonic sequence assigned by the queue at insertion time.
    pub seq: u64,
}

impl Event {
    /// Builds a new event without a sequence (the queue assigns it).
    pub fn new(
        event_type: impl Into<String>,
        schema_version: u32,
        key: impl Into<String>,
        payload: Value,
        priority: Priority,
    ) -> Self {
        Event {
            event_type: event_type.into(),
            schema_version,
            key: key.into(),
            payload,
            priority,
            seq: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_carry_type_version_key_payload_priority() {
        let event = Event::new(
            "message.received",
            1,
            "msg-1",
            serde_json::json!({ "from": "user" }),
            Priority::Normal,
        );
        assert_eq!(event.event_type, "message.received");
        assert_eq!(event.schema_version, 1);
        assert_eq!(event.key, "msg-1");
        assert_eq!(event.seq, 0); // assigned by the queue
        let json = serde_json::to_value(&event).expect("serialises");
        assert_eq!(json["priority"], "NORMAL");
    }
}
