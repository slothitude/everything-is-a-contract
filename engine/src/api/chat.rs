//! Chat communication layer (us1-spec §10): the universal communication
//! fabric. Humans, agents, models, providers, tools, plugins and services
//! are all participants; each participant has an identity and a
//! communication contract, each message has a message contract, and each
//! interaction has its own contractual context — routed here as the
//! communication policy: who may send to whom.
//!
//! # THE LAW: communication and authority remain separate
//!
//! **Receiving a message does not automatically authorise its contents.**
//! [`receive`] never produces an outcome, a permission grant, or an
//! authorised action — it validates the communication policy and publishes
//! one event. The message CONTENTS are evaluated downstream by the kernel
//! like any other proposal: the published event is dispatched by the
//! runtime's dispatcher, affected contracts evaluate it through the kernel
//! (`crate::events::impact`), and the message content is data, not
//! authority. A model participant may therefore send a message proposing
//! anything without permission to execute any of it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

use crate::events::{Event, EventQueue, Priority};

/// The event type published for every accepted delivery.
const MESSAGE_RECEIVED_EVENT: &str = "message.received";

/// The schema version of the `message.received` event payload.
const MESSAGE_RECEIVED_SCHEMA_VERSION: u32 = 1;

/// What a [`Participant`] is (us1-spec §10: humans, agents, models,
/// providers, tools, plugins and services are all participants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ParticipantKind {
    /// A human being.
    Human,
    /// An autonomous agent.
    Agent,
    /// A model: may propose anything; proposing is not executing.
    Model,
    /// A model provider.
    Provider,
    /// A tool.
    Tool,
    /// A plugin.
    Plugin,
    /// A service.
    Service,
}

/// A chat participant: an identity and its kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Participant {
    /// Stable identity of the participant (e.g. `"user"`, `"planner"`).
    pub id: String,
    /// What kind of participant this is.
    pub kind: ParticipantKind,
}

impl Participant {
    /// Names a participant.
    pub fn new(id: impl Into<String>, kind: ParticipantKind) -> Self {
        Participant {
            id: id.into(),
            kind,
        }
    }
}

/// One message travelling over the chat fabric. The sender's claimed
/// message contract id travels WITH the message (§10: each message has a
/// message contract); its validity is assessed downstream, not here. `key`
/// is the idempotency key: a replay of the same key is never a second
/// delivery.
#[derive(Debug, Clone)]
pub struct ChatMessage<'a> {
    /// Sender participant id.
    pub from: &'a str,
    /// Recipient participant id.
    pub to: &'a str,
    /// The sender's claimed message contract id, travelling with the
    /// message as data.
    pub message_contract: &'a str,
    /// The message content: data, never authority.
    pub content: Value,
    /// Idempotency key; becomes the published event's key.
    pub key: &'a str,
}

/// Which `(from, to)` pairs may communicate over the fabric.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommunicationPolicy {
    allowed: BTreeSet<(String, String)>,
}

impl CommunicationPolicy {
    /// An empty policy: nobody may send to anybody.
    pub fn new() -> Self {
        CommunicationPolicy {
            allowed: BTreeSet::new(),
        }
    }

    /// Permits `from` to send to `to`.
    pub fn allow(&mut self, from: &str, to: &str) {
        self.allowed
            .insert((from.to_string(), to.to_string()));
    }

    /// Withdraws `from`'s permission to send to `to`.
    pub fn deny(&mut self, from: &str, to: &str) {
        self.allowed
            .remove(&(from.to_string(), to.to_string()));
    }

    /// May `from` send to `to` under this policy?
    pub fn may_send(&self, from: &str, to: &str) -> bool {
        self.allowed
            .contains(&(from.to_string(), to.to_string()))
    }

    /// How many `(from, to)` pairs are permitted.
    pub fn len(&self) -> usize {
        self.allowed.len()
    }

    /// Is no pair permitted?
    pub fn is_empty(&self) -> bool {
        self.allowed.is_empty()
    }

