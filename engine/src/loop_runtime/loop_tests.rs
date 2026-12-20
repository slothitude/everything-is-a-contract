//! Tests for the Loop Contract runtime ([`super::loop_engine`], us1-spec §11).
//!
//! Every test drives only the public API of [`Loop`] / [`LoopSpec`]: the
//! closed transition table, the iteration lifecycle, the append-only
//! history, the typed [`LoopError`] rejections, nested parent views and the
//! [`ExecutionOutcome`] reporting mapping. The scenarios cover the Phase 3
//! gate: a loop can progress, pause, resume, terminate and report its state
//! without losing history.

use std::time::{Duration, SystemTime};

use crate::loop_runtime::{
    ApprovalState, CompletionState, Loop, LoopError, LoopSpec, LoopState, RetryPolicy,
    StopCondition,
};
use crate::ExecutionOutcome;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Unwraps a result expected to fail, returning the typed error.
fn expect_err(result: Result<impl std::fmt::Debug, LoopError>, context: &str) -> LoopError {
    match result {
        Ok(value) => panic!("{context}: expected an error, got Ok({value:?})"),
        Err(err) => err,
    }
}

/// A spec with a generous limit, no retries, and `OBJECTIVE_COMPLETE` as
/// the only configured stop condition.
fn spec() -> LoopSpec {
    custom_spec(10, 0, vec![StopCondition::ObjectiveComplete])
}

/// A spec with an explicit iteration limit, retry policy and configured
/// stop-condition set.
fn custom_spec(limit: u64, max_retries: u32, conditions: Vec<StopCondition>) -> LoopSpec {
    let mut s = LoopSpec::new("test objective", "tester");
    s.iteration_limit = limit;
    s.retry_policy = RetryPolicy::new(max_retries);
    s.stop_conditions = conditions;
    s
}

/// A loop already transitioned into `ACTIVE` (iteration 0, nothing open).
fn activated() -> Loop {
    let mut l = Loop::new(spec()).expect("create loop");
    l.transition(LoopState::Active, false)
        .expect("CREATED -> ACTIVE");
    l
}

/// Opens the next iteration and records `OBJECTIVE_COMPLETE` on it, so a
/// terminal transition is permitted immediately afterwards.
fn begin_iteration_with_stop_condition(l: &mut Loop) -> u64 {
    let n = l.begin_iteration().expect("begin iteration");
    l.record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("record configured stop condition");
    n
}

// ---------------------------------------------------------------------------
// S1 — happy path: CREATED -> ACTIVE -> EXECUTING -> VERIFYING -> COMPLETED
// ---------------------------------------------------------------------------

#[test]
fn happy_path_progresses_to_completed_with_full_history() {
    let mut l = Loop::new(spec()).expect("create loop");
    assert_eq!(l.current_state(), LoopState::Created);
    assert_eq!(l.completion_state(), CompletionState::Open);

    l.transition(LoopState::Active, false).expect("activate");
    let iteration = l.begin_iteration().expect("begin iteration 1");
    assert_eq!(iteration, 1);
    assert_eq!(l.open_iteration(), Some(1));

    // Record a full iteration: proposal, execution, evidence, stop condition.
    let decision = l
        .record_decision("choose the safe approach")
        .expect("record decision");
    assert_eq!(decision.iteration(), 1);
    assert!(
        decision.id().starts_with(l.loop_id()) && decision.id().ends_with("-d1"),
        "decision id should be <loop_id>-d1, got {}",
        decision.id()
    );
    let action = l
        .record_action(true, "apply the safe approach")
        .expect("record action");
    assert!(action.success());
    l.record_evidence("evidence://step-1")
        .expect("record evidence");
    l.record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("record stop condition");

    // Consequential execution entry requires confirmed authority.
    l.transition(LoopState::Executing, true).expect("execute");
    assert_eq!(l.approval_state(), ApprovalState::Confirmed);
    l.transition(LoopState::Verifying, false).expect("verify");

    let outcome = l.record_outcome(true).expect("close iteration 1");
    assert_eq!(outcome.iteration(), 1);
    assert!(outcome.verified());
    assert_eq!(
        outcome.state_path(),
        &[LoopState::Active, LoopState::Executing, LoopState::Verifying]
    );
    assert_eq!(outcome.decisions().len(), 1);
    assert_eq!(outcome.actions().len(), 1);
    assert_eq!(outcome.evidence_refs(), ["evidence://step-1"]);
    assert_eq!(outcome.stop_condition(), Some(StopCondition::ObjectiveComplete));

    // Terminal entry: authority + the recorded stop condition.
    l.transition(LoopState::Completed, true)
        .expect("complete the loop");
    assert_eq!(l.current_state(), LoopState::Completed);
    assert!(l.is_terminal());
    assert_eq!(l.completion_state(), CompletionState::Completed);

    // The report reflects the finished loop without losing history.
    let report = l.report();
    assert_eq!(report.iterations_completed, 1);
    assert_eq!(report.open_iteration, None);
    assert_eq!(report.last_evaluation, Some(ExecutionOutcome::Allow));
    assert_eq!(report.history.len(), 1);

    // Terminals have no exits.
    let err = expect_err(
        l.transition(LoopState::Active, true),
        "exit from COMPLETED",
    );
    assert!(
        matches!(err, LoopError::IllegalTransition { from: LoopState::Completed, to: LoopState::Active }),
        "unexpected error: {err:?}"
    );
    let err = expect_err(l.begin_iteration(), "iterate a completed loop");
    assert!(
        matches!(err, LoopError::TerminalLoop { operation: "begin_iteration", .. }),
        "unexpected error: {err:?}"
    );
}

