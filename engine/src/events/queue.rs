//! The event queue (us1-spec §7): priority ordering, FIFO within
//! priority, idempotency, bounded retries with dead-letter handling, and
//! checkpoints.
//!
//! Determinism contract: dequeue order is a pure function of insertion
//! order + priorities — `(priority desc, seq asc)`. No clock, no
//! randomness. Idempotency: a repeated [`Event::key`] is rejected, so a
//! replayed delivery can never enqueue twice (the spec's idempotency
//! requirement). Retries: a failed delivery re-queues its event, tracking
//! attempts; after [`EventQueue::MAX_ATTEMPTS`] the event is dead-lettered
//! (the spec's dead-letter handling) rather than retried forever.

use crate::events::event::Event;
use serde::Serialize;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// Maximum delivery attempts before an event is dead-lettered.
pub const MAX_ATTEMPTS: u32 = 3;

/// Queue insertion/retry errors.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum QueueError {
    /// The idempotency key was already seen (spec: idempotency).
    #[error("duplicate event key: {key}")]
    DuplicateKey { key: String },
    /// A failure was recorded for a key that is not queued.
    #[error("no queued event with key: {key}")]
    UnknownKey { key: String },
}

/// An event that exhausted its retries.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeadLetter {
    /// The event that failed too many times.
    pub event: Event,
    /// Delivery attempts made.
    pub attempts: u32,
    /// The last recorded failure reason.
    pub last_error: String,
}

/// Internal heap entry: orders by `(priority desc, seq asc)`.
#[derive(Debug, PartialEq)]
struct Scheduled {
    event: Event,
}

impl Eq for Scheduled {}

impl Ord for Scheduled {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Max-heap: highest priority pops first; within a priority, the
        // LOWEST sequence (earliest insert) pops first — FIFO.
        self.event
            .priority
            .cmp(&other.event.priority)
            .then_with(|| other.event.seq.cmp(&self.event.seq))
    }
}

impl PartialOrd for Scheduled {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The deterministic event queue.
#[derive(Debug, Default)]
pub struct EventQueue {
    heap: BinaryHeap<Scheduled>,
    seen_keys: HashSet<String>,
    attempts: HashMap<String, u32>,
    dead_letters: Vec<DeadLetter>,
    next_seq: u64,
}

impl EventQueue {
    /// An empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues an event, assigning its monotonic sequence. Rejects a
    /// repeated idempotency key (spec: idempotency) without consuming a
    /// sequence number.
    pub fn push(&mut self, event: Event) -> Result<(), QueueError> {
        if !self.seen_keys.insert(event.key.clone()) {
            return Err(QueueError::DuplicateKey { key: event.key });
        }
        let mut event = event;
        event.seq = self.next_seq;
        self.next_seq += 1;
        self.attempts.insert(event.key.clone(), 0);
        self.heap.push(Scheduled { event });
        Ok(())
    }

    /// Dequeues the next event: highest priority first, FIFO within a
    /// priority. The key stays seen (idempotency survives delivery) but
    /// the event leaves the queue; use [`EventQueue::fail`] to re-queue a
    /// failed delivery.
    pub fn pop(&mut self) -> Option<Event> {
        let scheduled = self.heap.pop()?;
        Some(scheduled.event)
    }

    /// Re-queues a POPPED event for retry (the dispatcher's Err path).
    /// Only an event the queue still tracks can re-enter — `push` remains
    /// the idempotency-guarded entry point for NEW events, so a re-queue
    /// can never smuggle a fresh key past dedup. The event keeps its
    /// original seq and priority: no queue-jumping on retry.
    pub fn requeue(&mut self, event: Event) -> Result<(), QueueError> {
        if !self.attempts.contains_key(&event.key) {
            return Err(QueueError::UnknownKey { key: event.key });
        }
        self.heap.push(Scheduled { event });
        Ok(())
    }

    /// Records a failed delivery of a TRACKED event: counts the attempt.
    /// On the retry path the caller first returns the popped event with
    /// [`EventQueue::requeue`] (same seq and priority — no queue-jumping);
    /// after [`MAX_ATTEMPTS`] failures the event is dead-lettered and
    /// stops being tracked. Calling `fail` at `MAX_ATTEMPTS` for an event
    /// that was never re-queued is a caller error and yields
    /// [`QueueError::UnknownKey`] — never a panic.
    pub fn fail(&mut self, key: &str, error: impl Into<String>) -> Result<(), QueueError> {
        if !self.attempts.contains_key(key) {
            return Err(QueueError::UnknownKey { key: key.to_string() });
        }
        let attempts = self.attempts.get(key).copied().unwrap_or(0) + 1;
        self.attempts.insert(key.to_string(), attempts);
        if attempts >= MAX_ATTEMPTS {
            // Dead-letter: rebuild the heap without the key (deterministic
            // removal), stop tracking, and record the failure.
            let mut kept = Vec::new();
            let mut dead = None;
            while let Some(entry) = self.heap.pop() {
                if entry.event.key == key {
                    dead = Some(entry);
                } else {
                    kept.push(entry);
                }
            }
            for entry in kept {
                self.heap.push(entry);
            }
            let Scheduled { event } = match dead {
                Some(entry) => entry,
                None => {
                    // The event was popped and never re-queued: the queue
                    // no longer holds it, so it cannot be dead-lettered
                    // here. Stop tracking and tell the caller.
                    self.attempts.remove(key);
                    return Err(QueueError::UnknownKey { key: key.to_string() });
                }
            };
            self.attempts.remove(key);
            self.dead_letters.push(DeadLetter {
                event,
                attempts,
                last_error: error.into(),
            });
            return Ok(());
        }
        Ok(())
    }