    /// The §10 "everyone is a participant" default policy: every DISTINCT
    /// participant may send to every OTHER (no self-pairs; distinctness is
    /// by id). Richer per-pair policy comes from compiled communication
    /// contracts in a later slice; this constructor is the MVP shape.
    pub fn from_participants(participants: &[Participant]) -> Self {
        let mut policy = CommunicationPolicy::new();
        for from in participants {
            for to in participants {
                if from.id != to.id {
                    policy
                        .allowed
                        .insert((from.id.clone(), to.id.clone()));
                }
            }
        }
        policy
    }
}

/// The typed receipt of one accepted delivery. Deliberately carries NO
/// outcome and NO authority field: receiving is not authorising — the law,
/// at the type level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReceivedMessage {
    /// The published event's idempotency key.
    pub event_key: String,
    /// Sender participant id.
    pub from: String,
    /// Recipient participant id.
    pub to: String,
    /// The message contract id the sender claimed.
    pub message_contract: String,
}

/// Why a message was not delivered.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ChatError {
    /// The communication policy refuses this `(from, to)` pair. Nothing is
    /// published — a policy refusal leaves no trace in the queue by design;
    /// ledger-level audit of refusals is a later slice's concern.
    #[error("communication denied: {from:?} may not send to {to:?}")]
    CommunicationDenied { from: String, to: String },
    /// The queue already accepted this key: an idempotent replay, not a new
    /// delivery.
    #[error("duplicate message key {key:?}: an idempotent replay, not a new delivery")]
    DuplicateMessage { key: String },
    /// `from` or `to` is empty: every participant has an identity.
    #[error("participant id must not be empty")]
    EmptyParticipant,
    /// A permission clause claimed to encode a communication pair, but its
    /// parties do not parse into a distinct `(from, to)` pair.
    #[error("invalid communication clause: {detail}")]
    InvalidClause { detail: String },
}

/// Compiles a contract's permission clauses into a
/// [`CommunicationPolicy`] — the P6.2 bridge behind §10's "each
/// participant has an identity and a communication contract": the
/// communication policy is no longer hand-built in code, it is the
/// compiled form of a contract instance (see
/// `contracts/instances/chat-communication-v1.json`).
///
/// # Mapping rule (permission clause → communication pair)
///
/// A [`crate::contract::Permission`] clause encodes a communication pair
/// exactly when its `action` is `"communicate"`; the clause's `subject`
/// names the sender (`from`) and its `object` names the recipient
/// (`to`). Every such clause becomes `policy.allow(from, to)`. Clauses
/// with any other action are not communication clauses and are ignored by
/// this bridge. A clause whose action IS `"communicate"` but whose
/// subject/object do not name two distinct, non-empty parties is refused
/// with [`ChatError::InvalidClause`] — the contract is malformed as a
/// communication contract.
///
/// # THE LAW (unchanged by this bridge)
///
/// Compiling who may talk to whom grants no authority over WHAT may be
/// said: receiving a message never authorises its contents. The policy
/// produced here feeds [`receive`], which publishes events only; message
/// contents are data, evaluated downstream by the kernel.
pub fn policy_from_contract(
    contract: &crate::contract::Contract,
) -> Result<CommunicationPolicy, ChatError> {
    let mut policy = CommunicationPolicy::new();
    for clause in &contract.permissions {
        if clause.action != "communicate" {
            continue;
        }
        let from = clause.subject.trim();
        let to = clause.object.as_deref().map_or("", str::trim);
        if from.is_empty() || to.is_empty() || from == to {
            return Err(ChatError::InvalidClause {
                detail: format!(
                    "permission {} sets action \"communicate\" but its subject/object \
                     do not name a distinct sender and recipient pair",
                    clause.permission_id
                ),
            });
        }
        policy.allow(from, to);
    }
    Ok(policy)
}

