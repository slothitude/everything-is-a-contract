//! The contract domain (us1-spec §14 `contract/`).
//!
//! The universal contract representation: vocabulary, relationships,
//! lifecycle, the general contract model extended with the us1-spec §3
//! universal envelope, statements, nodes, classes, instances, loader and
//! fixtures. These are the Phase 1 modules, placed under `contract/` per
//! plan.md Revision 2 (decision 3) without changing their public paths.

pub mod classes;
pub mod compiler;
pub mod contract;
pub mod fixtures;
pub mod instances;
pub mod ir;
pub mod lifecycle;
pub mod loader;
pub mod nodes;
pub mod registry;
pub mod relationship;
pub mod statement;
pub mod vocabulary;

// The contract model's types, re-exported so `crate::contract::X` keeps
// resolving exactly as it did when the modules lived at the crate root.
pub use self::contract::{
    Clause, Condition, ConditionReference, Contract, Dependency, Definition, Invariant,
    IoDeclaration, Obligation, Party, Permission, Prohibition, Revocation, StateTransition,
    Validation, ValidationRequirement, is_valid_identifier,
};

// The compiled IR (us1-spec §4) and the compiler that produces it.
pub use self::compiler::{CompileError, compile};
pub use self::ir::{CompiledContract, FailTrigger, FailureRoute, Instr};

// The compile-once registry (US1-P2B): versioned storage of compiled
// artifacts with dependency-aware staleness and revalidation.
pub use self::registry::{ContractRegistry, Registration, RegistryError};
