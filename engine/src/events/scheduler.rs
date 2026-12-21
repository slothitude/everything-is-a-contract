//! Deterministic event scheduling (us1-spec §7: "Scheduling").
//!
//! The queue has no clock and neither does this module: the CALLER
//! supplies `now` (epoch seconds), keeping the whole runtime
//! deterministic — the same schedule and the same `now` always yield the
//! same due set. Due order is `(deliver_at_epoch asc, event.seq asc)`.
//!
//! Scheduling keys do NOT participate in the queue's idempotency: the
//! same event may be scheduled twice at this layer (the [`Scheduler`]
//! holds no seen-key set); idempotency is enforced by the
//! [`crate::events::EventQueue`] when the event is actually pushed.

use crate::events::event::Event;
use serde::Serialize;
use std::collections::BTreeMap;

/// One event waiting for its delivery time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScheduledEvent {
    /// The event to deliver.
    pub event: Event,
    /// Epoch seconds at which the event becomes due.
    pub deliver_at_epoch: u64,
}

/// The deterministic time-ordered schedule.
#[derive(Debug, Default)]
pub struct Scheduler {
    pending: BTreeMap<(u64, u64), ScheduledEvent>,
}

impl Scheduler {
    /// An empty schedule.
    pub fn new() -> Self {
        Self::default()
    }

    /// Schedules an event for delivery at an absolute epoch time. The
    /// event keeps its queue-assigned sequence; delivery order ties break
    /// on it.
    pub fn schedule_at(&mut self, event: Event, deliver_at_epoch: u64) {
        let key = (deliver_at_epoch, event.seq);
        self.pending.insert(key, ScheduledEvent { event, deliver_at_epoch });
    }

    /// Schedules an event `delay_secs` after the caller-supplied `now`.
    pub fn schedule_in(&mut self, event: Event, now_epoch: u64, delay_secs: u64) {
        self.schedule_at(event, now_epoch.saturating_add(delay_secs));
    }

    /// Removes and returns every event due at `now_epoch`, in
    /// (deliver_at_epoch, seq) order. The caller pushes returned events
    /// into an [`crate::events::EventQueue`].
    pub fn tick(&mut self, now_epoch: u64) -> Vec<Event> {
        let due_keys: Vec<(u64, u64)> = self
            .pending
            .range(..=(now_epoch, u64::MAX))
            .map(|(key, _)| *key)
            .collect();
        due_keys
            .into_iter()
            .map(|key| self.pending.remove(&key).expect("ranged key exists").event)
            .collect()
    }

    /// Number of scheduled events waiting (due or not).
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether the schedule is empty.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// How many events are scheduled but NOT yet due at `now_epoch`.
    pub fn pending_before(&self, now_epoch: u64) -> usize {
        self.pending.keys().filter(|(at, _)| *at > now_epoch).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::event::Priority;
    use serde_json::json;

    fn event(key: &str, seq: u64) -> Event {
        let mut event = Event::new("timer.tick", 1, key, json!({ "key": key }), Priority::Normal);
        event.seq = seq;
        event
    }

    #[test]
    fn tick_returns_only_due_events_in_key_order() {
        let mut scheduler = Scheduler::new();
        scheduler.schedule_at(event("late", 3), 2_000);
        scheduler.schedule_at(event("early", 1), 1_000);
        scheduler.schedule_at(event("middle", 2), 1_500);
        scheduler.schedule_at(event("future", 4), 9_000);

        let due = scheduler.tick(1_600);
        let keys: Vec<String> = due.into_iter().map(|e| e.key).collect();
        assert_eq!(keys, vec!["early", "middle"]);
        assert_eq!(scheduler.len(), 2);
        assert_eq!(scheduler.pending_before(9_000), 0);
        assert_eq!(scheduler.pending_before(1_600), 2);
    }

    #[test]
    fn same_time_ties_break_on_sequence() {
        let mut scheduler = Scheduler::new();
        scheduler.schedule_at(event("second", 2), 1_000);
        scheduler.schedule_at(event("first", 1), 1_000);
        let due = scheduler.tick(1_000);
        let keys: Vec<String> = due.into_iter().map(|e| e.key).collect();
        assert_eq!(keys, vec!["first", "second"]);
    }

    #[test]
    fn schedule_in_is_schedule_at_now_plus_delay() {
        let mut scheduler = Scheduler::new();
        scheduler.schedule_in(event("d1", 1), 5_000, 300);
        scheduler.schedule_in(event("d2", 2), 5_000, 0);
        assert_eq!(scheduler.tick(5_299).len(), 1); // only d2 (now+0)
        assert_eq!(scheduler.tick(5_300).len(), 1); // d1 due at 5300
        assert!(scheduler.is_empty());
    }

    #[test]
    fn tick_on_empty_schedule_is_empty() {
        let mut scheduler = Scheduler::new();
        assert!(scheduler.tick(1_000).is_empty());
    }
}
