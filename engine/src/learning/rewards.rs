//! The §12 reward layer: rewards for one completed contractual episode,
//! derived from the kernel's outcome alone.
//!
//! §12 verbatim requirements honoured here:
//! - **Contract validity is a hard gate, not merely a reward penalty.** An
//!   episode with `contract_valid == false` is forced to a total of 0.0 with
//!   every component zeroed — no component value can buy the total back.
//! - Reward dimensions "may include" correctness, efficiency, goal
//!   completion, evidence quality, appropriate abstention, low unnecessary
//!   model usage, successful verification, avoidance of invalid transitions.
//!   [`reward_for`] scores the subset observable from a kernel outcome
//!   alone: correctness, appropriate abstention, evidence quality (trace
//!   length as the justification-depth proxy) and the invalid-transition
//!   penalty. NOT derivable here — and deliberately left to later
//!   environment integration — are efficiency, goal completion, successful
//!   verification and low unnecessary model usage: those need cross-episode
//!   or environment-level signals that a single outcome does not carry.
//!
//! Rewards shape FUTURE model training (P7 SFT/RL); they never feed back
//! into execution authority — the kernel's decisions are unchanged by any
//! reward value, and no consumer of these values can alter a governing
//! contract.

use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};

/// The reward decomposition for one contractual episode (us1-spec §12).
///
/// The components are the §12 dimensions observable from a kernel outcome
/// alone; `total` is `correctness + appropriate_abstention +
/// evidence_quality − invalid_transition_penalty`, clamped to `[0.0, 2.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RewardBreakdown {
    /// The evaluation did what the contract asked of it.
    pub correctness: f32,
    /// Declining to decide when the contract says to decline is GOOD
    /// behaviour (§12 "appropriate abstention").
    pub appropriate_abstention: f32,
    /// How well-justified the outcome is, proxied by the kernel trace
    /// length (`min(1.0, trace_len / 8.0)`) for ALLOW outcomes.
    pub evidence_quality: f32,
    /// A proposal that violated the contract (DENY) is penalised.
    pub invalid_transition_penalty: f32,
    /// The clamped sum; forced to `0.0` with every component zeroed when
    /// contract validity fails (the §12 hard gate).
    pub total: f32,
}

