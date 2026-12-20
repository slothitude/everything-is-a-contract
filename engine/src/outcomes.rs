//! Execution outcomes (us1-spec §5).
//!
//! The deterministic kernel resolves every evaluated operation to exactly
//! one explicit outcome; the set is closed (us1-spec §5: "Every outcome
//! must be explicit" — an unknown condition is not automatically true, an
//! absent permission is not permission). The enum lives beside the contract
//! language (plan.md Revision 2, decision 2) and is re-exported from the
//! crate root; the `kernel` module consumes it once built.

use serde::{Deserialize, Serialize};

/// The eight kernel execution outcomes (us1-spec §5, in listed order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionOutcome {
    /// The operation is authorised and executed.
    Allow,
    /// The operation is rejected by the kernel.
    Deny,
    /// The operation needs an approval before it may proceed.
    RequireApproval,
    /// The operation needs clarification before it may proceed.
    RequireClarification,
    /// The operation is postponed and may be taken up later.
    Defer,
    /// The operation is handed to a higher authority.
    Escalate,
    /// The operation failed transiently and must be retried.
    Retry,
    /// The operation is aborted.
    Abort,
}

impl ExecutionOutcome {
    /// All 8 outcomes, in us1-spec §5 order. `as_str` matches exhaustively
    /// over the enum without a wildcard arm, so adding a variant is a
    /// compile error until this table is extended — the completeness of
    /// this set is enforced by the type system as well as by tests.
    pub const ALL: [ExecutionOutcome; 8] = [
        ExecutionOutcome::Allow,
        ExecutionOutcome::Deny,
        ExecutionOutcome::RequireApproval,
        ExecutionOutcome::RequireClarification,
        ExecutionOutcome::Defer,
        ExecutionOutcome::Escalate,
        ExecutionOutcome::Retry,
        ExecutionOutcome::Abort,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionOutcome::Allow => "ALLOW",
            ExecutionOutcome::Deny => "DENY",
            ExecutionOutcome::RequireApproval => "REQUIRE_APPROVAL",
            ExecutionOutcome::RequireClarification => "REQUIRE_CLARIFICATION",
            ExecutionOutcome::Defer => "DEFER",
            ExecutionOutcome::Escalate => "ESCALATE",
            ExecutionOutcome::Retry => "RETRY",
            ExecutionOutcome::Abort => "ABORT",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// us1-spec §5: the outcome set is closed — exactly these 8 variants,
    /// no more and no fewer.
    #[test]
    fn execution_outcome_has_exactly_eight_variants() {
        assert_eq!(ExecutionOutcome::ALL.len(), 8);
        let names: Vec<&str> = ExecutionOutcome::ALL.iter().map(|o| o.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "ALLOW",
                "DENY",
                "REQUIRE_APPROVAL",
                "REQUIRE_CLARIFICATION",
                "DEFER",
                "ESCALATE",
                "RETRY",
                "ABORT",
            ]
        );
    }

    #[test]
    fn serde_round_trips_every_outcome() {
        for outcome in ExecutionOutcome::ALL {
            let json = serde_json::to_string(&outcome).expect("serialise");
            assert_eq!(json, format!("\"{}\"", outcome.as_str()));
            let back: ExecutionOutcome = serde_json::from_str(&json).expect("deserialise");
            assert_eq!(back, outcome);
        }
    }

    #[test]
    fn serde_rejects_outcomes_outside_the_closed_set() {
        // An invented outcome is not an outcome: every result must be
        // explicit and drawn from the us1-spec §5 set.
        assert!(serde_json::from_str::<ExecutionOutcome>("\"PROCEED\"").is_err());
        assert!(serde_json::from_str::<ExecutionOutcome>("\"require_approval\"").is_err());
    }
}
