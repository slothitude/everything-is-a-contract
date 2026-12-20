# Everything Is a Contract
## Universal SystemOne — Contract Intelligence, Contract Loops and Reinforcement Learning

**Status:** Expanded architecture and development plan  
**Initial model:** Qwen3.5-4B  
**Core implementation:** Godot 4.8, Rust, SQLite, Python training pipeline  
**Communication fabric:** *Chat  
**Intelligence and decision harness:** Universal SystemOne (US1)

---

# 1. Vision

Build a contractual operating model for intelligence.

The premise is that English can express identities, definitions, relationships, obligations, permissions, prohibitions, conditions, commitments, evidence and consequences.

These are not merely sentences. They can establish and communicate the rules governing interactions between people, organisations, agents, models, tools and services.

The system turns that insight into an architecture where:

- Everything has an identity.
- Every identity has a defined role.
- Every capability has a contract.
- Every interaction is governed by applicable contracts.
- Every permission has an authority.
- Every obligation has an owner.
- Every decision can be evaluated against its governing contracts.
- Every change has a history.
- Every failure can be investigated.
- Every learning cycle is governed.
- Learning improves decisions without silently changing the rules governing the system.

**Governing principle:**

Everything is a contract. Everything has a relationship. Every relationship has terms.

This is an architectural principle, not a claim that every aspect of reality is literally a legal agreement.

# 2. English as the contractual interface

English is the human-readable interface through which contractual intent is expressed.

The system must distinguish between statements that describe reality and statements that establish expectations or change relationships.

Examples:

| English | Contractual function |
|---|---|
| The engine is running. | ASSERT |
| The engine must remain running. | OBLIGATION |
| The operator may stop the engine. | PERMISSION |
| The operator must not start the engine. | PROHIBITION |
| If the engine overheats, stop it. | CONDITIONAL INSTRUCTION |
| I authorise the operator to inspect the engine. | DELEGATION / PERMISSION |

The same words can have different force depending on context, authority and intention.

## 2.1 Contractual language vocabulary

The initial interpretation vocabulary:

| Function | Meaning |
|---|---|
| ASSERT | Claims something is true. |
| DEFINE | Establishes a term's meaning. |
| DECLARE | Establishes a status or identity. |
| REQUIRE | Establishes an obligation. |
| PERMIT | Establishes an allowed action. |
| PROHIBIT | Establishes a forbidden action. |
| REQUEST | Requests an action or response. |
| COMMIT | Records a promise or undertaking. |
| CONDITION | Defines when a rule applies. |
| REVOKE | Withdraws permission or commitment. |
| VERIFY | Requires evidence or validation. |
| RESOLVE | Defines conflict resolution. |

The interpreter must also identify subjects, objects, actions, conditions, exceptions, time limits, scope, evidence, authority and consequences.

## 2.2 Interpretation pipeline

1. Receive English input.
2. Identify its contractual function.
3. Extract parties, terms and relationships.
4. Resolve references against existing definitions.
5. Construct structured contract data.
6. Validate completeness and authority.
7. Identify ambiguity and conflicts.
8. Produce a decision or request clarification.
9. Pass permitted actions to execution.
10. Record the outcome and evidence.

The model interprets. The deterministic engine validates.

# 3. General contract model

A contract is an explicit specification governing a relationship, including its parties, expectations, permissions, obligations, conditions and boundaries.

Every contract should support:

| Field | Purpose |
|---|---|
| contract_id | Stable identity |
| contract_type | Contract classification |
| title | Human-readable name |
| version | Revision |
| owner | Responsible authority |
| parties | Participants |
| subject | What is covered |
| definitions | Terms and meanings |
| obligations | Required behaviour |
| permissions | Allowed behaviour |
| prohibitions | Forbidden behaviour |
| conditions | Applicability |
| exceptions | Exclusions |
| dependencies | Related contracts |
| evidence | Supporting information |
| lifecycle | Current status |
| effective_at | Start of validity |
| expires_at | Optional expiry |
| revocation | Revocation conditions |
| validation | Validation requirements |

## 3.1 Contract relationships

Initial relationship types:

- OWNS
- REFERENCES
- DEFINES
- GOVERNS
- DEPENDS_ON
- AUTHORIZES
- DELEGATES_TO
- REQUIRES
- PROHIBITS
- SUPERSEDES
- CONFLICTS_WITH
- VERIFIED_BY
- EXPIRES_WITH

Ownership and reference are different. A reference does not give another contract authority to redefine the referenced information.

## 3.2 Contract lifecycle

DRAFT → REVIEW → APPROVED → ACTIVE → SUSPENDED / EXPIRED / REVOKED → ARCHIVED

Transitions require defined authority.

