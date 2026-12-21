//! The kernel executor (us1-spec §5): evaluates a proposal against the
//! current state, applies kernel-approved transitions to the state store,
//! and records every execution into the hash-chained ledger.
//!
//! # Flow
//!
//! 1. read the contract's current state from the [`StateStore`];
//! 2. run the deterministic evaluator ([`crate::kernel::evaluator::evaluate`]);
//! 3. on an `ALLOW`ed transition proposal, apply the state change and
//!    record it in the store's history — nothing else writes state;
//! 4. the caller persists via [`record_execution`], appending one
//!    hash-chained `Outcome` record; [`store_from_ledger`] replays those
//!    records after a restart, so the ledger is the authority and the
//!    store is its cache.
//!
//! Determinism: same inputs ⇒ same [`ExecutionRecord`]; timestamps and
//! hashes live only in the ledger layer.

use crate::kernel::authority::{ArtifactContext, FactResolver, Proposal};
use crate::kernel::evaluator::{EvalReport, evaluate};
use crate::kernel::state::{StateRecord, StateStore};
use crate::ledger::{Kind, Ledger, LedgerError, Record};
use crate::lifecycle::LifecycleState;
use crate::outcomes::ExecutionOutcome;
use serde::Serialize;
use serde_json::json;

/// The complete result of one kernel execution: the evaluation, the
/// transition it applied (if any), and the outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExecutionRecord {
    /// The deterministic evaluation of the proposal.
    pub evaluation: EvalReport,
    /// The `(from, to)` transition actually applied to the state store —
    /// `Some` only for `ALLOW`ed transition proposals.
    pub transition: Option<(LifecycleState, LifecycleState)>,
    /// The execution outcome (mirrors `evaluation.outcome`).
    pub outcome: ExecutionOutcome,
}

/// Executes one proposal against the current state (see the module docs).
pub fn execute(
    ctx: &ArtifactContext<'_>,
    proposal: &Proposal<'_>,
    facts: &FactResolver<'_>,
    store: &mut StateStore,
) -> ExecutionRecord {
    let current = store.current(proposal.contract_id);
    let evaluation = evaluate(ctx, current, proposal, facts);
    let mut transition = None;
    if evaluation.outcome == ExecutionOutcome::Allow {
        if let crate::kernel::authority::ProposedAction::Transition { to } = proposal.action {
            store.apply(StateRecord {
                contract_id: proposal.contract_id.to_string(),
                from: current,
                to,
                outcome: ExecutionOutcome::Allow,
            });
            transition = Some((current, to));
        }
    }
    let outcome = evaluation.outcome.clone();
    ExecutionRecord { evaluation, transition, outcome }
}

/// Persists one execution as a hash-chained `Outcome` record. The acting
/// authority is the proposal's confirmed claim (`KERNEL` for authority-free
/// observations, which by construction never act). The payload carries the
/// contract id, the applied transition (if any) and the failure trigger
/// (if any) — enough to rebuild state and audit the decision.
pub fn record_execution(
    ledger: &mut Ledger,
    executed: &ExecutionRecord,
    proposal: &Proposal<'_>,
) -> Result<Record, LedgerError> {
    let authority = match proposal.claimed_authority.trim() {
        "" => "KERNEL",
        claimed => claimed,
    };
    let payload = json!({
        "contract_id": proposal.contract_id,
        "transition": executed.transition.map(|(from, to)| json!({
            "from": from.as_str(),
            "to": to.as_str(),
        })),
        "failure": executed.evaluation.failure,
        "trace_len": executed.evaluation.trace.len(),
    });
    ledger.append(Kind::Outcome, authority, executed.outcome.clone(), payload)
}