// ---------------------------------------------------------------------------
// S2 — pause to WAITING_FOR_INFORMATION and resume with history intact
// ---------------------------------------------------------------------------

#[test]
fn pause_to_waiting_for_information_preserves_history_and_resumes() {
    let mut l = activated();

    // Iteration 1 completes normally.
    l.begin_iteration().expect("begin iteration 1");
    let decision1 = l
        .record_decision("decide the approach")
        .expect("record decision");
    let action1 = l
        .record_action(true, "execute the approach")
        .expect("record action");
    l.record_evidence("evidence://iter-1")
        .expect("record evidence");
    l.record_outcome(true).expect("close iteration 1");

    // Pause: ACTIVE -> WAITING_FOR_INFORMATION.
    l.transition(LoopState::WaitingForInformation, false)
        .expect("pause for information");
    assert_eq!(l.current_state(), LoopState::WaitingForInformation);
    assert_eq!(
        l.last_evaluation(),
        Some(ExecutionOutcome::RequireClarification)
    );
    // No iteration is open while paused, but history stays queryable.
    assert_eq!(l.open_iteration(), None);
    assert_eq!(l.history().len(), 1);
    // begin_iteration is refused while paused.
    let err = expect_err(l.begin_iteration(), "iterate while paused");
    assert!(
        matches!(
            err,
            LoopError::IterationNotStartableFromState { state: LoopState::WaitingForInformation }
        ),
        "unexpected error: {err:?}"
    );

    // Resume: WAITING_FOR_INFORMATION -> ACTIVE, then run iteration 2.
    l.transition(LoopState::Active, false).expect("resume");
    assert_eq!(l.current_state(), LoopState::Active);
    let iteration2 = l.begin_iteration().expect("begin iteration 2");
    assert_eq!(iteration2, 2);
    let decision2 = l
        .record_decision("apply the clarification")
        .expect("record decision in iteration 2");
    assert_eq!(decision2.iteration(), 2);
    l.record_action(true, "execute with clarification")
        .expect("record action in iteration 2");
    l.record_outcome(true).expect("close iteration 2");

    // All recorded iterations are still queryable; records preserved.
    let history = l.history();
    assert_eq!(history.len(), 2, "both iterations must remain in history");
    assert_eq!(history[0].decisions(), [decision1]);
    assert_eq!(history[0].actions(), [action1]);
    assert_eq!(history[0].evidence_refs(), ["evidence://iter-1"]);
    assert_eq!(history[1].decisions(), [decision2]);
}

// ---------------------------------------------------------------------------
// S3 — iteration limit is a hard bound
// ---------------------------------------------------------------------------