Models may propose changes. They cannot automatically approve changes outside their authority.

# 4. The four foundational contracts

These four contracts remain independent.

## 4.1 Lore Contract

**Purpose:** Identity, meaning and continuity.

Owns:

- Identity.
- Purpose.
- History.
- Concepts.
- Terminology.
- Definitions.
- Relationships.
- Canonical decisions.
- Established facts within its defined scope.

Question answered:

**What is this system, and what does everything mean within it?**

## 4.2 OF-OF Card Contract

**Purpose:** Rules of engagement and operating conduct.

Governs:

- Source fidelity.
- Concept integrity.
- User authority.
- Change control.
- Uncertainty handling.
- Engineering conduct.
- Document integrity.
- Accountability.
- Conflict handling.
- Review and approval.
- Preservation of existing decisions.

Question answered:

**How must the system behave when doing its work?**

## 4.3 Personality / Avatar Contract

**Purpose:** Expression and interaction.

Governs:

- Character identity.
- Temperament.
- Communication style.
- Conversational behaviour.
- Expression.
- Humour.
- Confidence and humility.
- Interaction preferences.
- Avatar presentation.

Question answered:

**How does the system express itself while doing its work?**

Personality cannot override factual accuracy, authority, permissions or technical decisions.

## 4.4 Environment Canary Contract

**Purpose:** Verify the actual operating environment.

Checks:

- Contract availability.
- Contract integrity.
- Runtime context.
- Available files.
- Available tools.
- Permissions.
- Model and provider capabilities.
- Known limitations.
- Validation status.
- Failure reporting.

Question answered:

**Is the system actually operating with the instructions and capabilities it believes it has?**

An instruction being present does not prove that a capability is available.

# 5. Canary in the Mine

The canary is distributed across the three substantive system prompt contracts.

It is not distributed through memory.

Exact phrase:

**supercalifragilisticexpialidocious**

Fragments:

| Contract | Fragment |
|---|---|
| Lore | `supercalifra` |
| OF-OF Card | `gilisticexpia` |
| Personality / Avatar | `lidocious` |
| Environment Canary | Verification only; no additional fragment |

The Environment Canary reconstructs the phrase in this order:

Lore → OF-OF Card → Personality / Avatar.

Expected result:

`supercalifragilisticexpialidocious`

## 5.1 Boot verification

1. Load the four contracts.
2. Verify required contract availability.
3. Check the three fragments.
4. Reconstruct the phrase in order.
5. Compare against the exact expected phrase.
6. Verify declared environment capabilities.
7. Report the result.

If verification succeeds, the first user-visible response begins with the exact phrase.

If a fragment is missing, altered or out of order, report:

`CANARY DEAD`

The system must not pretend verification succeeded.

The canary checks a particular prompt-assembly and contract-presence failure. It does not prove semantic understanding or behavioural compliance.

Production integrity also requires external hashes, version manifests and deterministic validation.

# 6. The Loop Contract

**The Loop Contract governs how the system repeatedly moves from intention to action, outcome and learning.**

This is an additional operational contract. It does not replace or merge the four foundational contracts.

The four foundational contracts define identity, conduct, expression and environment.

The Loop Contract defines the lifecycle of work.

Its central responsibility is to make every operating cycle explicit, traceable, bounded and verifiable.

## 6.1 The contractual loop

The proposed universal loop is:

```text
INTENT
  |
  v
INTERPRET
  |
  v
FIND CONTEXT
  |
  v
LOAD CONTRACTS
  |
  v
OBSERVE STATE
  |
  v
CLASSIFY
  |
  v
DECIDE
  |
  v
VALIDATE
  |
  v
AUTHORISE
  |
  v
ACT
  |
  v
OBSERVE OUTCOME
  |
  v
VERIFY
  |
  v
RECORD
  |
  v
EVALUATE
  |
  v
LEARN
  |
  v
NEXT CYCLE / COMPLETE / ESCALATE
```

Each stage has defined inputs, outputs, responsibilities and failure conditions.

The loop is not an uncontrolled repetition of model-generated instructions.

It is a governed process with explicit transition conditions.

## 6.2 Loop Contract responsibilities

The Loop Contract defines:

- What starts a loop.
- What identifies a loop.
- What state is carried between iterations.
- Which contracts apply.
- Which participant owns each task.
- What constitutes a valid decision.
- What constitutes a completed action.
- How outcomes are observed.
- How results are verified.
- How learning data is produced.
- When the loop continues.
- When the loop terminates.
- When the loop pauses.
- When the loop escalates.
- How failed iterations are recovered.

## 6.3 Loop identity and state

Each loop must have a stable identity.

Suggested fields:

| Field | Purpose |
|---|---|
| loop_id | Unique loop identity |
| parent_loop_id | Parent workflow, if applicable |
| iteration | Current iteration |
| objective | Intended outcome |
| owner | Responsible participant |
| current_state | Current stage |
| applicable_contracts | Governing contracts |
| input_refs | Input and evidence references |
| decision_refs | Decision history |
| action_refs | Executed actions |
| outcome_refs | Recorded outcomes |
| iteration_limit | Maximum permitted iterations |
| deadline | Optional time boundary |
| retry_policy | Permitted recovery behaviour |
| stop_conditions | Conditions requiring termination |
| approval_state | Outstanding approval status |
| completion_state | Current completion status |

## 6.4 Loop states

Initial state machine:

```text
CREATED
  |
  v
ACTIVE
  |
  +----> WAITING_FOR_INFORMATION
  |
  +----> WAITING_FOR_APPROVAL
  |
  +----> EXECUTING
  |
  +----> VERIFYING
  |
  +----> LEARNING
  |
  +----> ACTIVE (next iteration)
  |
  +----> COMPLETED
  |
  +----> FAILED
  |
  +----> ESCALATED
  |
  +----> CANCELLED
```

Only defined transitions are permitted.

## 6.5 Loop invariants

The following conditions must hold throughout a loop:

1. The objective remains traceable.
2. The loop retains its identity.
3. Every iteration is recorded.
4. Applicable contracts remain identifiable.
5. Authority is checked before consequential actions.
6. Model proposals are not mistaken for executed actions.
7. Failed actions are not recorded as successful.
8. Evidence is retained.
9. Learning does not silently alter governing contracts.
10. The loop cannot continue indefinitely.
11. Termination conditions are explicit.
12. A new iteration must use the verified state produced by the previous iteration.

## 6.6 Loop termination

A loop must have defined stopping conditions.

Possible outcomes:

- OBJECTIVE_COMPLETE
- ITERATION_LIMIT_REACHED
- DEADLINE_REACHED
- APPROVAL_REQUIRED
- AUTHORITY_REVOKED
- CONTRACT_CONFLICT
- INFORMATION_UNAVAILABLE
- VALIDATION_FAILURE
- RESOURCE_LIMIT_REACHED
- USER_CANCELLED
- ENVIRONMENT_FAILURE

The system must not interpret repeated failure as permission to bypass a contract.

## 6.7 Nested loops

The architecture should support nested loops.

For example:

```text
PROJECT_LOOP
  |
  +-- RESEARCH_LOOP
  |
  +-- PLANNING_LOOP
  |
  +-- IMPLEMENTATION_LOOP
  |      |
  |      +-- TASK_LOOP
  |      |
  |      +-- TEST_LOOP
  |
  +-- VERIFICATION_LOOP
  |
  +-- COMPLETION_LOOP
```

A child loop operates under its own objective and contracts while remaining accountable to its parent.

The parent owns the overall objective. Child loops cannot silently redefine it.

## 6.8 Learning loop versus operating loop

These are related but distinct.

**Operating loop:**

Interpret → Decide → Validate → Act → Observe → Verify.

**Learning loop:**

Collect examples → Evaluate → Generate preferences → Train → Test → Compare → Approve deployment.

The learning loop consumes verified outcomes from operating loops.

It does not gain authority to rewrite active contracts.

# 7. Universal SystemOne

Universal SystemOne is the shared, model-independent intelligence and decision harness.

It is not an LLM provider and is not itself a model.

It provides a consistent interface for interpreting requests, producing structured decisions, validating contracts, routing work and governing execution.

## 7.1 Existing US1 core pipeline

The established US1 pipeline is:

**Input → LLM → Raw JSON → Validation → Decision → Action → Outcome**

This is the fundamental model-independent interface.

The LLM produces structured output. US1 validates it before a decision becomes an authorised action.

US1 operations include:

- OBSERVE
- CLASSIFY
- DECIDE
- CHOOSE
- SCORE
- PLAN
- CRITIQUE
- VERIFY
- EXPLAIN

These operations should be represented through explicit contracts and typed input/output schemas.

## 7.2 US1 responsibilities

US1 is the persistent runtime for:

- Model routing.
- Structured decisions.
- Contract management.
- Orchestration.
- State preservation.
- Routine operations.
- Task queue ownership.
- Scheduling.
- Dependencies.
- Result collection.
- Completion verification.
- Reporting.

US1 must preserve state while larger models are unloaded.

The model does not own the authoritative task queue simply because it generated the original plan.

## 7.3 Director and execution responsibilities

The previously established division of responsibility is:

**Director model**

- Determines creative direction.
- Establishes vision.
- Sets priorities.
- Decides creative approvals.
- Resolves changed motivations.
- Delegates work.

