# Everything Is a Contract — Development Plan

**Project:** EIC / Universal SystemOne
**Source of truth:** [spec.md](spec.md) — founding architecture, saved verbatim 2026-12-20. This plan does not alter it.
**Technical authority:** [us1-spec.md](us1-spec.md) — US1 runtime implementation spec, saved verbatim 2026-12-20.
**Derived:** [plan.md](plan.md) (this file) · [todo.md](todo.md) (live task tracker)

## How the four documents relate

- **spec.md** — canonical requirements and architecture (§1–§18). Never edited during implementation; changes go through a new version, per spec §3.2 and §14.2.
- **us1-spec.md** — technical implementation spec for the US1 runtime (§1–§18): universal envelope, compiler/IR, kernel, events, model interface, persistence, performance, roadmap. Governs how the runtime is built; spec.md remains the authority on identity, meaning, the four foundational contracts, the canary and US1:find.
- **plan.md** — how and in what order we build it: phases, deliverables, acceptance gates, risks. This file.
- **todo.md** — the current actionable checklist, derived from this plan. Updated as work proceeds.

## Verified environment (2026-12-20, Rog)

| Item | Verified state | Impact on plan |
|---|---|---|
| Rust / cargo | 1.97.1 | Phases 1, 3, 5 unblocked |
| Python | 3.13.12 | Phases 7–11 orchestration unblocked |
| Git | 2.53.0 | Version control unblocked |
| Godot | **4.7.1** — spec §14.1 names 4.8 | Gate decision required before Phase 4 |
| Training GPU | Lappy RTX 3060 Laptop **6GB**, shared, queue-only (gpu-manager :8489; GPU law) | Phase 8 must measure real VRAM; QLoRA or cloud likely (spec §11.3 anticipates this) |
| Local inference | llama-swap :8180 on Lappy; a `qwen35-4b` model is referenced as on-demand (to verify) | Phase 8/12 local path exists |

## Governing rules

All work is bound by spec §16 (fundamental architectural rules). Two that shape sequencing:

- **Interpretation is not execution** — model output is proposal; the deterministic engine validates (§2.2).
- **No model may silently rewrite its governing contracts** — contract files are immutable revisions; every change is a new version with recorded authority.

---

## Revision 2 — US1 runtime spec incorporated (2026-12-20)

us1-spec.md is now the technical implementation spec for the runtime. Its §17 roadmap re-sequences the build as follows, superseding the original order below; the acceptance gates from spec §15 remain the completion authority.

| US1 phase (us1-spec §17) | Scope | Absorbs from the original order |
|---|---|---|
| US1-P1 Universal contract foundation | Universal envelope (us1-spec §3), semantic vocabulary, relationship types, lifecycle, parser + validator | P1 contract language + first half of P5 Rust engine |
| US1-P2 Compiler and IR | Typed IR, reference resolution, type-checking, compile-once, contract versioning | new |
| US1-P3 Execution kernel | Evaluator, authority checks, state machine engine, execution + verification, deterministic failure handling | second half of P5 |
| US1-P4 Event runtime | Event queue, scheduler, dependency resolution, retries, checkpoints, Loop Contract | P3 Loop Contract + new event runtime |
| US1-P5 Model integration | Universal model request/response schemas, provider adapters, raw-JSON validation, routing, Level 0/1/2 execution | part of P12 runtime integration |
| US1-P6 *Chat integration | Participants, message contracts, communication permissions, message routing | rest of P12 |
| US1-P7 Learning | Contractual datasets, Qwen3.5-4B SFT, simulated contract environment, preference optimisation, RL | P7–P11 |
| US1-P8 Editor and visualisation | Contract Tree, editor, relationship graph, state machine editor, diagnostics, execution tracing | P4 Godot editor |

Retained from spec.md, outside the US1 roadmap (still required):

- **Four foundational contracts + canary boot** (spec §4–§5) — boot integrity is not covered by us1-spec.
- **US1:find retrieval** (spec §8) — cross-conversation retrieval with provenance; integrates as a US1 operation after US1-P5.

