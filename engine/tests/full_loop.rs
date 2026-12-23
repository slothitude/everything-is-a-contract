//! P6.3 — the full-loop integration proof: us1-spec §7 + §10 composed
//! end-to-end, as one deterministic integration test over the lib's
//! PUBLIC API only (`use eic_engine::...` — a pure-consumer proof that
//! the public API suffices to run the whole system).
//!
//! The chain, per test:
//!
//! ```text
//! contracts/instances → ContractRegistry → auto_routes → Dispatcher
//! chat-communication-v1 → policy_from_contract → CommunicationPolicy
//! receive() → EventQueue("message.received")
//! Dispatcher.process_all(queue, ImpactBridge::dispatcher_handler(store, ledger))
//! ImpactBridge → kernel evaluate → Ledger(Kind::Outcome, authority "KERNEL")
//!             → "contract.evaluated" notifications back on the queue
//! Ledger reopened → verify_chain → records checked
//! ```
//!
//! # THE LAW (us1-spec §10, at system level)
//!
//! Communication and authority remain separate through the FULL chain:
//! a message being ACCEPTED on the fabric never means its CONTENTS are
//! authorised. The accepted message is data; the kernel evaluates the
//! facts downstream and the hash-chained ledger — not the chat fabric —
//! is the authority for every outcome.
//!
//! # Composition frictions found while writing this consumer (reported,
//! not fixed — engine/src is off-limits this slice):
//!
//! 1. Facts reach the bridge's fact resolver only via the event
//!    payload's TOP-LEVEL `facts` object (`events::impact::event_facts`
//!    reads `payload["facts"]`), but `api::receive` publishes the
//!    message content NESTED under `payload["content"]`. A chat message
//!    can therefore never carry kernel-visible facts through the §10
//!    fabric today; the authoritative §7 facts event is published with
//!    `Event::new` + `queue.push` (public API), exactly as the impact
//!    bridge's own tests do.
//! 2. `engine-operations-v1` declares no `inputs`, so `auto_routes`
//!    alone does not route `message.received` to it (only
//!    `chat-communication-v1` declares that input stream). The runtime
//!    composition adds the ops route explicitly via
//!    `Dispatcher::register`, which documents itself as the
//!    add/override path alongside auto-routing.
//! 3. Bulk-loading all nine instances in directory order can leave a
//!    dependent stale (compiled before its dependency registered), and a
//!    stale contract answers DEFER on every evaluation. The composition
//!    therefore runs the §4 mechanism after load — `revalidate` every
//!    stale dependent until the registry reports none — before any loop
//!    starts.

use std::path::{Path, PathBuf};

use eic_engine::api::{
    policy_from_contract, receive, ChatError, ChatMessage, CommunicationPolicy,
};
use eic_engine::contract::loader::load_contracts_dir;
use eic_engine::contract::registry::ContractRegistry;
use eic_engine::events::{auto_routes, Dispatcher, Event, EventQueue, ImpactBridge, Priority};
use eic_engine::kernel::StateStore;
use eic_engine::ledger::{Kind, Ledger};

use serde_json::json;

/// Repo-relative path of the contract instances directory.
fn instances_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../contracts/instances")
}

/// Per-test ledger fixture under `engine/target/p63-tests/`. Stale fixture
/// files are deleted first so reruns are idempotent. One subdirectory per
/// test: tests run in parallel and must not delete each other's fixtures.
fn fresh_ledger_path(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("p63-tests")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create p63 fixture dir");
    dir.join("ledger.jsonl")
}

