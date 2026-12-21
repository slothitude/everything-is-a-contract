//! The contract-impact bridge (us1-spec §7): events drive contract evaluation,
//! outcomes are recorded in the ledger, and per-contract notifications are
//! published back onto the queue.
//!
//! §7 mapping, as implemented:
//! 1. **Identify the affected contracts** — the [`crate::events::Dispatcher`] routes
//!    an event's type through its routing table to the contract ids it affects.
//! 2. **Evaluate exactly those contracts** — for each routed id this bridge builds an
//!    `Observe` proposal from the event's facts ([`event_facts`]) and runs the kernel
//!    ([`crate::kernel::evaluate`]) against the registered artifact and latest source,
//!    marking the evaluation `stale` when the registry reports drifted dependencies.
//! 3. **Record the results** — every evaluation is appended to the [`Ledger`] as a
//!    `Kind::Outcome` record with authority `KERNEL`; the ledger is the authority.
//! 4. **Publish the resulting events** — one `contract.evaluated` notification per
//!    evaluated contract is returned to the dispatcher, which pushes it onto the queue.
//!
//! Idempotency (deliberate): the notification key embeds the SOURCE event key —
//! `{source_key}:{contract_id}` — so replaying the same source event produces the
//! same notification key, which the queue's duplicate-key rejection suppresses
//! instead of duplicating (idempotent fan-out, not a duplicate delivery).

use crate::contract::{ContractRegistry, FailTrigger};
use crate::events::{Event, Priority};
use crate::kernel::{evaluate, ArtifactContext, Fact, ProposedAction, Proposal, StateStore};
use crate::ledger::{Kind, Ledger};
use crate::outcomes::ExecutionOutcome;
use serde_json::{json, Value};

/// Authority stamped on every outcome record this bridge appends.
pub const KERNEL_AUTHORITY: &str = "KERNEL";

/// Event type of the per-contract notification published for each evaluation.
pub const CONTRACT_EVALUATED: &str = "contract.evaluated";

/// Schema version of the `contract.evaluated` notification.
pub const CONTRACT_EVALUATED_SCHEMA: u32 = 1;

/// The recorded result of evaluating one contract for one event.
///
/// This is the per-contract projection of one [`ImpactBridge::evaluate_impact`] step:
/// the same facts that go into the `contract.evaluated` notification and the ledger
/// record, in typed form, for later slices (decision output, §8 follow-ups).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ImpactOutcome {
    pub contract_id: String,
    pub outcome: ExecutionOutcome,
    pub stale: bool,
    pub failure: Option<FailTrigger>,
    pub ledger_seq: u64,
}

/// Build a fact resolver from an event payload: `payload["facts"]` is read as an
/// object of `{condition_id: "TRUE" | "FALSE" | "UNKNOWN"}` (case-insensitive).
/// Anything missing, mis-cased, or mis-typed resolves to [`Fact::Unknown`] — per
/// us1-spec, an unknown condition is never automatically true.
pub fn event_facts(payload: &Value) -> impl Fn(&str) -> Fact + '_ {
    move |condition_id: &str| -> Fact {
        payload
            .get("facts")
            .and_then(|facts| facts.get(condition_id))
            .and_then(|value| value.as_str())
            .map(|raw| raw.trim().to_ascii_uppercase())
            .and_then(|raw| match raw.as_str() {
                "TRUE" => Some(Fact::True),
                "FALSE" => Some(Fact::False),
                _ => None,
            })
            .unwrap_or(Fact::Unknown)
    }
}

/// The bridge that turns a dispatched event into kernel evaluations of the affected
/// contracts, records every outcome in the ledger, and publishes per-contract
/// notification events.
pub struct ImpactBridge<'a> {
    registry: &'a ContractRegistry,
}

impl<'a> ImpactBridge<'a> {
    pub fn new(registry: &'a ContractRegistry) -> Self {
        Self { registry }
    }