/// Rebuilds a [`StateStore`] from a ledger's `Outcome` records (restart
/// recovery). Only `ALLOW` records carrying an applied transition move
/// state; records are replayed in ledger sequence order.
pub fn store_from_ledger(ledger: &Ledger) -> StateStore {
    let mut store = StateStore::new();
    for record in ledger.filter(Kind::Outcome) {
        if record.outcome != ExecutionOutcome::Allow {
            continue;
        }
        let Some(transition) = record.payload.get("transition") else {
            continue;
        };
        let (Ok(from), Ok(to)) = (
            serde_json::from_value::<LifecycleState>(transition["from"].clone()),
            serde_json::from_value::<LifecycleState>(transition["to"].clone()),
        ) else {
            continue;
        };
        store.apply(StateRecord {
            contract_id: record
                .payload
                .get("contract_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            from,
            to,
            outcome: record.outcome.clone(),
        });
    }
    store
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{CompiledContract, Contract, FailureRoute, Instr, loader};
    use crate::kernel::authority::{Fact, ProposedAction};
    use crate::lifecycle::AuthorityRole;
    use std::path::PathBuf;

    fn instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances")
    }

    fn real_source() -> Contract {
        loader::load_contract_file(&instances_dir().join("engine-operations-v1.json"))
            .expect("real instance loads")
    }

    /// A spine with both rules of a suspend/resume pair.
    fn suspend_resume_spine() -> CompiledContract {
        CompiledContract {
            contract_id: "engine-operations-v1".to_string(),
            version: "1".to_string(),
            compiled_from_hash: "test-hash".to_string(),
            entry: vec![
                Instr::PerformTransition {
                    from: LifecycleState::Active,
                    to: LifecycleState::Suspended,
                    required_authority: AuthorityRole::Owner,
                },
                Instr::PerformTransition {
                    from: LifecycleState::Suspended,
                    to: LifecycleState::Active,
                    required_authority: AuthorityRole::Owner,
                },
                Instr::EmitOutcome { outcome: ExecutionOutcome::Allow },
            ],
            verification: vec![],
            failure_routes: vec![FailureRoute::default_route()],
            resolved_refs: Default::default(),
        }
    }

    fn ctx<'a>(
        artifact: &'a CompiledContract,
        source: &'a Contract,
    ) -> ArtifactContext<'a> {
        ArtifactContext { artifact, source, stale: false }
    }

    const ALL_TRUE: fn(&str) -> Fact = |_| Fact::True;

    fn transition(to: LifecycleState) -> Proposal<'static> {
        Proposal {
            contract_id: "engine-operations-v1",
            action: ProposedAction::Transition { to },
            claimed_authority: "OWNER",
            authority_confirmed: true,
        }
    }

    fn observe() -> Proposal<'static> {
        Proposal {
            contract_id: "engine-operations-v1",
            action: ProposedAction::Observe,
            claimed_authority: "",
            authority_confirmed: false,
        }
    }

    fn ledger_path(name: &str) -> PathBuf {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("p3-tests")
            .join(name);
        // Tests must be idempotent across suite runs: a stale fixture
        // ledger would replay old history into the rebuilt store.
        if path.exists() {
            std::fs::remove_file(&path).expect("stale fixture ledger removed");
        }
        path
    }

    #[test]
    fn observe_executes_but_changes_no_state() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Active);
        let executed = execute(&ctx(&artifact, &source), &observe(), &ALL_TRUE, &mut store);
        assert_eq!(executed.outcome, ExecutionOutcome::Allow);
        assert_eq!(executed.transition, None);
        assert_eq!(store.current("engine-operations-v1"), LifecycleState::Active);
        assert_eq!(store.history().len(), 0);
    }

    #[test]
    fn allowed_transition_moves_the_state_and_records_history() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Active);
        let executed = execute(
            &ctx(&artifact, &source),
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
            &mut store,
        );
        assert_eq!(executed.outcome, ExecutionOutcome::Allow);
        assert_eq!(
            executed.transition,
            Some((LifecycleState::Active, LifecycleState::Suspended))
        );
        assert_eq!(store.current("engine-operations-v1"), LifecycleState::Suspended);
        assert_eq!(store.history().len(), 1);
    }

    #[test]
    fn unconfirmed_claims_change_nothing() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Active);
        let mut proposal = transition(LifecycleState::Suspended);
        proposal.authority_confirmed = false;
        let executed = execute(&ctx(&artifact, &source), &proposal, &ALL_TRUE, &mut store);
        assert_eq!(executed.outcome, ExecutionOutcome::RequireApproval);
        assert_eq!(executed.transition, None);
        assert_eq!(store.current("engine-operations-v1"), LifecycleState::Active);
    }

    #[test]
    fn current_state_gates_which_rules_apply() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Draft);
        let executed = execute(
            &ctx(&artifact, &source),
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
            &mut store,
        );
        // DRAFT matches no rule: absent permission is not permission.
        assert_eq!(executed.outcome, ExecutionOutcome::Deny);
        assert_eq!(executed.transition, None);
        assert_eq!(store.current("engine-operations-v1"), LifecycleState::Draft);
    }

    #[test]
    fn ledger_round_trip_recovers_the_state_after_restart() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let path = ledger_path("round-trip.jsonl");
        let mut ledger = Ledger::open(&path).expect("ledger opens");

        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Active);
        let executed = execute(
            &ctx(&artifact, &source),
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
            &mut store,
        );
        record_execution(&mut ledger, &executed, &transition(LifecycleState::Suspended))
            .expect("execution records");

        // Restart: reopen the ledger, verify the chain, rebuild the store.
        let reopened = Ledger::open(&path).expect("ledger reopens");
        let report = reopened.verify_chain().expect("chain verifies");
        assert!(report.ok);
        let rebuilt = store_from_ledger(&reopened);
        assert_eq!(rebuilt.current("engine-operations-v1"), LifecycleState::Suspended);
        assert_eq!(rebuilt, store);
    }

    #[test]
    fn execution_continues_after_a_restart() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let path = ledger_path("restart-continue.jsonl");

        // Session 1: ACTIVE -> SUSPENDED, persisted.
        let mut ledger = Ledger::open(&path).expect("ledger opens");
        let mut store = StateStore::new();
        store.set_current("engine-operations-v1", LifecycleState::Active);
        let executed = execute(
            &ctx(&artifact, &source),
            &transition(LifecycleState::Suspended),
            &ALL_TRUE,
            &mut store,
        );
        record_execution(&mut ledger, &executed, &transition(LifecycleState::Suspended))
            .expect("records");

        // Session 2: rebuild from the ledger, then resume (SUSPENDED -> ACTIVE).
        let reopened = Ledger::open(&path).expect("ledger reopens");
        let mut resumed = store_from_ledger(&reopened);
        let executed2 = execute(
            &ctx(&artifact, &source),
            &transition(LifecycleState::Active),
            &ALL_TRUE,
            &mut resumed,
        );
        assert_eq!(executed2.outcome, ExecutionOutcome::Allow);
        assert_eq!(
            executed2.transition,
            Some((LifecycleState::Suspended, LifecycleState::Active))
        );
        assert_eq!(resumed.current("engine-operations-v1"), LifecycleState::Active);
        record_execution(&mut ledger, &executed2, &transition(LifecycleState::Active))
            .expect("records");
        assert!(ledger.verify_chain().expect("chain verifies").ok);
    }

    #[test]
    fn executions_are_deterministic_across_fresh_stores() {
        let source = real_source();
        let artifact = suspend_resume_spine();
        let mut a = StateStore::new();
        a.set_current("engine-operations-v1", LifecycleState::Active);
        let mut b = StateStore::new();
        b.set_current("engine-operations-v1", LifecycleState::Active);
        let ctx_ref = ctx(&artifact, &source);
        assert_eq!(
            execute(&ctx_ref, &transition(LifecycleState::Suspended), &ALL_TRUE, &mut a),
            execute(&ctx_ref, &transition(LifecycleState::Suspended), &ALL_TRUE, &mut b)
        );
    }
}