/// The identical system composition every loop test starts from: ALL
/// instances loaded and registered, the communication policy compiled from
/// chat-communication-v1, and the §7 dispatcher built from auto-routing
/// plus the explicit ops route.
fn loop_setup() -> (ContractRegistry, CommunicationPolicy, Dispatcher) {
    let contracts = load_contracts_dir(&instances_dir()).expect("every contract instance loads");
    let chat = contracts
        .iter()
        .find(|contract| contract.contract_id == "chat-communication-v1")
        .expect("chat-communication-v1 is among the instances");
    let policy = policy_from_contract(chat)
        .expect("chat-communication-v1 compiles into a communication policy");
    // §7 routing: auto_routes derives the fabric-declared routes
    // (chat-communication-v1 declares `message.received` as its input
    // stream, so the communication contract observes every accepted
    // delivery). engine-operations-v1 declares no inputs today, so the ops
    // route is registered explicitly whenever auto-routing does not
    // already cover it — register() documents itself as the add path
    // alongside auto-routing (friction 2, see module docs).
    let mut dispatcher = auto_routes(&contracts);
    if !dispatcher
        .affected_contracts("message.received")
        .contains(&"engine-operations-v1".to_string())
    {
        dispatcher.register("message.received", "engine-operations-v1");
    }
    let ids: Vec<String> = contracts
        .iter()
        .map(|contract| contract.contract_id.clone())
        .collect();
    let mut registry = ContractRegistry::new();
    for contract in contracts {
        registry
            .register(contract)
            .expect("every instance registers into the registry");
    }
    // Bulk load can leave a dependent stale when its dependency registers
    // after it (us1-spec §4; directory order is not dependency order): a
    // stale contract answers DEFER on every evaluation. Recompile the stale
    // dependents against the now-complete registry until none are stale —
    // the rounds converge because revalidation never introduces drift.
    for _ in 0..=ids.len() {
        let stale_ids: Vec<&String> = ids
            .iter()
            .filter(|id| !registry.get_stale(id).is_empty())
            .collect();
        if stale_ids.is_empty() {
            break;
        }
        for id in stale_ids {
            registry
                .revalidate(id)
                .expect("stale dependents revalidate against the complete registry");
        }
    }
    for id in &ids {
        assert!(
            registry.get_stale(id).is_empty(),
            "{id} must not be stale after revalidation"
        );
    }
    (registry, policy, dispatcher)
}

/// The §7 facts payload under which `engine-operations-v1`'s maintenance
/// prohibition `proh-start-during-maintenance` is a LIVE violation (the
/// pattern from the impact bridge's own tests): production mode and the
/// scheduled shutdown are TRUE and maintenance is in progress — the kernel
/// answers DENY.
fn maintenance_facts() -> serde_json::Value {
    json!({
        "facts": {
            "cond-production-mode": "TRUE",
            "cond-scheduled-shutdown": "TRUE",
            "cond-maintenance-in-progress": "TRUE",
        }
    })
}