    /// A checkpoint: every queued event in dequeue order (spec:
    /// checkpoints). The queue is left empty; keys remain seen so a
    /// replayed checkpoint content cannot re-enqueue silently.
    pub fn checkpoint(&mut self) -> Vec<Event> {
        let mut events: Vec<Scheduled> = std::mem::take(&mut self.heap).into_vec();
        events.sort_by(|a, b| b.cmp(a));
        events.into_iter().map(|scheduled| scheduled.event).collect()
    }

    /// Number of events waiting.
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    /// Whether anything is waiting.
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    /// The dead-letter list (spec: dead-letter handling), oldest first.
    pub fn dead_letters(&self) -> &[DeadLetter] {
        &self.dead_letters
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::event::Priority;
    use serde_json::json;

    fn event(key: &str, priority: Priority) -> Event {
        Event::new("message.received", 1, key, json!({ "key": key }), priority)
    }

    #[test]
    fn higher_priority_dequeues_first_fifo_within_priority() {
        let mut queue = EventQueue::new();
        queue.push(event("a", Priority::Normal)).unwrap();
        queue.push(event("b", Priority::Critical)).unwrap();
        queue.push(event("c", Priority::Normal)).unwrap();
        queue.push(event("d", Priority::Low)).unwrap();
        queue.push(event("e", Priority::Critical)).unwrap();
        let order: Vec<String> =
            std::iter::from_fn(|| queue.pop().map(|e| e.key)).collect();
        assert_eq!(order, vec!["b", "e", "a", "c", "d"]);
    }

    #[test]
    fn duplicate_keys_are_rejected_without_consuming_a_sequence() {
        let mut queue = EventQueue::new();
        queue.push(event("dup", Priority::Normal)).unwrap();
        let error = queue.push(event("dup", Priority::Critical)).unwrap_err();
        assert_eq!(error, QueueError::DuplicateKey { key: "dup".to_string() });
        assert_eq!(queue.len(), 1);
        let first = queue.pop().unwrap();
        let replay = queue.push(event("dup", Priority::Normal)).unwrap_err();
        assert!(matches!(replay, QueueError::DuplicateKey { .. }));
        assert_eq!(first.seq, 0);
    }

    #[test]
    fn sequences_are_monotonic_across_priorities() {
        let mut queue = EventQueue::new();
        queue.push(event("x", Priority::High)).unwrap();
        queue.push(event("y", Priority::Low)).unwrap();
        let x = queue.pop().unwrap();
        let y = queue.pop().unwrap();
        assert_eq!(x.seq + 1, y.seq);
    }

    #[test]
    fn failures_retry_then_dead_letter_after_max_attempts() {
        let mut queue = EventQueue::new();
        queue.push(event("flaky", Priority::Normal)).unwrap();
        queue.fail("flaky", "timeout 1").unwrap();
        queue.fail("flaky", "timeout 2").unwrap();
        assert!(queue.dead_letters().is_empty()); // still within retries
        assert_eq!(queue.len(), 1); // re-queued in place
        queue.fail("flaky", "timeout 3").unwrap();
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.dead_letters().len(), 1);
        let dead = &queue.dead_letters()[0];
        assert_eq!(dead.attempts, MAX_ATTEMPTS);
        assert_eq!(dead.last_error, "timeout 3");
        assert_eq!(dead.event.key, "flaky");
    }

    #[test]
    fn failure_of_an_unknown_key_is_an_error() {
        let mut queue = EventQueue::new();
        assert_eq!(
            queue.fail("ghost", "nothing queued").unwrap_err(),
            QueueError::UnknownKey { key: "ghost".to_string() }
        );
    }

    #[test]
    fn popped_events_retry_via_requeue_and_dead_letter_after_max_attempts() {
        let mut queue = EventQueue::new();
        queue.push(event("r", Priority::Normal)).unwrap();
        let delivered = queue.pop().unwrap();
        // The dispatcher's retry path: requeue, then record the failure.
        queue.requeue(delivered.clone()).unwrap();
        queue.fail("r", "boom 1").unwrap();
        assert_eq!(queue.len(), 1);
        // Requeue of an untracked key is refused — idempotency preserved.
        assert_eq!(
            queue.requeue(event("ghost", Priority::Normal)).unwrap_err(),
            QueueError::UnknownKey { key: "ghost".to_string() }
        );
        let again = queue.pop().unwrap();
        assert_eq!(again.seq, delivered.seq); // no queue-jumping
        queue.requeue(again).unwrap();
        queue.fail("r", "boom 2").unwrap();
        let third = queue.pop().unwrap();
        queue.requeue(third).unwrap();
        queue.fail("r", "boom 3").unwrap();
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.dead_letters().len(), 1);
        assert_eq!(queue.dead_letters()[0].attempts, MAX_ATTEMPTS);
        assert_eq!(queue.dead_letters()[0].last_error, "boom 3");
    }

    #[test]
    fn checkpoint_drains_in_dequeue_order_and_keys_stay_seen() {
        let mut queue = EventQueue::new();
        queue.push(event("a", Priority::Normal)).unwrap();
        queue.push(event("b", Priority::Critical)).unwrap();
        let checkpoint = queue.checkpoint();
        assert_eq!(
            checkpoint.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
            vec!["b", "a"]
        );
        assert!(queue.is_empty());
        // Idempotency survives the checkpoint: a replay cannot re-enqueue.
        assert!(queue.push(event("b", Priority::Critical)).is_err());
    }
}
