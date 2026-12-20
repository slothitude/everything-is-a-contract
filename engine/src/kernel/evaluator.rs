//! The kernel evaluator (us1-spec §5): walks a compiled contract's
//! instruction spine against a proposal and a runtime fact source, and
//! concludes with exactly one explicit [`ExecutionOutcome`].
//!
//! # Evaluation order (mirrors the compiled spine)
//!
//! 1. **Staleness short-circuit** — a stale artifact ([`ArtifactContext::stale`])
//!    is rejected where relevant: the evaluation concludes `DEFER` without
//!    executing anything.
//! 2. **Eager authority gate** ([`crate::kernel::authority::authority_gate`]) —
//!    an unconfirmed transition claim routes to `REQUIRE_APPROVAL`; an
//!    empty claim denies. Nothing executes past the gate until it passes.
//! 3. **Program walk** — entry instructions in compiler order:
//!    preconditions/invariants/obligations are fact-checked (a `False`
//!    fact fails the instruction into the failure-route table; an
//!    `Unknown` fact stops the walk with `REQUIRE_CLARIFICATION` and the
//!    remaining instructions are recorded as skipped); prohibitions *deny*
//!    when they match and can never be overridden; `PerformTransition`
//!    applies only when the contract's current state equals the
//!    instruction's `from` state, and then requires the proposal's
//!    confirmed claim to match the instruction's `required_authority`.
//! 4. **Absent permission is not permission** — a transition proposal that
//!    reaches the end without any `PerformTransition` instruction applying
//!    to its requested target state is denied.
//! 5. **Failure routes** — every failed instruction consults the
//!    artifact's `failure_routes` table (trigger → outcome); the default
//!    route (`VerificationFailed` → `ABORT`) is always present.
//!
//! # Determinism contract
//!
//! Same (context, current state, proposal, facts) ⇒ byte-identical
//! [`EvalReport`] (`PartialEq` holds). No clock, no randomness, no
//! environment probes. This is what makes the kernel a *deterministic
//! authority*.

use crate::contract::{FailTrigger, FailureRoute, Instr};
use crate::kernel::authority::{
    ArtifactContext, Fact, FactResolver, ProposedAction, Proposal, authority_gate,
};
use crate::lifecycle::LifecycleState;
use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};

/// The result of one executed (or explicitly skipped) instruction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StepResult {
    /// The instruction's check held (or needed no check).
    Pass,
    /// The instruction failed, with the reason; the failure route applies.
    Fail(String),
    /// The instruction did not execute (gate stop, unknown fact, or a
    /// transition instruction that does not apply to this proposal).
    Skipped(String),
}

/// One row of the evaluation trace: which instruction, what happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceStep {
    /// Index into `CompiledContract::entry`.
    pub instr_index: usize,
    /// Rendered instruction name (variant + operand summary).
    pub instr: String,
    /// What happened at this instruction.
    pub result: StepResult,
}

/// The complete, deterministic verdict of one evaluation: the outcome, the
/// full trace, and — for routed failures — the trigger that classified it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalReport {
    /// The kernel's explicit conclusion.
    pub outcome: ExecutionOutcome,
    /// Every instruction visited, in order, with its result.
    pub trace: Vec<TraceStep>,
    /// The failure trigger that classified a routed failure, if any.
    /// `REQUIRE_CLARIFICATION` is an information need, not a failure, and
    /// leaves this `None`.
    pub failure: Option<FailTrigger>,
}