    /// §7 steps 2–4 for one dispatched event: evaluate each affected contract, record
    /// every outcome, and return the resulting notification events (the dispatcher
    /// pushes them onto the queue — §7 step 9).
    ///
    /// A routed-but-unregistered contract is a real failure and is returned as
    /// `Err` (naming the contract) rather than swallowed: the dispatcher's
    /// retry/dead-letter machinery must see it. A ledger append failure likewise
    /// aborts with `Err` so the event is retried instead of silently unrecorded.
    ///
    /// Proposals are `Observe` with no claimed authority (empty authority, not
    /// confirmed) — authority-carrying events are a later slice.
    pub fn evaluate_impact(
        &self,
        event: &Event,
        contract_ids: &[String],
        store: &mut StateStore,
        ledger: &mut Ledger,
    ) -> Result<Vec<Event>, String> {
        let facts = event_facts(&event.payload);
        let mut resulting = Vec::with_capacity(contract_ids.len());
        for contract_id in contract_ids {
            // §7 step 2: evaluate exactly the affected contract, in order.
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
            let outcome = report.outcome.clone();
            // §7 step 3: the ledger is the authority for the recorded outcome.
            let record = ledger
                .append(
                    Kind::Outcome,
                    KERNEL_AUTHORITY,
                    outcome.clone(),
                    json!({
                        "contract_id": contract_id,
                        "event_key": event.key.clone(),
                        "event_type": event.event_type.clone(),
                        "stale": stale,
                        "failure": report.failure,
                        "trace_len": report.trace.len(),
                    }),
                )
                .map_err(|error| {
                    format!("ledger append failed for contract {contract_id}: {error}")
                })?;
            // §7 step 4: publish the per-contract notification. The key embeds the
            // SOURCE event key, so a replayed source event yields the same key and is
            // suppressed by the queue as an idempotent replay (see module docs).
            let notification_key = format!("{}:{}", event.key, contract_id);
            let notification_payload = json!({
                "contract_id": contract_id,
                "outcome": outcome.as_str(),
                "ledger_seq": record.seq,
            });
            resulting.push(Event::new(
                CONTRACT_EVALUATED,
                CONTRACT_EVALUATED_SCHEMA,
                notification_key,
                notification_payload,
                Priority::Normal,
            ));
        }
        Ok(resulting)
    }

