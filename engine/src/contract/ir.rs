//! The typed intermediate representation produced by the contract compiler
//! (us1-spec §4: contract compiler).
//!
//! A [`CompiledContract`] is the executable form of one validated source
//! contract. It is pure data: cloning it is cheap, comparing it is exact
//! (`PartialEq`), and it contains no engine state — the compile-once
//! registry and versioning layer (US1-P2B) keys on these values.
//!
//! # us1-spec §4 mapping
//!
//! The IR carries everything the spec requires of the compiled form:
//!
//! - **contract identity** — `contract_id`, `version`, and
//!   `compiled_from_hash` (SHA-256 fingerprint of the canonical source
//!   contract; see "Hash rule" below);
//! - **typed operands** — lifecycle states and authority roles appear as
//!   enums ([`crate::lifecycle::LifecycleState`],
//!   [`crate::lifecycle::AuthorityRole`]), never as free strings;
//! - **contract references** — every `*_ref` operand is an index into an
//!   array of the *source* contract (see "Reference invariant" below);
//! - **preconditions** — `Instr::CheckPrecondition`;
//! - **state reads / writes** — `Instr::ReadState` / `Instr::WriteState`;
//! - **permitted transitions** — `Instr::PerformTransition` names the from
//!   state, the to state and the authority that may perform it;
//! - **execution instructions** — the `entry` program, ending in
//!   `Instr::EmitOutcome` (the deterministic spine the compiler emits);
//! - **verification conditions** — the `verification` program, mirroring
//!   the source contract's invariants and postconditions;
//! - **failure routes** — `failure_routes`, a trigger → outcome policy
//!   table; every compiled contract has at least one route (the default:
//!   [`FailTrigger::VerificationFailed`] → abort outcome).
//!
//! `Instr::CheckAuthority`, `Instr::ReadState` and `Instr::WriteState` are
//! part of the instruction set the runtime interprets, but the
//! deterministic pipeline in [`crate::contract::compiler`] does not emit
//! them yet (the source model has no typed clause-authority role and no
//! explicit state variables); they are emitted by later stages on top of
//! this spine.
//!
//! # Reference invariant
//!
//! Every `condition_ref`, `invariant_ref` and `clause_ref` operand is an
//! index into the arrays of the source contract identified by
//! `contract_id` + `version` (fingerprinted by `compiled_from_hash`).
//! Concretely: `condition_ref` indexes `Contract::conditions`,
//! `invariant_ref` indexes `Contract::invariants`, and a clause ref indexes
//! the collection its instruction kind stands for (`RequireObligation` →
//! `Contract::obligations`, `GrantPermission` → `Contract::permissions`,
//! `EnforceProhibition` → `Contract::prohibitions`).
//!
//! The indices are therefore **only valid for their own compiled-from
//! contract revision**. Mixing instructions from one revision with the
//! arrays of another is undefined; the registry (US1-P2B) must keep each
//! `CompiledContract` together with its exact source revision. The
//! compiler guarantees by construction (and defensively range-checks) that
//! every emitted index is in range for its source array, so executing the
//! IR can never panic on an out-of-range reference.
//!
//! # Hash rule
//!
//! `compiled_from_hash` is the SHA-256 (via the ledger's public
//! `crate::ledger::sha256_hex` helper) over the **canonical serde_json
//! bytes** of the source contract: `serde_json::to_value(&contract)`
//! followed by `serde_json::to_vec`. The contract's maps (`inputs`,
//! `outputs`) are `BTreeMap`s and serialise in sorted key order, and
//! struct fields serialise in declaration order, so the bytes are a
//! deterministic function of the contract value alone. Consequence: the
//! same contract always hashes identically (compile once, execute many),
//! and any change to the source — including a version bump — changes the
//! hash, which is the registry's recompile trigger.