/// The §7 + §10 ALLOW composition: a permitted delivery is accepted,
/// dispatched through auto-routing into kernel evaluation, every outcome
/// lands in the hash-chained ledger, and every per-contract notification
/// agrees with the ledger record it names. The loop settles to rest.
#[test]
fn the_full_allowed_loop() {
    let (registry, policy, mut dispatcher) = loop_setup();
    let ledger_path = fresh_ledger_path("the_full_allowed_loop");
    let mut ledger = Ledger::open(&ledger_path).expect("open ledger");
    let mut store = StateStore::new();
    let bridge = ImpactBridge::new(&registry);
    let mut queue = EventQueue::new();

    // §10: the communication is permitted by the COMPILED contract policy.
    let message = ChatMessage {
        from: "user",
        to: "assistant",
        message_contract: "chat-communication-v1",
        content: json!({ "text": "status check" }),
        key: "loop-1",
    };
    let receipt = receive(&message, &policy, &mut queue)
        .expect("user → assistant is a compiled §10 pair");
    assert_eq!(receipt.event_key, "loop-1");
    assert_eq!(receipt.from, "user");
    assert_eq!(receipt.to, "assistant");
    assert_eq!(receipt.message_contract, "chat-communication-v1");
    assert_eq!(queue.len(), 1, "exactly the fabric event is queued");

    // §7: dispatch. `max_steps = 1` consumes exactly the source event and
    // leaves its notifications on the queue for payload↔ledger inspection
    // (a full-drain pass would consume those too — they are unrouted).
    let mut handler = bridge.dispatcher_handler(&mut store, &mut ledger);
    let first = dispatcher.process_all(&mut queue, &mut handler, 1);
    assert_eq!(first.len(), 1, "one step: exactly the message.received event");
    assert_eq!(first[0].event_key, "loop-1");
    assert_eq!(first[0].event_type, "message.received");
    assert!(!first[0].failed);
    assert!(
        !first[0].contract_ids.is_empty(),
        "auto-routing found the affected contracts"
    );
    assert!(
        first[0]
            .contract_ids
            .contains(&"engine-operations-v1".to_string()),
        "the ops contract is among the affected"
    );
    assert!(
        first[0]
            .contract_ids
            .contains(&"chat-communication-v1".to_string()),
        "the fabric contract observes its own input stream"
    );
    assert!(
        first[0].resulting_events >= 1,
        "each evaluated contract publishes a notification"
    );

    // Every remaining queue event is a contract.evaluated notification.
    let mut notifications = Vec::new();
    while let Some(notification) = queue.pop() {
        notifications.push(notification);
    }
    assert!(
        notifications
            .iter()
            .all(|n| n.event_type == "contract.evaluated"),
        "only contract.evaluated notifications remain"
    );
    assert!(
        !notifications.is_empty(),
        "at least one contract.evaluated notification is in the queue"
    );
    assert!(
        dispatcher.affected_contracts("contract.evaluated").is_empty(),
        "notifications are data, not authority: no contract declares \
         contract.evaluated as an input"
    );

    // The ledger is the authority: reopened, chain-verified, and every
    // notification's payload outcome matches the record it names.
    drop(handler);
    drop(ledger);
    let mut reopened = Ledger::open(&ledger_path).expect("reopen ledger");
    let chain = reopened.verify_chain().expect("chain verifies");
    assert!(chain.ok, "the reopened hash chain verifies");

    let mut outcome_by_seq: std::collections::BTreeMap<u64, String> =
        std::collections::BTreeMap::new();
    for record in reopened.filter(Kind::Outcome) {
        assert_eq!(record.authority, "KERNEL", "the kernel is the authority");
        outcome_by_seq.insert(record.seq, record.outcome.as_str().to_string());
    }
    assert!(
        !outcome_by_seq.is_empty(),
        "at least one Outcome record with authority KERNEL"
    );
    assert_eq!(
        outcome_by_seq.len(),
        notifications.len(),
        "one ledger record per evaluation notification — §7 step 3 ↔ step 4"
    );
    for notification in &notifications {
        let seq = notification.payload["ledger_seq"]
            .as_u64()
            .expect("notification names its ledger seq");
        let outcome = outcome_by_seq
            .get(&seq)
            .unwrap_or_else(|| panic!("notification names missing ledger seq {seq}"));
        assert_eq!(
            outcome,
            notification.payload["outcome"].as_str().expect("outcome string"),
            "notification outcome and ledger record agree for {}",
            notification.payload["contract_id"]
        );
    }

    // Settlement: with the notifications consumed, the system is at rest —
    // a further pass dispatches nothing and records nothing further.
    let mut handler = bridge.dispatcher_handler(&mut store, &mut reopened);
    let rest = dispatcher.process_all(&mut queue, &mut handler, 50);
    assert!(
        rest.is_empty(),
        "the queue was already at rest: nothing further to dispatch"
    );
    drop(handler);
    assert!(queue.is_empty(), "the full loop ends at rest");
    assert_eq!(
        reopened.len(),
        outcome_by_seq.len(),
        "settlement recorded nothing further"
    );
}

