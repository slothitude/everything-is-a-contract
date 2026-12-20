# US1 — Universal Contract Runtime
## Technical Architecture and Implementation Specification

**Core principle:** Everything is a Contract.

**Mission:** Build an ultra-fast, model-independent intelligence harness in which every entity, relationship, message, decision, action, event, process and state transition is represented and governed through a universal contract system.

---

# 1. The architecture

US1 is a persistent intelligence and decision runtime.

It provides:
- Universal contract representation.
- Contract interpretation and compilation.
- Deterministic contract validation.
- State and relationship management.
- Event-driven execution.
- Model-independent inference integration.
- Decision and action orchestration.
- Evidence and outcome recording.
- Learning and policy improvement.

The runtime remains operational independently of whichever LLM is currently loaded.

## Fundamental pipeline

`English → Contract → Structured Representation → Compiled Contract → Execution → Verification → Learning`

Natural language is the expressive interface.

Structured contracts are the common representation.

Compiled contracts are the executable representation.

The runtime is responsible for executing them.

# 2. Everything is a contract

There are no isolated subsystems that operate outside the universal contract model.

Everything is a contract instance.

Examples:

| Object | Contract responsibility |
|---|---|
| Human | Identity, capabilities, relationships |
| Agent | Identity, role, authority, obligations |
| LLM | Provider, model, capabilities, limitations |
| Message | Sender, recipient, content, delivery conditions |
| Tool | Inputs, outputs, permissions, execution |
| Plugin | Capabilities, dependencies, lifecycle |
| Memory | Ownership, provenance, retention, access |
| Decision | Inputs, authority, conditions, result |
| Action | Preconditions, execution, postconditions |
| Event | Origin, meaning, consequences |
| State | Properties, invariants, transitions |
| Relationship | Parties, terms, obligations |
| Learning | Evaluation, permitted changes, evidence |
| Loop | Stages, transitions, continuation conditions |
| Contract | Its own identity, validity and lifecycle |

Contracts can contain other contracts and reference other contracts.

A contract can own another contract, depend on it, govern it, delegate to it or be verified by it.

# 3. Universal contract representation

Every contract uses a common envelope.

```json
{
  "contract_id": "unique-id",
  "contract_type": "operation",
  "version": 1,
  "status": "active",
  "owner": "us1",
  "parties": [],
  "definitions": {},
  "inputs": {},
  "outputs": {},
  "preconditions": [],
  "obligations": [],
  "permissions": [],
  "prohibitions": [],
  "invariants": [],
  "conditions": [],
  "transitions": [],
  "dependencies": [],
  "evidence": [],
  "postconditions": [],
  "failure_conditions": [],
  "lifecycle": {}
}
```

This is a common envelope, not a requirement that every contract contain every field.

Each contract type defines its own validated schema.

## Contract semantic vocabulary

The universal language must distinguish:

- ASSERT — state something as a claim.
- DEFINE — establish a meaning.
- DECLARE — establish an identity or state.
- REQUIRE — impose an obligation.
- PERMIT — grant authority.
- PROHIBIT — forbid an operation.
- REQUEST — ask for an operation.
- COMMIT — create a commitment.
- CONDITION — establish conditional behaviour.
- REVOKE — withdraw authority or validity.
- VERIFY — establish whether a condition holds.
- RESOLVE — determine an outcome.

These meanings must survive conversion from English into structured contracts.

# 4. Contract compiler

The compiler converts expressive contracts into executable representations.

## Compilation stages

1. Parse the contract.
2. Identify entities and relationships.
3. Resolve definitions and references.
4. Identify obligations, permissions and prohibitions.
5. Resolve conditions and dependencies.
6. Type-check all fields.
7. Validate contract consistency.
8. Detect unresolved ambiguity.
9. Generate an intermediate representation.
10. Compile executable operations.
11. Register the compiled contract.

A contract that fails validation cannot become executable.

## Intermediate representation

The intermediate representation (IR) is the bridge between language and execution.

It should contain:

- Contract identity.
- Typed operands.
- References to other contracts.
- Preconditions.
- State reads.
- State writes.
- Permitted transitions.
- Execution instructions.
- Verification conditions.
- Failure routes.

The IR should be independent of any particular LLM or provider.

## Compilation rule

Compile once, execute many times.

A change to a contract creates a new version and triggers validation and recompilation of affected dependencies.

Unchanged contracts retain their compiled representation.

# 5. The execution kernel

