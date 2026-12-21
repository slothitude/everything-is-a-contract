//! The event dispatcher (us1-spec §7): "An event enters the runtime. The
//! runtime identifies affected contracts. Only relevant contracts are
//! evaluated." — plus the publish step: "9. Publish resulting events".
//!
//! §7 line-to-code mapping:
//! - *An event enters the runtime* — [`Dispatcher::process_next`] pops one
//!   event from the [`EventQueue`].
//! - *The runtime identifies affected contracts* — the explicit routing
//!   table (`routes`: event type → contract ids) is resolved by
//!   [`Dispatcher::affected_contracts`].
//! - *Only relevant contracts are evaluated* — the handler receives
//!   exactly the affected contract ids; an unrouted event is evaluated
//!   with an empty list and the report records that choice honestly.
//! - *Publish resulting events* — events the handler returns are pushed
//!   back onto the queue; duplicate-key rejections are idempotent replays
//!   (the key was already seen by the queue), counted in
//!   [`ProcessReport::suppressed_replays`], never failures.
//! - Retries and dead-lettering are inherited from the queue (P4.1): on a
//!   handler error the dispatcher only calls [`EventQueue::fail`] — the
//!   queue re-queues or dead-letters, the dispatcher adds nothing there.
//!
//! Routing is explicit in this slice ([`Dispatcher::register`]);
//! auto-routing from contract `inputs` declarations is a LATER slice.

use crate::events::event::Event;
use crate::events::queue::EventQueue;
use serde::Serialize;
use std::collections::BTreeMap;

/// Explicit routing table: event type → contract ids to evaluate, in
/// registration order. Auto-routing from contract `inputs` declarations
/// is a LATER slice.
#[derive(Debug, Clone, Default)]
pub struct Dispatcher {
    routes: BTreeMap<String, Vec<String>>,
}

impl Dispatcher {
    /// A dispatcher with no routes.
    pub fn new() -> Self {
        Self::default()
    }

    /// Routes `event_type` to `contract_id`, appending to the existing
    /// route list (insertion order preserved). Re-registering the same
    /// pair is a no-op.
    pub fn register(&mut self, event_type: &str, contract_id: &str) {
        let ids = self.routes.entry(event_type.to_string()).or_default();
        if !ids.iter().any(|id| id == contract_id) {
            ids.push(contract_id.to_string());
        }
    }

    /// The contracts affected by an event of `event_type` (§7: identify
    /// affected contracts): the registered ids in insertion order, or an
    /// empty slice when the type is unrouted.
    pub fn affected_contracts(&self, event_type: &str) -> &[String] {
        self.routes
            .get(event_type)
            .map(|ids| ids.as_slice())
            .unwrap_or(&[])
    }

    /// Dispatches the next queued event (§7): resolves the affected
    /// contracts, evaluates exactly those via `handler`, and publishes
    /// the resulting events (§7 step 9) back onto the queue.
    ///
    /// - `Ok(resulting)`: every returned event is pushed onto the queue.
    ///   A duplicate-key rejection is NOT a failure — the key was already
    ///   seen by the queue, so it is an idempotent replay, counted in
    ///   [`ProcessReport::suppressed_replays`]. `resulting_events` counts
    ///   what the handler returned.
    /// - `Err(reason)`: the popped event is returned via
    ///   [`EventQueue::requeue`] and the failure recorded via
    ///   [`EventQueue::fail`] — re-queued on the retry path, dead-lettered
    ///   after `MAX_ATTEMPTS` (P4.1); the dispatcher adds nothing to that
    ///   machinery. The report carries the reason.
    ///
    /// Returns `None` when the queue is empty.
    pub fn process_next<F>(
        &mut self,
        queue: &mut EventQueue,
        handler: &mut F,
    ) -> Option<ProcessReport>
    where
        F: FnMut(&Event, &[String]) -> Result<Vec<Event>, String>,
    {
        let event = queue.pop()?;
        let contract_ids = self.affected_contracts(&event.event_type).to_vec();
        match handler(&event, &contract_ids) {
            Ok(resulting) => {
                let resulting_events = resulting.len();
                let mut suppressed_replays = 0;
                for resulting_event in resulting {
                    // DuplicateKey is the queue's only push rejection: the
                    // key was already seen — an idempotent replay, not a
                    // failure.
                    if queue.push(resulting_event).is_err() {
                        suppressed_replays += 1;
                    }
                }
                Some(ProcessReport {
                    event_key: event.key.clone(),
                    event_type: event.event_type.clone(),
                    contract_ids,
                    resulting_events,
                    suppressed_replays,
                    failed: false,
                    error: None,
                })
            }
            Err(reason) => {
                // Return the popped event to the heap FIRST (the queue can
                // only dead-letter an event it holds), then record the
                // failure — on the retry path the event waits for
                // redelivery; at MAX_ATTEMPTS it dead-letters (P4.1).
                queue.requeue(event.clone()).ok();
                let _ = queue.fail(&event.key, reason.clone());
                Some(ProcessReport {
                    event_key: event.key.clone(),
                    event_type: event.event_type.clone(),
                    contract_ids,
                    resulting_events: 0,
                    suppressed_replays: 0,
                    failed: true,
                    error: Some(reason),
                })
            }
        }
    }

