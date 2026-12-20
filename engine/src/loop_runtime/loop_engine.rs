//! Loop Contract core runtime (us1-spec §11).
//!
//! A [`Loop`] is the runtime handle for one loop contract. It owns the
//! 17-field loop record, enforces the closed transition table between the
//! 11 loop states, keeps the append-only per-iteration history (decisions,
//! actions, evidence, outcome), and rejects every illegal operation with a
//! typed [`LoopError`]. Records are data; the API is the only writer: there
//! is no setter for the immutable fields (objective, loop_id,
//! applicable_contracts), no way to flip an action's `success` or an
//! outcome's `verified` after the fact, and no way to reach a parent loop's
//! state through a child (the parent owns the objective).
//!
//! # Invariant enforcement map (spec invariants 1-12)
//!
//! 1. **Objective traceable** — [`Loop::new`] rejects an empty objective
//!    with [`LoopError::EmptyObjective`]; afterwards `objective` is only
//!    readable (no mutation API exists).
//! 2. **Loop retains identity** — `loop_id` is generated once in
//!    [`Loop::new`] and only ever read back.
//! 3. **Every iteration recorded** — [`Loop::begin_iteration`] is the only
//!    way an iteration is opened, appending to an internal append-only
//!    history; recording a decision/action/evidence/outcome without an open
//!    iteration is refused ([`LoopError::NoOpenIteration`]).
//! 4. + 9. **Applicable contracts identifiable; learning does not alter
//!    governing contracts** — `applicable_contracts` is fixed at creation;
//!    the getter returns a shared slice and no mutation API exists.
//! 5. **Authority checked before consequential actions** — [`Loop::transition`]
//!    demands `authority_confirmed = true` for entry into `EXECUTING`, entry
//!    into any terminal state, and the `FAILED -> ACTIVE` retry
//!    ([`LoopError::AuthorityNotConfirmed`]).
//! 6. **Proposals are not executed actions** — [`DecisionRecord`] and
//!    [`ActionRecord`] are distinct types with private fields; an
//!    `ActionRecord` can only be obtained from [`Loop::record_action`].
//! 7. **Failed actions never recorded as successful** — `success` /
//!    `verified` are set once at record creation and have no setters.
//! 8. **Evidence retained** — [`Loop::record_evidence`] only appends; the
//!    refs are snapshotted into the iteration outcome.
//! 10. **Loop cannot continue indefinitely** — `iteration_limit` is a hard
//!    bound: [`Loop::begin_iteration`] beyond it is refused with
//!    [`LoopError::IterationLimitReached`] (StopCondition
//!    `ITERATION_LIMIT_REACHED`).
//! 11. **Termination explicit** — terminal transitions require a recorded
//!    stop condition ([`LoopError::TerminationWithoutStopCondition`]);
//!    [`Loop::record_stop_condition`] only accepts configured conditions.
//! 12. **A new iteration uses the verified state of the previous one** —
//!    [`Loop::begin_iteration`] requires the previous iteration to have a
//!    recorded outcome with `verified = true`
//!    ([`LoopError::PreviousIterationMissingOutcome`] /
//!    [`LoopError::PreviousIterationUnverified`]).

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::outcomes::ExecutionOutcome;

/// Process-wide loop id counter. Ids are `loop-1`, `loop-2`, ...: unique
/// per process, generated exactly once at construction (invariant 2).
static NEXT_LOOP_ID: AtomicU64 = AtomicU64::new(1);

// ---------------------------------------------------------------------------
// Loop states
// ---------------------------------------------------------------------------

/// The 11 loop states (us1-spec §11, in listed order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoopState {
    /// Created, not yet activated.
    Created,
    /// Running; iteration work happens from here.
    Active,
    /// Paused pending information.
    WaitingForInformation,
    /// Paused pending an approval.
    WaitingForApproval,
    /// Consequential actions are being executed.
    Executing,
    /// The iteration's results are being verified.
    Verifying,
    /// Lessons are being captured for the next iteration.
    Learning,
    /// Terminal: objective met.
    Completed,
    /// Non-terminal: the iteration failed; retry, escalate or cancel.
    Failed,
    /// Terminal: handed to a higher authority.
    Escalated,
    /// Terminal: cancelled by the owner.
    Cancelled,
}

