//! The contract compiler (us1-spec §4): validated [`Contract`] → executable
//! [`CompiledContract`].
//!
//! # us1-spec §4 stage mapping
//!
//! 1. **parse** — already performed by the loader
//!    ([`crate::contract::loader`]); `compile` consumes the parsed,
//!    structurally-shaped `Contract` struct and never re-reads JSON.
//! 2. **entities / relationships** — every `Dependency` becomes a
//!    `LoadContract` instruction naming the related contract.
//! 3. **resolve definitions / references** — definition terms, condition
//!    references (envelope and per-clause), exception references, evidence
//!    references and clause authorities are resolved against the
//!    contract's own tables; anything unresolvable is
//!    [`CompileError::UnresolvedReference`].
//! 4. **obligations / permissions / prohibitions** — each clause becomes
//!    `RequireObligation` / `GrantPermission` / `EnforceProhibition`,
//!    carrying the index of the clause in its source collection.
//! 5. **conditions / dependencies** — envelope preconditions,
//!    postconditions and failure conditions resolve to indices into
//!    `Contract::conditions`.
//! 6. **type-check** — operands are typed by construction (lifecycle
//!    states and authority roles are enums, parsed by serde); free-string
//!    authorities must identify a declared party.
//! 7. **consistency** — every declared transition rule must be a legal
//!    lifecycle pair per the lifecycle module's edge table
//!    ([`crate::lifecycle::transition_rule`]) and must declare the
//!    authority that table prescribes, else
//!    [`CompileError::InvalidTransitionRule`].
//! 8. **ambiguity detection** — a term defined more than once is
//!    [`CompileError::AmbiguousDefinition`]; a duplicated identifier
//!    (condition, evidence, invariant, clause) is
//!    [`CompileError::DuplicateIdentifier`].
//! 9. **emit IR** — the deterministic program below. Registration in the
//!    compile-once registry and version handling belong to the registry
//!    layer (US1-P2B), not to the compiler.
//!
//! # Emission order (deterministic)
//!
//! `LoadContract` per dependency → `CheckPrecondition` per precondition →
//! `EvaluateInvariant` per invariant → `RequireObligation` /
//! `GrantPermission` / `EnforceProhibition` per clause →
//! `PerformTransition` per declared rule → `VerifyCondition` per
//! postcondition → `FailCondition` per failure condition →
//! `EmitEvidence` per evidence → final `EmitOutcome(Allow)` as the
//! program terminator. `verification` mirrors invariants +
//! postconditions in the same relative order.
//!
//! # Failure routes
//!
//! Every failure condition contributes a
//! [`FailTrigger::VerificationFailed`] route to failure handling; in this
//! IR revision every failure route resolves to the abort outcome, so all
//! failure-condition routes coincide with the canonical default route
//! ([`FailureRoute::default_route`]), which is therefore always present
//! exactly once. Every compiled contract has at least one route.
//!
//! # Never panics on references
//!
//! A raw index only enters the IR through [`resolve_condition`] or
//! [`checked`], which range-check it against the length of the source
//! array it targets. An out-of-range reference is a compile-time
//! [`CompileError::TypeMismatch`] / [`CompileError::UnresolvedReference`],
//! never a runtime panic.