/// The §10 law at system level: a REFUSED delivery leaves the whole system
/// untouched — no queue event, no ledger record, nothing to dispatch. The
/// full machinery (dispatcher, bridge, ledger) is armed and participates,
/// and still records nothing.
#[test]
fn the_denied_communication_loop() {
    let (registry, policy, mut dispatcher) = loop_setup();
    let ledger_path = fresh_ledger_path("the_denied_communication_loop");
    let mut ledger = Ledger::open(&ledger_path).expect("open ledger");
    let mut store = StateStore::new();
    let bridge = ImpactBridge::new(&registry);
    let mut queue = EventQueue::new();

    // planner → retriever is not a compiled pair of chat-communication-v1.
    let message = ChatMessage {
        from: "planner",
        to: "retriever",
        message_contract: "chat-communication-v1",
        content: json!({ "text": "gimme the cache" }),
        key: "loop-2",
    };
    match receive(&message, &policy, &mut queue) {
        Err(ChatError::CommunicationDenied { from, to }) => {
            assert_eq!(from, "planner");
            assert_eq!(to, "retriever");
        }
        other => panic!("expected CommunicationDenied, got {other:?}"),
    }
    assert_eq!(queue.len(), 0, "a policy refusal publishes nothing");

    // The armed pipeline has nothing to dispatch and nothing to record.
    let mut handler = bridge.dispatcher_handler(&mut store, &mut ledger);
    assert!(
        dispatcher
            .process_all(&mut queue, &mut handler, 50)
            .is_empty(),
        "nothing was ever queued to dispatch"
    );
    drop(handler);
    drop(ledger);
    let reopened = Ledger::open(&ledger_path).expect("reopen ledger");
    let chain = reopened.verify_chain().expect("chain verifies");
    assert!(chain.ok, "the untouched chain verifies");
    assert_eq!(
        reopened.len(),
        0,
        "a refused communication leaves the whole system untouched"
    );
    assert!(reopened.filter(Kind::Outcome).is_empty());
}