impl LoopState {
    /// All 11 states, in us1-spec §11 order.
    pub const ALL: [LoopState; 11] = [
        LoopState::Created,
        LoopState::Active,
        LoopState::WaitingForInformation,
        LoopState::WaitingForApproval,
        LoopState::Executing,
        LoopState::Verifying,
        LoopState::Learning,
        LoopState::Completed,
        LoopState::Failed,
        LoopState::Escalated,
        LoopState::Cancelled,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            LoopState::Created => "CREATED",
            LoopState::Active => "ACTIVE",
            LoopState::WaitingForInformation => "WAITING_FOR_INFORMATION",
            LoopState::WaitingForApproval => "WAITING_FOR_APPROVAL",
            LoopState::Executing => "EXECUTING",
            LoopState::Verifying => "VERIFYING",
            LoopState::Learning => "LEARNING",
            LoopState::Completed => "COMPLETED",
            LoopState::Failed => "FAILED",
            LoopState::Escalated => "ESCALATED",
            LoopState::Cancelled => "CANCELLED",
        }
    }

    /// The closed transition table. Any edge not listed here is rejected by
    /// [`Loop::transition`] with [`LoopError::IllegalTransition`].
    ///
    /// ```text
    /// CREATED                  -> { ACTIVE }
    /// ACTIVE                   -> { WAITING_FOR_INFORMATION, WAITING_FOR_APPROVAL,
    ///                               EXECUTING, LEARNING, COMPLETED, FAILED,
    ///                               ESCALATED, CANCELLED }
    /// WAITING_FOR_INFORMATION  -> { ACTIVE, EXECUTING, CANCELLED, ESCALATED }
    /// WAITING_FOR_APPROVAL     -> { ACTIVE, EXECUTING, CANCELLED, ESCALATED }
    /// EXECUTING                -> { VERIFYING, FAILED, ACTIVE } // ACTIVE = next iteration
    /// VERIFYING                -> { ACTIVE, COMPLETED, FAILED }
    /// LEARNING                 -> { ACTIVE, COMPLETED }
    /// FAILED                   -> { ACTIVE, ESCALATED, CANCELLED }
    ///                               // ACTIVE only if retry_policy permits
    /// COMPLETED, ESCALATED, CANCELLED            // terminal: no exits
    /// ```
    ///
    /// `transition` additionally requires `authority_confirmed = true` for
    /// every edge into `EXECUTING`, every edge into a terminal state, and
    /// the `FAILED -> ACTIVE` retry edge (invariant 5).
    pub fn permitted_transitions(state: LoopState) -> &'static [LoopState] {
        match state {
            LoopState::Created => &[LoopState::Active],
            LoopState::Active => &[
                LoopState::WaitingForInformation,
                LoopState::WaitingForApproval,
                LoopState::Executing,
                LoopState::Learning,
                LoopState::Completed,
                LoopState::Failed,
                LoopState::Escalated,
                LoopState::Cancelled,
            ],
            LoopState::WaitingForInformation => &[
                LoopState::Active,
                LoopState::Executing,
                LoopState::Cancelled,
                LoopState::Escalated,
            ],
            LoopState::WaitingForApproval => &[
                LoopState::Active,
                LoopState::Executing,
                LoopState::Cancelled,
                LoopState::Escalated,
            ],
            LoopState::Executing => &[
                LoopState::Verifying,
                LoopState::Failed,
                LoopState::Active,
            ],
            LoopState::Verifying => &[
                LoopState::Active,
                LoopState::Completed,
                LoopState::Failed,
            ],
            LoopState::Learning => &[LoopState::Active, LoopState::Completed],
            LoopState::Failed => &[
                LoopState::Active,
                LoopState::Escalated,
                LoopState::Cancelled,
            ],
            LoopState::Completed | LoopState::Escalated | LoopState::Cancelled => &[],
        }
    }

    /// `COMPLETED`, `ESCALATED` and `CANCELLED` are terminal: no exits.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            LoopState::Completed | LoopState::Escalated | LoopState::Cancelled
        )
    }
}

impl fmt::Display for LoopState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// Stop conditions
// ---------------------------------------------------------------------------

/// The 11 stop conditions (us1-spec §11, in listed order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StopCondition {
    /// The objective has been met.
    ObjectiveComplete,
    /// The iteration limit has been reached.
    IterationLimitReached,
    /// The deadline has passed.
    DeadlineReached,
    /// A consequential action needs an approval that is not available.
    ApprovalRequired,
    /// The acting authority was revoked.
    AuthorityRevoked,
    /// Governing contracts conflict.
    ContractConflict,
    /// Required information is unavailable.
    InformationUnavailable,
    /// Verification failed.
    ValidationFailure,
    /// A resource limit (budget, tokens, calls) was hit.
    ResourceLimitReached,
    /// The owner cancelled the loop.
    UserCancelled,
    /// The environment (tooling, platform) failed.
    EnvironmentFailure,
}

impl StopCondition {
    /// All 11 stop conditions, in us1-spec §11 order.
    pub const ALL: [StopCondition; 11] = [
        StopCondition::ObjectiveComplete,
        StopCondition::IterationLimitReached,
        StopCondition::DeadlineReached,
        StopCondition::ApprovalRequired,
        StopCondition::AuthorityRevoked,
        StopCondition::ContractConflict,
        StopCondition::InformationUnavailable,
        StopCondition::ValidationFailure,
        StopCondition::ResourceLimitReached,
        StopCondition::UserCancelled,
        StopCondition::EnvironmentFailure,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            StopCondition::ObjectiveComplete => "OBJECTIVE_COMPLETE",
            StopCondition::IterationLimitReached => "ITERATION_LIMIT_REACHED",
            StopCondition::DeadlineReached => "DEADLINE_REACHED",
            StopCondition::ApprovalRequired => "APPROVAL_REQUIRED",
            StopCondition::AuthorityRevoked => "AUTHORITY_REVOKED",
            StopCondition::ContractConflict => "CONTRACT_CONFLICT",
            StopCondition::InformationUnavailable => "INFORMATION_UNAVAILABLE",
            StopCondition::ValidationFailure => "VALIDATION_FAILURE",
            StopCondition::ResourceLimitReached => "RESOURCE_LIMIT_REACHED",
            StopCondition::UserCancelled => "USER_CANCELLED",
            StopCondition::EnvironmentFailure => "ENVIRONMENT_FAILURE",
        }
    }
}

impl fmt::Display for StopCondition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// Approval / completion bookkeeping
// ---------------------------------------------------------------------------

/// Authority state of the loop record (17-field record field
/// `approval_state`). `Confirmed` is set by any transition executed with
/// `authority_confirmed = true`; `Pending` is set on entry into
/// `WAITING_FOR_APPROVAL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ApprovalState {
    /// No authority question is currently open.
    NotRequired,
    /// The loop is waiting for an approval.
    Pending,
    /// A consequential transition was executed with confirmed authority.
    Confirmed,
}

/// Terminal resolution of the loop record (17-field record field
/// `completion_state`). Stays `Open` until a terminal state is entered and
/// can never return to `Open` afterwards (terminal states have no exits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CompletionState {
    /// The loop has not reached a terminal state.
    Open,
    /// Completed.
    Completed,
    /// Escalated.
    Escalated,
    /// Cancelled.
    Cancelled,
}

// ---------------------------------------------------------------------------
// Retry policy
// ---------------------------------------------------------------------------

/// Retry policy for the `FAILED -> ACTIVE` retry edge: the retry is
/// permitted only while `retries_used < max_retries`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// Maximum number of `FAILED -> ACTIVE` retries for the whole loop.
    pub max_retries: u32,
}

