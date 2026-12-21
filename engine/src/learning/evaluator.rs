//! The §12 CONTRACT EVALUATION step: the learning layer's observation of
//! the existing runtime.
//!
//! §12 mapping: the episode loop's CONTRACT EVALUATION is exactly what the
//! §7 contract-impact bridge already does — evaluate the affected contracts
//! through the kernel and record every outcome in the ledger
//! ([`ImpactBridge::evaluate_impact`], authority `KERNEL`). This module
//! WRAPS that step and adds the §12 observation: for each affected contract
//! it re-derives the same evaluation inputs (registry artifact / latest
//! source / staleness, the event's facts via [`event_facts`], the store's
//! current lifecycle state), runs the same deterministic kernel evaluation,
//! and attaches a [`reward_for`] breakdown.
//!
//! Layering law: §7 recording is UNCHANGED — the bridge's ledger appends
//! and `contract.evaluated` notifications happen exactly as before, and
//! this layer does NOT duplicate the notifications; it only adds
//! [`EpisodeRecord`]s (additive observation). Reinforcement learning (§12)
//! improves the model's ability to select useful contractual behaviour; it
//! does not determine the system's authority: the kernel's decisions are
//! unchanged by any reward value, and the learner never edits contracts.

use crate::contract::ContractRegistry;
use crate::events::{Event, ImpactBridge, event_facts};
use crate::kernel::{ArtifactContext, ProposedAction, Proposal, StateStore, evaluate};
use crate::learning::episode::EpisodeRecord;
use crate::learning::rewards::reward_for;
use crate::ledger::Ledger;
use serde_json::json;

/// The §12 episode evaluator: the §7 impact bridge plus per-episode
/// observation.
pub struct EpisodeEvaluator<'a> {
    registry: &'a ContractRegistry,
    bridge: ImpactBridge<'a>,
}

impl<'a> EpisodeEvaluator<'a> {
    /// Wraps the given registry: the same registry drives both the §7
    /// recording lane (the bridge) and the §12 observation lane.
    pub fn new(registry: &'a ContractRegistry) -> Self {
        Self {
            registry,
            bridge: ImpactBridge::new(registry),
        }
    }