The kernel is the deterministic authority of US1.

It does not need to generate language.

Its job is to evaluate contracts and execute authorised transitions.

Core responsibilities:

1. Resolve contract references.
2. Read the current state.
3. Check preconditions.
4. Check authority.
5. Evaluate permissions and prohibitions.
6. Validate invariants.
7. Authorise or reject the proposed transition.
8. Execute the permitted operation.
9. Check postconditions.
10. Record evidence.

## Execution outcomes

```text
ALLOW
DENY
REQUIRE_APPROVAL
REQUIRE_CLARIFICATION
DEFER
ESCALATE
RETRY
ABORT
```

Every outcome must be explicit.

An unknown condition is not automatically true.

An absent permission is not permission.

A failed validation cannot be bypassed by a model recommendation.

# 6. Contract state machines

Every contract has a lifecycle.

```text
DRAFT
  ↓
REVIEW
  ↓
APPROVED
  ↓
ACTIVE
  ↓
SUSPENDED / EXPIRED / REVOKED
  ↓
ARCHIVED
```

Operational contracts may also define their own state machines.

For example, a task:

```text
CREATED
  ↓
READY
  ↓
ASSIGNED
  ↓
RUNNING
  ↓
VERIFYING
  ↓
COMPLETED
```

Failure paths:

```text
RUNNING → FAILED → RETRY
RUNNING → FAILED → ESCALATED
VERIFYING → REJECTED → RUNNING
```

The contract determines which transitions are valid.

State transitions are evaluated against the current state and applicable contracts.

# 7. The event-driven runtime

US1 should be event-driven rather than continuously polling every component.

An event enters the runtime.

The runtime identifies affected contracts.

Only relevant contracts are evaluated.

Example:

```text
EVENT: message.received

1. Identify sender.
2. Resolve message contract.
3. Resolve recipient.
4. Evaluate communication permissions.
5. Match message to applicable operation.
6. Determine whether interpretation is required.
7. Execute or request model interpretation.
8. Record result.
9. Publish resulting events.
```

Events should be typed and versioned.

The runtime should support:
- Event queues.
- Priorities.
- Dependencies.
- Scheduling.
- Retries.
- Dead-letter handling.
- Cancellation.
- Idempotency.
- Checkpoints.

# 8. Three execution levels

The harness should avoid unnecessary model calls.

## Level 0 — Direct execution

Known, compiled and validated operation.

Examples:
- Change a task status.
- Check a permission.
- Update a counter.
- Route a known event.
- Verify a schema.
- Execute a previously approved operation.

No LLM required.

## Level 1 — Small-model interpretation

A small model handles bounded interpretation.

Examples:
- Classify an incoming request.
- Identify likely applicable contracts.
- Extract structured fields.
- Map natural language onto known operations.
- Identify ambiguity.
- Propose a state transition.

The model returns structured data. US1 validates it.

## Level 2 — Complex reasoning

A larger model handles problems that exceed known contracts or small-model capability.

Examples:
- Create new contracts.
- Resolve complex conflicts.
- Design new workflows.
- Analyse unfamiliar situations.
- Propose changes to existing policies.

The model proposes. The contract system validates. Appropriate authority approves.

# 9. The Universal SystemOne model interface

US1 must treat models as interchangeable reasoning providers.

The standard interaction is:

`Input → LLM → Raw JSON → Validation → Decision → Action → Outcome`

Every provider adapter translates between its native interface and the US1 model contract.

The runtime must not depend on one model's conversation format.

## Standard operations

| Operation | Responsibility |
|---|---|
| observe | Interpret incoming observations |
| classify | Classify events and requests |
| decide | Propose a decision |
| choose | Select among alternatives |
| score | Evaluate candidates |
| plan | Propose an ordered plan |
| critique | Identify weaknesses |
| verify | Check a claim or result |
| explain | Produce an explanation |

Each operation has a typed input and output schema.

## Model response example

```json
{
  "operation": "classify",
  "result": {
    "category": "task_update",
    "confidence": 0.96
  },
  "evidence": [],
  "uncertainties": [],
  "proposed_contracts": [],
  "requires_escalation": false
}
```

The example is a proposal, not an authorised action.

The validator checks its structure and applicable contractual conditions before it influences execution.

# 10. *Chat communication contract

*Chat is the universal communication fabric.

Humans, agents, models, providers, tools, plugins and services are all participants.

Each participant has an identity and communication contract.

Each message has a message contract.

Each interaction has its own contractual context.