use crate::contract::ir::{CompiledContract, FailureRoute, Instr};
use crate::contract::{Clause, Contract};
use crate::lifecycle::transition_rule;
use crate::outcomes::ExecutionOutcome;
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Why a contract could not be turned into executable IR (us1-spec §4:
/// a contract that fails compilation must never become executable).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CompileError {
    /// A reference does not resolve to anything defined in the contract.
    #[error("unresolved reference in {context}: '{reference}' does not resolve")]
    UnresolvedReference {
        /// Where the reference was found (stage and construct).
        context: String,
        /// The unresolvable identifier.
        reference: String,
    },

    /// A definition term is defined more than once (us1-spec §4
    /// ambiguity detection).
    #[error("ambiguous definition: term '{term}' is defined {occurrences} times")]
    AmbiguousDefinition {
        /// The ambiguous term.
        term: String,
        /// How many times it is defined.
        occurrences: usize,
    },

    /// A typed operand is out of range or of the wrong shape.
    #[error("type mismatch at '{field}': expected {expected}, got {got}")]
    TypeMismatch {
        /// The IR operand or field that failed the check.
        field: String,
        /// What the field requires.
        expected: String,
        /// What was supplied.
        got: String,
    },

    /// A declared transition rule is not a legal lifecycle pair, or
    /// declares a different authority than the lifecycle table prescribes.
    #[error("invalid transition rule {from} -> {to}: {reason}")]
    InvalidTransitionRule {
        /// Start state of the offending rule.
        from: String,
        /// End state of the offending rule.
        to: String,
        /// Why the rule is invalid.
        reason: String,
    },

    /// An identifier appears twice where identities must be unique.
    #[error("duplicate identifier '{id}'")]
    DuplicateIdentifier {
        /// The duplicated identifier.
        id: String,
    },

    /// The contract body compiles to zero instructions (it names no
    /// dependency, precondition, invariant, clause, transition,
    /// postcondition, failure condition or evidence): there is nothing to
    /// execute, so no executable IR is produced.
    #[error("contract '{0}' compiles to an empty program")]
    EmptyProgram(String),
}