    /// Evaluates one event's impact on the affected contracts exactly as §7
    /// demands (bridge: outcomes recorded in the ledger, notifications
    /// produced), and ADDITIONALLY returns one [`EpisodeRecord`] per
    /// affected contract (§12 CONTRACT EVALUATION → REWARD).
    ///
    /// The bridge's notification events are consumed here, not duplicated:
    /// §7 recording is unchanged; §12 observation is additive.
    ///
    /// `contract_valid` is `true` by construction: the episode is produced
    /// through the kernel, which never executes an invalid transition (the
    /// §12 hard gate is enforced by [`reward_for`] should a later slice ever
    /// record an episode outside the kernel).
    pub fn evaluate_episode(
        &self,
        event: &Event,
        contract_ids: &[String],
        store: &mut StateStore,
        ledger: &mut Ledger,
    ) -> Result<Vec<EpisodeRecord>, String> {
        // §7 steps 2–4, unchanged: evaluate, record, notify. The resulting
        // notifications are dropped — the dispatcher owns publishing.
        let _notifications = self.bridge.evaluate_impact(event, contract_ids, store, ledger)?;
        let facts = event_facts(&event.payload);
        let mut episodes = Vec::with_capacity(contract_ids.len());
        for contract_id in contract_ids {
            // Re-derive the SAME evaluation inputs the bridge used.
            let artifact = self
                .registry
                .get(contract_id)
                .ok_or_else(|| format!("contract {contract_id} not registered"))?;
            let source = self
                .registry
                .latest_source(contract_id)
                .ok_or_else(|| format!("contract {contract_id} not registered"))?;
            let stale = !self.registry.get_stale(contract_id).is_empty();
            let proposal = Proposal {
                contract_id: contract_id.as_str(),
                action: ProposedAction::Observe,
                claimed_authority: "",
                authority_confirmed: false,
            };
            let current_state = store.current(contract_id);
            // The kernel is deterministic: identical inputs conclude with
            // the identical outcome the bridge just recorded.
            let report = evaluate(
                &ArtifactContext {
                    artifact,
                    source,
                    stale,
                },
                current_state,
                &proposal,
                &facts,
            );
            let reward = reward_for(&report.outcome, true, report.trace.len());
            episodes.push(EpisodeRecord {
                episode_id: format!("{}:{}", event.key, contract_id),
                event_key: event.key.clone(),
                event_type: event.event_type.clone(),
                contract_id: contract_id.clone(),
                state: json!({
                    "facts": event.payload.get("facts").cloned().unwrap_or_else(|| json!({})),
                    "lifecycle": current_state.as_str(),
                    "stale": stale,
                }),
                proposal_kind: "observe".to_string(),
                outcome: report.outcome.clone(),
                contract_valid: true,
                reward,
            });
        }
        Ok(episodes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader::load_contract_file;
    use crate::events::impact::{CONTRACT_EVALUATED, KERNEL_AUTHORITY};
    use crate::events::{Dispatcher, EventQueue, Priority};
    use crate::ledger::Kind;
    use crate::outcomes::ExecutionOutcome;
    use serde_json::Value;
    use std::path::PathBuf;

    const OPS_ID: &str = "engine-operations-v1";

    /// Real contract instance from the repo's `contracts/instances`.
    fn register_ops(registry: &mut ContractRegistry) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../contracts/instances")
            .join("engine-operations-v1.json");
        registry
            .register(load_contract_file(&path).expect("real instance loads"))
            .expect("registers");
    }

    /// Per-test ledger fixture under `engine/target/p71-tests/`. Stale
    /// fixture files are deleted first so reruns are idempotent. One
    /// subdirectory per test: tests run in parallel and must not delete
    /// each other's fixtures.
    fn fresh_ledger_path(test: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("p71-tests")
            .join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create p71 fixture dir");
        dir.join("ledger.jsonl")
    }

    /// Facts for `engine-operations-v1` — the same pattern the §7 tests
    /// use: production mode and the scheduled shutdown TRUE, the
    /// maintenance-prohibition gate `cond-maintenance-in-progress`
    /// explicitly FALSE. Under these facts the kernel's verdict is a DENY
    /// (a proposal requirement of the contract is unmet); the episode
    /// layer observes whatever the kernel concluded — it never
    /// second-guesses the engine's authority.
    fn allow_facts() -> Value {
        json!({ "facts": {
            "cond-production-mode": "TRUE",
            "cond-scheduled-shutdown": "TRUE",
            "cond-maintenance-in-progress": "FALSE",
        }})
    }

    fn source_event(key: &str, payload: Value) -> Event {
        Event::new("message.received", 1, key, payload, Priority::Normal)
    }

    /// Re-derives the kernel evaluation for one contract with the same
    /// inputs the evaluator uses, and returns its trace length — the
    /// independent recomputation the reward assertion compares against.
    fn trace_len_for(
        registry: &ContractRegistry,
        event: &Event,
        store: &StateStore,
        contract_id: &str,
    ) -> usize {
        let artifact = registry.get(contract_id).expect("registered");
        let source = registry.latest_source(contract_id).expect("registered");
        let stale = !registry.get_stale(contract_id).is_empty();
        let facts = event_facts(&event.payload);
        let report = evaluate(
            &ArtifactContext {
                artifact,
                source,
                stale,
            },
            store.current(contract_id),
            &Proposal {
                contract_id,
                action: ProposedAction::Observe,
                claimed_authority: "",
                authority_confirmed: false,
            },
            &facts,
        );
        report.trace.len()
    }

    /// The §12 integration: a real instance, a real ledger and the real
    /// dispatcher route one `message.received` event to the contract; the
    /// §7 lane records the outcome and publishes the notification, and the
    /// §12 evaluator produces the episode records. (Running both lanes on
    /// the same event records the same deterministic outcome twice — once
    /// per lane — which is exactly what the assertions compare.)
    #[test]
    fn integration_produces_episodes_matching_the_recorded_outcome() {
        let mut registry = ContractRegistry::new();
        register_ops(&mut registry);
        let evaluator = EpisodeEvaluator::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("integration");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        // §7 lane: the dispatcher routes the event through the bridge
        // handler; the outcome is recorded and the notification queued.
        let mut queue = EventQueue::new();
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("message.received", OPS_ID);
        queue
            .push(source_event("evt-p71-1", allow_facts()))
            .expect("push");
        let mut handler = evaluator.bridge.dispatcher_handler(&mut store, &mut ledger);
        let report = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("routed event is processed");
        assert!(!report.failed);
        assert_eq!(report.contract_ids, &[OPS_ID.to_string()]);
        assert_eq!(report.resulting_events, 1);
        drop(handler);

        // §12 lane: the evaluator re-derives the same evaluation and
        // attaches rewards. Its own bridge notifications are dropped — the
        // episode records are purely additive observation.
        let event = source_event("evt-p71-1", allow_facts());
        let ids = vec![OPS_ID.to_string()];
        let episodes = evaluator
            .evaluate_episode(&event, &ids, &mut store, &mut ledger)
            .expect("episodes are produced");
        assert_eq!(episodes.len(), 1);
        let episode = &episodes[0];

        // The episode identifies itself and its observation.
        assert_eq!(episode.episode_id, "evt-p71-1:engine-operations-v1");
        assert_eq!(episode.event_key, "evt-p71-1");
        assert_eq!(episode.event_type, "message.received");
        assert_eq!(episode.contract_id, OPS_ID);
        assert_eq!(episode.proposal_kind, "observe");
        assert!(episode.contract_valid, "kernel-produced episodes are valid");
        assert_eq!(episode.state["lifecycle"], store.current(OPS_ID).as_str());
        assert_eq!(episode.state["facts"], allow_facts()["facts"]);
        assert_eq!(episode.state["stale"], false);

        // The kernel's verdict for this fact pattern is a DENY — pinned so
        // the reward assertions below are anchored to a known outcome
        // class: the invalid-transition penalty path, total clamped to
        // 0.0, zero correctness and evidence.
        assert_eq!(episode.outcome, ExecutionOutcome::Deny);
        assert_eq!(episode.reward.invalid_transition_penalty, 1.0);
        assert_eq!(episode.reward.correctness, 0.0);
        assert_eq!(episode.reward.evidence_quality, 0.0);
        assert_eq!(episode.reward.appropriate_abstention, 0.0);
        assert_eq!(episode.reward.total, 0.0);

        // The outcome matches the bridge's notification (§7 step 4).
        let notification = queue.pop().expect("the §7 notification is queued");
        assert_eq!(notification.event_type, CONTRACT_EVALUATED);
        assert_eq!(notification.key, "evt-p71-1:engine-operations-v1");
        assert_eq!(notification.payload["contract_id"], OPS_ID);
        assert_eq!(notification.payload["outcome"], episode.outcome.as_str());

        // … and it matches every Outcome record in the ledger (§7 step 3):
        // one record per lane, both KERNEL-authored, both the same verdict.
        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let records = reopened.filter(Kind::Outcome);
        assert_eq!(
            records.len(),
            2,
            "one Outcome per lane: the §7 dispatch and the §12 evaluation"
        );
        for record in records {
            assert_eq!(
                record.outcome, episode.outcome,
                "the kernel is deterministic: both lanes recorded the same verdict"
            );
            assert_eq!(record.authority, KERNEL_AUTHORITY);
            assert_eq!(record.payload["event_key"], "evt-p71-1");
        }

        // The reward matches an independent reward_for recomputation over
        // the same deterministic evaluation the episode recorded.
        let recomputed = reward_for(
            &episode.outcome,
            episode.contract_valid,
            trace_len_for(&registry, &event, &store, OPS_ID),
        );
        assert_eq!(episode.reward, recomputed);
    }

    /// The §12 authority law: reinforcement learning does not determine the
    /// system's authority. Re-running the SAME evaluation concludes
    /// identically — reward values played no role (the kernel never sees
    /// them) — and the episode record structurally carries nothing that
    /// could mutate a governing contract: every serialised key is one of
    /// the fixed episode fields; no contract-definition content (source,
    /// clauses, statements, transitions, versions) is present.
    #[test]
    fn the_authority_law() {
        let mut registry = ContractRegistry::new();
        register_ops(&mut registry);
        let evaluator = EpisodeEvaluator::new(&registry);
        let ledger_path = fresh_ledger_path("authority_law");

        let event = source_event("evt-law-1", allow_facts());
        let ids = vec![OPS_ID.to_string()];

        // Re-run the SAME evaluation twice (fresh store and ledger per
        // run): the kernel is deterministic and reward-blind, so both runs
        // must conclude identically, episode for episode.
        let mut store_a = StateStore::new();
        let mut ledger_a = Ledger::open(&ledger_path).expect("open ledger A");
        let first = evaluator
            .evaluate_episode(&event, &ids, &mut store_a, &mut ledger_a)
            .expect("first evaluation");
        drop(ledger_a);

        let mut store_b = StateStore::new();
        let mut ledger_b = Ledger::open(&ledger_path).expect("open ledger B");
        let second = evaluator
            .evaluate_episode(&event, &ids, &mut store_b, &mut ledger_b)
            .expect("second evaluation");
        drop(ledger_b);

        assert_eq!(
            first, second,
            "rewards played no role: identical inputs re-conclude identically"
        );
        assert_eq!(first[0].outcome, second[0].outcome);

        // Structural authority law: the serialised episode's keys are a
        // subset of the known episode fields, and its nested state/reward
        // objects likewise — no contract-definition keys can hide anywhere.
        let episode_json: Value = serde_json::to_value(&first[0]).expect("episode serialises");
        let known_episode_keys: &[&str] = &[
            "episode_id",
            "event_key",
            "event_type",
            "contract_id",
            "state",
            "proposal_kind",
            "outcome",
            "contract_valid",
            "reward",
        ];
        let known_state_keys: &[&str] = &["facts", "lifecycle", "stale"];
        let known_reward_keys: &[&str] = &[
            "correctness",
            "appropriate_abstention",
            "evidence_quality",
            "invalid_transition_penalty",
            "total",
        ];
        let obj = episode_json.as_object().expect("episode is an object");
        assert_eq!(obj.len(), known_episode_keys.len());
        for key in obj.keys() {
            assert!(
                known_episode_keys.contains(&key.as_str()),
                "episode carries unknown key {key:?} — no field may mutate contracts"
            );
        }
        for (field, known_keys) in [
            ("state", known_state_keys),
            ("reward", known_reward_keys),
        ] {
            let nested = episode_json[field].as_object().expect("nested object");
            assert_eq!(nested.len(), known_keys.len());
            for key in nested.keys() {
                assert!(
                    known_keys.contains(&key.as_str()),
                    "{field} carries unknown key {key:?}"
                );
            }
        }
    }
}