impl RetryPolicy {
    /// A policy allowing `max_retries` retries.
    pub fn new(max_retries: u32) -> RetryPolicy {
        RetryPolicy { max_retries }
    }
}

impl Default for RetryPolicy {
    /// No retries by default.
    fn default() -> RetryPolicy {
        RetryPolicy { max_retries: 0 }
    }
}

// ---------------------------------------------------------------------------
// Per-iteration records
// ---------------------------------------------------------------------------
//
// The record types below have private fields on purpose: records are
// produced by the Loop API and are immutable once produced (invariants 6
// and 7 — proposals are not executed actions, and a success/verified flag
// cannot be flipped). Values are read through getters; serde can still
// (de)serialise them because the derives live in this module.

/// A recorded decision (a proposal). Distinct from [`ActionRecord`]:
/// proposing something is not executing it (invariant 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRecord {
    id: String,
    iteration: u64,
    description: String,
}

impl DecisionRecord {
    /// Module-only constructor; decisions exist only via
    /// [`Loop::record_decision`].
    fn new(id: String, iteration: u64, description: String) -> DecisionRecord {
        DecisionRecord {
            id,
            iteration,
            description,
        }
    }

    /// Record id (`<loop_id>-d<n>`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Iteration the decision was recorded in.
    pub fn iteration(&self) -> u64 {
        self.iteration
    }

    /// What was decided.
    pub fn description(&self) -> &str {
        &self.description
    }
}

/// A recorded executed action with its explicit, final `success` flag
/// (invariant 7). Only [`Loop::record_action`] creates one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionRecord {
    id: String,
    iteration: u64,
    description: String,
    success: bool,
}

impl ActionRecord {
    /// Module-only constructor; the `success` flag is fixed at creation.
    fn new(id: String, iteration: u64, description: String, success: bool) -> ActionRecord {
        ActionRecord {
            id,
            iteration,
            description,
            success,
        }
    }

    /// Record id (`<loop_id>-a<n>`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Iteration the action was executed in.
    pub fn iteration(&self) -> u64 {
        self.iteration
    }

    /// What was executed.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Explicit success flag; set once, never flipped.
    pub fn success(&self) -> bool {
        self.success
    }
}

/// The per-iteration outcome record: iteration number, state path taken,
/// decisions, actions (with success flags), the `verified` flag, evidence
/// refs, and the stop condition if one was recorded. Immutable once
/// produced by [`Loop::record_outcome`] (invariant 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IterationOutcome {
    id: String,
    iteration: u64,
    state_path: Vec<LoopState>,
    decisions: Vec<DecisionRecord>,
    actions: Vec<ActionRecord>,
    verified: bool,
    evidence_refs: Vec<String>,
    stop_condition: Option<StopCondition>,
}

impl IterationOutcome {
    /// Record id (`<loop_id>-o<n>`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The iteration this outcome closes.
    pub fn iteration(&self) -> u64 {
        self.iteration
    }

    /// State path taken during the iteration, from `begin_iteration` up to
    /// (and including) the state active at `record_outcome`.
    pub fn state_path(&self) -> &[LoopState] {
        &self.state_path
    }

    /// Decisions recorded during the iteration.
    pub fn decisions(&self) -> &[DecisionRecord] {
        &self.decisions
    }

    /// Actions executed during the iteration, with success flags.
    pub fn actions(&self) -> &[ActionRecord] {
        &self.actions
    }

    /// Explicit verification flag; set once at `record_outcome`, never
    /// flipped (invariant 7 / gate for invariant 12).
    pub fn verified(&self) -> bool {
        self.verified
    }

    /// Evidence refs retained for the iteration (invariant 8).
    pub fn evidence_refs(&self) -> &[String] {
        &self.evidence_refs
    }

    /// Stop condition recorded for the iteration, if any (invariant 11).
    pub fn stop_condition(&self) -> Option<StopCondition> {
        self.stop_condition
    }
}

// ---------------------------------------------------------------------------
// Nested loops: the read-only parent view
// ---------------------------------------------------------------------------

/// Read-only view of a parent loop, held by a nested child. It is a point
/// in time clone of the parent's identity/objective/owner/contracts plus
/// the parent's state when the view was taken. The parent owns the
/// objective: there is deliberately no API to mutate a parent through a
/// child — to change a parent's objective, act on the parent loop itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentView {
    /// Parent loop id (becomes the child's `parent_loop_id`).
    pub loop_id: String,
    /// Parent objective (owned by the parent; read-only here).
    pub objective: String,
    /// Parent owner.
    pub owner: String,
    /// Parent's governing contracts.
    pub applicable_contracts: Vec<String>,
    /// Parent iteration limit.
    pub iteration_limit: u64,
    /// Parent state when the view was taken.
    pub current_state: LoopState,
}

// ---------------------------------------------------------------------------
// Spec, record, report
// ---------------------------------------------------------------------------

/// Creation specification for a [`Loop`]. Use [`LoopSpec::new`] and then
/// adjust the public fields; everything on the spec is frozen into the
/// loop at construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopSpec {
    /// Objective; must be non-empty (invariant 1), immutable afterwards.
    pub objective: String,
    /// Owner of the loop.
    pub owner: String,
    /// Governing contract ids; immutable after creation (invariants 4, 9).
    pub applicable_contracts: Vec<String>,
    /// Input references the loop starts from.
    pub input_refs: Vec<String>,
    /// Hard iteration bound (invariant 10).
    pub iteration_limit: u64,
    /// Retry policy for the `FAILED -> ACTIVE` edge.
    pub retry_policy: RetryPolicy,
    /// Optional deadline; `begin_iteration` refuses once it has passed.
    pub deadline: Option<SystemTime>,
    /// The stop conditions this loop may be terminated with; a stop
    /// condition outside this set cannot be recorded (invariant 11).
    pub stop_conditions: Vec<StopCondition>,
    /// Read-only parent view for nested loops; sets `parent_loop_id`.
    pub parent: Option<ParentView>,
}

