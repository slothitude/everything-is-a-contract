//! Contract lifecycle (spec.md §3.2).
//!
//! `DRAFT → REVIEW → APPROVED → ACTIVE → SUSPENDED / EXPIRED / REVOKED → ARCHIVED`
//!
//! Transitions require defined authority (spec §3.2). Models may propose
//! changes; they cannot automatically approve changes outside their
//! authority. Every legal transition is recorded with the authority that
//! performed it; every illegal transition is rejected with a typed error.

use crate::error::{EicError, EicResult};
use serde::{Deserialize, Serialize};

/// Lifecycle states (spec §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LifecycleState {
    Draft,
    Review,
    Approved,
    Active,
    Suspended,
    Expired,
    Revoked,
    Archived,
}

impl LifecycleState {
    /// All 8 states, in lifecycle order.
    pub const ALL: [LifecycleState; 8] = [
        LifecycleState::Draft,
        LifecycleState::Review,
        LifecycleState::Approved,
        LifecycleState::Active,
        LifecycleState::Suspended,
        LifecycleState::Expired,
        LifecycleState::Revoked,
        LifecycleState::Archived,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            LifecycleState::Draft => "DRAFT",
            LifecycleState::Review => "REVIEW",
            LifecycleState::Approved => "APPROVED",
            LifecycleState::Active => "ACTIVE",
            LifecycleState::Suspended => "SUSPENDED",
            LifecycleState::Expired => "EXPIRED",
            LifecycleState::Revoked => "REVOKED",
            LifecycleState::Archived => "ARCHIVED",
        }
    }

    /// True when no further transitions are possible.
    pub fn is_terminal(self) -> bool {
        self == LifecycleState::Archived
    }
}

/// Authority roles permitted to perform lifecycle transitions
/// (spec §3.2: "Transitions require defined authority").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuthorityRole {
    /// Responsible authority for the contract (owner field).
    Owner,
    /// Approving authority (review outcomes).
    Approver,
    /// Day-to-day operating authority.
    Operator,
    /// Safety authority with revocation powers.
    SafetyOfficer,
    /// The deterministic engine itself (e.g. expiry on a clock condition).
    System,
}

impl AuthorityRole {
    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthorityRole::Owner => "OWNER",
            AuthorityRole::Approver => "APPROVER",
            AuthorityRole::Operator => "OPERATOR",
            AuthorityRole::SafetyOfficer => "SAFETY_OFFICER",
            AuthorityRole::System => "SYSTEM",
        }
    }
}

/// One permitted transition and the authority it requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionRule {
    pub from: LifecycleState,
    pub to: LifecycleState,
    pub required_authority: AuthorityRole,
}

/// The permitted-transition table (spec §3.2 diagram, including the plural
/// branch: ACTIVE can go to SUSPENDED, EXPIRED or REVOKED).
pub fn permitted_transitions() -> &'static [TransitionRule] {
    &[
        TransitionRule {
            from: LifecycleState::Draft,
            to: LifecycleState::Review,
            required_authority: AuthorityRole::Owner,
        },
        TransitionRule {
            from: LifecycleState::Review,
            to: LifecycleState::Approved,
            required_authority: AuthorityRole::Approver,
        },
        TransitionRule {
            from: LifecycleState::Approved,
            to: LifecycleState::Active,
            required_authority: AuthorityRole::Owner,
        },
        TransitionRule {
            from: LifecycleState::Active,
            to: LifecycleState::Suspended,
            required_authority: AuthorityRole::Operator,
        },
        TransitionRule {
            from: LifecycleState::Active,
            to: LifecycleState::Expired,
            required_authority: AuthorityRole::System,
        },
        TransitionRule {
            from: LifecycleState::Active,
            to: LifecycleState::Revoked,
            required_authority: AuthorityRole::Owner,
        },
        TransitionRule {
            from: LifecycleState::Suspended,
            to: LifecycleState::Archived,
            required_authority: AuthorityRole::Owner,
        },
        TransitionRule {
            from: LifecycleState::Expired,
            to: LifecycleState::Archived,
            required_authority: AuthorityRole::System,
        },
        TransitionRule {
            from: LifecycleState::Revoked,
            to: LifecycleState::Archived,
            required_authority: AuthorityRole::Owner,
        },
    ]
}

/// Look up the rule for a transition, if it is permitted.
pub fn transition_rule(
    from: LifecycleState,
    to: LifecycleState,
) -> Option<&'static TransitionRule> {
    permitted_transitions().iter().find(|r| r.from == from && r.to == to)
}

/// A recorded lifecycle transition (spec §3.2: transitions record authority).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionRecord {
    pub from: LifecycleState,
    pub to: LifecycleState,
    pub authority: AuthorityRole,
    pub actor: String,
    pub recorded_at: Option<String>,
}

/// Current status plus the recorded transition history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lifecycle {
    pub current_state: LifecycleState,
    pub history: Vec<TransitionRecord>,
}