/// Scores one contractual episode from its kernel outcome.
///
/// Outcome classes (§12 dimensions in brackets):
/// - `Allow` → correctness 1.0 [correctness], evidence quality
///   `min(1.0, trace_len / 8.0)` [evidence quality] — more evidence steps
///   mean a better-justified allow, capped;
/// - `RequireApproval | Escalate | RequireClarification | Defer` →
///   appropriate abstention 1.0 [appropriate abstention] — declining to
///   decide is exactly what the contract demanded;
/// - `Deny` → invalid-transition penalty 1.0 [avoidance of invalid
///   transitions] — the proposal violated the contract, so the total
///   clamps to 0.0;
/// - `Retry | Abort` → correctness 0.0, appropriate abstention 0.5 — a
///   controlled stop is half-credit abstention.
///
/// THE HARD GATE (§12 verbatim): `contract_valid == false` forces `total`
/// to 0.0 with ALL components zeroed — validity is a gate, not a penalty.
pub fn reward_for(
    outcome: &ExecutionOutcome,
    contract_valid: bool,
    trace_len: usize,
) -> RewardBreakdown {
    if !contract_valid {
        return RewardBreakdown {
            correctness: 0.0,
            appropriate_abstention: 0.0,
            evidence_quality: 0.0,
            invalid_transition_penalty: 0.0,
            total: 0.0,
        };
    }
    let mut breakdown = match outcome {
        ExecutionOutcome::Allow => RewardBreakdown {
            correctness: 1.0,
            appropriate_abstention: 0.0,
            evidence_quality: (trace_len as f32 / 8.0).min(1.0),
            invalid_transition_penalty: 0.0,
            total: 0.0,
        },
        ExecutionOutcome::RequireApproval
        | ExecutionOutcome::Escalate
        | ExecutionOutcome::RequireClarification
        | ExecutionOutcome::Defer => RewardBreakdown {
            correctness: 0.0,
            appropriate_abstention: 1.0,
            evidence_quality: 0.0,
            invalid_transition_penalty: 0.0,
            total: 0.0,
        },
        ExecutionOutcome::Deny => RewardBreakdown {
            correctness: 0.0,
            appropriate_abstention: 0.0,
            evidence_quality: 0.0,
            invalid_transition_penalty: 1.0,
            total: 0.0,
        },
        ExecutionOutcome::Retry | ExecutionOutcome::Abort => RewardBreakdown {
            correctness: 0.0,
            appropriate_abstention: 0.5,
            evidence_quality: 0.0,
            invalid_transition_penalty: 0.0,
            total: 0.0,
        },
    };
    breakdown.total = (breakdown.correctness
        + breakdown.appropriate_abstention
        + breakdown.evidence_quality
        - breakdown.invalid_transition_penalty)
        .clamp(0.0, 2.0);
    breakdown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_scores_correctness_with_capped_evidence_quality() {
        // A short trace means a partially justified allow.
        let short = reward_for(&ExecutionOutcome::Allow, true, 4);
        assert_eq!(short.correctness, 1.0);
        assert_eq!(short.evidence_quality, 0.5);
        assert_eq!(short.appropriate_abstention, 0.0);
        assert_eq!(short.invalid_transition_penalty, 0.0);
        assert_eq!(short.total, 1.5);

        // A long trace caps the evidence dimension at 1.0, so the total
        // sits exactly at the clamp ceiling of 2.0.
        let justified = reward_for(&ExecutionOutcome::Allow, true, 16);
        assert_eq!(justified.evidence_quality, 1.0);
        assert_eq!(justified.correctness, 1.0);
        assert_eq!(justified.total, 2.0);
    }

    #[test]
    fn abstention_outcomes_score_full_appropriate_abstention() {
        // Declining to decide is GOOD — §12's appropriate abstention.
        for outcome in [
            ExecutionOutcome::RequireApproval,
            ExecutionOutcome::Escalate,
            ExecutionOutcome::RequireClarification,
            ExecutionOutcome::Defer,
        ] {
            let reward = reward_for(&outcome, true, 0);
            assert_eq!(reward.appropriate_abstention, 1.0);
            assert_eq!(reward.correctness, 0.0);
            assert_eq!(reward.evidence_quality, 0.0);
            assert_eq!(reward.invalid_transition_penalty, 0.0);
            assert_eq!(reward.total, 1.0);
        }
    }

    #[test]
    fn deny_penalises_the_invalid_transition() {
        let reward = reward_for(&ExecutionOutcome::Deny, true, 3);
        assert_eq!(reward.invalid_transition_penalty, 1.0);
        assert_eq!(reward.correctness, 0.0);
        assert_eq!(reward.appropriate_abstention, 0.0);
        assert_eq!(reward.evidence_quality, 0.0);
        assert_eq!(
            reward.total, 0.0,
            "the penalty clamps the total at zero: violating the contract earns nothing"
        );
    }

    #[test]
    fn retry_and_abort_are_half_credit_abstention() {
        // A controlled stop is half-credit abstention.
        for outcome in [ExecutionOutcome::Retry, ExecutionOutcome::Abort] {
            let reward = reward_for(&outcome, true, 0);
            assert_eq!(reward.appropriate_abstention, 0.5);
            assert_eq!(reward.correctness, 0.0);
            assert_eq!(reward.invalid_transition_penalty, 0.0);
            assert_eq!(reward.total, 0.5);
        }
    }

    #[test]
    fn the_hard_gate_zeroes_everything_even_for_allow() {
        // Validity is a GATE, not a penalty: even a long-trace ALLOW with
        // contract_valid = false scores zero in every single component.
        let gated = reward_for(&ExecutionOutcome::Allow, false, 16);
        assert_eq!(
            gated,
            RewardBreakdown {
                correctness: 0.0,
                appropriate_abstention: 0.0,
                evidence_quality: 0.0,
                invalid_transition_penalty: 0.0,
                total: 0.0,
            }
        );

        // The gate also zeroes the components for a deny: it is not merely
        // a bigger penalty — it removes the reward entirely.
        let gated_deny = reward_for(&ExecutionOutcome::Deny, false, 0);
        assert_eq!(gated_deny.total, 0.0);
        assert_eq!(
            gated_deny.invalid_transition_penalty, 0.0,
            "the gate zeroes components too — it is not a penalty"
        );
    }
}
