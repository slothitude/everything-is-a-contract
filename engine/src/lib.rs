//! # eic-engine
//!
//! The deterministic contract engine for **Everything Is a Contract**
//! (spec.md), reconciled with the US1 runtime specification (us1-spec.md)
//! per plan.md "Revision 2 — US1 runtime spec incorporated".
//!
//! Module layout follows us1-spec §14:
//!
//! - [`contract`] — the contract domain: the general contract model with
//!   the us1-spec §3 universal envelope, vocabulary, relationships,
//!   lifecycle, statements, nodes, classes, instances, loader and fixtures.
//! - [`outcomes`] — the eight kernel execution outcomes (us1-spec §5).
//! - [`error`] — typed errors (crate root).
//! - [`kernel`], [`state`], [`events`], [`models`], [`loop_runtime`],
//!   [`learning`], [`ledger`] and [`api`] — placeholders pre-registered for
//!   the runtime modules later US1 phases fill in (us1-spec §14). `kernel`
//!   and `loop_runtime` are intentionally clean.
//!
//! The contract-domain modules keep their historical top-level paths via
//! re-exports, so existing code and tests compile unchanged.
//!
//! The model interprets; the deterministic engine validates (spec §2.2).

pub mod api;
pub mod contract;
pub mod error;
pub mod events;
pub mod kernel;
pub mod learning;
pub mod ledger;
pub mod loop_runtime;
pub mod models;
pub mod outcomes;
pub mod state;

// Historical top-level module paths for the contract domain.
pub use contract::classes;
pub use contract::fixtures;
pub use contract::instances;
pub use contract::lifecycle;
pub use contract::loader;
pub use contract::nodes;
pub use contract::relationship;
pub use contract::statement;
pub use contract::vocabulary;

// The public API, at its old top-level paths.
pub use contract::classes::{ContractClass, EXPECTED_CANARY_PHRASE};
pub use contract::contract::Contract;
pub use contract::fixtures::{Fixture, FixtureCategory};
pub use contract::instances::{ContractInstance, InstanceRegistry};
pub use contract::lifecycle::{AuthorityRole, Lifecycle, LifecycleState};
pub use contract::relationship::RelationshipType;
pub use contract::statement::Statement;
pub use contract::vocabulary::Vocabulary;
pub use outcomes::ExecutionOutcome;