    /// Dispatches up to `max_events` events, returning one
    /// [`ProcessReport`] per dispatched event. Bounded processing is the
    /// spec's guard against self-publishing feedback loops running
    /// forever: the count caps the dispatches, and the loop stops early
    /// as soon as the queue is empty — which also covers the case where
    /// every remaining event has been dead-lettered (dead-lettering
    /// removes events from the queue).
    pub fn process_all<F>(
        &mut self,
        queue: &mut EventQueue,
        handler: &mut F,
        max_events: usize,
    ) -> Vec<ProcessReport>
    where
        F: FnMut(&Event, &[String]) -> Result<Vec<Event>, String>,
    {
        let mut reports = Vec::new();
        for _ in 0..max_events {
            if queue.is_empty() {
                break;
            }
            match self.process_next(queue, handler) {
                Some(report) => reports.push(report),
                None => break,
            }
        }
        reports
    }
}

/// The outcome of dispatching one event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcessReport {
    /// Idempotency key of the dispatched event.
    pub event_key: String,
    /// Event type of the dispatched event.
    pub event_type: String,
    /// The affected contract ids actually handed to the handler (a copy
    /// of the route resolution; empty when the type is unrouted).
    pub contract_ids: Vec<String>,
    /// Number of resulting events the handler returned for publication.
    pub resulting_events: usize,
    /// Resulting events suppressed as idempotent replays (their key was
    /// already seen by the queue) — never counted as failures.
    pub suppressed_replays: usize,
    /// Whether the handler rejected the delivery.
    pub failed: bool,
    /// The handler's failure reason, when [`ProcessReport::failed`].
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::event::Priority;
    use crate::events::queue::MAX_ATTEMPTS;
    use serde_json::json;

    fn event(key: &str, event_type: &str) -> Event {
        Event::new(event_type, 1, key, json!({ "key": key }), Priority::Normal)
    }

    #[test]
    fn routing_identifies_affected_contracts_exactly() {
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("message.received", "echo");
        dispatcher.register("message.received", "audit");
        dispatcher.register("timer.tick", "scheduler");

        assert_eq!(
            dispatcher.affected_contracts("message.received").to_vec(),
            vec!["echo", "audit"]
        );
        assert_eq!(
            dispatcher.affected_contracts("timer.tick").to_vec(),
            vec!["scheduler"]
        );
        // An unrouted type affects no contract.
        assert!(dispatcher.affected_contracts("unknown.type").is_empty());

        // Re-registering the same pair is a no-op; order is preserved.
        dispatcher.register("message.received", "echo");
        assert_eq!(
            dispatcher.affected_contracts("message.received").to_vec(),
            vec!["echo", "audit"]
        );
    }

    #[test]
    fn successful_dispatch_publishes_resulting_events() {
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("user.created", "welcome_email");
        let mut queue = EventQueue::new();
        queue.push(event("u-1", "user.created")).unwrap();

        let mut handler =
            |_event: &Event, contracts: &[String]| -> Result<Vec<Event>, String> {
                assert_eq!(contracts.to_vec(), vec!["welcome_email"]);
                Ok(vec![event("mail-1", "email.queued")])
            };
        let report = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("queue was seeded");

        assert_eq!(report.event_key, "u-1");
        assert_eq!(report.event_type, "user.created");
        assert_eq!(report.contract_ids, vec!["welcome_email"]);
        assert_eq!(report.resulting_events, 1);
        assert_eq!(report.suppressed_replays, 0);
        assert!(!report.failed);
        assert_eq!(report.error, None);

        // The resulting event entered the queue under its own distinct
        // key — published, not suppressed.
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.pop().unwrap().key, "mail-1");
        assert!(queue.is_empty());
    }

    #[test]
    fn idempotent_replay_is_suppressed_not_failed() {
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("message.received", "echo");
        let mut queue = EventQueue::new();
        queue.push(event("m-1", "message.received")).unwrap();
        queue.push(event("m-2", "message.received")).unwrap();

        // The handler publishes an event whose key ("m-2") the queue has
        // already seen: rejected as a duplicate — an idempotent replay,
        // never a delivery failure.
        let mut handler =
            |_event: &Event, _contracts: &[String]| -> Result<Vec<Event>, String> {
                Ok(vec![event("m-2", "message.received")])
            };
        let report = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("queue was seeded");

        assert_eq!(report.event_key, "m-1");
        assert_eq!(report.resulting_events, 1);
        assert_eq!(report.suppressed_replays, 1);
        assert!(!report.failed);
        assert_eq!(report.error, None);
        // The replay left the queue unchanged: "m-1" was consumed, "m-2"
        // still waits, nothing was added.
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.pop().unwrap().key, "m-2");
    }

    #[test]
    fn handler_errors_retry_then_dead_letter_after_max_attempts() {
        // The queue-side P4.1 gap (a popped event could not re-enter) is
        // fixed by `EventQueue::requeue`; the dispatcher's Err path calls
        // requeue-then-fail, so retries redeliver and the event
        // dead-letters after MAX_ATTEMPTS — the original design intent.
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("payment.settled", "ledger");
        let mut queue = EventQueue::new();
        queue.push(event("p-1", "payment.settled")).unwrap();

        let mut boom =
            |_event: &Event, _contracts: &[String]| -> Result<Vec<Event>, String> {
                Err("boom".to_string())
            };

        for attempt in 1..=MAX_ATTEMPTS {
            let report = dispatcher.process_next(&mut queue, &mut boom).unwrap();
            assert!(report.failed);
            assert_eq!(report.error.as_deref(), Some("boom"));
            assert_eq!(report.contract_ids, vec!["ledger"]);
            assert_eq!(report.resulting_events, 0);
            assert_eq!(report.suppressed_replays, 0);
            if attempt < MAX_ATTEMPTS {
                assert!(queue.dead_letters().is_empty());
                assert_eq!(
                    queue.len(),
                    1,
                    "a failed delivery must be re-queued for retry"
                );
            }
        }
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.dead_letters().len(), 1);
        assert_eq!(queue.dead_letters()[0].attempts, MAX_ATTEMPTS);
        assert_eq!(queue.dead_letters()[0].last_error, "boom");
    }

    #[test]
    fn process_all_respects_max_events_and_stops_on_drain() {
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("message.received", "echo");
        let mut queue = EventQueue::new();
        for i in 0..5 {
            queue
                .push(event(&format!("m-{i}"), "message.received"))
                .unwrap();
        }

        let mut handler =
            |_event: &Event, _contracts: &[String]| -> Result<Vec<Event>, String> {
                Ok(Vec::new())
            };

        // Bounded processing: at most max_events dispatches even though
        // five events wait.
        let reports = dispatcher.process_all(&mut queue, &mut handler, 3);
        assert_eq!(reports.len(), 3);
        assert_eq!(queue.len(), 2);
        assert_eq!(reports[2].event_key, "m-2");

        // Draining the rest: the pass stops early once the queue is
        // empty, and a further pass reports nothing.
        let rest = dispatcher.process_all(&mut queue, &mut handler, 10);
        let keys: Vec<String> = rest.iter().map(|r| r.event_key.clone()).collect();
        assert_eq!(keys, vec!["m-3", "m-4"]);
        assert!(queue.is_empty());
        assert!(dispatcher
            .process_all(&mut queue, &mut handler, 10)
            .is_empty());
    }

    #[test]
    fn unrouted_event_still_dispatches_with_empty_contract_list() {
        let mut dispatcher = Dispatcher::new();
        // No route for "timer.tick": the event still enters the runtime,
        // the handler sees zero contracts, and the report records the
        // runtime's choice to ignore it honestly.
        let mut queue = EventQueue::new();
        queue.push(event("t-1", "timer.tick")).unwrap();

        let mut seen_contract_lists: Vec<Vec<String>> = Vec::new();
        let mut handler =
            |_event: &Event, contracts: &[String]| -> Result<Vec<Event>, String> {
                seen_contract_lists.push(contracts.to_vec());
                Ok(Vec::new())
            };
        let report = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("queue was seeded");

        assert_eq!(report.event_key, "t-1");
        assert_eq!(report.event_type, "timer.tick");
        assert!(report.contract_ids.is_empty());
        assert_eq!(report.resulting_events, 0);
        assert_eq!(report.suppressed_replays, 0);
        assert!(!report.failed);
        assert_eq!(report.error, None);
        // The handler was evaluated with exactly the affected ids: none.
        assert_eq!(seen_contract_lists.len(), 1);
        assert!(seen_contract_lists[0].is_empty());
        assert!(queue.is_empty());
    }
}