impl LoopSpec {
    /// Minimal spec with defaults: no contracts/input refs, an iteration
    /// limit of 1, no retries, no deadline, no configured stop conditions,
    /// no parent. Adjust fields before passing to [`Loop::new`].
    pub fn new(objective: impl Into<String>, owner: impl Into<String>) -> LoopSpec {
        LoopSpec {
            objective: objective.into(),
            owner: owner.into(),
            applicable_contracts: Vec::new(),
            input_refs: Vec::new(),
            iteration_limit: 1,
            retry_policy: RetryPolicy::default(),
            deadline: None,
            stop_conditions: Vec::new(),
            parent: None,
        }
    }
}

/// The 17-field loop record snapshot (all record fields required by
/// us1-spec §11). A detached value: mutating a record does not affect the
/// [`Loop`] it came from; the loop itself only changes through its API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopRecord {
    /// Immutable loop identity (invariant 2).
    pub loop_id: String,
    /// Parent loop id for nested loops; `None` for root loops.
    pub parent_loop_id: Option<String>,
    /// Current iteration number; `0` before the first `begin_iteration`.
    pub iteration: u64,
    /// Non-empty, immutable objective (invariant 1).
    pub objective: String,
    /// Owner.
    pub owner: String,
    /// Current loop state.
    pub current_state: LoopState,
    /// Governing contract ids; immutable after creation (invariants 4, 9).
    pub applicable_contracts: Vec<String>,
    /// Input references.
    pub input_refs: Vec<String>,
    /// Ids of all recorded decisions, append-only.
    pub decision_refs: Vec<String>,
    /// Ids of all executed actions, append-only.
    pub action_refs: Vec<String>,
    /// Ids of all recorded iteration outcomes, append-only.
    pub outcome_refs: Vec<String>,
    /// Hard iteration bound (invariant 10).
    pub iteration_limit: u64,
    /// Optional deadline.
    pub deadline: Option<SystemTime>,
    /// Retry policy for `FAILED -> ACTIVE`.
    pub retry_policy: RetryPolicy,
    /// Configured stop conditions (invariant 11).
    pub stop_conditions: Vec<StopCondition>,
    /// Authority bookkeeping.
    pub approval_state: ApprovalState,
    /// Terminal resolution; `Open` until a terminal state is entered.
    pub completion_state: CompletionState,
}

/// Point-in-time report over a [`Loop`]: the 17-field record plus derived
/// facts and the last kernel-style evaluation of the loop's situation
/// expressed with the crate's [`ExecutionOutcome`] vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopReport {
    /// Full 17-field record snapshot.
    pub record: LoopRecord,
    /// Number of iterations with a recorded outcome.
    pub iterations_completed: u64,
    /// Iteration currently open (begun, outcome not yet recorded), if any.
    pub open_iteration: Option<u64>,
    /// Retries consumed so far.
    pub retries_used: u32,
    /// All recorded iteration outcomes, in order.
    pub history: Vec<IterationOutcome>,
    /// Last evaluation of the loop's situation; `None` only for `CREATED`.
    pub last_evaluation: Option<ExecutionOutcome>,
}

// ---------------------------------------------------------------------------
// Typed errors
// ---------------------------------------------------------------------------

/// All rejections produced by the loop runtime. Every refusal is typed and
/// names the facts (matching `crate::error::EicError` style; the loop
/// runtime keeps its own enum because `error.rs` is read-only for this
/// module).
#[derive(Debug, Error)]
pub enum LoopError {
    /// Invariant 1: the objective must be non-empty.
    #[error("invalid loop spec: objective must be non-empty")]
    EmptyObjective,

    /// The transition is not in the closed table (invariant: exact edges).
    #[error("illegal loop transition {from} -> {to}")]
    IllegalTransition { from: LoopState, to: LoopState },

    /// Invariant 5: a consequential transition without confirmed authority.
    #[error(
        "unauthorised loop transition {from} -> {to}: consequential transition requires authority_confirmed=true"
    )]
    AuthorityNotConfirmed { from: LoopState, to: LoopState },

    /// Retry policy exhausted on the `FAILED -> ACTIVE` edge.
    #[error(
        "retry refused {from} -> {to}: {retries_used} retries used of max_retries {max_retries}"
    )]
    RetryLimitExhausted {
        from: LoopState,
        to: LoopState,
        retries_used: u32,
        max_retries: u32,
    },

    /// Invariant 10: `iteration_limit` is a hard bound
    /// (`ITERATION_LIMIT_REACHED`).
    #[error(
        "iteration {attempted} refused: iteration_limit {iteration_limit} reached (ITERATION_LIMIT_REACHED)"
    )]
    IterationLimitReached { iteration_limit: u64, attempted: u64 },

    /// The configured deadline has passed (`DEADLINE_REACHED`).
    #[error("iteration refused: deadline {deadline:?} already passed (DEADLINE_REACHED)")]
    DeadlineReached { deadline: SystemTime },

    /// Invariant 12: the previous iteration has no recorded outcome.
    #[error(
        "cannot begin iteration {attempted}: previous iteration {previous_iteration} has no recorded outcome"
    )]
    PreviousIterationMissingOutcome {
        previous_iteration: u64,
        attempted: u64,
    },

    /// Invariant 12: the previous iteration's outcome is not verified.
    #[error(
        "cannot begin iteration {attempted}: previous iteration {previous_iteration} outcome is recorded with verified=false"
    )]
    PreviousIterationUnverified {
        previous_iteration: u64,
        attempted: u64,
    },

    /// `begin_iteration` requires the `ACTIVE` state (transition to
    /// `ACTIVE` first — e.g. `EXECUTING -> ACTIVE` means "next iteration").
    #[error(
        "cannot begin an iteration from state {state}: begin_iteration() requires ACTIVE; transition to ACTIVE first"
    )]
    IterationNotStartableFromState { state: LoopState },

    /// The loop is in a terminal state; only reads are possible.
    #[error("loop is terminal ({state}): {operation} refused")]
    TerminalLoop {
        state: LoopState,
        operation: &'static str,
    },

    /// Invariant 3: recording requires an open iteration.
    #[error("{operation} refused: no open iteration; begin_iteration() must be called first")]
    NoOpenIteration { operation: &'static str },

    /// The iteration is closed by a recorded outcome; no further recording.
    #[error("{operation} refused: iteration {iteration} already closed by a recorded outcome")]
    IterationAlreadyClosed {
        iteration: u64,
        operation: &'static str,
    },

    /// Invariant 11: only configured stop conditions can be recorded.
    #[error("stop condition {condition} is not configured for this loop")]
    StopConditionNotConfigured { condition: StopCondition },

    /// One stop condition per iteration; it cannot be replaced.
    #[error(
        "iteration {iteration} already recorded stop condition {recorded}; cannot replace it with {condition}"
    )]
    StopConditionAlreadyRecorded {
        iteration: u64,
        recorded: StopCondition,
        condition: StopCondition,
    },

    /// Invariant 11: terminal entry requires a recorded stop condition.
    #[error(
        "terminal transition {from} -> {to} refused: iteration {iteration} has no recorded stop condition (termination must be explicit)"
    )]
    TerminationWithoutStopCondition {
        from: LoopState,
        to: LoopState,
        iteration: u64,
    },

    /// Evidence refs must be non-empty.
    #[error("invalid evidence ref: must be non-empty")]
    EmptyEvidenceRef,
}