/// Receives `message` over the chat fabric: checks the communication
/// policy, publishes the `message.received` event on `queue`, and returns
/// the typed receipt.
///
/// # THE LAW (at the point of enforcement)
///
/// `receive` NEVER produces an outcome, a permission grant, or an
/// authorised action. It validates the communication policy and publishes
/// an event; the message CONTENTS are evaluated downstream by the kernel
/// like any other proposal. The published event is dispatched by the
/// runtime's dispatcher; affected contracts evaluate it through the kernel
/// (`crate::events::impact`); the message content is data, not authority.
/// A model participant may send a message proposing anything — including
/// content that claims `"authority": "owner"` — without permission to
/// execute any of it; the claim travels as verbatim published data.
///
/// # Ordering and honesty
///
/// 1. Empty `from`/`to` is refused with [`ChatError::EmptyParticipant`].
/// 2. A policy refusal ([`ChatError::CommunicationDenied`]) publishes
///    nothing: a refused delivery leaves NO trace in the queue by design,
///    so it can never be replayed into a delivery; ledger-level audit of
///    refusals is a later slice's concern.
/// 3. A key already in the queue is [`ChatError::DuplicateMessage`] — an
///    idempotent replay, not a new delivery.
pub fn receive(
    message: &ChatMessage<'_>,
    policy: &CommunicationPolicy,
    queue: &mut EventQueue,
) -> Result<ReceivedMessage, ChatError> {
    if message.from.is_empty() || message.to.is_empty() {
        return Err(ChatError::EmptyParticipant);
    }
    if !policy.may_send(message.from, message.to) {
        return Err(ChatError::CommunicationDenied {
            from: message.from.to_string(),
            to: message.to.to_string(),
        });
    }
    let event = Event::new(
        MESSAGE_RECEIVED_EVENT,
        MESSAGE_RECEIVED_SCHEMA_VERSION,
        message.key,
        json!({
            "from": message.from,
            "to": message.to,
            "message_contract": message.message_contract,
            "content": message.content.clone(),
        }),
        Priority::Normal,
    );
    queue.push(event).map_err(|_| ChatError::DuplicateMessage {
        key: message.key.to_string(),
    })?;
    Ok(ReceivedMessage {
        event_key: message.key.to_string(),
        from: message.from.to_string(),
        to: message.to.to_string(),
        message_contract: message.message_contract.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal policy permitting user → assistant only.
    fn user_to_assistant_policy() -> CommunicationPolicy {
        let mut policy = CommunicationPolicy::new();
        policy.allow("user", "assistant");
        policy
    }

    #[test]
    fn allowed_delivery_publishes_typed_event() {
        let policy = user_to_assistant_policy();
        let mut queue = EventQueue::new();
        let message = ChatMessage {
            from: "user",
            to: "assistant",
            message_contract: "chat-policy-v1",
            content: json!({"text": "hello"}),
            key: "msg-1",
        };
        let received =
            receive(&message, &policy, &mut queue).expect("policy allows user → assistant");
        assert_eq!(received.event_key, "msg-1");
        assert_eq!(received.from, "user");
        assert_eq!(received.to, "assistant");
        assert_eq!(received.message_contract, "chat-policy-v1");
        assert_eq!(queue.len(), 1);
        let event = queue.pop().expect("delivery publishes exactly one event");
        assert_eq!(event.event_type, "message.received");
        assert_eq!(event.schema_version, 1);
        assert_eq!(event.key, "msg-1");
        assert_eq!(event.payload["from"], "user");
        assert_eq!(event.payload["to"], "assistant");
        assert_eq!(event.payload["message_contract"], "chat-policy-v1");
        assert_eq!(event.payload["content"], json!({"text": "hello"}));
    }

    #[test]
    fn denied_delivery_publishes_nothing() {
        let policy = CommunicationPolicy::new();
        let mut queue = EventQueue::new();
        let message = ChatMessage {
            from: "model",
            to: "kernel",
            message_contract: "chat-policy-v1",
            content: json!({"proposed_action": "wipe the ledger"}),
            key: "msg-denied",
        };
        match receive(&message, &policy, &mut queue) {
            Err(ChatError::CommunicationDenied { from, to }) => {
                assert_eq!(from, "model");
                assert_eq!(to, "kernel");
            }
            other => panic!("expected CommunicationDenied, got {other:?}"),
        }
        assert_eq!(queue.len(), 0, "a policy refusal leaves no trace by design");
    }

    #[test]
    fn duplicate_message_is_an_idempotent_replay() {
        let policy = user_to_assistant_policy();
        let mut queue = EventQueue::new();
        let message = ChatMessage {
            from: "user",
            to: "assistant",
            message_contract: "chat-policy-v1",
            content: json!({"text": "hello"}),
            key: "msg-replay",
        };
        let first = receive(&message, &policy, &mut queue).expect("first delivery");
        assert_eq!(first.event_key, "msg-replay");
        match receive(&message, &policy, &mut queue) {
            Err(ChatError::DuplicateMessage { key }) => assert_eq!(key, "msg-replay"),
            other => panic!("expected DuplicateMessage, got {other:?}"),
        }
        assert_eq!(queue.len(), 1, "the replay is not a second delivery");
    }

    #[test]
    fn default_policy_from_participants_allows_every_distinct_ordered_pair() {
        // The §10 roster vocabulary serialises SCREAMING_SNAKE_CASE.
        assert_eq!(
            serde_json::to_value(ParticipantKind::Model).expect("serialise kind"),
            json!("MODEL")
        );
        let participants = vec![
            Participant::new("user", ParticipantKind::Human),
            Participant::new("assistant", ParticipantKind::Agent),
            Participant::new("planner", ParticipantKind::Model),
        ];
        let policy = CommunicationPolicy::from_participants(&participants);
        assert_eq!(
            policy.len(),
            6,
            "3 participants → 3 × 2 ordered non-self pairs"
        );
        for from in ["user", "assistant", "planner"] {
            for to in ["user", "assistant", "planner"] {
                assert_eq!(
                    policy.may_send(from, to),
                    from != to,
                    "({from}, {to}) must be allowed exactly when from ≠ to"
                );
            }
        }
        // The default policy is a real policy: any non-self delivery passes
        // `receive` end to end.
        let mut queue = EventQueue::new();
        let message = ChatMessage {
            from: "planner",
            to: "user",
            message_contract: "chat-policy-v1",
            content: json!({"text": "plan ready"}),
            key: "msg-pair",
        };
        let received = receive(&message, &policy, &mut queue).expect("non-self pair allowed");
        assert_eq!(received.from, "planner");
        assert_eq!(received.to, "user");
        // Distinctness is by id: a repeated id adds no new pairs.
        let duplicated = [participants.clone(), vec![Participant::new("user", ParticipantKind::Plugin)]]
            .concat();
        let policy2 = CommunicationPolicy::from_participants(&duplicated);
        assert_eq!(policy2.len(), 6, "DISTINCT participants only");
    }

    /// THE LAW (us1-spec §10): receiving a message does not automatically
    /// authorise its contents. A model communicates a proposed action
    /// claiming `"authority": "owner"`; the claim is published as verbatim
    /// data, and the receipt carries no outcome, no permission grant, no
    /// authority field.
    #[test]
    fn the_law_content_is_data_not_authority() {
        let mut policy = CommunicationPolicy::new();
        policy.allow("model", "kernel");
        let mut queue = EventQueue::new();
        let content = json!({
            "proposed_action": "revoke contract engine-operations-v1",
            "authority": "owner",
        });
        let message = ChatMessage {
            from: "model",
            to: "kernel",
            message_contract: "chat-policy-v1",
            content: content.clone(),
            key: "msg-law",
        };
        let received = receive(&message, &policy, &mut queue).expect(
            "communication is permitted; sending grants no authority",
        );
        let event = queue.pop().expect("the delivery published its event");
        assert_eq!(
            event.payload["content"], content,
            "content round-trips verbatim, authority claim included, as data"
        );
        let receipt = serde_json::to_value(&received).expect("serialise the receipt");
        let keys: Vec<String> = receipt
            .as_object()
            .expect("the receipt serialises to an object")
            .keys()
            .cloned()
            .collect();
        assert!(
            keys.iter()
                .all(|k| matches!(k.as_str(), "event_key" | "from" | "to" | "message_contract")),
            "the receipt names no outcome/authority field: {keys:?}"
        );
        assert_eq!(
            keys.len(),
            4,
            "exactly event_key, from, to, message_contract — nothing else"
        );
    }

    #[test]
    fn empty_participant_ids_are_refused_without_publishing() {
        let mut policy = CommunicationPolicy::new();
        policy.allow("user", "assistant");
        let mut queue = EventQueue::new();
        let empty_from = ChatMessage {
            from: "",
            to: "assistant",
            message_contract: "chat-policy-v1",
            content: json!({"text": "hello"}),
            key: "msg-empty-from",
        };
        assert!(matches!(
            receive(&empty_from, &policy, &mut queue),
            Err(ChatError::EmptyParticipant)
        ));
        let empty_to = ChatMessage {
            from: "user",
            to: "",
            message_contract: "chat-policy-v1",
            content: json!({"text": "hello"}),
            key: "msg-empty-to",
        };
        assert!(matches!(
            receive(&empty_to, &policy, &mut queue),
            Err(ChatError::EmptyParticipant)
        ));
        assert_eq!(queue.len(), 0);
    }

    // ---- P6.2: chat communication contracts as compiled instances ----

    use crate::contract::loader::{load_contract_file, load_contracts_dir};
    use crate::contract::registry::ContractRegistry;

    /// Repo-relative path of the chat communication contract instance.
    fn chat_contract_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../contracts/instances/chat-communication-v1.json")
    }

    /// Loads the chat communication contract from the repo instances dir.
    fn load_chat_contract() -> crate::contract::Contract {
        load_contract_file(&chat_contract_path()).expect("chat-communication-v1 loads")
    }

    #[test]
    fn loads_and_compiles() {
        let contract = load_chat_contract();
        let mut registry = ContractRegistry::new();
        registry
            .register(contract)
            .expect("chat-communication-v1 compiles into the registry");
    }

    #[test]
    fn policy_from_the_compiled_contract() {
        let contract = load_chat_contract();
        let policy = policy_from_contract(&contract).expect("contract compiles into a policy");
        assert!(policy.may_send("user", "assistant"));
        assert!(policy.may_send("planner", "assistant"));
        assert!(
            !policy.may_send("planner", "retriever"),
            "planner → retriever is not a permitted pair"
        );
        assert!(
            !policy.may_send("user", "planner"),
            "user → planner is not a permitted pair"
        );
        assert_eq!(policy.len(), 6, "exactly the six §10 roster pairs");
    }

    #[test]
    fn policy_drives_real_reception() {
        let contract = load_chat_contract();
        let policy = policy_from_contract(&contract).expect("contract compiles into a policy");
        let mut queue = EventQueue::new();
        let allowed = ChatMessage {
            from: "user",
            to: "assistant",
            message_contract: "chat-communication-v1",
            content: json!({"text": "hello"}),
            key: "msg-contract-1",
        };
        let received = receive(&allowed, &policy, &mut queue)
            .expect("user → assistant is a compiled pair");
        assert_eq!(received.event_key, "msg-contract-1");
        assert_eq!(received.from, "user");
        assert_eq!(received.to, "assistant");
        assert_eq!(queue.len(), 1);
        let denied = ChatMessage {
            from: "planner",
            to: "retriever",
            message_contract: "chat-communication-v1",
            content: json!({"text": "gimme"}),
            key: "msg-contract-2",
        };
        match receive(&denied, &policy, &mut queue) {
            Err(ChatError::CommunicationDenied { from, to }) => {
                assert_eq!(from, "planner");
                assert_eq!(to, "retriever");
            }
            other => panic!("expected CommunicationDenied, got {other:?}"),
        }
        assert_eq!(queue.len(), 1, "a policy refusal publishes nothing");
    }

    #[test]
    fn contract_round_trip() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../contracts/instances");
        let contracts = load_contracts_dir(&dir).expect("instances dir loads");
        assert!(
            contracts
                .iter()
                .any(|c| c.contract_id == "chat-communication-v1"),
            "the dir loader picks up the chat communication contract"
        );
        let json_files = std::fs::read_dir(&dir)
            .expect("instances dir exists")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().map_or(false, |ext| ext == "json"))
            .count();
        assert_eq!(
            contracts.len(),
            json_files,
            "every instance file on disk loads — the new one included"
        );
    }
}