/// The full DENIED-evaluation composition: the §10 fabric ACCEPTS the
/// communication (acceptance ≠ authorisation), the §7 pipeline then
/// evaluates the behaviour against engine-operations-v1, the maintenance
/// prohibition fires, and the ledger records DENY with the prohibition
/// failure — both facts of the law visible in one system run.
#[test]
fn the_full_denied_evaluation_loop() {
    let (registry, policy, mut dispatcher) = loop_setup();
    let ledger_path = fresh_ledger_path("the_full_denied_evaluation_loop");
    let mut ledger = Ledger::open(&ledger_path).expect("open ledger");
    let mut store = StateStore::new();
    let bridge = ImpactBridge::new(&registry);
    let mut queue = EventQueue::new();

    // §10: the COMMUNICATION is lawful. The prohibited intent travels as
    // verbatim content data — sending it is not executing it.
    let message = ChatMessage {
        from: "user",
        to: "assistant",
        message_contract: "chat-communication-v1",
        content: json!({
            "text": "begin the maintenance shutdown now",
            "facts": maintenance_facts()["facts"],
        }),
        key: "loop-3-comm",
    };
    let receipt = receive(&message, &policy, &mut queue)
        .expect("the communication is permitted: sending is not executing");
    assert_eq!(receipt.event_key, "loop-3-comm");

    // §7: the AUTHORITATIVE facts event (friction 1, see module docs —
    // receive() nests content under payload["content"], while the bridge's
    // fact resolver reads the payload's top-level facts).
    queue
        .push(Event::new(
            "message.received",
            1,
            "loop-3-facts",
            maintenance_facts(),
            Priority::Normal,
        ))
        .expect("the facts event is queued");
    assert_eq!(
        queue.len(),
        2,
        "the accepted delivery and the facts event are queued, in order"
    );

    // Two dispatch steps: the accepted message first, then the facts event
    // (the queue is FIFO within a priority; the notifications produced by
    // step 1 are queued after the facts event).
    let mut handler = bridge.dispatcher_handler(&mut store, &mut ledger);
    let rounds = dispatcher.process_all(&mut queue, &mut handler, 2);
    assert_eq!(
        rounds.len(),
        2,
        "two dispatch rounds: the accepted message, then the facts event"
    );
    assert_eq!(rounds[0].event_key, "loop-3-comm");
    assert_eq!(rounds[0].event_type, "message.received");
    assert!(!rounds[0].failed);
    assert!(!rounds[0].contract_ids.is_empty());
    assert_eq!(rounds[1].event_key, "loop-3-facts");
    assert!(
        rounds[1]
            .contract_ids
            .contains(&"engine-operations-v1".to_string()),
        "the facts evaluation lands on engine-operations-v1"
    );

    // The DENY notification is on the queue, addressed to the ops contract,
    // keyed by the facts event that caused it.
    let mut deny_notification = None;
    let mut notification_count = 0usize;
    let mut seen_notifications = Vec::new();
    while let Some(notification) = queue.pop() {
        notification_count += 1;
        assert_eq!(notification.event_type, "contract.evaluated");
        seen_notifications.push(format!(
            "{} → {}",
            notification.key,
            notification.payload["outcome"].as_str().expect("outcome string")
        ));
        if notification.payload["contract_id"] == "engine-operations-v1"
            && notification.payload["outcome"] == "DENY"
        {
            deny_notification = Some(notification);
        }
    }
    let deny = deny_notification.unwrap_or_else(|| {
        panic!(
            "the prohibited behaviour produced a DENY notification; \
             notifications seen: {seen_notifications:?}"
        )
    });
    assert_eq!(deny.key, "loop-3-facts:engine-operations-v1");

    // The reopened ledger holds both facts of the law: the accepted-but-
    // unauthorised message evaluated as data awaiting clarification, and
    // the prohibited behaviour recorded as DENY with its failure.
    drop(handler);
    drop(ledger);
    let mut reopened = Ledger::open(&ledger_path).expect("reopen ledger");
    let chain = reopened.verify_chain().expect("chain verifies");
    assert!(chain.ok, "the reopened hash chain verifies");

    let mut outcome_by_seq: std::collections::BTreeMap<u64, String> =
        std::collections::BTreeMap::new();
    let mut deny_failure_recorded = false;
    let mut chat_event_needed_clarification = false;
    for record in reopened.filter(Kind::Outcome) {
        assert_eq!(record.authority, "KERNEL", "the kernel is the authority");
        let outcome = record.outcome.as_str().to_string();
        if outcome == "DENY" {
            deny_failure_recorded = !record.payload["failure"].is_null();
        }
        if outcome == "REQUIRE_CLARIFICATION"
            && record.payload["event_key"] == "loop-3-comm"
        {
            chat_event_needed_clarification = true;
        }
        outcome_by_seq.insert(record.seq, outcome);
    }
    assert_eq!(
        outcome_by_seq.len(),
        notification_count,
        "one ledger record per evaluation notification"
    );
    assert!(
        chat_event_needed_clarification,
        "the accepted message evaluated as data awaiting clarification, \
         not as an executed action"
    );
    let deny_seq = deny.payload["ledger_seq"].as_u64().expect("deny seq");
    assert_eq!(
        outcome_by_seq
            .get(&deny_seq)
            .expect("the DENY record is in the reopened ledger"),
        deny.payload["outcome"].as_str().expect("outcome string"),
        "the DENY notification and its ledger record agree"
    );
    assert!(
        deny_failure_recorded,
        "the DENY is recorded with the prohibition failure"
    );

    // Settlement: nothing further to dispatch, nothing further recorded.
    let mut handler = bridge.dispatcher_handler(&mut store, &mut reopened);
    let settle = dispatcher.process_all(&mut queue, &mut handler, 50);
    assert!(
        settle.is_empty(),
        "the queue is at rest: notifications were consumed by inspection"
    );
    drop(handler);
    assert!(queue.is_empty(), "the full loop ends at rest");
    assert_eq!(
        reopened.len(),
        outcome_by_seq.len(),
        "settlement recorded nothing further"
    );
}