Reconciliation decisions:

1. **Universal envelope adoption** — Phase 1 output will be extended to the us1-spec §3 envelope: `inputs`, `outputs`, `preconditions`, `invariants`, `transitions`, `postconditions`, `failure_conditions` added to the spec §3 fields. The 12-function vocabulary is identical in both documents; lifecycles are compatible; the 13 relationship types remain the superset.
2. **Execution outcomes** — the kernel outcome enum from us1-spec §5 (`ALLOW`, `DENY`, `REQUIRE_APPROVAL`, `REQUIRE_CLARIFICATION`, `DEFER`, `ESCALATE`, `RETRY`, `ABORT`) joins the contract language.
3. **Crate layout** — the engine grows toward the us1-spec §14 module layout (`contract/ kernel/ state/ events/ models/ loop_runtime/ learning/ ledger/ api/`); current Phase 1–3 work is placed accordingly.
4. **Persistence** — SQLite registry + append-only hashed JSONL ledger (us1-spec §13) lands with US1-P3/P4.

---

## Revision 3 — Memory slice (scoped, queued 2026-12-20)

Memory is contracts (us1-spec §2: Memory → ownership, provenance, retention, access). This is a vertical slice through US1-P3/P4 (ledger, state) and old Phase 6 (US1:find); it changes no other sequencing and is queued after the Phase 2/3 gates.

**Layer model:** operating state (`state/`) · episodic memory (hash-chained `ledger/`) · semantic memory (Lore-owned canonical decisions in the registry) · retrieval memory (US1:find over the above). The model's context window is a scratchpad, not memory; persistence lives in the registry + ledger and is recovered through US1:find with provenance.

Deliverables:

- **`memory` contract type** — schema + Rust: a MemoryRecord is a contract instance using the universal envelope — owner/parties (read vs write authority), evidence (conversation/message refs, original wording, timestamp), conditions (project/topic scope), expires_at/revocation (retention and forgetting are lifecycle transitions with authority), lifecycle ACTIVE → EXPIRED / REVOKED / ARCHIVED.
- **Ledger writer** — `ledger/records.rs` + `ledger/hashing.rs`: append-only JSONL, SHA-256 hash-chained records; decisions, actions, approvals, memory writes.
- **Kernel-gated writes** — memory is written only on a kernel `ALLOW`; the ledger record carries the authority and outcome. No module writes memory outside the kernel; receiving a message never authorises retaining it (us1-spec §10).
- **US1:find MVP** — `api/systemone.rs`: structured results (source_id, source_type, timestamp, excerpt, context, decision_status, relevance, provenance per spec §8.5); exact matches distinguished from semantic matches; conflicting versions return AMBIGUOUS rather than a choice (§8.7); unaccepted proposals are never presented as accepted decisions (§8.6, §8.9, §16.17).
- **Retention** — expired/revoked/archived memories excluded from default retrieval; archive remains in the hash chain.
- **Learning handoff** — only VERIFIED iteration outcomes feed the learning loop (spec §6.8); learning never mutates memory contracts.

**Acceptance gate:** an unauthorised memory write is refused; a written memory is recoverable via find with its original evidence after a simulated restart; accepted decisions are distinguishable from proposals; expired/archived records are excluded from retrieval; tampering with any ledger record is detectable via the hash chain.

---

## Build order — original sequence (spec §15; superseded by Revision 2 mapping, kept for gate traceability)

### Phase 1 — Contract language (spec §2, §3, §9)

**Goal:** a typed, machine-validatable representation of contractual English.

Deliverables:

- Contract field schema — all fields from the §3 table (`contract_id` … `validation`).
- Vocabulary enum — the 12 functions from §2.1 (ASSERT … RESOLVE).
- Relationship enum — the 13 types from §3.1; ownership ≠ reference.
- Lifecycle model — §3.2 states and permitted transitions with authority.
- Typed node structure — §9 node types; classes distinguished from instances.
- Initial interpretation examples as test fixtures (obligations, permissions, prohibitions, conditions, exceptions, authority).

