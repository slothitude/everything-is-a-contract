# EIC — Task Tracker

Derived from [plan.md](plan.md), which derives from [spec.md](spec.md) §15 and [us1-spec.md](us1-spec.md) §17. Check items off as completed; each phase ends with its acceptance gate from the spec. Suggested bootstrap items are marked *(suggested)*.

---

## Bootstrap *(suggested)*

- [x] Initialise git repo; first commit contains spec.md, plan.md, todo.md
- [x] Agree repo layout: `contracts/` · `engine/` (Rust) · `editor/` (Godot) · `training/` (Python) · `ledger/`
- [x] Record toolchain facts from plan.md in the repo README

## Reconciliation — US1 runtime spec adoption

- [x] Extend Phase 1 output to the us1-spec §3 universal envelope (`inputs`, `outputs`, `preconditions`, `invariants`, `transitions`, `postconditions`, `failure_conditions`) — refs resolve, transitions authority-carried, 72 tests
- [x] Add kernel execution-outcome enum: `ALLOW` `DENY` `REQUIRE_APPROVAL` `REQUIRE_CLARIFICATION` `DEFER` `ESCALATE` `RETRY` `ABORT` — exactly 8, compile-error on a 9th
- [x] Align engine crate layout with the us1-spec §14 module tree (`contract/ kernel/ state/ events/ models/ loop_runtime/ learning/ ledger/ api/`)

## US1 runtime roadmap (us1-spec §17 — technical implementation sequence)

Original spec gates remain the acceptance authority; mapping in plan.md Revision 2.

- [x] US1-P1 Universal contract foundation — envelope, semantic types, relationships, lifecycle, parser + validator — done via Phase 1 + reconciliation, 72/72 tests
- [x] US1-P2 Compiler and IR — typed IR, reference resolution, type-check, compile-once, versioning — PASS: failed contracts emit no IR; registry caches by (id, hash) with dependency-staleness revalidation over immutable generations; 127/127 tests, verified 2026-12-20
- [x] US1-P3 Execution kernel — evaluator, authority checks, state machine engine, execution + verification, deterministic failure handling — PASS: eager authority gate (unconfirmed → approval, empty claim → deny), unknown-condition ≠ true → clarification, absent permission ≠ permission, prohibitions cannot be overridden, stale → defer; ALLOWed transitions move the state store and land as hash-chained Outcome records with restart recovery; 149/149 tests, verified 2026-12-20
- [x] US1-P4 Event runtime — event queue, scheduler, dependency resolution, retries, checkpoints, Loop Contract — PASS: deterministic queue (priorities, idempotency, bounded retries, dead-letter, checkpoints), dispatcher with explicit + input-declaration auto-routing (routes derived from what contracts declare), caller-time scheduler with (time, seq) ordering, contract-impact bridge (kernel evaluation of affected contracts, hash-chained outcomes, replay-safe notifications); Loop Contract built in the kernel phase; 205/205 tests, verified 2026-12-22
- [ ] US1-P5 Model integration — request/response schemas, provider adapters, raw-JSON validation, routing, Level 0/1/2 (in progress: schemas + validation gate + provider adapters + level routing done — nine operations, proposal law enforced through router and gate, Direct/Assisted/Reasoned tiers, DeterministicProvider = Level 0; Level 1/2 real providers pending on §12 learning)
- [ ] US1-P6 *Chat integration — participants, message contracts, communication permissions, routing (in progress: chat fabric + communication contract instance + full-loop integration proof done — seven participant kinds, per-pair policy, typed message events, chat-communication-v1 compiled with PERMIT-clause policy mapping, §7+§10 composition proven end-to-end as a pure-consumer test crate (225 tests); facts-through-fabric hoisting and richer message contracts pending)
- [ ] US1-P7 Learning — datasets, Qwen3.5-4B SFT, simulated contract environment, preference optimisation, RL (in progress: contractual environment + reward layer + dataset generation done — episode records as JSONL corpus, outcome-derived rewards with validity hard gate, episode evaluator wrapping the live pipeline, deterministic sweep generation with byte-identical corpora; corpus generation at scale, Qwen3.5-4B SFT (LoRA-only, escalate if 6 GB VRAM insufficient — never silently switch), preference optimisation and RL pending)
- [ ] US1-P8 Editor and visualisation — Contract Tree, editor, relationship graph, state machine editor, diagnostics, execution tracing