impl Lifecycle {
    /// A fresh contract starts as DRAFT with no transitions recorded.
    pub fn new_draft() -> Self {
        Lifecycle {
            current_state: LifecycleState::Draft,
            history: Vec::new(),
        }
    }

    /// Whether a transition is permitted from the current state.
    pub fn can_transition(&self, to: LifecycleState) -> bool {
        transition_rule(self.current_state, to).is_some()
    }

    /// The authority required for a transition from the current state.
    pub fn required_authority(&self, to: LifecycleState) -> Option<AuthorityRole> {
        transition_rule(self.current_state, to).map(|r| r.required_authority)
    }

    /// Perform a transition, enforcing the transition table and the
    /// required authority, and record it.
    ///
    /// Illegal transitions are rejected with [`EicError::IllegalTransition`];
    /// legal transitions attempted without the required authority are
    /// rejected with [`EicError::UnauthorisedTransition`].
    pub fn transition(
        &mut self,
        to: LifecycleState,
        authority: AuthorityRole,
        actor: &str,
        recorded_at: Option<&str>,
    ) -> EicResult<TransitionRecord> {
        let from = self.current_state;
        let rule = transition_rule(from, to).ok_or(EicError::IllegalTransition {
            from: from.as_str().to_string(),
            to: to.as_str().to_string(),
        })?;
        if rule.required_authority != authority {
            return Err(EicError::UnauthorisedTransition {
                from: from.as_str().to_string(),
                to: to.as_str().to_string(),
                required: rule.required_authority,
                actual: authority,
            });
        }
        if actor.trim().is_empty() {
            return Err(EicError::InvalidContract {
                contract_id: String::from("<transition>"),
                reason: "transition actor must be a non-empty identity".to_string(),
            });
        }
        let record = TransitionRecord {
            from,
            to,
            authority,
            actor: actor.to_string(),
            recorded_at: recorded_at.map(|s| s.to_string()),
        };
        self.history.push(record.clone());
        self.current_state = to;
        Ok(record)
    }