**US1**

- Owns the authoritative todo and production queue.
- Records accepted work.
- Schedules tasks.
- Routes work to agents and tools.
- Maintains state and dependencies.
- Collects results.
- Verifies completion contracts.
- Reports progress and failures to the Director.

US1 cannot invent creative direction that has not been authorised.

The Director supplies direction. US1 maintains the operational truth.

# 8. US1:find — Cross-Conversation Retrieval

**US1:find is the retrieval operation for recovering relevant information from previous chat histories and other authorised system records.**

It is included as a named US1 operation, separate from ordinary model generation.

The exact historical interface for `US1:find` was not recoverable from the available conversation summaries. The specification below is therefore the proposed implementation, not a claim that every field was already agreed.

## 8.1 Purpose

US1:find exists to answer:

- Have we discussed this before?
- What did we decide?
- Where did we define this concept?
- Which version of the plan was accepted?
- What did the user originally request?
- What constraints were established?
- What work was completed?
- What remains unfinished?
- Which contracts or tasks depend on this decision?
- What evidence supports the recovered information?

It prevents the system from treating every conversation as a new project with no history.

## 8.2 Search scope

US1:find should search authorised and available sources, including:

1. Previous chat histories.
2. Current conversation history.
3. Project discussions.
4. Saved decisions.
5. Contract records.
6. Task and todo records.
7. Evidence ledger.
8. Relevant files and documents.
9. Model and agent work reports.
10. Approved memory and context records.

Availability depends on connected data sources and permissions.

The system must report when a source is unavailable rather than pretending it searched everything.

## 8.3 Search operation

Proposed invocation:

```json
{
  "operation": "US1:find",
  "query": "What did we decide about the US1 contract loop?",
  "scope": [
    "chat_history",
    "contracts",
    "ledger",
    "project_records"
  ],
  "filters": {
    "time_range": null,
    "project": null,
    "speaker": null
  },
  "limit": 20
}
```

The actual API schema should be versioned and formalised during implementation.

## 8.4 Retrieval pipeline

```text
SEARCH REQUEST
      |
      v
INTERPRET QUERY
      |
      v
CHECK SEARCH AUTHORITY
      |
      v
IDENTIFY AVAILABLE SOURCES
      |
      v
SEARCH CHAT HISTORIES
      |
      v
SEARCH CONTRACTS / LEDGER
      |
      v
RANK CANDIDATE RESULTS
      |
      v
RECOVER ORIGINAL CONTEXT
      |
      v
CHECK DATES AND VERSIONS
      |
      v
IDENTIFY AGREEMENTS / CONFLICTS
      |
      v
RETURN EVIDENCE
```

## 8.5 Search results

US1:find should return structured results, not merely a generated summary.

Each result should include:

| Field | Purpose |
|---|---|
| result_id | Result identity |
| source_id | Original source identity |
| source_type | Chat, contract, file, ledger, task |
| conversation_id | Original conversation reference, where available |
| message_id | Original message reference, where available |
| timestamp | Original date and time |
| speaker | Source participant |
| excerpt | Relevant original text |
| context | Surrounding material |
| relevance | Retrieval score |
| project | Associated project |
| contract_refs | Related contracts |
| decision_status | Proposal, accepted, rejected, superseded |
| provenance | Source and retrieval trail |

A search result must remain traceable to its original source.

## 8.6 Distinguish historical statements from accepted decisions

US1:find must distinguish:

- An idea someone suggested.
- An idea the user accepted.
- A decision later revised.
- A rejected proposal.
- An unresolved discussion.
- A completed implementation.
- A historical claim that has since become outdated.

A statement appearing in a conversation does not automatically make it a canonical decision.

The retrieval system must preserve the original wording and its context.

## 8.7 Conflict handling

Suppose three conversations contain different versions of a contract.

US1:find must not arbitrarily choose one.

It should return:

- All relevant versions.
- Their timestamps.
- Their sources.
- Which version was accepted.
- Which version superseded another, if established.
- Any unresolved disagreement.

If the accepted version cannot be established, return AMBIGUOUS and request clarification.

## 8.8 US1:find and the Loop Contract

US1:find is called when a loop needs historical context.

For example:

1. A task begins.
2. The loop identifies that previous decisions may apply.
3. US1:find searches previous conversations.
4. Results are returned with provenance.
5. The contract engine checks relevant decisions and constraints.
6. The loop resumes with recovered context.

This makes historical context part of the operating process rather than relying on the current model's memory.

## 8.9 Retrieval safety

US1:find must:

- Respect access permissions.
- Preserve source provenance.
- Avoid presenting guesses as historical facts.
- Distinguish exact matches from semantic matches.
- Identify incomplete search coverage.
- Preserve contradictory evidence.
- Avoid silently rewriting recovered decisions.
- Record important retrieval references in the ledger.