## Phase 1 — Contract language

- [x] Contract field schema — all fields from spec §3 table (`contract_id` … `validation`)
- [x] Vocabulary enum — 12 functions from §2.1 (ASSERT … RESOLVE)
- [x] Relationship enum — 13 types from §3.1 (ownership ≠ reference)
- [x] Lifecycle model — §3.2 states, permitted transitions, transition authority
- [x] Typed node structure — §9 node types, classes vs instances distinguished
- [x] Interpretation fixtures: obligations, permissions, prohibitions, conditions, exceptions, authority
- [x] **GATE:** system can represent obligations, permissions, prohibitions, conditions, exceptions and authority — PASS, 61/61 tests, independently verified 2026-12-20

## Phase 2 — Four foundational contracts

- [x] Lore Contract (§4.1) with fragment `supercalifra`
- [x] OF-OF Card Contract (§4.2) with fragment `gilisticexpia`
- [x] Personality/Avatar Contract (§4.3) with fragment `lidocious`
- [x] Environment Canary Contract (§4.4) — verification only, no fragment; ten `capability:*` checks declared
- [x] Boot sequence per §5.1: load → verify → reconstruct Lore→OF-OF→Personality → compare exact phrase → verify capabilities → report
- [x] `CANARY DEAD` reporting on missing, altered or out-of-order fragment (never silently pass) — phrase suppressed on any dead verdict
- [x] **GATE:** all four contracts remain independent and are assembled predictably — PASS, 79/79 tests, independently verified 2026-12-20

## Phase 3 — Loop Contract

- [x] Loop identity/state fields per §6.3 table (`loop_id`, `parent_loop_id`, iteration, objective, owner, refs, limits) — all 17 fields
- [x] State machine per §6.4 — only defined transitions permitted; typed errors name from/to
- [x] All 12 invariants (§6.5) enforced as runtime checks — each mapped to a mechanism, not a comment
- [x] Stop conditions per §6.6 — full 11-value enumeration; terminals require a recorded stop condition
- [x] Retry policy, nested loops with parent accountability (§6.7), outcome records
- [x] **GATE:** a loop can progress, pause, resume, terminate and report its state without losing history — PASS, 98/98 tests, independently verified 2026-12-20

## Memory slice — contract-governed memory (in progress: MA ledger → MB find relay)

Scoped vertical slice through US1-P3/P4 (ledger, state) and old Phase 6 (US1:find); design in plan.md Revision 3.

- [x] `memory` contract type — governing contract + 2 record instances, loader-validated (typed via Contract envelope; separate schema files deferred — the loader is the validator)
- [x] Ledger writer: append-only JSONL, SHA-256 hash chaining — `ledger/ledger_engine.rs` (sha2 0.10.9, genesis-linked, `verify_chain`/`verify_file` with `first_bad_seq`)
- [x] Kernel-gated writes: `append_memory` proceeds only on `ALLOW`; any other outcome → `UnauthorizedWrite`, file untouched
- [x] US1:find MVP (`api/systemone.rs`) — structured results with provenance + decision_status; honest Exact/Keyword match kinds; AMBIGUOUS when a subject group has no accepted version
- [x] Retention: EXPIRED/REVOKED/ARCHIVED excluded from default retrieval (count reported); archive intact in the hash chain
- [x] Tests: tamper detection, unauthorised write refused, provenance round-trip, restart recovery, conflict ambiguity — MA 8 + MB 8
- [x] **GATE:** unauthorised write refused; written memory recoverable with original evidence after restart; accepted decisions distinguished from proposals; tampering detectable — PASS, 114/114 tests, independently verified 2026-12-20

## Phase 4 — Contract Editor