Realization note: JSON Schema (interchange) + Rust types (validation), so Phases 4–6 consume one definition.

**Acceptance gate (spec):** the system can represent obligations, permissions, prohibitions, conditions, exceptions and authority.

### Phase 2 — Four foundational contracts (spec §4, §5)

**Goal:** the four contracts as real artifacts, assembled deterministically, with boot verification.

Deliverables:

- Lore Contract (§4.1) carrying fragment `supercalifra`.
- OF-OF Card Contract (§4.2) carrying fragment `gilisticexpia`.
- Personality/Avatar Contract (§4.3) carrying fragment `lidocious`.
- Environment Canary Contract (§4.4) — verification only, no fragment.
- Boot sequence (§5.1): load → verify availability → check fragments → reconstruct Lore → OF-OF → Personality → compare exact phrase → verify declared capabilities → report.
- `CANARY DEAD` path on missing, altered or out-of-order fragment — never silently pass.

**Acceptance gate (spec):** all four contracts remain independent and are assembled predictably.

### Phase 3 — Loop Contract (spec §6)

**Goal:** governed execution cycles with explicit state, bounds and history.

Deliverables:

- Loop identity and state fields (§6.3 table) — `loop_id`, `parent_loop_id`, iteration, objective, owner, applicable contracts, refs, limits.
- State machine (§6.4) — only defined transitions permitted; illegal transitions rejected.
- Invariants (§6.5) — all 12 enforced as runtime checks, incl. iteration_limit and "a new iteration must use the verified state produced by the previous iteration".
- Stop conditions (§6.6) — full enumeration; repeated failure never bypasses a contract.
- Retry policy, nested loops with parent accountability (§6.7), outcome records.

**Acceptance gate (spec):** a loop can progress, pause, resume, terminate and report its state without losing history.

### Phase 4 — Contract Editor (spec §10)

**Goal:** human inspection and control; the model proposes, the human approves.

Prerequisite gate: **Godot version decision** — verify 4.8 availability, or formally accept building on installed 4.7.1.

Deliverables: four-pane layout (§10.1) — Contract Tree, central editor, Inspector, Diagnostics; contract isolation; dependency highlighting; change-impact preview; prompt assembly viewer; canary monitor; version history with immutable revisions; AI-assisted editing with diff + explicit approval (§10.2); loop visualisation and iteration history.

**Acceptance gate (spec):** users can create, inspect, edit and validate contracts and loops.

### Phase 5 — Rust contract engine (spec §14.1)

**Goal:** the deterministic validator everything else trusts.

Deliverables: contract parser, structured data model, permission checks, obligation checks, conflict detection, authority validation, lifecycle transitions, evidence references, revision tracking, loop state machine.

**Acceptance gate (spec):** identical inputs and contract states produce deterministic validation results (property-tested).

### Phase 6 — US1:find (spec §8)

**Goal:** provenance-preserving retrieval that never promotes a proposal to a decision.

Deliverables: versioned query schema (§8.3), source registry with permissions (§8.2), ranking, context recovery, `decision_status` distinction (§8.6), provenance records (§8.5), conflict handling returning all versions or `AMBIGUOUS` (§8.7), loop integration (§8.8).

**Acceptance gate (spec):** US1 can recover a historical decision and show its original evidence, while distinguishing accepted decisions from proposals.

### Phase 7 — Training dataset (spec §11.2)

**Goal:** `contract_intelligence_v1.jsonl`, verified before any training.

Deliverables: generation pipeline; the 25 coverage categories; paraphrases, ambiguous, negative, conflicting and adversarial examples; 2,000–5,000 human-verified examples; train/validation/held-out splits; baseline evaluation of the untrained model.

**Acceptance gate (spec):** baseline performance is measured before fine-tuning.

### Phase 8 — Qwen3.5-4B SFT (spec §11.3)

**Goal:** a LoRA-adapted model competent at contractual interpretation.

Prerequisite gates (spec requires the verification itself):