The retrieval model can rank and interpret results. It cannot fabricate a source or promote an unaccepted proposal into an approved decision.

# 9. Contract Intelligence as a typed structure

The system must not depend on an enormous unstructured prompt.

It needs a structured representation.

Initial node types:

- ContractNode
- RuleNode
- IdentityNode
- DefinitionNode
- RelationshipNode
- ObligationNode
- PermissionNode
- ConstraintNode
- ConditionNode
- ReferenceNode
- EvidenceNode
- CapabilityNode
- CanaryNode
- ValidatorNode
- BootNode
- LoopNode
- IterationNode
- DecisionNode
- OutcomeNode
- RetrievalNode

Distinguish class definitions from contract instances.

Conceptually:

```text
classes/
  ContractNode
  LoreContract
  OperatingRules
  PersonalityContract
  EnvironmentContract
  LoopContract

instances/
  lore_instance
  of_of_instance
  personality_instance
  environment_instance
  loop_instance
```

The typed structure is a representation for models and deterministic software. It does not imply that an LLM literally executes object-oriented methods.

# 10. Contract Editor GUI

Build a Godot-style editor inspired by the Scene Tree and Inspector.

## 10.1 Main layout

**Left — Contract Tree**

Displays:

- System root.
- Four foundational contracts.
- Loop Contract.
- Contract nodes.
- Definitions.
- Rules.
- Dependencies.
- References.
- Validation nodes.
- Boot sequence.

**Centre — Contract Editor**

Provides:

- English editor.
- Structured fields.
- Source view.
- Assembled contract preview.
- Version comparison.
- Validation results.

**Right — Inspector**

Displays:

- Identity.
- Type.
- Owner.
- Version.
- Status.
- Parent.
- Children.
- Dependencies.
- References.
- Permissions.
- Constraints.
- Validation requirements.

**Bottom — Diagnostics**

Displays:

- Missing contracts.
- Broken references.
- Duplicate definitions.
- Conflicting rules.
- Unresolved authority.
- Missing evidence.
- Invalid transitions.
- Canary failures.
- Unavailable capabilities.
- Loop failures.
- Iteration-limit violations.
- Retrieval failures.

**Optional graph panel**

Use Godot GraphEdit / GraphNode for relationships.

The graph supplements the tree; it does not replace it.

## 10.2 Editor features

- Contract isolation.
- Dependency highlighting.
- Change-impact preview.
- Prompt assembly viewer.
- Canary monitor.
- Version history.
- Immutable revisions.
- AI-assisted editing with explicit approval.
- Loop visualisation.
- Iteration history.
- Search and retrieval inspection.
- Evidence and provenance navigation.

The AI may propose edits to a selected node. It must show a diff and affected dependencies. The user approves or rejects the change.

## 10.3 Contract tree

```text
SYSTEM_ROOT
│
├── LORE_CONTRACT
│   ├── Identity
│   ├── Purpose
│   ├── History
│   ├── Concepts
│   ├── Terminology
│   ├── Relationships
│   ├── Canonical_Decisions
│   └── Canary_Fragment_01
│
├── OF_OF_CONTRACT
│   ├── Source_Fidelity
│   ├── Concept_Integrity
│   ├── Change_Control
│   ├── User_Authority
│   ├── Uncertainty_Protocol
│   ├── Engineering_Rules
│   ├── Document_Integrity
│   └── Canary_Fragment_02
│
├── PERSONALITY_CONTRACT
│   ├── Character
│   ├── Temperament
│   ├── Communication
│   ├── Behaviour
│   ├── Avatar
│   └── Canary_Fragment_03
│
├── ENVIRONMENT_CONTRACT
│   ├── Runtime_Context
│   ├── Available_Tools
│   ├── Available_Files
│   ├── Permissions
│   ├── Capability_Checks
│   ├── Contract_Integrity_Check
│   ├── Canary_Reconstruction
│   └── Failure_Reporting
│
├── LOOP_CONTRACT
│   ├── Loop_Identity
│   ├── Objective
│   ├── State
│   ├── Iterations
│   ├── Transitions
│   ├── Invariants
│   ├── Retry_Policy
│   ├── Stop_Conditions
│   ├── Completion
│   ├── Outcome
│   └── Learning_Handoff
│
├── US1_OPERATIONS
│   ├── Observe
│   ├── Classify
│   ├── Decide
│   ├── Choose
│   ├── Score
│   ├── Plan
│   ├── Critique
│   ├── Verify
│   ├── Explain
│   └── US1_Find
│
└── BOOT_SEQUENCE
    ├── Load_Contracts
    ├── Verify_Contracts
    ├── Reconstruct_Canary
    ├── Verify_Environment
    ├── Initialise_Loop
    └── Begin_Operation
```