/// Compile a validated contract into its executable IR. Deterministic: the
/// same contract always yields an equal [`CompiledContract`] (compare
/// [`CompiledContract::compiled_from_hash`]).
///
/// On any [`CompileError`] no IR is produced: a contract that fails
/// compilation cannot become executable (us1-spec §4).
pub fn compile(contract: &Contract) -> Result<CompiledContract, CompileError> {
    let contract_id = contract.contract_id.clone();

    // --- stage 8: ambiguity detection (definition terms) ----------------
    let mut term_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for definition in &contract.definitions {
        *term_counts.entry(definition.term.as_str()).or_insert(0) += 1;
    }
    // BTreeMap iteration keeps the error deterministic for multiple
    // ambiguous terms.
    for (term, occurrences) in &term_counts {
        if *occurrences > 1 {
            return Err(CompileError::AmbiguousDefinition {
                term: (*term).to_string(),
                occurrences: *occurrences,
            });
        }
    }

    // --- stage 8: duplicate identifiers ----------------------------------
    require_unique(
        "condition_id",
        contract.conditions.iter().map(|c| c.condition_id.as_str()),
    )?;
    require_unique(
        "evidence_id",
        contract.evidence.iter().map(|e| e.evidence_id.as_str()),
    )?;
    require_unique(
        "invariant_id",
        contract.invariants.iter().map(|i| i.invariant_id.as_str()),
    )?;
    require_unique("clause id", contract.clause_ids().into_iter())?;

    // --- stage 3: resolution tables ---------------------------------------
    let condition_index: BTreeMap<&str, usize> = contract
        .conditions
        .iter()
        .enumerate()
        .map(|(index, condition)| (condition.condition_id.as_str(), index))
        .collect();
    let exception_ids: BTreeSet<&str> = contract
        .exceptions
        .iter()
        .map(|e| e.exception_id.as_str())
        .collect();
    let evidence_ids: BTreeSet<&str> = contract
        .evidence
        .iter()
        .map(|e| e.evidence_id.as_str())
        .collect();
    let party_ids: BTreeSet<&str> = contract.parties.iter().map(|p| p.party_id.as_str()).collect();

    let mut resolved_refs: BTreeSet<String> = BTreeSet::new();
    for definition in &contract.definitions {
        resolved_refs.insert(definition.term.clone());
    }

    let mut entry: Vec<Instr> = Vec::new();

    // --- stage 2: entities / relationships --------------------------------
    for dependency in &contract.dependencies {
        entry.push(Instr::LoadContract {
            contract_id: dependency.target_contract_id.clone(),
        });
        resolved_refs.insert(dependency.target_contract_id.clone());
    }

    // --- stage 5: preconditions -------------------------------------------
    for precondition in &contract.preconditions {
        let condition_ref = resolve_condition(
            &condition_index,
            &precondition.condition,
            "precondition",
        )?;
        entry.push(Instr::CheckPrecondition { condition_ref });
        resolved_refs.insert(precondition.condition.clone());
    }

    // --- invariants ---------------------------------------------------------
    for (invariant_ref, invariant) in contract.invariants.iter().enumerate() {
        entry.push(Instr::EvaluateInvariant {
            invariant_ref: checked(contract.invariants.len(), invariant_ref, "invariant_ref")?,
        });
        resolved_refs.insert(invariant.invariant_id.clone());
    }

    // --- stage 4: obligations / permissions / prohibitions -----------------
    for (clause_ref, obligation) in contract.obligations.iter().enumerate() {
        let context = format!("obligation '{}'", obligation.obligation_id);
        resolve_clause_refs(
            &obligation.as_clause(),
            &context,
            &condition_index,
            &exception_ids,
            &evidence_ids,
            &party_ids,
            &mut resolved_refs,
        )?;
        entry.push(Instr::RequireObligation {
            clause_ref: checked(contract.obligations.len(), clause_ref, "clause_ref")?,
        });
        resolved_refs.insert(obligation.obligation_id.clone());
    }

    for (clause_ref, permission) in contract.permissions.iter().enumerate() {
        let context = format!("permission '{}'", permission.permission_id);
        // spec §1: every permission has an authority.
        if permission.authority.is_none() {
            return Err(CompileError::UnresolvedReference {
                context: format!(
                    "{context} authority (spec §1: every permission has an authority)"
                ),
                reference: "<absent>".to_string(),
            });
        }
        resolve_clause_refs(
            &permission.as_clause(),
            &context,
            &condition_index,
            &exception_ids,
            &evidence_ids,
            &party_ids,
            &mut resolved_refs,
        )?;
        entry.push(Instr::GrantPermission {
            clause_ref: checked(contract.permissions.len(), clause_ref, "clause_ref")?,
        });
        resolved_refs.insert(permission.permission_id.clone());
    }

    for (clause_ref, prohibition) in contract.prohibitions.iter().enumerate() {
        let context = format!("prohibition '{}'", prohibition.prohibition_id);
        resolve_clause_refs(
            &prohibition.as_clause(),
            &context,
            &condition_index,
            &exception_ids,
            &evidence_ids,
            &party_ids,
            &mut resolved_refs,
        )?;
        entry.push(Instr::EnforceProhibition {
            clause_ref: checked(contract.prohibitions.len(), clause_ref, "clause_ref")?,
        });
        resolved_refs.insert(prohibition.prohibition_id.clone());
    }

    // --- stage 7: consistency (transition rules against the lifecycle
    //     edge table) --------------------------------------------------------
    for transition in &contract.transitions {
        match transition_rule(transition.from, transition.to) {
            None => {
                return Err(CompileError::InvalidTransitionRule {
                    from: transition.from.as_str().to_string(),
                    to: transition.to.as_str().to_string(),
                    reason: "not a permitted lifecycle pair per the spec §3.2 transition table"
                        .to_string(),
                })
            }
            Some(rule) => {
                if rule.required_authority != transition.required_authority {
                    return Err(CompileError::InvalidTransitionRule {
                        from: transition.from.as_str().to_string(),
                        to: transition.to.as_str().to_string(),
                        reason: format!(
                            "the lifecycle table requires {} authority for this pair, the rule declares {}",
                            rule.required_authority.as_str(),
                            transition.required_authority.as_str()
                        ),
                    });
                }
            }
        }
        entry.push(Instr::PerformTransition {
            from: transition.from,
            to: transition.to,
            required_authority: transition.required_authority,
        });
    }

    // --- stage 5: postconditions (entry spine + verification mirror) -------
    let mut verification: Vec<Instr> = Vec::new();
    for (invariant_ref, _) in contract.invariants.iter().enumerate() {
        verification.push(Instr::EvaluateInvariant { invariant_ref });
    }
    for postcondition in &contract.postconditions {
        let condition_ref = resolve_condition(
            &condition_index,
            &postcondition.condition,
            "postcondition",
        )?;
        entry.push(Instr::VerifyCondition { condition_ref });
        verification.push(Instr::VerifyCondition { condition_ref });
        resolved_refs.insert(postcondition.condition.clone());
    }

    // --- stage 5: failure conditions ----------------------------------------
    for failure_condition in &contract.failure_conditions {
        let condition_ref = resolve_condition(
            &condition_index,
            &failure_condition.condition,
            "failure condition",
        )?;
        entry.push(Instr::FailCondition { condition_ref });
        resolved_refs.insert(failure_condition.condition.clone());
    }

    // --- evidence ------------------------------------------------------------
    for evidence in &contract.evidence {
        entry.push(Instr::EmitEvidence {
            evidence_ref: evidence.evidence_id.clone(),
        });
        resolved_refs.insert(evidence.evidence_id.clone());
    }

    // --- empty-program gate, then the program terminator --------------------
    if entry.is_empty() {
        return Err(CompileError::EmptyProgram(contract_id));
    }
    entry.push(Instr::EmitOutcome {
        outcome: ExecutionOutcome::Allow,
    });

    // --- failure routes -------------------------------------------------------
    let mut failure_routes: Vec<FailureRoute> = Vec::new();
    for _ in &contract.failure_conditions {
        failure_routes.push(FailureRoute::default_route());
    }
    let default_route = FailureRoute::default_route();
    if !failure_routes.contains(&default_route) {
        failure_routes.push(default_route);
    }

    // --- identity + source fingerprint -----------------------------------------
    // Canonical bytes: to_value normalises maps (the contract's inputs and
    // outputs are BTreeMaps, serialised in sorted key order) and struct
    // fields serialise in declaration order, so the bytes depend only on
    // the contract value. Serialisation of a Contract cannot fail
    // (string-keyed maps, no custom serialisers); the expects document
    // that invariant rather than invent an error variant for it.
    let value = serde_json::to_value(contract).expect("a Contract always serialises to JSON");
    let canonical = serde_json::to_vec(&value).expect("a serde_json Value always serialises");
    let compiled_from_hash = crate::ledger::sha256_hex(&canonical);

    Ok(CompiledContract {
        contract_id,
        version: contract.version.clone(),
        compiled_from_hash,
        entry,
        verification,
        failure_routes,
        resolved_refs,
    })
}