// ---------------------------------------------------------------------------
// The loop runtime handle
// ---------------------------------------------------------------------------

/// The 17-field loop state plus the append-only iteration history. All
/// mutation goes through the methods below; the immutable fields have no
/// setters, and the record/report accessors return detached snapshots.
#[derive(Debug, Clone)]
pub struct Loop {
    // The 17 record fields.
    loop_id: String,
    parent: Option<ParentView>,
    iteration: u64,
    objective: String,
    owner: String,
    current_state: LoopState,
    applicable_contracts: Vec<String>,
    input_refs: Vec<String>,
    decision_refs: Vec<String>,
    action_refs: Vec<String>,
    outcome_refs: Vec<String>,
    iteration_limit: u64,
    deadline: Option<SystemTime>,
    retry_policy: RetryPolicy,
    stop_conditions: Vec<StopCondition>,
    approval_state: ApprovalState,
    completion_state: CompletionState,

    // Append-only iteration history plus per-record id counters.
    iterations: Vec<Iteration>,
    decision_counter: u64,
    action_counter: u64,
    outcome_counter: u64,
    retries_used: u32,
}

/// Internal per-iteration working record; opened by `begin_iteration`,
/// closed by `record_outcome`. Never removed once appended (invariant 3).
#[derive(Debug, Clone)]
struct Iteration {
    number: u64,
    state_path: Vec<LoopState>,
    decisions: Vec<DecisionRecord>,
    actions: Vec<ActionRecord>,
    evidence_refs: Vec<String>,
    stop_condition: Option<StopCondition>,
    outcome: Option<IterationOutcome>,
}

impl Loop {
    /// Creates a loop in `CREATED` at iteration 0 from `spec`.
    ///
    /// Rejects an empty objective ([`LoopError::EmptyObjective`], invariant
    /// 1). `loop_id` is generated here and never changes (invariant 2). For
    /// a nested loop, pass the parent's [`Loop::view`] as `spec.parent`;
    /// the child then records `parent_loop_id` and holds only the read-only
    /// view — the parent owns the objective.
    pub fn new(spec: LoopSpec) -> Result<Loop, LoopError> {
        if spec.objective.trim().is_empty() {
            return Err(LoopError::EmptyObjective);
        }
        let loop_id = format!("loop-{}", NEXT_LOOP_ID.fetch_add(1, Ordering::Relaxed));
        let parent = spec.parent;
        Ok(Loop {
            loop_id,
            parent,
            iteration: 0,
            objective: spec.objective,
            owner: spec.owner,
            current_state: LoopState::Created,
            applicable_contracts: spec.applicable_contracts,
            input_refs: spec.input_refs,
            decision_refs: Vec::new(),
            action_refs: Vec::new(),
            outcome_refs: Vec::new(),
            iteration_limit: spec.iteration_limit,
            deadline: spec.deadline,
            retry_policy: spec.retry_policy,
            stop_conditions: spec.stop_conditions,
            approval_state: ApprovalState::NotRequired,
            completion_state: CompletionState::Open,
            iterations: Vec::new(),
            decision_counter: 0,
            action_counter: 0,
            outcome_counter: 0,
            retries_used: 0,
        })
    }

    // -- immutable field accessors --------------------------------------

    /// Loop id; generated once, immutable (invariant 2).
    pub fn loop_id(&self) -> &str {
        &self.loop_id
    }

    /// Parent loop id, `None` for root loops.
    pub fn parent_loop_id(&self) -> Option<&str> {
        self.parent.as_ref().map(|p| p.loop_id.as_str())
    }

    /// Objective; non-empty by construction, immutable (invariant 1).
    pub fn objective(&self) -> &str {
        &self.objective
    }

    /// Owner.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Governing contract ids; shared slice, no mutation API
    /// (invariants 4 and 9).
    pub fn applicable_contracts(&self) -> &[String] {
        &self.applicable_contracts
    }

    /// Input references.
    pub fn input_refs(&self) -> &[String] {
        &self.input_refs
    }

    /// Hard iteration bound (invariant 10).
    pub fn iteration_limit(&self) -> u64 {
        self.iteration_limit
    }

    /// Optional deadline.
    pub fn deadline(&self) -> Option<SystemTime> {
        self.deadline
    }

