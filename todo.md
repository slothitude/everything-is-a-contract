# EIC — Task Tracker

Derived from [plan.md](plan.md), which derives from [spec.md](spec.md) §15. Check items off as completed; each phase ends with its acceptance gate from the spec. Suggested bootstrap items are marked *(suggested)*.

---

## Bootstrap *(suggested)*

- [ ] Initialise git repo; first commit contains spec.md, plan.md, todo.md
- [ ] Agree repo layout: `contracts/` · `engine/` (Rust) · `editor/` (Godot) · `training/` (Python) · `ledger/`
- [ ] Record toolchain facts from plan.md in the repo README

## Phase 1 — Contract language

- [ ] Contract field schema — all fields from spec §3 table (`contract_id` … `validation`)
- [ ] Vocabulary enum — 12 functions from §2.1 (ASSERT … RESOLVE)
- [ ] Relationship enum — 13 types from §3.1 (ownership ≠ reference)
- [ ] Lifecycle model — §3.2 states, permitted transitions, transition authority
- [ ] Typed node structure — §9 node types, classes vs instances distinguished
- [ ] Interpretation fixtures: obligations, permissions, prohibitions, conditions, exceptions, authority
- [ ] **GATE:** system can represent obligations, permissions, prohibitions, conditions, exceptions and authority

## Phase 2 — Four foundational contracts

- [ ] Lore Contract (§4.1) with fragment `supercalifra`
- [ ] OF-OF Card Contract (§4.2) with fragment `gilisticexpia`
- [ ] Personality/Avatar Contract (§4.3) with fragment `lidocious`
- [ ] Environment Canary Contract (§4.4) — verification only, no fragment
- [ ] Boot sequence per §5.1: load → verify → reconstruct Lore→OF-OF→Personality → compare exact phrase → verify capabilities → report
- [ ] `CANARY DEAD` reporting on missing, altered or out-of-order fragment (never silently pass)
- [ ] **GATE:** all four contracts remain independent and are assembled predictably

## Phase 3 — Loop Contract

- [ ] Loop identity/state fields per §6.3 table (`loop_id`, `parent_loop_id`, iteration, objective, owner, refs, limits)
- [ ] State machine per §6.4 — only defined transitions permitted
- [ ] All 12 invariants (§6.5) enforced as runtime checks, incl. iteration_limit
- [ ] Stop conditions per §6.6 — full enumeration; repeated failure never bypasses a contract
- [ ] Retry policy, nested loops with parent accountability (§6.7), outcome records
- [ ] **GATE:** a loop can progress, pause, resume, terminate and report its state without losing history

## Phase 4 — Contract Editor

- [ ] **GATE (prerequisite):** Godot version decision — 4.8 availability confirmed, or 4.7.1 formally accepted
- [ ] Godot project skeleton with four-pane layout (§10.1): Tree / Editor / Inspector / Diagnostics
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
- [ ] **GATE (prerequisite):** measure actual VRAM on the 6GB card via gpu-manager queue; decide LoRA vs QLoRA vs cloud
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