/// Range-check an index before it may enter the IR. The tables are built
/// from the same slices the indices target, so this cannot fail in the
/// compiler; it keeps the never-panic-on-references invariant explicit at
/// the exact boundary where a raw `usize` becomes an IR operand.
fn checked(len: usize, index: usize, field: &str) -> Result<usize, CompileError> {
    if index < len {
        Ok(index)
    } else {
        Err(CompileError::TypeMismatch {
            field: field.to_string(),
            expected: format!("an index into a collection of length {len}"),
            got: format!("{index}"),
        })
    }
}

/// Resolve a condition reference to its index in `Contract::conditions`.
fn resolve_condition(
    condition_index: &BTreeMap<&str, usize>,
    reference: &str,
    context: &str,
) -> Result<usize, CompileError> {
    let index = condition_index.get(reference).copied().ok_or_else(|| {
        CompileError::UnresolvedReference {
            context: context.to_string(),
            reference: reference.to_string(),
        }
    })?;
    checked(condition_index.len(), index, "condition_ref")
}

/// Resolve every reference a clause carries (conditions, exceptions,
/// evidence, authority). `context` names the clause in error messages.
fn resolve_clause_refs(
    clause: &Clause,
    context: &str,
    condition_index: &BTreeMap<&str, usize>,
    exception_ids: &BTreeSet<&str>,
    evidence_ids: &BTreeSet<&str>,
    party_ids: &BTreeSet<&str>,
    resolved_refs: &mut BTreeSet<String>,
) -> Result<(), CompileError> {
    for condition_ref in &clause.conditions {
        resolve_condition(condition_index, condition_ref, &format!("{context} condition"))?;
        resolved_refs.insert(condition_ref.clone());
    }
    for exception_ref in &clause.exceptions {
        if !exception_ids.contains(exception_ref.as_str()) {
            return Err(CompileError::UnresolvedReference {
                context: format!("{context} exception"),
                reference: exception_ref.clone(),
            });
        }
        resolved_refs.insert(exception_ref.clone());
    }
    for evidence_ref in &clause.evidence {
        if !evidence_ids.contains(evidence_ref.as_str()) {
            return Err(CompileError::UnresolvedReference {
                context: format!("{context} evidence"),
                reference: evidence_ref.clone(),
            });
        }
        resolved_refs.insert(evidence_ref.clone());
    }
    if let Some(authority) = &clause.authority {
        if !party_ids.contains(authority.as_str()) {
            return Err(CompileError::UnresolvedReference {
                context: format!("{context} authority"),
                reference: authority.clone(),
            });
        }
        resolved_refs.insert(authority.clone());
    }
    Ok(())
}