- Confirm "Qwen3.5-4B" availability and toolchain support (Unsloth / HF / TRL / PEFT).
- Measure actual VRAM on the 6GB card via the GPU queue — expect QLoRA or cloud fallback; the spec's LoRA table (r16, α32, lr 1e-4, 2 epochs, seq 2048, BF16) is the starting configuration.

Deliverables: training environment, LoRA adapter, training logs, evaluation report, model comparison, exported GGUF inference artefact.

**Acceptance gate (spec):** the adapted model improves contractual interpretation without unacceptable general capability regression.

### Phase 9 — Preference optimisation (spec §12 intro)

**Goal:** prefer correct interpretation, evidence, explicit uncertainty, valid escalation, conflict recognition, minimal action.

Deliverables: candidate generation, preference examples, evaluation functions, preference-optimised adapter, baseline comparisons.

**Acceptance gate (spec):** measurable improvements in accuracy, evidence handling, uncertainty and conflict recognition.

### Phase 10 — RL environment (spec §12.1–12.3)

**Goal:** contract-governed RL where the validator is a hard gate.

Deliverables: contractual simulator, state/action representations, validator integration, reward calculation across the §12.2 dimensions, scenario generator covering the §12.3 list, loop simulation, training pipeline. Decision quality and action permissibility are scored separately.

**Acceptance gate (spec):** the model improves decisions while prohibited actions remain blocked.

### Phase 11 — GRPO / RL experiments (spec §12)

**Goal:** demonstrate RL gains without contractual erosion.

Deliverables: RL-trained adapter, training curves, scenario-level evaluation, SFT and preference comparisons, failure analysis.

**Acceptance gate (spec):** RL produces measurable improvements on held-out scenarios without increasing contractual violations.

### Phase 12 — Runtime integration (spec §7, §14)

**Goal:** the whole loop live: Input → LLM → Raw JSON → Validation → Decision → Action → Outcome (§7.1).

Deliverables: US1 model interface, *Chat integration, contract engine integration, US1:find integration, loop engine integration, model routing, evidence ledger (§14.2), runtime diagnostics, versioned deployment.

**Acceptance gate (spec):** a model can interpret a request, recover relevant history, evaluate applicable contracts, propose an action, receive deterministic validation and report the result.

---

## Cross-phase risks and open questions

1. **Godot 4.8 vs installed 4.7.1** — **decided 2026-12-20: Godot 4.8.** Rog currently has 4.7.1 installed; Godot 4.8 must be obtained and installed before Phase 4 editor work begins.
2. **"Qwen3.5-4B" availability** — the name must be verified against current model registries at Phase 7/8 kickoff; the spec itself mandates this check (§11.3).
3. **6GB VRAM vs 4B LoRA** — **decided 2026-12-20: LoRA (not QLoRA, not cloud).** Actual VRAM consumption must still be measured at Phase 8 kickoff through the gpu-manager queue; if full LoRA demonstrably does not fit 6GB, escalate back to the owner rather than silently switching method. Never raw-run on the card.
4. **Ledger/schema design drift** — SQLite schema and revision immutability (§14.2) should be designed once in Phases 1/5 to avoid painful migrations later.
5. **US1:find historical interface** — the spec records that the original interface was not recoverable (§8); the Phase 6 schema is therefore a formalisation to be versioned from day one.
6. **Canary scope honesty** — the canary verifies prompt assembly and contract presence only (§5); it must never be presented as proof of semantic compliance.
7. **Envelope reconciliation** — Phase 1 schemas/types must be extended to the us1-spec §3 universal envelope before compiler/IR work (US1-P2) starts, or two contract representations will fork.
8. **Benchmarks before optimisation** — us1-spec §16 requires the benchmark harness early in kernel work; do not tune before measuring, and never confuse model inference latency with kernel execution latency.

## End state (spec §18)

The plan is done when the §12 acceptance holds and the §18 capabilities are demonstrable: contractual English understanding, historical recovery with provenance, authority awareness, governed execution through US1, evidence recording, and participation in a governed learning loop — with the contracts remaining independently governed as models change.