    /// Retry policy for the `FAILED -> ACTIVE` edge.
    pub fn retry_policy(&self) -> RetryPolicy {
        self.retry_policy
    }

    /// Configured stop conditions; only these can be recorded
    /// (invariant 11).
    pub fn configured_stop_conditions(&self) -> &[StopCondition] {
        &self.stop_conditions
    }

    // -- mutable state accessors ----------------------------------------

    /// Current loop state.
    pub fn current_state(&self) -> LoopState {
        self.current_state
    }

    /// Current iteration number (`0` before the first `begin_iteration`).
    pub fn iteration(&self) -> u64 {
        self.iteration
    }

    /// Ids of all recorded decisions, append-only.
    pub fn decision_refs(&self) -> &[String] {
        &self.decision_refs
    }

    /// Ids of all executed actions, append-only.
    pub fn action_refs(&self) -> &[String] {
        &self.action_refs
    }

    /// Ids of all recorded iteration outcomes, append-only.
    pub fn outcome_refs(&self) -> &[String] {
        &self.outcome_refs
    }

    /// Authority bookkeeping state.
    pub fn approval_state(&self) -> ApprovalState {
        self.approval_state
    }

    /// Terminal resolution; `Open` until a terminal state is entered.
    pub fn completion_state(&self) -> CompletionState {
        self.completion_state
    }

    /// `true` once the loop has reached a terminal state (no exits).
    pub fn is_terminal(&self) -> bool {
        self.current_state.is_terminal()
    }

    /// Retries consumed so far.
    pub fn retries_used(&self) -> u32 {
        self.retries_used
    }

    /// Retries still available under the retry policy.
    pub fn retries_remaining(&self) -> u32 {
        self.retry_policy.max_retries.saturating_sub(self.retries_used)
    }

    /// Iteration currently open (begun, outcome not yet recorded), if any.
    pub fn open_iteration(&self) -> Option<u64> {
        self.iterations
            .last()
            .filter(|it| it.outcome.is_none())
            .map(|it| it.number)
    }

    // -- transitions ------------------------------------------------------

    /// Applies one edge of the closed transition table, in this order:
    ///
    /// 1. edge must be in [`LoopState::permitted_transitions`] — else
    ///    [`LoopError::IllegalTransition`] naming `from`/`to`;
    /// 2. consequential edges (entry into `EXECUTING`, entry into a
    ///    terminal state, `FAILED -> ACTIVE` retry) require
    ///    `authority_confirmed = true` — else
    ///    [`LoopError::AuthorityNotConfirmed`] (invariant 5);
    /// 3. `FAILED -> ACTIVE` additionally requires
    ///    `retries_used < max_retries` — else
    ///    [`LoopError::RetryLimitExhausted`];
    /// 4. entry into a terminal state additionally requires a stop
    ///    condition recorded for the current iteration — else
    ///    [`LoopError::TerminationWithoutStopCondition`] (invariant 11).
    ///
    /// Terminal states have no exits, so a terminal loop can never leave
    /// `completion_state`.
    pub fn transition(
        &mut self,
        to: LoopState,
        authority_confirmed: bool,
    ) -> Result<(), LoopError> {
        let from = self.current_state;

        if !LoopState::permitted_transitions(from).contains(&to) {
            return Err(LoopError::IllegalTransition { from, to });
        }
        if Self::is_consequential(from, to) && !authority_confirmed {
            return Err(LoopError::AuthorityNotConfirmed { from, to });
        }
        if from == LoopState::Failed && to == LoopState::Active {
            if self.retries_used >= self.retry_policy.max_retries {
                return Err(LoopError::RetryLimitExhausted {
                    from,
                    to,
                    retries_used: self.retries_used,
                    max_retries: self.retry_policy.max_retries,
                });
            }
        }
        if to.is_terminal() {
            let recorded = self.iterations.last().and_then(|it| it.stop_condition);
            if recorded.is_none() {
                return Err(LoopError::TerminationWithoutStopCondition {
                    from,
                    to,
                    iteration: self.iteration,
                });
            }
        }

        self.current_state = to;
        if let Some(it) = self.iterations.last_mut() {
            it.state_path.push(to);
        }
        self.approval_state = if to == LoopState::WaitingForApproval {
            ApprovalState::Pending
        } else if authority_confirmed {
            ApprovalState::Confirmed
        } else {
            ApprovalState::NotRequired
        };
        if to.is_terminal() {
            self.completion_state = match to {
                LoopState::Completed => CompletionState::Completed,
                LoopState::Escalated => CompletionState::Escalated,
                LoopState::Cancelled => CompletionState::Cancelled,
                other => unreachable!("{other} is terminal but has no completion state"),
            };
        }
        if from == LoopState::Failed && to == LoopState::Active {
            self.retries_used += 1;
        }
        Ok(())
    }

    /// Consequential transitions (invariant 5): entry into `EXECUTING`,
    /// entry into any terminal state, and the `FAILED -> ACTIVE` retry.
    fn is_consequential(from: LoopState, to: LoopState) -> bool {
        to == LoopState::Executing
            || to.is_terminal()
            || (from == LoopState::Failed && to == LoopState::Active)
    }

    // -- iteration lifecycle ----------------------------------------------