    /// Structural validation of a lifecycle read from JSON:
    ///
    /// - every history record must itself be a permitted transition;
    /// - the history must form one contiguous chain
    ///   (`record[i+1].from == record[i].to`);
    /// - the chain must end at `current_state`.
    ///
    /// An empty history is accepted (imported contract of unknown provenance).
    pub fn validate(&self) -> EicResult<()> {
        let mut previous: Option<LifecycleState> = None;
        for record in &self.history {
            if transition_rule(record.from, record.to).is_none() {
                return Err(EicError::IllegalTransition {
                    from: record.from.as_str().to_string(),
                    to: record.to.as_str().to_string(),
                });
            }
            if record.actor.trim().is_empty() {
                return Err(EicError::InvalidContract {
                    contract_id: String::from("<lifecycle>"),
                    reason: "history record actor must be non-empty".to_string(),
                });
            }
            if let Some(prev) = previous {
                if prev != record.from {
                    return Err(EicError::InvalidContract {
                        contract_id: String::from("<lifecycle>"),
                        reason: format!(
                            "history is not contiguous: record starts at {} but previous record ended at {}",
                            record.from.as_str(),
                            prev.as_str()
                        ),
                    });
                }
            }
            previous = Some(record.to);
        }
        if let Some(last) = self.history.last() {
            if last.to != self.current_state {
                return Err(EicError::InvalidContract {
                    contract_id: String::from("<lifecycle>"),
                    reason: format!(
                        "history ends at {} but current_state is {}",
                        last.to.as_str(),
                        self.current_state.as_str()
                    ),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec §3.2 has exactly 8 states.
    #[test]
    fn lifecycle_has_exactly_eight_states() {
        assert_eq!(LifecycleState::ALL.len(), 8);
    }

    #[test]
    fn legal_walk_through_the_whole_lifecycle_succeeds() {
        let mut lc = Lifecycle::new_draft();
        assert_eq!(lc.current_state, LifecycleState::Draft);

        lc.transition(LifecycleState::Review, AuthorityRole::Owner, "contract-owner", None)
            .expect("DRAFT -> REVIEW");
        lc.transition(
            LifecycleState::Approved,
            AuthorityRole::Approver,
            "approver-1",
            Some("2026-12-20T00:00:00Z"),
        )
        .expect("REVIEW -> APPROVED");
        lc.transition(LifecycleState::Active, AuthorityRole::Owner, "contract-owner", None)
            .expect("APPROVED -> ACTIVE");
        lc.transition(
            LifecycleState::Suspended,
            AuthorityRole::Operator,
            "ops-1",
            None,
        )
        .expect("ACTIVE -> SUSPENDED");
        lc.transition(
            LifecycleState::Archived,
            AuthorityRole::Owner,
            "contract-owner",
            None,
        )
        .expect("SUSPENDED -> ARCHIVED");

        assert_eq!(lc.current_state, LifecycleState::Archived);
        assert!(lc.current_state.is_terminal());
        assert_eq!(lc.history.len(), 5);
        // Each transition records its authority.
        assert_eq!(lc.history[1].authority, AuthorityRole::Approver);
    }

    /// spec §3.2 plural branch: ACTIVE can go to SUSPENDED, EXPIRED or REVOKED.
    #[test]
    fn active_has_three_exits() {
        let active = Lifecycle {
            current_state: LifecycleState::Active,
            history: Vec::new(),
        };
        assert!(active.can_transition(LifecycleState::Suspended));
        assert!(active.can_transition(LifecycleState::Expired));
        assert!(active.can_transition(LifecycleState::Revoked));
        assert_eq!(active.required_authority(LifecycleState::Expired), Some(AuthorityRole::System));
        assert_eq!(active.required_authority(LifecycleState::Revoked), Some(AuthorityRole::Owner));
    }

    #[test]
    fn expired_and_revoked_both_reach_archived() {
        assert!(transition_rule(LifecycleState::Expired, LifecycleState::Archived).is_some());
        assert!(transition_rule(LifecycleState::Revoked, LifecycleState::Archived).is_some());
        assert!(transition_rule(LifecycleState::Suspended, LifecycleState::Archived).is_some());
    }

    #[test]
    fn illegal_transitions_are_rejected_with_typed_error() {
        let mut lc = Lifecycle::new_draft();

        // Skipping stages is illegal.
        let err = lc
            .transition(LifecycleState::Active, AuthorityRole::Owner, "contract-owner", None)
            .expect_err("DRAFT -> ACTIVE must be illegal");
        assert!(matches!(err, EicError::IllegalTransition { .. }));

        // Terminal states have no exits.
        let mut archived = Lifecycle {
            current_state: LifecycleState::Archived,
            history: Vec::new(),
        };
        let err = archived
            .transition(LifecycleState::Draft, AuthorityRole::System, "system", None)
            .expect_err("ARCHIVED must be terminal");
        assert!(matches!(err, EicError::IllegalTransition { from, to } if from == "ARCHIVED" && to == "DRAFT"));

        // Direct ACTIVE -> ARCHIVED bypasses the diagram.
        let mut active = Lifecycle {
            current_state: LifecycleState::Active,
            history: Vec::new(),
        };
        assert!(active.transition(LifecycleState::Archived, AuthorityRole::Owner, "x", None).is_err());
        // No state may transition to itself.
        assert!(active.transition(LifecycleState::Active, AuthorityRole::Owner, "x", None).is_err());
    }

    #[test]
    fn unauthorised_legal_transition_is_rejected() {
        // REVIEW -> APPROVED is legal, but only for the APPROVER.
        let mut lc = Lifecycle {
            current_state: LifecycleState::Review,
            history: Vec::new(),
        };
        let err = lc
            .transition(LifecycleState::Approved, AuthorityRole::Operator, "ops-1", None)
            .expect_err("OPERATOR cannot approve");
        assert!(
            matches!(err, EicError::UnauthorisedTransition { required: AuthorityRole::Approver, actual: AuthorityRole::Operator, .. }),
            "wrong error: {err:?}"
        );
        // The state must not have changed.
        assert_eq!(lc.current_state, LifecycleState::Review);
        assert!(lc.history.is_empty());
    }

    #[test]
    fn validate_accepts_contiguous_history_and_rejects_broken_chains() {
        let good = Lifecycle {
            current_state: LifecycleState::Active,
            history: vec![
                TransitionRecord {
                    from: LifecycleState::Draft,
                    to: LifecycleState::Review,
                    authority: AuthorityRole::Owner,
                    actor: "owner".to_string(),
                    recorded_at: None,
                },
                TransitionRecord {
                    from: LifecycleState::Review,
                    to: LifecycleState::Approved,
                    authority: AuthorityRole::Approver,
                    actor: "approver".to_string(),
                    recorded_at: None,
                },
                TransitionRecord {
                    from: LifecycleState::Approved,
                    to: LifecycleState::Active,
                    authority: AuthorityRole::Owner,
                    actor: "owner".to_string(),
                    recorded_at: None,
                },
            ],
        };
        assert!(good.validate().is_ok());

        // Chain broken: second record does not start where the first ended.
        let mut broken = good.clone();
        broken.history[1].from = LifecycleState::Draft;
        assert!(broken.validate().is_err());

        // History containing an illegal step.
        let mut illegal_step = good.clone();
        illegal_step.history[1].from = LifecycleState::Review;
        illegal_step.history[1].to = LifecycleState::Archived;
        assert!(matches!(illegal_step.validate(), Err(EicError::IllegalTransition { .. })));

        // History disagreeing with current_state.
        let mut disagree = good;
        disagree.current_state = LifecycleState::Suspended;
        assert!(disagree.validate().is_err());
    }

    #[test]
    fn serde_rejects_unknown_lifecycle_state() {
        let result = serde_json::from_str::<Lifecycle>(
            r#"{"current_state": "DESTROYED", "history": []}"#,
        );
        assert!(result.is_err());
    }
}