Communication and authority remain separate.

Receiving a message does not automatically authorise its contents.

A model may communicate a proposed action without having permission to execute it.

# 11. The Loop Contract

The continuous operating process is itself contractual.

The loop is not an external controller. It is a contract-governed process.

## Universal loop

```text
OBSERVE
   ↓
INTERPRET
   ↓
PROPOSE
   ↓
VALIDATE
   ↓
DECIDE
   ↓
ACT
   ↓
VERIFY
   ↓
LEARN
   ↓
UPDATE STATE
   ↓
OBSERVE
```

Each stage has:
- Entry conditions.
- Required inputs.
- Permitted operations.
- Expected outputs.
- Failure conditions.
- Exit conditions.
- Evidence requirements.

The loop can branch, pause, resume, retry or terminate according to its contracts.

## Loop example

An incoming request arrives.

The observation contract records it.

The interpretation contract determines its meaning.

The proposal contract creates a structured candidate operation.

The validation contract checks its authority and conditions.

The decision contract determines whether it can proceed.

The action contract executes it.

The verification contract compares the result with the expected outcome.

The learning contract evaluates performance.

The state contract records the result.

The loop continues.

# 12. Reinforcement learning integration

Reinforcement learning improves the model's ability to select useful contractual behaviour.

It does not determine the system's authority.

The learner operates inside a contractual environment.

```text
STATE
  ↓
MODEL POLICY
  ↓
PROPOSED ACTION
  ↓
CONTRACT VALIDATOR
  ↓
AUTHORISED EXECUTION
  ↓
ENVIRONMENT RESULT
  ↓
CONTRACT EVALUATION
  ↓
REWARD
  ↓
POLICY IMPROVEMENT
```

Reward dimensions may include:

- Correctness.
- Efficiency.
- Goal completion.
- Evidence quality.
- Appropriate abstention.
- Low unnecessary model usage.
- Successful verification.
- Avoidance of invalid transitions.

Contract validity is a hard gate, not merely a reward penalty.

The learner may propose better policies. It cannot silently rewrite governing contracts.

# 13. Persistence and ledger

US1 must preserve its operating state independently of model residency.

The model can unload, restart or change without losing:

- Active contracts.
- Contract versions.
- Relationships.
- State machines.
- Task queues.
- Schedules.
- Dependencies.
- Execution state.
- Retries.
- Checkpoints.
- Verification results.
- Learning history.

Recommended initial persistence:

**SQLite**
- Contract registry.
- Contract versions.
- Relationships.
- Runtime state.
- Event queue.
- Task queue.
- Model registry.
- Execution records.

**Append-only JSONL ledger**
- Decisions.
- Actions.
- Approvals.
- Contract changes.
- Verification evidence.
- Failures.
- Outcomes.

Use hashes and chained records to make unauthorised history changes detectable.

# 14. Performance architecture

The priority is minimising work in the hot execution path.

## Required optimisations

1. Compile contracts ahead of execution.
2. Cache resolved contract references.
3. Use compact numeric contract identifiers internally.
4. Use typed structures rather than repeatedly parsing JSON.
5. Use indexed state lookups.
6. Validate only affected dependencies where sound.
7. Avoid unnecessary database round trips.
8. Batch ledger writes where durability requirements permit.
9. Use asynchronous event processing.
10. Avoid model calls for known deterministic operations.

## Proposed Rust runtime modules

```text
us1/
├── contract/
│   ├── schema.rs
│   ├── parser.rs
│   ├── compiler.rs
│   ├── ir.rs
│   ├── registry.rs
│   └── versioning.rs
│
├── kernel/
│   ├── evaluator.rs
│   ├── validator.rs
│   ├── authority.rs
│   ├── transitions.rs
│   └── executor.rs
│
├── state/
│   ├── store.rs
│   ├── cache.rs
│   ├── relationships.rs
│   └── checkpoints.rs
│
├── events/
│   ├── event.rs
│   ├── queue.rs
│   ├── scheduler.rs
│   └── dispatcher.rs
│
├── models/
│   ├── provider.rs
│   ├── adapter.rs
│   ├── request.rs
│   ├── response.rs
│   └── router.rs
│
├── loop_runtime/
│   ├── loop_contract.rs
│   ├── stages.rs
│   ├── recovery.rs
│   └── lifecycle.rs
│
├── learning/
│   ├── evaluator.rs
│   ├── rewards.rs
│   └── policy.rs
│
├── ledger/
│   ├── records.rs
│   ├── hashing.rs
│   └── persistence.rs
│
└── api/
    ├── systemone.rs
    └── chat.rs
```