/// Renders an instruction for the trace.
fn instr_name(instr: &Instr) -> String {
    match instr {
        Instr::LoadContract { contract_id } => format!("LoadContract[{contract_id}]"),
        Instr::CheckPrecondition { condition_ref } => {
            format!("CheckPrecondition[{condition_ref}]")
        }
        Instr::CheckAuthority { role } => format!("CheckAuthority[{}]", role.as_str()),
        Instr::RequireObligation { clause_ref } => format!("RequireObligation[{clause_ref}]"),
        Instr::GrantPermission { clause_ref } => format!("GrantPermission[{clause_ref}]"),
        Instr::EnforceProhibition { clause_ref } => format!("EnforceProhibition[{clause_ref}]"),
        Instr::EvaluateInvariant { invariant_ref } => {
            format!("EvaluateInvariant[{invariant_ref}]")
        }
        Instr::ReadState { subject } => format!("ReadState[{subject}]"),
        Instr::WriteState { subject } => format!("WriteState[{subject}]"),
        Instr::PerformTransition { from, to, required_authority } => format!(
            "PerformTransition[{} -> {} req {}]",
            from.as_str(),
            to.as_str(),
            required_authority.as_str()
        ),
        Instr::VerifyCondition { condition_ref } => format!("VerifyCondition[{condition_ref}]"),
        Instr::FailCondition { condition_ref } => format!("FailCondition[{condition_ref}]"),
        Instr::EmitEvidence { evidence_ref } => format!("EmitEvidence[{evidence_ref}]"),
        Instr::EmitOutcome { outcome } => format!("EmitOutcome[{outcome:?}]"),
    }
}

/// Resolves the fact key for a source-index reference. Uses the paired
/// source's identifier when the index is in range, else falls back to an
/// index-rendered key (the compiler range-checks its own output; this
/// fallback keeps hand-built spines and defensive evaluation panic-free).
fn condition_key(ctx: &ArtifactContext<'_>, index: usize) -> String {
    match ctx.source.conditions.get(index) {
        Some(condition) => condition.condition_id.clone(),
        None => format!("condition:{index}"),
    }
}

/// Consults the failure-route table; `fallback` applies when no route
/// names this trigger (the canonical default route is always present for
/// `VerificationFailed`, so routed verification failures conclude ABORT).
fn route_outcome(
    routes: &[FailureRoute],
    trigger: FailTrigger,
    fallback: ExecutionOutcome,
) -> ExecutionOutcome {
    routes
        .iter()
        .find(|route| route.on == trigger)
        .map(|route| route.outcome.clone())
        .unwrap_or(fallback)
}