- [x] **GATE (prerequisite):** Godot version decision — owner chose Godot 4.8 (2026-12-20)
- [x] Install Godot 4.8 on Rog — installed 2026-12-20: `C:\Users\aaron\Godot\Godot_v4.8-stable_win64.exe` (4.8.stable.official.6b1d9928d), wrapper `godot48.bat`; existing `godot.bat` (4.7.1) untouched
- [x] Godot project skeleton with four-pane layout (§10.1): Tree / Editor / Inspector / Diagnostics — 4.8 project, headless-verified (8/8 instances parsed, errors=0); read-only inspect mode, edit features below
- [ ] Contract isolation, dependency highlighting, change-impact preview
- [ ] Prompt assembly viewer and canary monitor
- [ ] Version history with immutable revisions
- [ ] AI-assisted editing: proposal shows diff + affected dependencies; explicit human approval
- [ ] Loop visualisation and iteration history
- [ ] **GATE:** users can create, inspect, edit and validate contracts and loops

## Phase 5 — Rust contract engine

- [ ] Contract parser and structured data model
- [ ] Permission checks and obligation checks
- [ ] Conflict detection and authority validation
- [ ] Lifecycle transitions, evidence references, revision tracking
- [ ] Loop state machine
- [ ] **GATE:** identical inputs and contract states produce deterministic validation results (property-tested)

## Phase 6 — US1:find

- [ ] Versioned query schema (§8.3) and source registry with search permissions (§8.2)
- [ ] Search, ranking, and context recovery
- [ ] `decision_status` distinction (§8.6) — proposal ≠ accepted decision
- [ ] Provenance records per §8.5 field table
- [ ] Conflict handling: all versions + timestamps, or `AMBIGUOUS` (§8.7)
- [ ] Loop integration (§8.8)
- [ ] **GATE:** recover a historical decision with original evidence, distinguishing accepted decisions from proposals

## Phase 7 — Training dataset

- [ ] `contract_intelligence_v1.jsonl` generation pipeline
- [ ] All 25 coverage categories (§11.2)
- [ ] Paraphrases, ambiguous, negative, conflicting and adversarial examples included
- [ ] 2,000–5,000 human-verified examples; train/validation/held-out splits
- [ ] Baseline evaluation of the untrained model
- [ ] **GATE:** baseline performance measured before fine-tuning

## Phase 8 — Qwen3.5-4B SFT

- [ ] **GATE (prerequisite):** verify "Qwen3.5-4B" availability and toolchain support (Unsloth / HF / TRL / PEFT)
- [ ] **GATE (prerequisite):** measure actual VRAM on the 6GB card via gpu-manager queue — method decided 2026-12-20: **LoRA** (no QLoRA, no cloud); escalate to owner if it does not fit
- [ ] Training environment set up (queue-compliant)
- [ ] LoRA run with spec starting config: r16, α32, lr 1e-4, 2 epochs, seq 2048, BF16
- [ ] Training logs, evaluation report, model comparison
- [ ] Exported GGUF inference artefact
- [ ] **GATE:** improved contractual interpretation without unacceptable general regression

## Phase 9 — Preference optimisation

- [ ] Candidate generation and preference examples
- [ ] Evaluation functions
- [ ] Preference-optimised adapter with baseline comparisons
- [ ] **GATE:** measurable improvements in accuracy, evidence handling, uncertainty, conflict recognition

## Phase 10 — RL environment

- [ ] Contractual simulator with state and action representations
- [ ] Validator integrated as hard gate (§12.1)
- [ ] Reward calculation across the 8 dimensions (§12.2); decision quality vs action permissibility scored separately
- [ ] Scenario generator covering the §12.3 list
- [ ] Loop simulation and RL training pipeline
- [ ] **GATE:** model improves decisions while prohibited actions remain blocked

## Phase 11 — GRPO / RL experiments

- [ ] RL-trained adapter with training curves
- [ ] Scenario-level evaluation; SFT and preference comparisons
- [ ] Failure analysis
- [ ] **GATE:** measurable improvements on held-out scenarios without increased contractual violations

## Phase 12 — Runtime integration

- [ ] US1 model interface and model routing
- [ ] *Chat integration
- [ ] Contract engine, US1:find and loop engine integration
- [ ] Evidence ledger per §14.2
- [ ] Runtime diagnostics and versioned deployment
- [ ] **GATE:** interpret a request → recover history → evaluate contracts → propose → deterministic validation → report