    /// Opens the next iteration and returns its number. Only possible from
    /// `ACTIVE` (`EXECUTING -> ACTIVE` / `VERIFYING -> ACTIVE` /
    /// `LEARNING -> ACTIVE` / the `FAILED -> ACTIVE` retry all mean "next
    /// iteration"). Checks, in order:
    ///
    /// * loop not terminal ([`LoopError::TerminalLoop`]);
    /// * state is `ACTIVE` ([`LoopError::IterationNotStartableFromState`]);
    /// * invariant 12 — for iteration n >= 1, iteration n must have a
    ///   recorded outcome ([`LoopError::PreviousIterationMissingOutcome`])
    ///   with `verified = true`
    ///   ([`LoopError::PreviousIterationUnverified`]);
    /// * invariant 10 — `n + 1` must not exceed `iteration_limit`
    ///   ([`LoopError::IterationLimitReached`],
    ///   `ITERATION_LIMIT_REACHED`);
    /// * deadline must not have passed ([`LoopError::DeadlineReached`],
    ///   `DEADLINE_REACHED`).
    ///
    /// The first iteration (`n = 0 -> 1`) has no previous iteration and is
    /// gated only by the limit and the deadline.
    pub fn begin_iteration(&mut self) -> Result<u64, LoopError> {
        if self.completion_state != CompletionState::Open {
            return Err(LoopError::TerminalLoop {
                state: self.current_state,
                operation: "begin_iteration",
            });
        }
        if self.current_state != LoopState::Active {
            return Err(LoopError::IterationNotStartableFromState {
                state: self.current_state,
            });
        }
        if self.iteration >= 1 {
            let attempted = self.iteration + 1;
            // `iteration` counts `iterations` entries one-to-one.
            let previous = self
                .iterations
                .last()
                .expect("iteration >= 1 implies a recorded iteration entry");
            match &previous.outcome {
                None => {
                    return Err(LoopError::PreviousIterationMissingOutcome {
                        previous_iteration: self.iteration,
                        attempted,
                    });
                }
                Some(outcome) if !outcome.verified => {
                    return Err(LoopError::PreviousIterationUnverified {
                        previous_iteration: self.iteration,
                        attempted,
                    });
                }
                Some(_) => {}
            }
        }
        let attempted = self.iteration + 1;
        if attempted > self.iteration_limit {
            return Err(LoopError::IterationLimitReached {
                iteration_limit: self.iteration_limit,
                attempted,
            });
        }
        if let Some(deadline) = self.deadline {
            if SystemTime::now() >= deadline {
                return Err(LoopError::DeadlineReached { deadline });
            }
        }
        self.iteration = attempted;
        self.iterations.push(Iteration {
            number: attempted,
            state_path: vec![self.current_state],
            decisions: Vec::new(),
            actions: Vec::new(),
            evidence_refs: Vec::new(),
            stop_condition: None,
            outcome: None,
        });
        Ok(attempted)
    }

    // -- recording ---------------------------------------------------------

    /// Records a decision (a proposal, not an execution — invariant 6) in
    /// the open iteration and returns the immutable record.
    pub fn record_decision(
        &mut self,
        description: impl Into<String>,
    ) -> Result<DecisionRecord, LoopError> {
        let iteration = self.open_iteration_number("record_decision")?;
        self.decision_counter += 1;
        let record = DecisionRecord::new(
            format!("{}-d{}", self.loop_id, self.decision_counter),
            iteration,
            description.into(),
        );
        self.decision_refs.push(record.id().to_string());
        self.iterations
            .last_mut()
            .expect("open iteration number implies an open iteration entry")
            .decisions
            .push(record.clone());
        Ok(record)
    }

    /// Records an executed action in the open iteration. The explicit
    /// `success` flag is fixed here and can never be flipped
    /// (invariant 7); there is no other way to obtain an
    /// [`ActionRecord`] (invariant 6).
    pub fn record_action(
        &mut self,
        success: bool,
        description: impl Into<String>,
    ) -> Result<ActionRecord, LoopError> {
        let iteration = self.open_iteration_number("record_action")?;
        self.action_counter += 1;
        let record = ActionRecord::new(
            format!("{}-a{}", self.loop_id, self.action_counter),
            iteration,
            description.into(),
            success,
        );
        self.action_refs.push(record.id().to_string());
        self.iterations
            .last_mut()
            .expect("open iteration number implies an open iteration entry")
            .actions
            .push(record.clone());
        Ok(record)
    }

    /// Appends an evidence ref to the open iteration (invariant 8:
    /// append-only; no removal API exists).
    pub fn record_evidence(&mut self, evidence_ref: impl Into<String>) -> Result<(), LoopError> {
        let evidence_ref = evidence_ref.into();
        if evidence_ref.trim().is_empty() {
            return Err(LoopError::EmptyEvidenceRef);
        }
        self.open_iteration_mut("record_evidence")?
            .evidence_refs
            .push(evidence_ref);
        Ok(())
    }

    /// Records the stop condition that will justify termination
    /// (invariant 11). The condition must be one of the loop's configured
    /// stop conditions; one condition per iteration, recorded before
    /// `record_outcome` so the outcome snapshot captures it.
    pub fn record_stop_condition(&mut self, condition: StopCondition) -> Result<(), LoopError> {
        let iteration = self.open_iteration_number("record_stop_condition")?;
        if !self.stop_conditions.contains(&condition) {
            return Err(LoopError::StopConditionNotConfigured { condition });
        }
        let entry = self
            .iterations
            .last_mut()
            .expect("open iteration number implies an open iteration entry");
        if let Some(recorded) = entry.stop_condition {
            return Err(LoopError::StopConditionAlreadyRecorded {
                iteration,
                recorded,
                condition,
            });
        }
        entry.stop_condition = Some(condition);
        Ok(())
    }

    /// Closes the open iteration with an explicit outcome. The `verified`
    /// flag is fixed here and can never be flipped (invariant 7); a
    /// `verified = true` outcome is the gate for the next
    /// `begin_iteration` (invariant 12). The outcome snapshots the state
    /// path, decisions, actions, evidence refs and stop condition taken so
    /// far, and further recording into the closed iteration is refused
    /// ([`LoopError::IterationAlreadyClosed`]).
    pub fn record_outcome(&mut self, verified: bool) -> Result<IterationOutcome, LoopError> {
        let number = self.open_iteration_number("record_outcome")?;
        self.outcome_counter += 1;
        let id = format!("{}-o{}", self.loop_id, self.outcome_counter);
        let entry = self
            .iterations
            .last_mut()
            .expect("open iteration number implies an open iteration entry");
        let outcome = IterationOutcome {
            id,
            iteration: number,
            state_path: entry.state_path.clone(),
            decisions: entry.decisions.clone(),
            actions: entry.actions.clone(),
            verified,
            evidence_refs: entry.evidence_refs.clone(),
            stop_condition: entry.stop_condition,
        };
        entry.outcome = Some(outcome.clone());
        self.outcome_refs.push(outcome.id().to_string());
        Ok(outcome)
    }

