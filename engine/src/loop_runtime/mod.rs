//! Loop Contract runtime (us1-spec §11).
//!
//! [`loop_engine`] is the core module: the loop state machine (11 states,
//! closed transition table), the 17-field loop record, the append-only
//! iteration history (decisions, actions, evidence, outcomes) and the
//! typed [`LoopError`] rejections that enforce the loop invariants.

pub mod loop_engine;

#[cfg(test)]
mod loop_tests;

pub use loop_engine::{
    ActionRecord, ApprovalState, CompletionState, DecisionRecord, IterationOutcome, Loop,
    LoopError, LoopRecord, LoopReport, LoopSpec, LoopState, ParentView, RetryPolicy,
    StopCondition,
};
