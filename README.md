# Everything Is a Contract (EIC) — Universal SystemOne

A contractual operating model for intelligence — and a working Rust engine that
practises it: **every action is authorised by a contract, every outcome is
recorded in a tamper-evident ledger, and nothing — not even the system itself —
is above its own rules.**

EIC is built to a fixed architecture. The canonical specifications
([`spec.md`](spec.md), [`us1-spec.md`](us1-spec.md)) are never edited; the code
converges toward them slice by slice, with an acceptance gate per roadmap phase
([`plan.md`](plan.md), [`todo.md`](todo.md)).

## The idea

Conventional software scatters authority: whoever holds the API key, the admin
flag, or the model prompt decides what happens. EIC inverts that. Behaviour is
declared in **contract instances** (plain JSON), compiled to a typed IR, and
evaluated by a kernel whose verdicts are fully deterministic. Models, chat
messages, schedulers, editors — everything that *wants* something goes through
a contract. What comes out is not an action but an **outcome**, hash-chained
into an append-only ledger:

```
Contract (JSON) → Compiler → typed IR → Registry (compile-once, staleness-aware)
                                            ↓
     Event → Queue → Dispatcher → Impact bridge → Kernel evaluation
                                            ↓
              Outcome (Allow / Deny / Defer / Escalate / RequireApproval / …)
                                            ↓
                        Hash-chained ledger ← verified on every restart
```

## The laws

The kernel enforces a small set of non-negotiable rules, each proven by tests:

- **An unknown condition is not automatically true** → `RequireClarification`.
- **An absent permission is not a permission** → `Deny`.
- **A prohibition cannot be overridden** — not by the owner, not by a model,
  not by another contract. Prohibitions fire and are recorded.
- **Unconfirmed authority is not authority** → `RequireApproval`.
- **A stale contract is not a valid one** — drifted dependencies force
  `Defer` until recompiled.
- **Full determinism** — the same contract, state, and proposal always produce
  the identical verdict and trace.
- **The proposal law** — a model's validated response is a *proposal* carrying
  exactly six wire keys; authority-class fields are rejected at the gate.
- **Communication ≠ authority** (§10) — receiving a message, from anyone,
  never authorises its contents. A model may propose anything and still be
  unable to execute anything.
- **Validity is a hard gate, not a penalty** (§12) — the learner's rewards go
  to zero on invalid contracts; the learner may propose better policies but
  can never silently rewrite governing contracts.

## Documents

| File | Role |
|---|---|
| [spec.md](spec.md) | Canonical requirements and architecture (§1–§18). Never edited during implementation. |
| [us1-spec.md](us1-spec.md) | The US1 system specification: contract language, kernel laws, ledger, event runtime, chat fabric, learning integration, editor. Never edited. |
| [plan.md](plan.md) | Development plan: phases, deliverables, acceptance gates, risks. |
| [todo.md](todo.md) | Live task tracker with per-phase acceptance gates. |
| [README.md](README.md) | This overview. |

## Layout

| Directory | Contents |
|---|---|
| `contracts/` | Contract schemas (`schema/`), instances (`instances/`), interpretation fixtures (`fixtures/`) |
| `engine/` | Rust deterministic contract engine (`eic-engine`) — the whole runtime |
| `editor/` | Godot contract editor (Godot 4.8) |
| `training/` | Python training pipeline (Phases 7–11) |
| `ledger/` | Evidence ledger data (§14.2) |

Inside `engine/src/`: `contract/` (compiler, IR, registry, staleness),
`kernel/` (authority gate, evaluator, state), `ledger/` (hash-chained records),
`events/` (queue, dispatcher, scheduler, impact bridge), `models/` (nine
operations, validation gate, adapters, level routing), `api/` (SystemOne +
chat fabric), `learning/` (episodes, rewards, datasets), `loop_runtime/`,
`tests/` (full-pipeline proofs).

## The nine SystemOne operations (§9)

`observe · classify · decide · choose · score · plan · critique · verify ·
explain` — the complete model surface. Every call flows through the validation
gate; nothing a model returns is ever executed directly.

## Status

Roadmap phases (details in [todo.md](todo.md)):

- **P1–P4 — complete.** Contract language, compiler/IR/registry, kernel and
  ledger, event runtime (queue, dispatcher, scheduler, impact bridge).
- **P5 — nearly complete.** Schemas, gate, adapters, routing done; Level 1/2
  real providers await P7's training stages.
- **P6 — in progress.** Chat fabric and communication contracts done.
- **P7 — foundation done.** Contractual environment, episode corpus, reward
  layer; dataset generation and Qwen3.5-4B SFT (LoRA-only) next.
- **P8 — pending.** Editor completion: isolation, impact views, canary
  monitor, approval-gated editing.

217 tests green at the last gate (2026-12-22). A phase gate is ticked only
after the full suite passes — no exceptions.

## Verified toolchain (updated 2026-12-22)

- Rust / cargo 1.97.1
- Python 3.13.12
- Godot 4.8 stable (`godot48.bat` wrapper)
- Training GPU: Lappy RTX 3060 Laptop 6 GB, shared, queue-only (`gpu-manager` :8489)

## Build

```sh
cd engine
cargo build     # zero warnings is the standing bar
cargo test      # lib + integration suites
```

Contracts are loaded from `contracts/instances/` at runtime; test fixtures
write only under `engine/target/`.

---

*Everything is a contract — including this repository's own process: agents
implement, the orchestrator verifies, gates tick only on green, and the ledger
remembers everything.*
