//! The event-driven runtime (us1-spec §7): typed, versioned events; a
//! deterministic queue with priorities, idempotency, bounded retries,
//! dead-letter handling and checkpoints; a dispatcher that routes events
//! to the contracts they affect; deterministic scheduling; and the
//! contract-impact bridge that evaluates affected contracts through the
//! kernel and records every outcome.
//!
//! Runtime shape (spec): an event enters the runtime (chat, scheduler or
//! another component), the dispatcher identifies the affected contracts —
//! by default from the contracts' OWN `inputs` declarations
//! ([`auto_routes`]) — and only those contracts are evaluated
//! ([`ImpactBridge`]); resulting events are published back onto the
//! queue. The scheduler ([`Scheduler`]) holds events until their caller
//! supplied delivery time.

pub mod auto_route;
pub mod dispatcher;
pub mod event;
pub mod impact;
pub mod queue;
pub mod scheduler;

pub use auto_route::{auto_routes, route_report};
pub use dispatcher::{Dispatcher, ProcessReport};
pub use event::{Event, Priority};
pub use impact::{event_facts, ImpactBridge, ImpactOutcome};
pub use queue::{DeadLetter, EventQueue, QueueError, MAX_ATTEMPTS};
pub use scheduler::{Scheduler, ScheduledEvent};