    // -- history / views / report -------------------------------------------

    /// All recorded iteration outcomes, in order (append-only history).
    pub fn history(&self) -> Vec<IterationOutcome> {
        self.iterations
            .iter()
            .filter_map(|it| it.outcome.clone())
            .collect()
    }

    /// A read-only view of this loop, for embedding as a child's
    /// `spec.parent`. A point-in-time snapshot of the identity, objective,
    /// owner, contracts and state; the child can never mutate the parent
    /// through it — the parent owns the objective.
    pub fn view(&self) -> ParentView {
        ParentView {
            loop_id: self.loop_id.clone(),
            objective: self.objective.clone(),
            owner: self.owner.clone(),
            applicable_contracts: self.applicable_contracts.clone(),
            iteration_limit: self.iteration_limit,
            current_state: self.current_state,
        }
    }

    /// This loop's own parent view, `None` for a root loop.
    pub fn parent_view(&self) -> Option<ParentView> {
        self.parent.clone()
    }

    /// The 17-field record snapshot.
    pub fn record(&self) -> LoopRecord {
        LoopRecord {
            loop_id: self.loop_id.clone(),
            parent_loop_id: self.parent.as_ref().map(|p| p.loop_id.clone()),
            iteration: self.iteration,
            objective: self.objective.clone(),
            owner: self.owner.clone(),
            current_state: self.current_state,
            applicable_contracts: self.applicable_contracts.clone(),
            input_refs: self.input_refs.clone(),
            decision_refs: self.decision_refs.clone(),
            action_refs: self.action_refs.clone(),
            outcome_refs: self.outcome_refs.clone(),
            iteration_limit: self.iteration_limit,
            deadline: self.deadline,
            retry_policy: self.retry_policy,
            stop_conditions: self.stop_conditions.clone(),
            approval_state: self.approval_state,
            completion_state: self.completion_state,
        }
    }

    /// Point-in-time [`LoopReport`]: record, derived counts, history, and
    /// the last evaluation expressed with the kernel's
    /// [`ExecutionOutcome`] vocabulary (see [`Loop::last_evaluation`]).
    pub fn report(&self) -> LoopReport {
        let history = self.history();
        let iterations_completed = history.len() as u64;
        LoopReport {
            record: self.record(),
            iterations_completed,
            open_iteration: self.open_iteration(),
            retries_used: self.retries_used,
            history,
            last_evaluation: self.last_evaluation(),
        }
    }

    /// The loop's current situation in the kernel's outcome vocabulary:
    ///
    /// * `CREATED` — nothing evaluated yet (`None`);
    /// * `ACTIVE` / `EXECUTING` / `VERIFYING` / `LEARNING` — proceeding
    ///   (`ALLOW`);
    /// * `WAITING_FOR_INFORMATION` — `REQUIRE_CLARIFICATION`;
    /// * `WAITING_FOR_APPROVAL` — `REQUIRE_APPROVAL`;
    /// * `COMPLETED` — `ALLOW`;
    /// * `FAILED` — `RETRY` while retries remain, else `ABORT`;
    /// * `ESCALATED` — `ESCALATE`;
    /// * `CANCELLED` — `ABORT`.
    pub fn last_evaluation(&self) -> Option<ExecutionOutcome> {
        match self.current_state {
            LoopState::Created => None,
            LoopState::Active
            | LoopState::Executing
            | LoopState::Verifying
            | LoopState::Learning => Some(ExecutionOutcome::Allow),
            LoopState::WaitingForInformation => Some(ExecutionOutcome::RequireClarification),
            LoopState::WaitingForApproval => Some(ExecutionOutcome::RequireApproval),
            LoopState::Completed => Some(ExecutionOutcome::Allow),
            LoopState::Failed => {
                if self.retries_used < self.retry_policy.max_retries {
                    Some(ExecutionOutcome::Retry)
                } else {
                    Some(ExecutionOutcome::Abort)
                }
            }
            LoopState::Escalated => Some(ExecutionOutcome::Escalate),
            LoopState::Cancelled => Some(ExecutionOutcome::Abort),
        }
    }

    // -- internal guards -----------------------------------------------------

    /// Number of the open iteration, or the typed refusal: terminal loop,
    /// no iteration begun, or the iteration already closed by an outcome.
    fn open_iteration_number(&self, operation: &'static str) -> Result<u64, LoopError> {
        if self.completion_state != CompletionState::Open {
            return Err(LoopError::TerminalLoop {
                state: self.current_state,
                operation,
            });
        }
        match self.iterations.last() {
            None => Err(LoopError::NoOpenIteration { operation }),
            Some(it) if it.outcome.is_some() => Err(LoopError::IterationAlreadyClosed {
                iteration: it.number,
                operation,
            }),
            Some(it) => Ok(it.number),
        }
    }

    /// Mutable handle on the open iteration, with the same guards as
    /// [`Loop::open_iteration_number`].
    fn open_iteration_mut(&mut self, operation: &'static str) -> Result<&mut Iteration, LoopError> {
        if self.completion_state != CompletionState::Open {
            return Err(LoopError::TerminalLoop {
                state: self.current_state,
                operation,
            });
        }
        match self.iterations.last_mut() {
            None => Err(LoopError::NoOpenIteration { operation }),
            Some(it) if it.outcome.is_some() => Err(LoopError::IterationAlreadyClosed {
                iteration: it.number,
                operation,
            }),
            Some(it) => Ok(it),
        }
    }
}