#[test]
fn iteration_limit_is_a_hard_bound() {
    let mut l = Loop::new(custom_spec(2, 0, vec![StopCondition::ObjectiveComplete]))
        .expect("create loop");
    l.transition(LoopState::Active, false).expect("activate");

    l.begin_iteration().expect("begin iteration 1");
    l.record_outcome(true).expect("close iteration 1");
    l.begin_iteration().expect("begin iteration 2");
    l.record_outcome(true).expect("close iteration 2");

    let err = expect_err(l.begin_iteration(), "begin a third iteration");
    assert!(
        matches!(
            err,
            LoopError::IterationLimitReached { iteration_limit: 2, attempted: 3 }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.iteration(), 2, "the refused iteration must not open");
}

// ---------------------------------------------------------------------------
// S4 — illegal transitions are rejected with a typed error
// ---------------------------------------------------------------------------

#[test]
fn illegal_transition_created_to_executing_is_rejected() {
    let mut l = activated();
    // Force the state back to CREATED is impossible; use a fresh loop.
    let mut fresh = Loop::new(spec()).expect("create loop");
    let err = expect_err(
        fresh.transition(LoopState::Executing, true),
        "CREATED -> EXECUTING directly",
    );
    assert!(
        matches!(
            err,
            LoopError::IllegalTransition { from: LoopState::Created, to: LoopState::Executing }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(fresh.current_state(), LoopState::Created);

    // A wrong edge from ACTIVE is equally refused, e.g. ACTIVE -> VERIFYING.
    let err = expect_err(l.transition(LoopState::Verifying, false), "ACTIVE -> VERIFYING");
    assert!(
        matches!(
            err,
            LoopError::IllegalTransition { from: LoopState::Active, to: LoopState::Verifying }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.current_state(), LoopState::Active);
}

// ---------------------------------------------------------------------------
// S5 — failed actions / unverified outcomes keep their fixed flags
// ---------------------------------------------------------------------------

#[test]
fn failed_action_and_unverified_outcome_flags_are_fixed() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");
    let failed = l
        .record_action(false, "the risky step failed")
        .expect("record failed action");
    assert!(!failed.success(), "a failed action must record success=false");
    let ok = l
        .record_action(true, "the retrying step succeeded")
        .expect("record successful action");
    assert!(ok.success());

    let outcome = l.record_outcome(false).expect("close iteration unverified");
    assert!(!outcome.verified(), "the outcome must keep verified=false");
    assert_eq!(outcome.actions()[0].success(), false);
    assert_eq!(outcome.actions()[1].success(), true);

    // The history snapshot keeps the same flags; no API exists to flip them.
    let history = l.history();
    assert_eq!(history.len(), 1);
    assert!(!history[0].verified());
    assert!(!history[0].actions()[0].success());
    assert!(history[0].actions()[1].success());
}

// ---------------------------------------------------------------------------
// S6 — authority gate on entry into EXECUTING
// ---------------------------------------------------------------------------

#[test]
fn entering_executing_requires_confirmed_authority() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");

    let err = expect_err(
        l.transition(LoopState::Executing, false),
        "execute without confirmed authority",
    );
    assert!(
        matches!(
            err,
            LoopError::AuthorityNotConfirmed { from: LoopState::Active, to: LoopState::Executing }
        ),
        "unexpected error: {err:?}"
    );
    // The refused transition must not move the loop.
    assert_eq!(l.current_state(), LoopState::Active);
    assert_eq!(l.approval_state(), ApprovalState::NotRequired);

    // The retry with confirmed authority succeeds.
    l.transition(LoopState::Executing, true)
        .expect("execute with confirmed authority");
    assert_eq!(l.current_state(), LoopState::Executing);
    assert_eq!(l.approval_state(), ApprovalState::Confirmed);
}

// ---------------------------------------------------------------------------
// S7 — terminal entry requires a recorded stop condition
// ---------------------------------------------------------------------------

#[test]
fn terminal_transition_without_stop_condition_is_refused() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");

    // Authority is confirmed, but no stop condition has been recorded yet.
    let err = expect_err(
        l.transition(LoopState::Completed, true),
        "terminate without a recorded stop condition",
    );
    assert!(
        matches!(
            err,
            LoopError::TerminationWithoutStopCondition {
                from: LoopState::Active,
                to: LoopState::Completed,
                iteration: 1
            }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.current_state(), LoopState::Active);
    assert_eq!(l.completion_state(), CompletionState::Open);

    // Recording the configured condition (before the outcome, per the
    // iteration recipe) makes the same edge legal.
    l.record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("record stop condition");
    l.record_outcome(true).expect("close iteration 1");
    l.transition(LoopState::Completed, true)
        .expect("terminate with the recorded stop condition");
    assert_eq!(l.completion_state(), CompletionState::Completed);
    assert_eq!(l.history().len(), 1, "the terminated loop keeps its history");
}

// ---------------------------------------------------------------------------
// S7b — only configured stop conditions can be recorded
// ---------------------------------------------------------------------------

#[test]
fn unconfigured_stop_condition_is_refused() {
    let mut l = activated();
    assert_eq!(l.configured_stop_conditions(), [StopCondition::ObjectiveComplete]);
    l.begin_iteration().expect("begin iteration 1");

    let err = expect_err(
        l.record_stop_condition(StopCondition::DeadlineReached),
        "record an unconfigured stop condition",
    );
    assert!(
        matches!(
            err,
            LoopError::StopConditionNotConfigured { condition: StopCondition::DeadlineReached }
        ),
        "unexpected error: {err:?}"
    );
    // The configured condition is accepted.
    l.record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("record the configured stop condition");
}

/// One stop condition per iteration; it cannot be replaced.
#[test]
fn stop_condition_cannot_be_replaced_within_one_iteration() {
    let mut l = Loop::new(custom_spec(
        10,
        0,
        vec![StopCondition::ObjectiveComplete, StopCondition::IterationLimitReached],
    ))
    .expect("create loop");
    l.transition(LoopState::Active, false).expect("activate");
    l.begin_iteration().expect("begin iteration 1");
    l.record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("record the first stop condition");

    let err = expect_err(
        l.record_stop_condition(StopCondition::IterationLimitReached),
        "replace the recorded stop condition",
    );
    assert!(
        matches!(
            err,
            LoopError::StopConditionAlreadyRecorded {
                iteration: 1,
                recorded: StopCondition::ObjectiveComplete,
                condition: StopCondition::IterationLimitReached,
            }
        ),
        "unexpected error: {err:?}"
    );
}

// ---------------------------------------------------------------------------
// S8 — nested loops: child records the parent, parent stays untouched
// ---------------------------------------------------------------------------

#[test]
fn nested_child_records_parent_loop_id_and_parent_is_unchanged() {
    let mut parent_spec = LoopSpec::new("parent objective", "parent-owner");
    parent_spec.applicable_contracts = vec!["contract-a".to_string()];
    parent_spec.iteration_limit = 5;
    let mut parent = Loop::new(parent_spec).expect("create parent");
    parent.transition(LoopState::Active, false).expect("activate parent");
    let parent_report_before = parent.report();

    // Child is built from the parent's read-only view.
    let view = parent.view();
    assert_eq!(view.loop_id, parent.loop_id());
    assert_eq!(view.objective, "parent objective");
    assert_eq!(view.current_state, LoopState::Active);
    let mut child_spec = LoopSpec::new("child objective", "child-owner");
    child_spec.stop_conditions = vec![StopCondition::ObjectiveComplete];
    child_spec.parent = Some(view);
    let mut child = Loop::new(child_spec).expect("create child");
    child.transition(LoopState::Active, false)
        .expect("activate child");

    assert_ne!(child.loop_id(), parent.loop_id());
    assert_eq!(child.parent_loop_id(), Some(parent.loop_id()));

    // Child work: a full recorded iteration.
    child.begin_iteration().expect("child begins iteration 1");
    child
        .record_decision("child decides")
        .expect("child records a decision");
    child
        .record_action(true, "child acts")
        .expect("child records an action");
    child
        .record_stop_condition(StopCondition::ObjectiveComplete)
        .expect("child records a stop condition");
    let outcome = child.record_outcome(true).expect("child closes iteration 1");

    // The child's record carries the parent loop id.
    let child_record = child.record();
    assert_eq!(child_record.parent_loop_id, Some(parent.loop_id().to_string()));
    assert_eq!(outcome.iteration(), 1);

    // The parent is untouched: same objective, same report snapshot.
    assert_eq!(parent.objective(), "parent objective");
    assert_eq!(parent.report(), parent_report_before);
}

// ---------------------------------------------------------------------------
// S9 — invariant 12: previous iteration must exist, with a verified outcome
// ---------------------------------------------------------------------------

#[test]
fn begin_iteration_without_previous_outcome_is_refused() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");
    l.record_decision("work done, no outcome recorded")
        .expect("record decision");
    // Iteration 1 is open without an outcome; the state is still ACTIVE.
    let err = expect_err(l.begin_iteration(), "begin iteration 2 without closing 1");
    assert!(
        matches!(
            err,
            LoopError::PreviousIterationMissingOutcome { previous_iteration: 1, attempted: 2 }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.iteration(), 1, "the refused iteration must not open");
}

#[test]
fn begin_iteration_with_unverified_previous_outcome_is_refused() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");
    l.record_outcome(false).expect("close iteration 1 unverified");
    // Return to ACTIVE as if starting the next iteration.
    l.transition(LoopState::Executing, true).expect("execute");
    l.transition(LoopState::Active, false).expect("next iteration");

    let err = expect_err(l.begin_iteration(), "begin iteration 2 after unverified 1");
    assert!(
        matches!(
            err,
            LoopError::PreviousIterationUnverified { previous_iteration: 1, attempted: 2 }
        ),
        "unexpected error: {err:?}"
    );
}

// ---------------------------------------------------------------------------
// S10 — retry policy on the FAILED -> ACTIVE edge
// ---------------------------------------------------------------------------

#[test]
fn default_retry_policy_refuses_failed_to_active_retry() {
    let mut l = activated(); // RetryPolicy::default() = 0 retries
    l.begin_iteration().expect("begin iteration 1");
    l.record_outcome(true).expect("close iteration 1");
    l.transition(LoopState::Failed, false).expect("fail the iteration");
    assert_eq!(l.last_evaluation(), Some(ExecutionOutcome::Abort));

    let err = expect_err(
        l.transition(LoopState::Active, true),
        "retry with zero retries allowed",
    );
    assert!(
        matches!(
            err,
            LoopError::RetryLimitExhausted {
                from: LoopState::Failed,
                to: LoopState::Active,
                retries_used: 0,
                max_retries: 0
            }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.current_state(), LoopState::Failed);
    assert_eq!(l.retries_used(), 0);
}

#[test]
fn retry_policy_of_one_permits_single_retry_then_exhausts() {
    let mut l = Loop::new(custom_spec(5, 1, vec![StopCondition::ObjectiveComplete]))
        .expect("create loop");
    l.transition(LoopState::Active, false).expect("activate");

    // Iteration 1 fails: the recorded failure is verified (evidence holds),
    // so invariant 12 permits the retried iteration.
    l.begin_iteration().expect("begin iteration 1");
    let action = l
        .record_action(false, "the step failed")
        .expect("record failed action");
    assert!(!action.success());
    l.record_outcome(true).expect("close iteration 1 (failure verified)");
    l.transition(LoopState::Failed, false).expect("fail the iteration");
    assert_eq!(l.last_evaluation(), Some(ExecutionOutcome::Retry));

    // The retry edge is consequential: it needs confirmed authority too.
    let err = expect_err(
        l.transition(LoopState::Active, false),
        "retry without confirmed authority",
    );
    assert!(
        matches!(err, LoopError::AuthorityNotConfirmed { from: LoopState::Failed, to: LoopState::Active }),
        "unexpected error: {err:?}"
    );

    // With authority the first retry succeeds and is counted.
    l.transition(LoopState::Active, true).expect("first retry");
    assert_eq!(l.retries_used(), 1);
    assert_eq!(l.retries_remaining(), 0);

    // Iteration 2 fails as well; the policy of one retry is now exhausted.
    l.begin_iteration().expect("begin iteration 2");
    l.record_outcome(true).expect("close iteration 2");
    l.transition(LoopState::Failed, false).expect("fail iteration 2");
    let err = expect_err(
        l.transition(LoopState::Active, true),
        "second retry beyond the policy",
    );
    assert!(
        matches!(
            err,
            LoopError::RetryLimitExhausted {
                from: LoopState::Failed,
                to: LoopState::Active,
                retries_used: 1,
                max_retries: 1
            }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.retries_used(), 1, "a refused retry must not consume one");
}

// ---------------------------------------------------------------------------
// S11 — deadline enforcement
// ---------------------------------------------------------------------------

#[test]
fn past_deadline_refuses_new_iteration_but_future_deadline_allows_it() {
    // A deadline in the past (the epoch) refuses the very first iteration.
    let mut overdue_spec = spec();
    overdue_spec.deadline = Some(SystemTime::UNIX_EPOCH);
    let mut overdue = Loop::new(overdue_spec).expect("create overdue loop");
    overdue.transition(LoopState::Active, false).expect("activate");
    let err = expect_err(overdue.begin_iteration(), "iterate past the deadline");
    assert!(
        matches!(
            err,
            LoopError::DeadlineReached { deadline } if deadline == SystemTime::UNIX_EPOCH
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(overdue.iteration(), 0);

    // A deadline in the future still permits the iteration.
    let mut future_spec = spec();
    future_spec.deadline = Some(SystemTime::now() + Duration::from_secs(3600));
    let mut future = Loop::new(future_spec).expect("create future-deadline loop");
    future.transition(LoopState::Active, false).expect("activate");
    assert_eq!(future.begin_iteration().expect("begin iteration 1"), 1);
}

// ---------------------------------------------------------------------------
// S12 — ExecutionOutcome mapping
// ---------------------------------------------------------------------------

#[test]
fn last_evaluation_maps_states_to_kernel_outcomes() {
    // CREATED: nothing evaluated yet.
    let fresh = Loop::new(spec()).expect("create loop");
    assert_eq!(fresh.last_evaluation(), None);

    // RUNNING states map to ALLOW.
    let mut running = activated();
    assert_eq!(running.last_evaluation(), Some(ExecutionOutcome::Allow));
    running.transition(LoopState::Executing, true).expect("execute");
    assert_eq!(running.last_evaluation(), Some(ExecutionOutcome::Allow));
    running.transition(LoopState::Verifying, false).expect("verify");
    assert_eq!(running.last_evaluation(), Some(ExecutionOutcome::Allow));
    running.transition(LoopState::Active, false).expect("back to active");
    running.transition(LoopState::Learning, false).expect("learn");
    assert_eq!(running.last_evaluation(), Some(ExecutionOutcome::Allow));

    // WAITING_FOR_INFORMATION -> REQUIRE_CLARIFICATION.
    let mut clarifying = activated();
    clarifying
        .transition(LoopState::WaitingForInformation, false)
        .expect("pause for information");
    assert_eq!(
        clarifying.last_evaluation(),
        Some(ExecutionOutcome::RequireClarification)
    );

    // WAITING_FOR_APPROVAL -> REQUIRE_APPROVAL.
    let mut approving = activated();
    approving
        .transition(LoopState::WaitingForApproval, false)
        .expect("pause for approval");
    assert_eq!(approving.last_evaluation(), Some(ExecutionOutcome::RequireApproval));
    assert_eq!(approving.approval_state(), ApprovalState::Pending);

    // FAILED with retries remaining -> RETRY.
    let mut retrying = Loop::new(custom_spec(10, 1, vec![StopCondition::ObjectiveComplete]))
        .expect("create loop");
    retrying.transition(LoopState::Active, false).expect("activate");
    retrying.transition(LoopState::Failed, false).expect("fail");
    assert_eq!(retrying.last_evaluation(), Some(ExecutionOutcome::Retry));

    // FAILED with retries exhausted -> ABORT (covered fully in S10; the
    // default policy loop below asserts the mapping again).
    let mut aborted = activated();
    aborted.transition(LoopState::Failed, false).expect("fail");
    assert_eq!(aborted.last_evaluation(), Some(ExecutionOutcome::Abort));

    // ESCALATED -> ESCALATE.
    let mut escalating = activated();
    begin_iteration_with_stop_condition(&mut escalating);
    escalating
        .transition(LoopState::Escalated, true)
        .expect("escalate");
    assert_eq!(escalating.last_evaluation(), Some(ExecutionOutcome::Escalate));
    assert_eq!(escalating.completion_state(), CompletionState::Escalated);

    // CANCELLED -> ABORT.
    let mut cancelling = activated();
    begin_iteration_with_stop_condition(&mut cancelling);
    cancelling
        .transition(LoopState::Cancelled, true)
        .expect("cancel");
    assert_eq!(cancelling.last_evaluation(), Some(ExecutionOutcome::Abort));
    assert_eq!(cancelling.completion_state(), CompletionState::Cancelled);
}

// ---------------------------------------------------------------------------
// S13 — recording guards: NoOpenIteration / IterationAlreadyClosed
// ---------------------------------------------------------------------------

#[test]
fn recording_without_open_iteration_is_refused() {
    let mut l = activated();
    assert_eq!(l.open_iteration(), None);

    let err = expect_err(l.record_decision("too early"), "decision without iteration");
    assert!(
        matches!(err, LoopError::NoOpenIteration { operation: "record_decision" }),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_action(true, "too early"),
        "action without iteration",
    );
    assert!(
        matches!(err, LoopError::NoOpenIteration { operation: "record_action" }),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_evidence("evidence://too-early"),
        "evidence without iteration",
    );
    assert!(
        matches!(err, LoopError::NoOpenIteration { operation: "record_evidence" }),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_stop_condition(StopCondition::ObjectiveComplete),
        "stop condition without iteration",
    );
    assert!(
        matches!(err, LoopError::NoOpenIteration { operation: "record_stop_condition" }),
        "unexpected error: {err:?}"
    );
    let err = expect_err(l.record_outcome(true), "outcome without iteration");
    assert!(
        matches!(err, LoopError::NoOpenIteration { operation: "record_outcome" }),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.history(), Vec::new(), "nothing may have been recorded");
}

#[test]
fn recording_after_recorded_outcome_is_refused() {
    let mut l = activated();
    l.begin_iteration().expect("begin iteration 1");
    l.record_outcome(true).expect("close iteration 1");
    assert_eq!(l.open_iteration(), None);

    let err = expect_err(l.record_decision("too late"), "decision after close");
    assert!(
        matches!(
            err,
            LoopError::IterationAlreadyClosed { iteration: 1, operation: "record_decision" }
        ),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_action(true, "too late"),
        "action after close",
    );
    assert!(
        matches!(
            err,
            LoopError::IterationAlreadyClosed { iteration: 1, operation: "record_action" }
        ),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_evidence("evidence://too-late"),
        "evidence after close",
    );
    assert!(
        matches!(
            err,
            LoopError::IterationAlreadyClosed { iteration: 1, operation: "record_evidence" }
        ),
        "unexpected error: {err:?}"
    );
    let err = expect_err(
        l.record_stop_condition(StopCondition::ObjectiveComplete),
        "stop condition after close",
    );
    assert!(
        matches!(
            err,
            LoopError::IterationAlreadyClosed { iteration: 1, operation: "record_stop_condition" }
        ),
        "unexpected error: {err:?}"
    );
    let err = expect_err(l.record_outcome(true), "second outcome after close");
    assert!(
        matches!(
            err,
            LoopError::IterationAlreadyClosed { iteration: 1, operation: "record_outcome" }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(l.history().len(), 1, "the refusal must not append records");
}

// ---------------------------------------------------------------------------
// S14 — LoopSpec defaults and the empty-objective rejection
// ---------------------------------------------------------------------------

#[test]
fn spec_defaults_match_and_empty_objective_is_rejected() {
    let s = LoopSpec::new("build the thing", "alice");
    assert_eq!(s.objective, "build the thing");
    assert_eq!(s.owner, "alice");
    assert!(s.applicable_contracts.is_empty());
    assert!(s.input_refs.is_empty());
    assert_eq!(s.iteration_limit, 1);
    assert_eq!(s.retry_policy, RetryPolicy::default());
    assert_eq!(s.retry_policy.max_retries, 0);
    assert_eq!(s.deadline, None);
    assert!(s.stop_conditions.is_empty());
    assert_eq!(s.parent, None);

    // A default loop is CREATED at iteration 0 with an open completion.
    let l = Loop::new(s).expect("create loop");
    assert_eq!(l.current_state(), LoopState::Created);
    assert_eq!(l.iteration(), 0);
    assert_eq!(l.completion_state(), CompletionState::Open);
    assert_eq!(l.approval_state(), ApprovalState::NotRequired);
    assert_eq!(l.parent_loop_id(), None);
    assert_eq!(l.iteration_limit(), 1);
    assert_eq!(l.retry_policy(), RetryPolicy::default());
    assert_eq!(l.deadline(), None);
    assert_eq!(l.objective(), "build the thing");
    assert_eq!(l.owner(), "alice");

    // Empty and whitespace-only objectives are refused (invariant 1).
    let err = expect_err(Loop::new(LoopSpec::new("", "alice")), "empty objective");
    assert!(matches!(err, LoopError::EmptyObjective), "unexpected error: {err:?}");
    let err = expect_err(
        Loop::new(LoopSpec::new("   ", "alice")),
        "whitespace-only objective",
    );
    assert!(matches!(err, LoopError::EmptyObjective), "unexpected error: {err:?}");
}