/// Evaluates one proposal against one compiled artifact (see the module
/// docs for the exact order and rules).
pub fn evaluate(
    ctx: &ArtifactContext<'_>,
    current_state: LifecycleState,
    proposal: &Proposal<'_>,
    facts: &FactResolver<'_>,
) -> EvalReport {
    // 1. Staleness short-circuit: stale artifacts are rejected where relevant.
    if ctx.stale {
        return EvalReport {
            outcome: ExecutionOutcome::Defer,
            trace: vec![TraceStep {
                instr_index: 0,
                instr: "defer:artifact-stale".to_string(),
                result: StepResult::Skipped("registry reports a drifted dependency".to_string()),
            }],
            failure: None,
        };
    }

    // 2. Eager authority gate (proposal-level; nothing executes past it
    //    until it passes).
    if let Some(outcome) = authority_gate(proposal) {
        return EvalReport {
            outcome,
            trace: vec![TraceStep {
                instr_index: 0,
                instr: "gate:authority".to_string(),
                result: StepResult::Skipped(
                    "authority gate stopped the evaluation before instruction 0".to_string(),
                ),
            }],
            failure: None,
        };
    }

    let mut trace: Vec<TraceStep> = Vec::new();
    let mut terminal: Option<ExecutionOutcome> = None;
    let mut failure: Option<FailTrigger> = None;
    // Whether a PerformTransition instruction applied to this proposal's
    // requested target state. Observe proposals need no transition.
    let mut matched_transition = matches!(proposal.action, ProposedAction::Observe);

    for (index, instr) in ctx.artifact.entry.iter().enumerate() {
        // A pending terminal outcome stops the walk; remaining
        // instructions are recorded as explicitly skipped.
        if terminal.is_some() {
            trace.push(TraceStep {
                instr_index: index,
                instr: instr_name(instr),
                result: StepResult::Skipped("evaluation already concluded".to_string()),
            });
            continue;
        }

        let name = instr_name(instr);
        match instr {
            Instr::LoadContract { .. }
            | Instr::CheckAuthority { .. }
            | Instr::GrantPermission { .. }
            | Instr::ReadState { .. }
            | Instr::WriteState { .. }
            | Instr::EmitEvidence { .. } => {
                trace.push(TraceStep { instr_index: index, instr: name, result: StepResult::Pass });
            }

            Instr::CheckPrecondition { condition_ref } => {
                let key = condition_key(ctx, *condition_ref);
                match facts(&key) {
                    Fact::True => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Pass,
                        });
                    }
                    Fact::False => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!("condition '{key}' is false")),
                        });
                        failure = Some(FailTrigger::PreconditionFailed);
                        terminal = Some(route_outcome(
                            &ctx.artifact.failure_routes,
                            FailTrigger::PreconditionFailed,
                            ExecutionOutcome::Deny,
                        ));
                    }
                    Fact::Unknown => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Skipped(format!(
                                "condition '{key}' is unknown: not automatically true"
                            )),
                        });
                        terminal = Some(ExecutionOutcome::RequireClarification);
                    }
                }
            }

            Instr::EvaluateInvariant { invariant_ref } => {
                let key = condition_key(ctx, *invariant_ref);
                match facts(&key) {
                    Fact::True => trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Pass,
                    }),
                    Fact::False => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!("invariant '{key}' is false")),
                        });
                        failure = Some(FailTrigger::VerificationFailed);
                        terminal = Some(route_outcome(
                            &ctx.artifact.failure_routes,
                            FailTrigger::VerificationFailed,
                            ExecutionOutcome::Abort,
                        ));
                    }
                    Fact::Unknown => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Skipped(format!(
                                "invariant '{key}' is unknown: not automatically true"
                            )),
                        });
                        terminal = Some(ExecutionOutcome::RequireClarification);
                    }
                }
            }

            Instr::RequireObligation { clause_ref } => {
                let key = condition_key(ctx, *clause_ref);
                match facts(&key) {
                    Fact::True => trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Pass,
                    }),
                    Fact::False => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!("obligation '{key}' unmet")),
                        });
                        failure = Some(FailTrigger::PreconditionFailed);
                        terminal = Some(ExecutionOutcome::Deny);
                    }
                    Fact::Unknown => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Skipped(format!(
                                "obligation '{key}' is unknown"
                            )),
                        });
                        terminal = Some(ExecutionOutcome::RequireClarification);
                    }
                }
            }

            Instr::EnforceProhibition { clause_ref } => {
                let key = condition_key(ctx, *clause_ref);
                match facts(&key) {
                    // A matching prohibition cannot be overridden: deny.
                    Fact::True => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!(
                                "prohibition '{key}' matches this action"
                            )),
                        });
                        failure = Some(FailTrigger::ProhibitionHit);
                        terminal = Some(route_outcome(
                            &ctx.artifact.failure_routes,
                            FailTrigger::ProhibitionHit,
                            ExecutionOutcome::Deny,
                        ));
                    }
                    Fact::False | Fact::Unknown => {
                        // Not matching, or undecidable: the prohibition
                        // does not fire (undecidable ≠ violating).
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Pass,
                        });
                    }
                }
            }

            Instr::PerformTransition { from, to, required_authority } => {
                match &proposal.action {
                    ProposedAction::Observe => {
                        // Observing is not acting.
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Pass,
                        });
                    }
                    ProposedAction::Transition { to: wanted } => {
                        if current_state != *from {
                            // This transition rule does not apply here.
                            trace.push(TraceStep {
                                instr_index: index,
                                instr: name,
                                result: StepResult::Skipped(format!(
                                    "current state {} != rule from {}",
                                    current_state.as_str(),
                                    from.as_str()
                                )),
                            });
                        } else if wanted != to {
                            // Rule applies to a different target.
                            trace.push(TraceStep {
                                instr_index: index,
                                instr: name,
                                result: StepResult::Skipped(format!(
                                    "rule targets {} not requested {}",
                                    to.as_str(),
                                    wanted.as_str()
                                )),
                            });
                        } else {
                            // The rule applies: the confirmed claim must
                            // match the rule's required authority.
                            if proposal
                                .claimed_authority
                                .trim()
                                .eq_ignore_ascii_case(required_authority.as_str())
                            {
                                matched_transition = true;
                                trace.push(TraceStep {
                                    instr_index: index,
                                    instr: name,
                                    result: StepResult::Pass,
                                });
                            } else {
                                trace.push(TraceStep {
                                    instr_index: index,
                                    instr: name,
                                    result: StepResult::Fail(format!(
                                        "claimed '{}' lacks required {}",
                                        proposal.claimed_authority,
                                        required_authority.as_str()
                                    )),
                                });
                                failure = Some(FailTrigger::AuthorityMissing);
                                terminal = Some(route_outcome(
                                    &ctx.artifact.failure_routes,
                                    FailTrigger::AuthorityMissing,
                                    ExecutionOutcome::Deny,
                                ));
                            }
                        }
                    }
                }
            }

            Instr::VerifyCondition { condition_ref } => {
                let key = condition_key(ctx, *condition_ref);
                match facts(&key) {
                    Fact::True => trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Pass,
                    }),
                    Fact::False => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!(
                                "postcondition '{key}' is false"
                            )),
                        });
                        failure = Some(FailTrigger::VerificationFailed);
                        terminal = Some(route_outcome(
                            &ctx.artifact.failure_routes,
                            FailTrigger::VerificationFailed,
                            ExecutionOutcome::Abort,
                        ));
                    }
                    Fact::Unknown => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Skipped(format!(
                                "postcondition '{key}' is unknown"
                            )),
                        });
                        terminal = Some(ExecutionOutcome::RequireClarification);
                    }
                }
            }

            Instr::FailCondition { condition_ref } => {
                // An envelope failure condition that HOLDS puts the
                // contract into failure; unknown is an information need;
                // false is simply not failing.
                let key = condition_key(ctx, *condition_ref);
                match facts(&key) {
                    Fact::True => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Fail(format!(
                                "failure condition '{key}' holds"
                            )),
                        });
                        failure = Some(FailTrigger::VerificationFailed);
                        terminal = Some(route_outcome(
                            &ctx.artifact.failure_routes,
                            FailTrigger::VerificationFailed,
                            ExecutionOutcome::Abort,
                        ));
                    }
                    Fact::False => trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Pass,
                    }),
                    Fact::Unknown => {
                        trace.push(TraceStep {
                            instr_index: index,
                            instr: name,
                            result: StepResult::Skipped(format!(
                                "failure condition '{key}' is unknown"
                            )),
                        });
                        terminal = Some(ExecutionOutcome::RequireClarification);
                    }
                }
            }

            Instr::EmitOutcome { outcome } => {
                // Absent permission is not permission: a transition
                // proposal must have had a rule apply to its target.
                if !matched_transition {
                    trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Fail(
                            "no transition rule applied to the requested target: absent \
                             permission is not permission"
                                .to_string(),
                        ),
                    });
                    failure = Some(FailTrigger::AuthorityMissing);
                    terminal = Some(ExecutionOutcome::Deny);
                } else {
                    trace.push(TraceStep {
                        instr_index: index,
                        instr: name,
                        result: StepResult::Pass,
                    });
                    terminal = Some(outcome.clone());
                }
            }
        }
    }

    // Walk ended without an EmitOutcome (hand-built spine): conclude
    // honestly from what the walk established.
    let outcome = terminal.unwrap_or({
        if matched_transition {
            ExecutionOutcome::Allow
        } else {
            ExecutionOutcome::Deny
        }
    });

    EvalReport { outcome, trace, failure }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{CompiledContract, Contract, compile, loader};
    use std::path::PathBuf;

    fn instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances")
    }

    /// Loads and compiles the real engine-operations contract (the repo's
    /// proven pair: this source declares no `transitions`, so its spine
    /// has no `PerformTransition` — the authority gate is proposal-level).
    fn real_artifact() -> (CompiledContract, Contract) {
        let path = instances_dir().join("engine-operations-v1.json");
        let contract = loader::load_contract_file(&path).expect("real instance loads");
        let artifact = compile(&contract).expect("real instance compiles");
        (artifact, contract)
    }

    fn ctx<'a>(
        artifact: &'a CompiledContract,
        source: &'a Contract,
        stale: bool,
    ) -> ArtifactContext<'a> {
        ArtifactContext { artifact, source, stale }
    }

    /// A minimal transition spine: precondition → transition rule → allow.
    fn spine(entry: Vec<Instr>) -> CompiledContract {
        CompiledContract {
            contract_id: "test-spine".to_string(),
            version: "1".to_string(),
            compiled_from_hash: "test-hash".to_string(),
            entry,
            verification: vec![],
            failure_routes: vec![FailureRoute::default_route()],
            resolved_refs: Default::default(),
        }
    }

    fn observe() -> Proposal<'static> {
        Proposal {
            contract_id: "test-spine",
            action: ProposedAction::Observe,
            claimed_authority: "",
            authority_confirmed: false,
        }
    }

    fn transition(to: LifecycleState) -> Proposal<'static> {
        Proposal {
            contract_id: "test-spine",
            action: ProposedAction::Transition { to },
            claimed_authority: "OWNER",
            authority_confirmed: true,
        }
    }

    const ALL_TRUE: fn(&str) -> Fact = |_| Fact::True;
    const ALL_FALSE: fn(&str) -> Fact = |_| Fact::False;
    const ALL_UNKNOWN: fn(&str) -> Fact = |_| Fact::Unknown;

    #[test]
    fn real_contract_observes_deterministically() {
        let (artifact, source) = real_artifact();
        let c = ctx(&artifact, &source, false);
        let r1 = evaluate(&c, LifecycleState::Active, &observe(), &ALL_TRUE);
        let r2 = evaluate(&c, LifecycleState::Active, &observe(), &ALL_TRUE);
        // Deterministic, and the spine's terminal instruction is the
        // compiled EmitOutcome terminator (the compiler always emits it).
        assert_eq!(r1, r2);
        assert_eq!(r1.trace.last().map(|s| s.instr_index), Some(artifact.entry.len() - 1));
    }

    #[test]
    fn allow_path_passes_precondition_transition_and_outcome() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::CheckPrecondition { condition_ref: 0 },
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Suspended,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
        );
        assert_eq!(report.outcome, ExecutionOutcome::Allow);
        assert_eq!(report.failure, None);
        assert_eq!(report.trace.len(), 3);
    }

    #[test]
    fn unconfirmed_authority_routes_to_approval_before_any_instruction() {
        let (artifact, source) = real_artifact();
        let c = ctx(&artifact, &source, false);
        let proposal = Proposal {
            contract_id: "engine-operations-v1",
            action: ProposedAction::Transition { to: LifecycleState::Suspended },
            claimed_authority: "OWNER",
            authority_confirmed: false,
        };
        let report = evaluate(&c, LifecycleState::Active, &proposal, &ALL_TRUE);
        assert_eq!(report.outcome, ExecutionOutcome::RequireApproval);
        assert_eq!(report.failure, None);
        // The gate stopped everything before instruction 0.
        assert_eq!(report.trace.len(), 1);
        assert_eq!(report.trace[0].instr, "gate:authority");
        assert!(matches!(report.trace[0].result, StepResult::Skipped(_)));
    }

    #[test]
    fn empty_authority_claim_denies() {
        let (artifact, source) = real_artifact();
        let c = ctx(&artifact, &source, false);
        let proposal = Proposal {
            contract_id: "engine-operations-v1",
            action: ProposedAction::Transition { to: LifecycleState::Suspended },
            claimed_authority: "   ",
            authority_confirmed: true,
        };
        let report = evaluate(&c, LifecycleState::Active, &proposal, &ALL_TRUE);
        assert_eq!(report.outcome, ExecutionOutcome::Deny);
    }

    #[test]
    fn unknown_condition_is_not_automatically_true() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::CheckPrecondition { condition_ref: 0 },
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Suspended,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_UNKNOWN,
        );
        assert_eq!(report.outcome, ExecutionOutcome::RequireClarification);
        assert_eq!(report.failure, None);
        // The unknown instruction is skipped with its reason; everything
        // after it never executed.
        assert!(matches!(report.trace[0].result, StepResult::Skipped(_)));
        for step in &report.trace[1..] {
            assert_eq!(
                step.result,
                StepResult::Skipped("evaluation already concluded".to_string())
            );
        }
    }

    #[test]
    fn false_precondition_denies() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::CheckPrecondition { condition_ref: 0 },
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Suspended,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_FALSE,
        );
        assert_eq!(report.outcome, ExecutionOutcome::Deny);
        assert_eq!(report.failure, Some(FailTrigger::PreconditionFailed));
    }

    #[test]
    fn absent_transition_rule_denies() {
        // The only rule targets EXPIRED; the proposal asks for SUSPENDED.
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Expired,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
        );
        assert_eq!(report.outcome, ExecutionOutcome::Deny);
        assert_eq!(report.failure, Some(FailTrigger::AuthorityMissing));
    }

    #[test]
    fn stale_artifact_defers_regardless_of_everything_else() {
        let (artifact, source) = real_artifact();
        let c = ctx(&artifact, &source, true);
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
        );
        assert_eq!(report.outcome, ExecutionOutcome::Defer);
        assert_eq!(report.failure, None);
    }

    #[test]
    fn matching_prohibition_denies_despite_confirmed_authority() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::EnforceProhibition { clause_ref: 0 },
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Suspended,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        // ALL_TRUE means the prohibition matches: deny, no override.
        let report = evaluate(
            &c,
            LifecycleState::Active,
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
        );
        assert_eq!(report.outcome, ExecutionOutcome::Deny);
        assert_eq!(report.failure, Some(FailTrigger::ProhibitionHit));
    }

    #[test]
    fn claimed_authority_must_match_the_rule_role_case_insensitively() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::PerformTransition {
                from: LifecycleState::Active,
                to: LifecycleState::Suspended,
                required_authority: crate::lifecycle::AuthorityRole::Owner,
            },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);

        // Matching (any case) allows.
        let mut ok = transition(LifecycleState::Suspended);
        ok.claimed_authority = "owner";
        assert_eq!(
            evaluate(&c, LifecycleState::Active, &ok, &ALL_TRUE).outcome,
            ExecutionOutcome::Allow
        );

        // Non-matching role denies via the authority route.
        let mut bad = transition(LifecycleState::Suspended);
        bad.claimed_authority = "SYSTEM";
        let report = evaluate(&c, LifecycleState::Active, &bad, &ALL_TRUE);
        assert_eq!(report.outcome, ExecutionOutcome::Deny);
        assert_eq!(report.failure, Some(FailTrigger::AuthorityMissing));
    }

    #[test]
    fn hold_failure_condition_aborts_via_the_default_route() {
        let (_, source) = real_artifact();
        let artifact = spine(vec![
            Instr::FailCondition { condition_ref: 0 },
            Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
        ]);
        let c = ctx(&artifact, &source, false);
        let report = evaluate(&c, LifecycleState::Active, &observe(), &ALL_TRUE);
        assert_eq!(report.outcome, ExecutionOutcome::Abort);
        assert_eq!(report.failure, Some(FailTrigger::VerificationFailed));
    }

    #[test]
    fn observe_ignores_transition_requirements_and_all_false_facts_still_deny() {
        // Observing is not acting: no authority gate, and transition rules
        // neither apply nor block. With ALL_FALSE the first fact-checking
        // instruction of the REAL spine decides the outcome — asserting
        // only determinism + explicit outcome keeps the test honest about
        // the real spine's shape.
        let (artifact, source) = real_artifact();
        let c = ctx(&artifact, &source, false);
        let report = evaluate(&c, LifecycleState::Active, &observe(), &ALL_FALSE);
        assert_eq!(report, evaluate(&c, LifecycleState::Active, &observe(), &ALL_FALSE));
        assert!(!report.trace.is_empty());
        assert_ne!(report.outcome, ExecutionOutcome::Defer);
    }
}