    /// Thin closure wrapping [`ImpactBridge::evaluate_impact`] for
    /// [`crate::events::Dispatcher::process_next`] / `process_all`. The dispatcher
    /// owns the retry semantics: a returned `Err` requeues the event and, after
    /// three failures, dead-letters it.
    pub fn dispatcher_handler<'s>(
        &'s self,
        store: &'s mut StateStore,
        ledger: &'s mut Ledger,
    ) -> impl FnMut(&Event, &[String]) -> Result<Vec<Event>, String> + 's
    where
        'a: 's,
    {
        move |event: &Event, contract_ids: &[String]| {
            self.evaluate_impact(event, contract_ids, store, ledger)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader::load_contract_file;
    use crate::events::{Dispatcher, EventQueue};
    use std::path::PathBuf;

    const OPS_ID: &str = "engine-operations-v1";
    const GATE_ID: &str = "memory-loop-gate-accepted";

    /// Real contract instances from the repo's `contracts/instances` directory.
    fn instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../contracts/instances")
    }

    fn register_instance(registry: &mut ContractRegistry, name: &str) {
        let path = instances_dir().join(name);
        registry
            .register(load_contract_file(&path).expect("real instance loads"))
            .expect("registers");
    }

    /// Per-test ledger fixture under `engine/target/p43-tests/`. Stale fixture files
    /// are deleted first so reruns are idempotent. One subdirectory per test: tests
    /// run in parallel and must not delete each other's fixtures.
    fn fresh_ledger_path(test: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("p43-tests")
            .join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create p43 fixture dir");
        dir.join("ledger.jsonl")
    }

    /// Facts for `engine-operations-v1` under which the contract is satisfied with no
    /// live violation: production mode and the scheduled shutdown are TRUE, while the
    /// maintenance-prohibition gate `cond-maintenance-in-progress` is explicitly
    /// FALSE — setting it TRUE would activate `proh-start-during-maintenance`, a live
    /// violation the kernel correctly answers with DENY.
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

    /// The §7 allow flow. `memory-loop-gate-accepted` is a pure memory record — no
    /// obligations, permissions, prohibitions or conditions — so its compiled
    /// program is LoadContract(dependency) + EmitEvidence + EmitOutcome(Allow): with
    /// no drifted dependency it is the fixture where the kernel answers ALLOW.
    /// (`engine-operations-v1` cannot: under all-TRUE facts its maintenance
    /// prohibition is a live violation and the kernel correctly answers DENY — that
    /// flow is exercised by `dispatcher_integration`, which records it.)
    #[test]
    fn allow_flow() {
        let mut registry = ContractRegistry::new();
        register_instance(&mut registry, "engine-operations-v1.json");
        register_instance(&mut registry, "memory-loop-gate-accepted.json");
        assert!(
            registry.get_stale(GATE_ID).is_empty(),
            "the freshly registered pair is not stale"
        );
        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("allow_flow");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        let event = source_event("evt-allow-1", json!({ "facts": {} }));
        let ids = vec![GATE_ID.to_string()];
        let resulting = bridge
            .evaluate_impact(&event, &ids, &mut store, &mut ledger)
            .expect("evaluation succeeds");

        assert_eq!(resulting.len(), 1, "one notification per affected contract");
        assert_eq!(resulting[0].event_type, CONTRACT_EVALUATED);
        assert_eq!(resulting[0].key, "evt-allow-1:memory-loop-gate-accepted");
        assert_eq!(resulting[0].priority, Priority::Normal);
        assert_eq!(resulting[0].payload["contract_id"], GATE_ID);
        assert_eq!(resulting[0].payload["outcome"], "ALLOW");

        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let chain = reopened.verify_chain().expect("chain verifies");
        assert!(chain.ok, "reopened chain must verify");
        let outcome_records = reopened.filter(Kind::Outcome);
        assert_eq!(outcome_records.len(), 1);
        assert_eq!(outcome_records[0].authority, KERNEL_AUTHORITY);
        assert_eq!(outcome_records[0].outcome, ExecutionOutcome::Allow);
        assert_eq!(outcome_records[0].payload["event_key"], "evt-allow-1");
    }

    #[test]
    fn unknown_facts_demand_clarification() {
        let mut registry = ContractRegistry::new();
        register_instance(&mut registry, "engine-operations-v1.json");
        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("unknown_facts");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        // Missing facts object, explicit UNKNOWN, and mis-typed values must all
        // resolve to Unknown — an unknown condition is never automatically true.
        let cases = [
            ("evt-unknown-missing", json!({ "body": "no facts object" })),
            (
                "evt-unknown-explicit",
                json!({ "facts": {
                    "cond-production-mode": "UNKNOWN",
                    "cond-scheduled-shutdown": "unknown",
                    "cond-maintenance-in-progress": "UNKNOWN",
                }}),
            ),
            (
                "evt-unknown-mistyped",
                json!({ "facts": {
                    "cond-production-mode": 1,
                    "cond-scheduled-shutdown": true,
                    "cond-maintenance-in-progress": null,
                }}),
            ),
        ];
        for (key, payload) in cases {
            let event = source_event(key, payload);
            let ids = vec![OPS_ID.to_string()];
            let resulting = bridge
                .evaluate_impact(&event, &ids, &mut store, &mut ledger)
                .expect("evaluation succeeds");
            assert_eq!(resulting.len(), 1);
            assert_eq!(resulting[0].payload["outcome"], "REQUIRE_CLARIFICATION");
        }

        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let records = reopened.filter(Kind::Outcome);
        assert_eq!(records.len(), 3, "every evaluation is recorded");
        for record in records {
            assert_eq!(record.outcome, ExecutionOutcome::RequireClarification);
            // No failure trigger: serialized as-is, None becomes null.
            assert_eq!(record.payload["failure"], Value::Null);
        }
    }

    #[test]
    fn stale_contract_defers() {
        let mut registry = ContractRegistry::new();
        // Dependency pair: the gate REFERENCES engine-operations-v1.
        register_instance(&mut registry, "engine-operations-v1.json");
        register_instance(&mut registry, "memory-loop-gate-accepted.json");
        // Dependency drift: re-register the dependency with a bumped version so the
        // already-compiled dependent becomes stale.
        let mut bumped = load_contract_file(&instances_dir().join("engine-operations-v1.json"))
            .expect("real instance loads");
        bumped.version = "1.0.1".to_string();
        registry.register(bumped).expect("re-register with bumped version");
        assert!(
            !registry.get_stale(GATE_ID).is_empty(),
            "gate must be stale after its dependency drifts"
        );

        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("stale_defers");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        // The gate has no conditions of its own, so an empty facts map is enough:
        // the DEFER must come from the staleness, not from unknown facts.
        let event = source_event("evt-stale-1", json!({ "facts": {} }));
        let ids = vec![GATE_ID.to_string()];
        let resulting = bridge
            .evaluate_impact(&event, &ids, &mut store, &mut ledger)
            .expect("evaluation succeeds");

        assert_eq!(resulting.len(), 1);
        assert_eq!(resulting[0].payload["contract_id"], GATE_ID);
        assert_eq!(resulting[0].payload["outcome"], "DEFER");

        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let records = reopened.filter(Kind::Outcome);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].outcome, ExecutionOutcome::Defer);
        assert_eq!(records[0].payload["stale"], true);
    }

    #[test]
    fn unregistered_contract_is_a_hard_error() {
        let registry = ContractRegistry::new();
        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("unregistered");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        let event = source_event("evt-ghost-1", json!({}));
        let ids = vec!["ghost".to_string()];
        let error = bridge
            .evaluate_impact(&event, &ids, &mut store, &mut ledger)
            .expect_err("routed-but-missing contract is a hard error");
        assert!(error.contains("ghost"), "error names the contract: {error}");

        // The ledger is untouched: the failure happens before any append, so the
        // dispatcher's retry/dead-letter machinery sees a clean failure.
        assert!(ledger.is_empty());
        assert_eq!(ledger.len(), 0);
    }

    #[test]
    fn dispatcher_integration() {
        let mut registry = ContractRegistry::new();
        register_instance(&mut registry, "engine-operations-v1.json");
        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("dispatcher");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        let mut queue = EventQueue::new();
        let mut dispatcher = Dispatcher::new();
        dispatcher.register("message.received", OPS_ID);
        queue
            .push(source_event("evt-route-1", allow_facts()))
            .expect("push");

        let mut handler = bridge.dispatcher_handler(&mut store, &mut ledger);

        // First dispatch: the routed event is evaluated, recorded, and one
        // notification is queued.
        let report = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("routed event is processed");
        assert!(!report.failed);
        assert_eq!(report.event_key, "evt-route-1");
        assert_eq!(report.contract_ids, &[OPS_ID.to_string()]);
        assert_eq!(report.resulting_events, 1);
        assert_eq!(queue.len(), 1);

        // Second dispatch: the notification itself is unrouted, so the handler sees
        // an empty affected set — nothing is evaluated, nothing recorded, no new
        // events.
        let report2 = dispatcher
            .process_next(&mut queue, &mut handler)
            .expect("notification is processed");
        assert!(!report2.failed);
        assert_eq!(report2.event_type, CONTRACT_EVALUATED);
        assert!(report2.contract_ids.is_empty());
        assert_eq!(report2.resulting_events, 0);
        assert!(queue.is_empty());

        drop(handler);
        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let records = reopened.filter(Kind::Outcome);
        assert_eq!(records.len(), 1, "only the routed evaluation is recorded");
        assert_eq!(records[0].authority, KERNEL_AUTHORITY);
    }

    #[test]
    fn ledger_records_carry_kernel_authority() {
        let mut registry = ContractRegistry::new();
        register_instance(&mut registry, "engine-operations-v1.json");
        let bridge = ImpactBridge::new(&registry);
        let mut store = StateStore::new();
        let ledger_path = fresh_ledger_path("authority");
        let mut ledger = Ledger::open(&ledger_path).expect("open ledger");

        for (key, payload) in [
            ("evt-auth-1", allow_facts()),
            ("evt-auth-2", json!({})),
        ] {
            let event = source_event(key, payload);
            let ids = vec![OPS_ID.to_string()];
            bridge
                .evaluate_impact(&event, &ids, &mut store, &mut ledger)
                .expect("evaluation succeeds");
        }

        drop(ledger);
        let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
        let chain = reopened.verify_chain().expect("chain verifies");
        assert!(chain.ok, "chain must verify");
        assert_eq!(chain.records, 2, "one outcome record per evaluation");
        for record in reopened.records() {
            assert_eq!(
                record.authority, KERNEL_AUTHORITY,
                "every record is KERNEL-authored"
            );
            assert_eq!(record.kind, Kind::Outcome);
        }
    }
}