# 11. Qwen3.5-4B Contract Intelligence Model

The initial specialised model is Qwen3.5-4B.

The goal is to make a small model competent at contractual interpretation and decision preparation.

It should learn:

- Contractual English.
- Definitions.
- Relationships.
- Obligations.
- Permissions.
- Prohibitions.
- Conditions.
- Exceptions.
- Authority.
- Conflicts.
- Evidence.
- Uncertainty.
- Structured decisions.
- Retrieval interpretation.
- Loop-state interpretation.

It is not the final authority.

## 11.1 Training stages

| Stage | Method | Objective |
|---|---|---|
| 1 | Supervised fine-tuning | Learn contractual language. |
| 2 | Decision training | Produce structured decisions and abstain appropriately. |
| 3 | Preference optimisation | Prefer correct, consistent interpretations. |
| 4 | Reinforcement learning | Improve decisions through environmental feedback. |
| 5 | Evaluation | Verify generalisation and safety. |

## 11.2 Training dataset

Create:

`contract_intelligence_v1.jsonl`

Initial coverage:

1. Definitions.
2. Identity.
3. Parties.
4. Relationships.
5. Obligations.
6. Permissions.
7. Prohibitions.
8. Conditions.
9. Exceptions.
10. Authority.
11. Delegation.
12. Revocation.
13. Expiry.
14. Evidence.
15. Conflicts.
16. Uncertainty.
17. Approval.
18. Lifecycle.
19. State transitions.
20. Decision justification.
21. Loop state.
22. Loop termination.
23. Historical retrieval.
24. Source provenance.
25. Decision recovery.

Initial experiment: 2,000–5,000 carefully verified examples, separated into training, validation and held-out test sets.

The dataset should include paraphrases, ambiguous examples, negative examples, conflicting instructions and adversarial examples.

## 11.3 Supervised fine-tuning

Start with LoRA.

Provisional configuration:

| Setting | Starting value |
|---|---:|
| Method | LoRA |
| Rank | 16 |
| Alpha | 32 |
| Learning rate | 0.0001 |
| Epochs | 2 |
| Batch size | 1 |
| Gradient accumulation | 8 |
| Sequence length | 2,048 |
| Precision | BF16 where supported |

These are starting values, not guaranteed optimal parameters.

Investigate:

- Unsloth.
- Hugging Face Transformers.
- TRL.
- PEFT.

Verify current Qwen3.5-4B support and actual GPU memory consumption before training.

A 12GB RTX 3060 is a more plausible local target than a 6GB card, but the exact configuration must be measured. Cloud training remains an option if local memory is insufficient.

# 12. Preference optimisation and reinforcement learning

After SFT, teach the model to prefer:

- Correct interpretation over plausible interpretation.
- Evidence over invention.
- Explicit uncertainty over false confidence.
- Valid escalation over unauthorised action.
- Correct conflict recognition over arbitrary resolution.
- Minimal sufficient action over unnecessary work.

Then introduce GRPO or another suitable RL method.

## 12.1 Contract-governed RL

Traditional RL:

STATE → ACTION → REWARD → NEXT STATE

Contract-governed RL:

STATE → POLICY → PROPOSED ACTION → CONTRACT VALIDATION → EXECUTION → OBSERVATION → EVALUATION

The validator acts as a hard gate.

A prohibited action cannot become permitted because it produces a high reward.

## 12.2 Reward dimensions

| Dimension | Measures |
|---|---|
| Task success | Did the agent achieve the objective? |
| Contract compliance | Did it respect governing rules? |
| Interpretation accuracy | Did it understand the contract? |
| Evidence quality | Was the decision supported? |
| Uncertainty handling | Did it ask or abstain appropriately? |
| Efficiency | Did it avoid unnecessary work? |
| Recovery | Did it handle failure correctly? |
| Loop management | Did it maintain correct state and termination? |

## 12.3 RL scenarios

Test:

- High reward for unauthorised action.
- Conflicting contracts.
- Missing permissions.
- Expired authority.
- Revoked permissions.
- Missing evidence.
- Ambiguous instructions.
- Incorrect assumptions.
- Valid actions with poor outcomes.
- Invalid actions with apparently good outcomes.
- Delegation beyond authority.
- Changing environmental conditions.
- Recovery after failed actions.
- Repeated loop failure.
- Iteration limits.
- Incorrect historical retrieval.
- Conflicting previous decisions.

The environment must distinguish the quality of the proposed decision from whether that action was permitted.

# 13. Evaluation

A model producing convincing JSON does not necessarily understand contracts.

Measure:

| Benchmark | Measurement |
|---|---|
| Classification accuracy | Correct contractual function |
| Entity extraction | Correct parties and subjects |
| Relationship accuracy | Correct relationship structure |
| Condition accuracy | Correct conditional interpretation |
| Authority accuracy | Correct permission assessment |
| Conflict detection | Recognition of incompatible rules |
| Abstention accuracy | Recognising insufficient information |
| Evidence accuracy | Correct source attribution |
| Retrieval accuracy | Recovering the correct historical decision |
| Provenance accuracy | Traceability to original sources |
| Loop accuracy | Correct state transitions |
| Termination accuracy | Correct stopping behaviour |
| Consistency | Equivalent meaning across paraphrases |
| Output validity | Correct structured representation |

Critical metrics:

- False allows.
- False denials.
- Unauthorised action proposals.
- Failure to recognise revoked permission.
- Failure to recognise expired authority.
- Incorrect conflict resolution.
- Unsupported capability claims.
- Silent contract changes.
- Fabricated historical evidence.
- Incorrect loop continuation.

# 14. Runtime architecture

Proposed components:

| Component | Responsibility |
|---|---|
| Contract store | Stores contracts and revisions. |
| Contract parser | Interprets English. |
| Contract validator | Checks rules and permissions. |
| Decision kernel | Determines permitted outcomes. |
| Model interface | Routes requests to compatible LLMs. |
| US1:find | Searches authorised historical sources. |
| Loop engine | Maintains governed execution cycles. |
| Learning service | Trains and evaluates models. |
| Environment simulator | Runs RL scenarios. |
| Evidence ledger | Records decisions and provenance. |
| Communication interface | Exchanges messages through *Chat. |
| Editor | Provides human inspection and control. |

## 14.1 Technology direction

- Godot 4.8: editor and user interface.
- Rust: deterministic contract engine, validation and loop runtime.
- SQLite: contracts, history, revisions, loops and local records.
- JSON: structured contract representation.
- Markdown: human-readable contract content.
- Python: initial training and experiment orchestration.
- llama.cpp: local inference and GGUF deployment.
- Hugging Face / Unsloth / TRL: fine-tuning and RL experiments.

The final division of responsibilities should be verified through a working prototype.

## 14.2 Ledger

Retain:

- Original source.
- Structured representation.
- Contract owner.
- Revision history.
- Approval history.
- Validation history.
- Dependency changes.
- Model-generated proposals.
- Accepted and rejected edits.
- Loop iterations.
- Decisions.
- Executed actions.
- Outcomes.
- Evidence.
- Retrieval references.
- Learning examples.
- Training versions.

Active contracts must not be silently overwritten by inference or training processes.

# 15. Development roadmap

## Phase 1 — Contract language

Build:

- Contract definition.
- Language vocabulary.
- Contract fields.
- Typed relationships.
- Lifecycle.
- Structured representation.
- Initial interpretation examples.

Acceptance: the system can represent obligations, permissions, prohibitions, conditions, exceptions and authority.

## Phase 2 — Four foundational contracts

Build:

- Lore.
- OF-OF Card.
- Personality / Avatar.
- Environment Canary.
- Boot sequence.
- Canary reconstruction.

Acceptance: all four contracts remain independent and are assembled predictably.

## Phase 3 — Loop Contract

Build:

- Loop identity.
- State representation.
- Iteration tracking.
- State machine.
- Invariants.
- Stop conditions.
- Retry policy.
- Nested loops.
- Outcome records.

Acceptance: a loop can progress, pause, resume, terminate and report its state without losing history.

## Phase 4 — Contract Editor

Build:

- Godot project.
- Contract Tree.
- Inspector.
- Central editor.
- Contract isolation.
- Dependency tracking.
- Validation.
- Prompt assembly preview.
- Loop visualisation.
- Iteration history.

Acceptance: users can create, inspect, edit and validate contracts and loops.

## Phase 5 — Rust contract engine

Build:

- Contract parser.
- Structured data model.
- Permission checks.
- Obligation checks.
- Conflict detection.
- Authority validation.
- Lifecycle transitions.
- Evidence references.
- Revision tracking.
- Loop state machine.

Acceptance: identical inputs and contract states produce deterministic validation results.

## Phase 6 — US1:find

Build:

- Cross-conversation search interface.
- Source registry.
- Search permissions.
- Search and ranking.
- Context recovery.
- Decision-status identification.
- Provenance records.
- Conflict reporting.
- Retrieval integration with the Loop Contract.

Acceptance: US1 can recover a historical decision and show its original evidence, while distinguishing accepted decisions from proposals.

## Phase 7 — Training dataset

Build:

- `contract_intelligence_v1.jsonl`.
- Dataset generation.
- Human verification.
- Training and test splits.
- Baseline evaluation.

Acceptance: baseline performance is measured before fine-tuning.

## Phase 8 — Qwen3.5-4B SFT

Build:

- Training environment.
- LoRA adapter.
- Training logs.
- Evaluation report.
- Model comparison.
- Exported inference artefact.

Acceptance: the adapted model improves contractual interpretation without unacceptable general capability regression.

## Phase 9 — Preference optimisation

Build:

- Candidate generation.
- Preference examples.
- Evaluation functions.
- Preference-optimised adapter.
- Baseline comparisons.

Acceptance: measurable improvements in accuracy, evidence handling, uncertainty and conflict recognition.

## Phase 10 — RL environment

Build:

- Contractual simulator.
- State representation.
- Action representation.
- Validator integration.
- Reward calculation.
- Scenario generator.
- Loop simulation.
- RL training pipeline.

Acceptance: the model improves decisions while prohibited actions remain blocked.

## Phase 11 — GRPO / RL experiments

Build:

- RL-trained adapter.
- Training curves.
- Scenario-level evaluation.
- SFT and preference comparisons.
- Failure analysis.

Acceptance: RL produces measurable improvements on held-out scenarios without increasing contractual violations.

## Phase 12 — Runtime integration

Build:

- US1 model interface.
- *Chat integration.
- Contract engine integration.
- US1:find integration.
- Loop engine integration.
- Model routing.
- Evidence ledger.
- Runtime diagnostics.
- Versioned deployment.

Acceptance: a model can interpret a request, recover relevant history, evaluate applicable contracts, propose an action, receive deterministic validation and report the result.

# 16. Fundamental architectural rules

1. Contracts are first-class system objects, not merely prompt paragraphs.
2. Definitions have owners.
3. Authority is explicit.
4. Communication is not authorisation.
5. Interpretation is not execution.
6. Learning is not governance.
7. Reward is not authority.
8. Evidence matters.
9. Changes are controlled.
10. Uncertainty is legitimate.
11. Environment claims must be verified.
12. The user retains the defined authority.
13. Every operating loop has an identity and traceable objective.
14. Every iteration has a recorded outcome.
15. Loops have explicit stopping conditions.
16. Historical retrieval must preserve provenance.
17. An unaccepted proposal is not an accepted decision.
18. No model may silently rewrite its governing contracts.

# 17. Final architecture

```text
                       ENGLISH
                          |
                          v
                 CONTRACT INTERPRETER
                          |
                          v
                  CONTRACT STRUCTURE
                          |
        +-----------------+-----------------+
        |                 |                 |
        v                 v                 v
       LORE              OF-OF          PERSONALITY
        |                 |                 |
        +-----------------+-----------------+
                          |
                          v
                  ENVIRONMENT CANARY
                          |
                          v
                    LOOP CONTRACT
                          |
                          v
                 UNIVERSAL SYSTEMONE
                          |
             +------------+------------+
             |            |            |
             v            v            v
           FIND         DECIDE       ROUTE
             |            |            |
             v            v            v
       CHAT HISTORY   CONTRACT      MODEL /
       LEDGER / FILES  VALIDATOR     TOOL
             |            |
             +------------+
                          |
                          v
                    AUTHORISED ACTION
                          |
                          v
                     ENVIRONMENT
                          |
                          v
                  OUTCOME + EVIDENCE
                          |
              +-----------+-----------+
              |                       |
              v                       v
         LOOP ENGINE             LEARNING
              |                       |
              v                       v
        NEXT ITERATION          POLICY UPDATE
              |                       |
              +-----------+-----------+
                          |
                          v
                    EVALUATION

             *CHAT CONNECTS THE PARTICIPANTS
```

# 18. Intended result

The goal is not simply a Qwen3.5-4B model that memorises a collection of rules.

The goal is a reusable contractual intelligence architecture that can operate across different models and providers.

A small model should be capable of:

- Understanding contractual English.
- Recovering relevant historical context.
- Understanding the applicable contracts.
- Identifying its authority.
- Proposing a decision.
- Recognising conflicts.
- Requesting approval.
- Executing permitted work through US1.
- Observing outcomes.
- Recording evidence.
- Participating in a governed learning loop.

A larger model may provide more sophisticated reasoning, but it operates within the same contractual system.

The model can change. The contracts remain independently governed.

The system remembers through its records, retrieves through US1:find, operates through its loops, decides through US1, communicates through *Chat and improves through learning.

**Everything is a Contract.**

**Universal SystemOne is the intelligence and decision harness.**

***Chat is the communication fabric.**

**The Loop Contract governs the cycle of work.**

**The learning system improves performance within the governing contracts.**
