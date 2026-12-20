//! # eic-engine
//!
//! The deterministic contract engine for **Everything Is a Contract**
//! (spec.md). Phase 1 — Contract language:
//!
//! - [`vocabulary`] — the 12 contractual functions (spec §2.1).
//! - [`relationship`] — the 13 typed relationship types (spec §3.1).
//! - [`lifecycle`] — the contract lifecycle state machine with transition
//!   authority (spec §3.2).
//! - [`contract`] — the general contract model, all fields of the §3 table.
//! - [`statement`] — structured interpretation of English statements (§2.2).
//! - [`nodes`] — the 20 typed node structures (spec §9).
//! - [`classes`] — class definitions, distinguished from instances (spec §9).
//! - [`instances`] — registry of concrete contract instances (spec §9).
//! - [`loader`] — JSON → typed contract with structural validation.
//! - [`fixtures`] — interpretation fixtures for the six acceptance categories.
//!
//! The model interprets; the deterministic engine validates (spec §2.2).

pub mod classes;
pub mod contract;
pub mod error;
pub mod fixtures;
pub mod instances;
pub mod lifecycle;
pub mod loader;
pub mod nodes;
pub mod relationship;
pub mod statement;
pub mod vocabulary;

pub use classes::{ContractClass, EXPECTED_CANARY_PHRASE};
pub use contract::Contract;
pub use error::{EicError, EicResult};
pub use fixtures::{Fixture, FixtureCategory};
pub use instances::{ContractInstance, InstanceRegistry};
pub use lifecycle::{AuthorityRole, Lifecycle, LifecycleState};
pub use relationship::RelationshipType;
pub use statement::Statement;
pub use vocabulary::Vocabulary;