use crate::lifecycle::{AuthorityRole, LifecycleState};
use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The executable form of one validated contract (us1-spec §4). Produced
/// only by [`crate::contract::compiler::compile`]; registration and
/// versioning belong to the registry layer (US1-P2B).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledContract {
    /// Stable identity of the compiled-from contract.
    pub contract_id: String,
    /// Revision of the compiled-from contract.
    pub version: String,
    /// SHA-256 over the canonical serde_json bytes of the source contract
    /// (see "Hash rule" in the module docs). Identifies the exact source
    /// revision these instructions were compiled from.
    pub compiled_from_hash: String,
    /// The execution program, in deterministic compiler order.
    pub entry: Vec<Instr>,
    /// Verification program: invariants and postconditions, mirroring the
    /// source contract. Checked by the runtime after (or alongside) entry.
    pub verification: Vec<Instr>,
    /// Trigger → outcome policy. Always non-empty: the default route
    /// ([`FailTrigger::VerificationFailed`] → abort) is always present.
    pub failure_routes: Vec<FailureRoute>,
    /// Every identifier the compiler successfully resolved while compiling
    /// (dependency contract ids, definition terms, condition ids, clause
    /// ids, invariant ids, evidence ids, authority party ids). Sorted,
    /// duplicate-free; useful to the registry for dependency tracking.
    pub resolved_refs: BTreeSet<String>,
}

/// One instruction of the compiled program. Reference operands
/// (`condition_ref`, `invariant_ref`, `clause_ref`) are indices into the
/// source contract's arrays — see "Reference invariant" in the module docs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Instr {
    /// Ensure a dependency contract is present (one per `Dependency`).
    LoadContract { contract_id: String },
    /// Check an envelope precondition; `condition_ref` indexes
    /// `Contract::conditions`.
    CheckPrecondition { condition_ref: usize },
    /// Assert the acting principal holds the given authority role.
    CheckAuthority { role: AuthorityRole },
    /// Execute an obligation; `clause_ref` indexes `Contract::obligations`.
    RequireObligation { clause_ref: usize },
    /// Execute a permission; `clause_ref` indexes `Contract::permissions`.
    GrantPermission { clause_ref: usize },
    /// Police a prohibition; `clause_ref` indexes
    /// `Contract::prohibitions`.
    EnforceProhibition { clause_ref: usize },
    /// Evaluate an invariant; `invariant_ref` indexes
    /// `Contract::invariants`.
    EvaluateInvariant { invariant_ref: usize },
    /// Read the state of a subject (state model is the runtime's).
    ReadState { subject: String },
    /// Write the state of a subject (state model is the runtime's).
    WriteState { subject: String },
    /// Perform a declared transition rule of the contract's own state
    /// machine; the triple mirrors `StateTransition` exactly.
    PerformTransition {
        from: LifecycleState,
        to: LifecycleState,
        required_authority: AuthorityRole,
    },
    /// Check an envelope postcondition; `condition_ref` indexes
    /// `Contract::conditions`.
    VerifyCondition { condition_ref: usize },
    /// Register an envelope failure condition; `condition_ref` indexes
    /// `Contract::conditions`.
    FailCondition { condition_ref: usize },
    /// Record supporting evidence; `evidence_ref` is the `evidence_id` of
    /// an `Contract::evidence` entry.
    EmitEvidence { evidence_ref: String },
    /// Produce the execution outcome. The compiled spine ends with
    /// `EmitOutcome { outcome: Allow }`.
    EmitOutcome { outcome: ExecutionOutcome },
}

/// What went wrong, as classified by the failure-route policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailTrigger {
    /// A precondition did not hold.
    PreconditionFailed,
    /// The acting principal lacked the required authority.
    AuthorityMissing,
    /// A prohibition was violated.
    ProhibitionHit,
    /// A verification condition (invariant, postcondition) failed.
    VerificationFailed,
    /// The contract or its inputs were ambiguous.
    AmbiguityDetected,
}

/// One row of the failure-route policy: when `on` fires, the runtime
/// concludes with `outcome`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FailureRoute {
    /// The failure classification this route answers.
    pub on: FailTrigger,
    /// The outcome the route resolves the failure to.
    pub outcome: ExecutionOutcome,
}

impl FailureRoute {
    /// The canonical default route every compiled contract carries:
    /// [`FailTrigger::VerificationFailed`] → abort outcome.
    pub fn default_route() -> Self {
        FailureRoute {
            on: FailTrigger::VerificationFailed,
            outcome: ExecutionOutcome::Abort,
        }
    }
}
