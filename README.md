# Everything Is a Contract (EIC)

**A contract-governed runtime where every action is authorised by a contract, every outcome is recorded in a tamper-evident ledger, and nothing — not even the system itself — is above its own rules.**

EIC inverts how software handles authority. Conventional systems scatter it: whoever holds the API key, the admin flag, or the model prompt decides what happens. In EIC, behaviour is declared in **contract instances** (plain JSON), compiled to a typed intermediate representation, and evaluated by a deterministic kernel. Models, chat messages, schedulers, editors — everything that *wants* something goes through a contract. What comes out is never an action; it is an **outcome**, hash-chained into an append-only ledger.

```
Contract (JSON) → Compiler → typed IR → Registry (compile-once, staleness-aware)
                                            ↓
     Event → Queue → Dispatcher → Impact bridge → Kernel evaluation
                                            ↓
       Outcome: Allow · Deny · Defer · Escalate · RequireApproval · RequireClarification
                                            ↓
                     Hash-chained ledger ← verified on every restart
```

The whole pipeline runs locally, deterministically, in milliseconds — the same contract, state, and proposal always produce the identical verdict and trace.

## The laws

Nine rules the kernel enforces. Each is proven by a named test, not a comment.

| Law | Enforcement |
|---|---|
| An unknown condition is not automatically true | `RequireClarification` |
| An absent permission is not a permission | `Deny` |
| A prohibition cannot be overridden — by anyone | fires + `ProhibitionHit` recorded |
| Unconfirmed authority is not authority | `RequireApproval` |
| A stale contract is not a valid one | `Defer` until recompiled |
| Full determinism | byte-identical verdicts and traces |
| The proposal law — a model's answer is a proposal, never an action | authority-class fields rejected at the gate |
| Communication ≠ authority (§10) — receiving a message never authorises its contents | receipts structurally cannot carry authority |
| Validity is a hard gate, not a penalty (§12) — the learner can propose, never rewrite | rewards forced to zero on invalid contracts |

The proposal law deserves its own line: a model's validated response carries **exactly six wire keys**. A canned response containing `"authority": "owner"` is rejected by the gate with `UnknownField { field: "authority" }` — and that rejection is tested at the provider boundary, at the router, and at the chat fabric.

## Using the engine

Every stage is a public, composable API. Abbreviated from [`engine/tests/full_loop.rs`](engine/tests/full_loop.rs), the end-to-end integration proof:

```rust
use eic_engine::{api, contract, events, kernel, ledger};

// 1. Load and compile the governing contracts (plain JSON instances).
let contracts = contract::loader::load_contracts_dir(&instances_dir)?;
let mut registry = contract::registry::ContractRegistry::new();
for c in &contracts { registry.register(c.clone())?; }

// 2. Routing is derived from what contracts themselves declare.
let mut dispatcher = events::auto_routes(&contracts);
let bridge = events::ImpactBridge::new(&registry);

// 3. Communication policy is contract data too (§10).
let chat_contract = contracts.iter().find(|c| c.contract_id == "chat-communication-v1").unwrap();
let policy = api::policy_from_contract(chat_contract)?;

let mut queue = events::EventQueue::new();
let mut store = kernel::StateStore::new();
let mut ledger = ledger::Ledger::open(&ledger_path)?;

// 4. Receive a message — accepted for delivery, never for execution.
api::receive(&api::ChatMessage {
    from: "user", to: "assistant", message_contract: "chat-communication-v1",
    content: serde_json::json!({ "text": "status check" }), key: "loop-1",
}, &policy, &mut queue)?;

// 5. Dispatch: affected contracts are evaluated by the kernel,
//    every outcome is hash-chained, notifications are published.
let mut handler = bridge.dispatcher_handler(&mut store, &mut ledger);
for report in dispatcher.process_all(&mut queue, &mut handler, 50) { /* … */ }

// 6. The ledger re-opens and verifies — the record IS the authority.
ledger.verify_chain()?;
```

And a contract instance is exactly what it sounds like — clauses that mean what they say, no code required:

```json
{
  "permission_id": "perm-user-to-assistant",
  "function": "PERMIT",
  "statement": "user may communicate with assistant",
  "subject": "user",
  "action": "communicate",
  "object": "assistant",
  "authority": "assistant"
}
```

## The nine model operations (§9)

`observe · classify · decide · choose · score · plan · critique · verify · explain`

The complete model surface. Every call flows through the validation gate; nothing a model returns is ever executed directly. Routing across the three execution levels — **Direct** (deterministic, no model), **Assisted** (small-model interpretation), **Reasoned** (complex reasoning) — is a provider *selection*, never an authorisation.

## Repository layout

| Path | Contents |
|---|---|
| `contracts/` | The governing contracts themselves — schemas (`schema/`), live instances (`instances/`), fixtures (`fixtures/`) |
| `engine/` | The Rust runtime (`eic-engine`, edition 2021): `contract/` compiler · IR · registry · staleness — `kernel/` authority gate · evaluator · state — `ledger/` hash-chained records — `events/` queue · dispatcher · scheduler · impact bridge — `models/` operations · gate · adapters · routing — `api/` SystemOne · chat fabric — `learning/` episodes · rewards · datasets — `loop_runtime/` · `tests/` full-pipeline proofs |
| `editor/` | Godot 4.8 contract editor |
| `training/` | Python training pipeline (Qwen3.5-4B, LoRA-only — P7) |
| `ledger/` | Evidence ledger data (§14.2) |

## Status

| Phase | Scope | State |
|---|---|---|
| P1 | Contract language | ✅ complete |
| P2 | Compiler, IR, registry, versioning | ✅ complete |
| P3 | Kernel, ledger, Loop Contracts | ✅ complete |
| P4 | Event runtime: queue, dispatcher, scheduler, impact bridge | ✅ complete |
| P5 | Model schemas, gate, adapters, routing | nearly — Level 1/2 providers await training |
| P6 | Chat integration | core done — facts-through-fabric hoisting remains |
| P7 | Learning: environment, corpus, rewards | foundation done — SFT/RL stages pending |
| P8 | Editor completion | pending |

**225 tests green** at publish (222 lib + 3 integration). A phase gate is ticked only after the full suite passes — the gate discipline is part of the project.

## Build

```sh
cd engine
cargo build    # zero warnings is the standing bar
cargo test     # lib + integration suites
```

Contracts load from `contracts/instances/`; tests write only under `engine/target/`. Verified toolchain: Rust 1.97.1 · Python 3.13.12 · Godot 4.8 stable.

## Design documents

- [`spec.md`](spec.md) — canonical requirements and architecture (§1–§18). Never edited during implementation.
- [`us1-spec.md`](us1-spec.md) — the US1 system specification: contract language, kernel laws, ledger, event runtime, chat fabric, learning integration, editor. Never edited.
- [`plan.md`](plan.md) — phased plan with acceptance gates · [`todo.md`](todo.md) — live gate status.

The spec documents are load-bearing: the implementation converges toward them slice by slice, and every deviation an agent discovered was reported and recorded rather than silently patched into the docs.
