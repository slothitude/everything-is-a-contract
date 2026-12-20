//! Kernel proposal and authority types (us1-spec §5: execution kernel).
//!
//! The kernel is the deterministic authority. These types describe what is
//! being proposed, against which compiled artifact, and how runtime facts
//! reach the evaluator. Declarative condition checks are deliberately
//! decoupled from contract internals: the evaluator never interprets
//! condition prose, it only asks a caller-supplied [`FactResolver`] whether
//! a named condition holds. An unknown condition is *not* automatically
//! true — the resolver can answer [`Fact::Unknown`] and the evaluator
//! treats that as an information need, not as a pass.
//!
//! # Authority rule (us1-spec: "every action has explicit authority";
//! "communication is not authorisation")
//!
//! A [`ProposedAction::Transition`] proposal passes an **eager,
//! proposal-level gate** before any instruction executes:
//!
//! 1. `authority_confirmed == false` → [`ExecutionOutcome::RequireApproval`]
//!    (the approval gate; evaluation stops — nothing executes);
//! 2. an empty (or whitespace-only) `claimed_authority` → [`ExecutionOutcome::Deny`];
//! 3. otherwise the claim is carried into the program walk, where every
//!    *applying* [`Instr::PerformTransition`] additionally requires the
//!    claim to match the instruction's `required_authority`
//!    (case-insensitive against [`AuthorityRole::as_str`]); a mismatch is
//!    an [`FailTrigger::AuthorityMissing`] failure.
//!
//! [`ProposedAction::Observe`] proposals need no authority: observing is
//! not acting.
//!
//! Staleness is not decided here: the registry's verdict travels in
//! [`ArtifactContext::stale`] and the evaluator short-circuits on it.

use crate::contract::{CompiledContract, Contract};
use crate::lifecycle::LifecycleState;
use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};

/// The answer a runtime fact source gives about one named condition.
///
/// us1-spec: an unknown condition is not automatically true. `Unknown` is
/// a distinct, honest answer and the evaluator routes it to
/// [`ExecutionOutcome::RequireClarification`] rather than guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Fact {
    /// The condition demonstrably holds.
    True,
    /// The condition demonstrably fails.
    False,
    /// The runtime cannot decide; the evaluator demands clarification.
    Unknown,
}

/// The runtime's fact interface: maps a condition/clause identifier to a
/// [`Fact`]. The evaluator supplies the *identifier* (resolved from the
/// paired source contract when possible, falling back to an
/// index-rendered key such as `condition:3`); the resolver supplies the
/// answer. Determinism contract: the same key must always receive the
/// same answer within one evaluation.
pub type FactResolver<'a> = dyn Fn(&str) -> Fact + 'a;

/// What the caller asks the kernel to do with the contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProposedAction {
    /// Perform a lifecycle transition of the contract's own state machine.
    Transition {
        /// Target state of the requested transition.
        to: LifecycleState,
    },
    /// Read-only interaction; no authority required, no state written.
    Observe,
}

/// One kernel evaluation request.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal<'a> {
    /// Contract being acted upon.
    pub contract_id: &'a str,
    /// The proposed action.
    pub action: ProposedAction,
    /// The acting principal's claimed authority (matched case-insensitively
    /// against the required [`crate::lifecycle::AuthorityRole`] names).
    pub claimed_authority: &'a str,
    /// Whether the authority claim has been *confirmed* (us1-spec:
    /// communication is not authorisation — a claim must be confirmed
    /// before it acts; an unconfirmed claim routes to approval).
    pub authority_confirmed: bool,
}

/// The compiled artifact under evaluation, paired with its exact source
/// revision (the registry's pairing guarantee — see the reference
/// invariant in `contract::ir`) and the registry's staleness verdict.
pub struct ArtifactContext<'a> {
    /// The compiled program being evaluated.
    pub artifact: &'a CompiledContract,
    /// The exact source revision the artifact's refs index into.
    pub source: &'a Contract,
    /// Registry verdict: has any dependency drifted since this artifact's
    /// dependency snapshot was taken? Stale artifacts are rejected where
    /// relevant — the evaluator concludes `DEFER`.
    pub stale: bool,
}

/// The eager, proposal-level authority gate (see the module docs).
///
/// Returns `Some(outcome)` when the gate *stops* the evaluation before any
/// instruction executes (`RequireApproval` for an unconfirmed claim, `Deny`
/// for an empty claim on a transition proposal) and `None` when the walk
/// may proceed.
pub fn authority_gate(proposal: &Proposal<'_>) -> Option<ExecutionOutcome> {
    match proposal.action {
        ProposedAction::Observe => None,
        ProposedAction::Transition { .. } => {
            if !proposal.authority_confirmed {
                Some(ExecutionOutcome::RequireApproval)
            } else if proposal.claimed_authority.trim().is_empty() {
                Some(ExecutionOutcome::Deny)
            } else {
                None
            }
        }
    }
}