# 15. Contract editor

The visual editor should represent contracts as a navigable tree.

## Main interface

**Left — Contract Tree**
- Contract hierarchy.
- Ownership.
- Relationships.
- Dependencies.
- Search.

**Centre — Contract Editor**
- Human-readable contract.
- Structured contract representation.
- Visual state machine.
- Relationship graph.

**Right — Inspector**
- Identity.
- Type.
- Version.
- Authority.
- Preconditions.
- Permissions.
- Obligations.
- Dependencies.

**Bottom — Diagnostics**
- Validation failures.
- Unresolved definitions.
- Conflicts.
- Missing permissions.
- Dependency errors.
- Compilation output.
- Execution traces.

The editor should support both natural-language authoring and structured editing.

Changes are versioned and validated before becoming active.

# 16. Testing and performance targets

Build benchmarks before optimising.

Measure:

- Contract lookup latency.
- Contract evaluation latency.
- State transition latency.
- Event dispatch latency.
- Database overhead.
- Memory usage.
- Throughput.
- Model routing overhead.
- End-to-end operation latency.

Test against:
- Simple contracts.
- Deeply nested contracts.
- Large relationship graphs.
- Conflicting contracts.
- Missing permissions.
- Revoked permissions.
- Concurrent state changes.
- Model timeouts.
- Invalid model output.
- Interrupted execution.
- Recovery after restart.

Important correctness requirements:

- Invalid actions never execute.
- Failed verification is recorded.
- Stale contract versions are rejected where relevant.
- Concurrent operations cannot silently violate invariants.
- Repeated events do not duplicate non-idempotent actions.
- Model unloading never destroys authoritative runtime state.

Performance targets should be established empirically on the target hardware. Do not confuse model inference latency with kernel execution latency.

# 17. Implementation roadmap

## Phase 1 — Universal contract foundation
- Define the universal contract schema.
- Define semantic types.
- Define relationship types.
- Define lifecycle.
- Implement parser and validator.

## Phase 2 — Compiler and IR
- Build typed intermediate representation.
- Resolve references.
- Type-check contracts.
- Compile known operations.
- Add contract versioning.

## Phase 3 — Execution kernel
- Build evaluator.
- Build authority checks.
- Build state machine engine.
- Build execution and verification.
- Add deterministic failure handling.

## Phase 4 — Event runtime
- Build event queue.
- Build scheduler.
- Add dependency resolution.
- Add retries and checkpoints.
- Implement the Loop Contract.

## Phase 5 — Model integration
- Implement universal model request and response schemas.
- Add provider adapters.
- Add raw JSON validation.
- Add model routing.
- Implement Level 0, Level 1 and Level 2 execution.

## Phase 6 — *Chat integration
- Register participants.
- Implement message contracts.
- Add communication permissions.
- Route messages through US1.

## Phase 7 — Learning
- Build contractual training datasets.
- Fine-tune Qwen3.5-4B for interpretation and structured proposals.
- Build a simulated contract environment.
- Evaluate policies.
- Introduce preference optimisation and reinforcement learning.

## Phase 8 — Editor and visualisation
- Build Contract Tree.
- Build contract editor.
- Build relationship graph.
- Build state machine editor.
- Build diagnostics and execution tracing.

---

# 18. Non-negotiable architecture principles

1. Everything is a contract.
2. Every relationship is represented contractually.
3. Every operation has defined inputs and outputs.
4. Every state transition has governing conditions.
5. Every action has explicit authority.
6. Contracts are compiled and reused.
7. Known operations do not require repeated LLM interpretation.
8. Models propose; the kernel validates and executes.
9. Learning improves behaviour without silently changing authority.
10. State survives model changes and unloading.
11. Every consequential operation has an auditable outcome.
12. The runtime remains model-independent.

# Final architectural statement

**US1 is a Universal Contract Runtime.**

It represents the world, its participants, their relationships, their communications, their obligations, their decisions and their actions through contracts.

It compiles those contracts into executable structures.

It runs those structures through a deterministic, event-driven kernel.

It calls intelligence when interpretation or reasoning is needed, rather than making intelligence a prerequisite for every operation.

It learns from outcomes while preserving contractual authority.

The result is an intelligence harness in which reasoning is available when needed, execution is fast when possible, and everything remains governed by explicit contracts.
