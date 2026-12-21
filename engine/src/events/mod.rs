//! The event-driven runtime (us1-spec §7): typed, versioned events and a
//! deterministic queue with priorities, idempotency, bounded retries,
//! dead-letter handling and checkpoints.
//!
//! Runtime shape (spec): an event enters the runtime, the runtime
//! identifies the affected contracts, and only relevant contracts are
//! evaluated. Scheduling, dispatcher wiring and contract-impact routing
//! arrive in the next slice ([`crate::events`] grows `scheduler.rs` and
//! `dispatcher.rs` per the §14 module layout); this slice is the queue's
//! deterministic core.

pub mod event;
pub mod queue;

pub use event::{Event, Priority};
pub use queue::{DeadLetter, EventQueue, QueueError, MAX_ATTEMPTS};
