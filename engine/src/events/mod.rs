//! The event-driven runtime (us1-spec §7): typed, versioned events and a
//! deterministic queue with priorities, idempotency, bounded retries,
//! dead-letter handling and checkpoints.
//!
//! Runtime shape (spec): an event enters the runtime, the dispatcher
//! identifies the affected contracts (the routing table), and only those
//! contracts are evaluated; resulting events are published back onto the
//! queue. Scheduler and contract-impact routing from the contracts' own
//! input declarations arrive in later slices (`scheduler.rs`,
//! `dispatcher` grows the auto-routing) per the §14 module layout.

pub mod dispatcher;
pub mod event;
pub mod impact;
pub mod queue;

pub use dispatcher::{Dispatcher, ProcessReport};
pub use event::{Event, Priority};
pub use impact::{event_facts, ImpactBridge, ImpactOutcome};
pub use queue::{DeadLetter, EventQueue, QueueError, MAX_ATTEMPTS};