/// Reject duplicated identifiers within one id space.
fn require_unique<'a>(
    kind: &str,
    ids: impl Iterator<Item = &'a str>,
) -> Result<(), CompileError> {
    let _ = kind;
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(CompileError::DuplicateIdentifier {
                id: id.to_string(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader::{load_contract_file, load_contracts_dir};
    use crate::contract::{Condition, ConditionReference, Definition, StateTransition};
    use crate::lifecycle::{AuthorityRole, LifecycleState};
    use std::path::PathBuf;

    /// The repo's real instance directory (engine/.. /contracts/instances).
    fn instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances")
    }

    /// A small real instance: memory-loop-gate-accepted.
    fn memory_loop_gate() -> Contract {
        load_contract_file(&instances_dir().join("memory-loop-gate-accepted.json"))
            .expect("load memory-loop-gate-accepted.json")
    }

    /// Every real repo instance compiles to a non-empty program with a
    /// hash and at least one failure route, ending in EmitOutcome(Allow).
    #[test]
    fn all_repo_instances_compile() {
        let contracts = load_contracts_dir(&instances_dir()).expect("load instances dir");
        assert!(
            contracts.len() >= 8,
            "expected the 8 repo instances, got {}",
            contracts.len()
        );
        for contract in &contracts {
            let compiled = compile(contract).unwrap_or_else(|e| {
                panic!("instance '{}' must compile, got {e}", contract.contract_id)
            });
            assert_eq!(compiled.contract_id, contract.contract_id);
            assert_eq!(compiled.version, contract.version);
            assert!(!compiled.entry.is_empty());
            assert!(!compiled.compiled_from_hash.is_empty());
            assert!(
                !compiled.failure_routes.is_empty(),
                "every compiled contract must have at least one failure route"
            );
            assert_eq!(
                compiled.entry.last(),
                Some(&Instr::EmitOutcome {
                    outcome: ExecutionOutcome::Allow
                })
            );
        }
    }

    /// Compile once, execute many: compiling the same contract twice
    /// yields equal IR, including the hash.
    #[test]
    fn compilation_is_deterministic() {
        let contract = memory_loop_gate();
        let first = compile(&contract).expect("first compile");
        let second = compile(&contract).expect("second compile");
        assert_eq!(first, second);

        // The deterministic spine: the dependency first, terminator last.
        assert_eq!(
            first.entry.first(),
            Some(&Instr::LoadContract {
                contract_id: "engine-operations-v1".to_string()
            })
        );
        // This instance has no invariants or postconditions, so the
        // verification mirror is empty.
        assert!(first.verification.is_empty());
    }

    /// A dangling postcondition reference fails compilation with
    /// UnresolvedReference — and no IR is emitted (compile returned Err,
    /// so no CompiledContract exists to execute).
    #[test]
    fn dangling_postcondition_is_unresolved_and_emits_no_ir() {
        let mut contract = memory_loop_gate();
        contract.postconditions.push(ConditionReference {
            condition: "no-such-condition".to_string(),
            description: None,
        });
        let err = compile(&contract).expect_err("a dangling postcondition must not compile");
        assert!(matches!(
            &err,
            CompileError::UnresolvedReference { reference, .. }
                if reference == "no-such-condition"
        ));
    }

    /// A term defined twice is ambiguous (us1-spec §4 ambiguity detection).
    #[test]
    fn duplicate_definition_term_is_ambiguous() {
        let mut contract = memory_loop_gate();
        contract.definitions.push(Definition {
            term: "decision_status".to_string(),
            meaning: "a conflicting meaning".to_string(),
            defined_by: None,
        });
        let err = compile(&contract).expect_err("duplicate term must not compile");
        assert!(matches!(
            &err,
            CompileError::AmbiguousDefinition { term, occurrences: 2 }
                if term == "decision_status"
        ));
    }

    /// A transition rule naming an illegal lifecycle pair (here
    /// DRAFT -> ACTIVE, skipping REVIEW/APPROVED) is rejected.
    #[test]
    fn illegal_transition_pair_is_rejected() {
        let mut contract = memory_loop_gate();
        contract.transitions.push(StateTransition {
            from: LifecycleState::Draft,
            to: LifecycleState::Active,
            required_authority: AuthorityRole::Owner,
        });
        let err = compile(&contract).expect_err("DRAFT -> ACTIVE must be illegal");
        assert!(matches!(
            &err,
            CompileError::InvalidTransitionRule { from, to, .. }
                if from == "DRAFT" && to == "ACTIVE"
        ));
    }

    /// A version bump changes compiled_from_hash — the registry's
    /// recompile trigger (US1-P2B).
    #[test]
    fn version_change_changes_the_compiled_from_hash() {
        let contract = memory_loop_gate();
        let mut bumped = contract.clone();
        bumped.version = "1.0.1".to_string();
        let v1 = compile(&contract).expect("compile v1");
        let v2 = compile(&bumped).expect("compile v2");
        assert_ne!(v1.compiled_from_hash, v2.compiled_from_hash);
    }

    /// Every compiled contract carries at least one failure route, and the
    /// default route (VerificationFailed -> Abort) is always present —
    /// with and without declared failure conditions.
    #[test]
    fn failure_routes_always_include_the_default_route() {
        let plain = compile(&memory_loop_gate()).expect("compile plain");
        assert!(plain.failure_routes.contains(&FailureRoute::default_route()));

        let mut contract = memory_loop_gate();
        contract.conditions.push(Condition {
            condition_id: "cond-gate-passed".to_string(),
            expression: "the loop contract gate has passed".to_string(),
            applies_to: None,
        });
        contract.failure_conditions.push(ConditionReference {
            condition: "cond-gate-passed".to_string(),
            description: None,
        });
        let compiled = compile(&contract).expect("compile with failure condition");
        assert_eq!(
            compiled
                .entry
                .iter()
                .filter(|instr| matches!(instr, Instr::FailCondition { .. }))
                .count(),
            1,
            "each failure condition becomes one FailCondition instr"
        );
        assert!(compiled.failure_routes.contains(&FailureRoute::default_route()));
    }
}
