//! Execution kernel (us1-spec §5).
//!
//! Currently hosts boot verification (spec.md §5, §5.1): the Environment
//! Canary loads the four foundational contracts, reconstructs the canary
//! phrase and verifies the declared environment capabilities, reporting
//! `CANARY ALIVE` or `CANARY DEAD`. The evaluator, authority checks and
//! state-machine engine arrive with US1-P3.

pub mod authority;
pub mod boot;
pub mod evaluator;
pub mod executor;
pub mod state;

pub use authority::{ArtifactContext, Fact, FactResolver, Proposal, ProposedAction, authority_gate};
pub use boot::{
    BootReport, CanaryVerdict, CapabilityResult, CapabilityStatus, ContractBootStatus,
    ContractLoadState, boot_verify, boot_verify_repo, boot_verify_with_order,
};
pub use evaluator::{EvalReport, StepResult, TraceStep, evaluate};
pub use executor::{ExecutionRecord, execute, record_execution, store_from_ledger};
pub use state::{StateRecord, StateStore};
