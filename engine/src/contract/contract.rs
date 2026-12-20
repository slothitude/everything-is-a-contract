//! The general contract model (spec.md §3), extended with the universal
//! contract envelope (us1-spec §3).
//!
//! One Rust type per field group, mirroring `contracts/schema/*.schema.json`.
//! `Contract::validate` enforces the same structural rules the JSON Schema
//! states, plus the cross-references a schema cannot express (owner is a
//! party, clause conditions resolve, permission has an authority, envelope
//! condition references resolve, transition rules name lifecycle states, ...).

use crate::error::{EicError, EicResult};
use crate::lifecycle::{AuthorityRole, Lifecycle, LifecycleState};
use crate::relationship::RelationshipType;
use crate::vocabulary::Vocabulary;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A participant (§3 `parties`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    pub party_id: String,
    pub role: String,
    pub name: Option<String>,
}

/// A term and its meaning (§3 `definitions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub term: String,
    pub meaning: String,
    pub defined_by: Option<String>,
}

/// The shared interpretation shape of obligations, permissions and
/// prohibitions: an English statement interpreted into subject, action,
/// conditions, exceptions, authority, evidence and consequence
/// (spec §2.2 steps 2–5). Used for shared validation; the three clause
/// structs carry these fields explicitly (no serde flatten).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    pub function: Vocabulary,
    pub statement: String,
    pub subject: String,
    pub action: String,
    pub object: Option<String>,
    /// `condition_id`s defined in `Contract::conditions`.
    pub conditions: Vec<String>,
    /// `exception_id`s defined in `Contract::exceptions`.
    pub exceptions: Vec<String>,
    /// Granting authority; must identify a party.
    pub authority: Option<String>,
    /// `evidence_id`s defined in `Contract::evidence`.
    pub evidence: Vec<String>,
    pub consequence: Option<String>,
}

macro_rules! clause_struct {
    ($(#[$doc:meta])* $name:ident, $id_field:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            #[doc = "Unique clause id within the contract."]
            pub $id_field: String,
            /// Contractual function; must match the collection this clause lives in.
            pub function: Vocabulary,
            /// The English statement (spec §2: English is the contractual interface).
            pub statement: String,
            /// Who the clause binds or entitles.
            pub subject: String,
            /// The governed action.
            pub action: String,
            /// The thing acted upon, if any.
            pub object: Option<String>,
            /// `condition_id`s defined in `Contract::conditions`.
            pub conditions: Vec<String>,
            /// `exception_id`s defined in `Contract::exceptions`.
            pub exceptions: Vec<String>,
            /// Granting authority; must identify a party.
            pub authority: Option<String>,
            /// `evidence_id`s defined in `Contract::evidence`.
            pub evidence: Vec<String>,
            /// Consequence of breach or exercise, if stated.
            pub consequence: Option<String>,
        }

        impl $name {
            /// The shared [`Clause`] view used for validation.
            pub fn as_clause(&self) -> Clause {
                Clause {
                    function: self.function,
                    statement: self.statement.clone(),
                    subject: self.subject.clone(),
                    action: self.action.clone(),
                    object: self.object.clone(),
                    conditions: self.conditions.clone(),
                    exceptions: self.exceptions.clone(),
                    authority: self.authority.clone(),
                    evidence: self.evidence.clone(),
                    consequence: self.consequence.clone(),
                }
            }
        }
    };
}

clause_struct!(
    /// Required behaviour (§3 `obligations`). The contractual function is
    /// REQUIRE (spec §2.1: "Establishes an obligation").
    Obligation,
    obligation_id
);
clause_struct!(
    /// Allowed behaviour (§3 `permissions`). The contractual function is
    /// PERMIT, and spec §1 requires every permission to have an authority.
    Permission,
    permission_id
);
clause_struct!(
    /// Forbidden behaviour (§3 `prohibitions`). The contractual function is
    /// PROHIBIT (spec §2.1: "Establishes a forbidden action").
    Prohibition,
    prohibition_id
);

/// Applicability (§3 `conditions`; contractual function CONDITION).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub condition_id: String,
    pub expression: String,
    pub applies_to: Option<String>,
}

/// Exclusions (§3 `exceptions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    pub exception_id: String,
    pub description: String,
    /// Obligation/permission/prohibition id suspended by this exception.
    pub waives: Option<String>,
    pub authority: Option<String>,
}

/// A related contract, linked by a typed relationship (§3 `dependencies`,
/// relationship types from §3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub target_contract_id: String,
    pub relationship: RelationshipType,
    pub note: Option<String>,
}

/// Supporting information (§3 `evidence`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub evidence_id: String,
    pub description: String,
    pub source: Option<String>,
    pub recorded_at: Option<String>,
}

/// Revocation conditions (§3 `revocation`; contractual function REVOKE).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revocation {
    pub revocable: bool,
    pub conditions: Vec<String>,
    pub revoked_at: Option<String>,
    pub revoked_by: Option<String>,
    pub reason: Option<String>,
}

/// One validation requirement (§3 `validation`; contractual function VERIFY).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationRequirement {
    pub validator: String,
    pub description: String,
    pub evidence_refs: Vec<String>,
}

/// Validation requirements (§3 `validation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Validation {
    pub requirements: Vec<ValidationRequirement>,
}

/// A typed input or output declaration (us1-spec §3 universal envelope
/// `inputs` / `outputs`). The envelope maps free-form names to these
/// declarations: every declared value names its data type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IoDeclaration {
    /// Declared data type of the value, e.g. `identifier`, `string`, `number`.
    #[serde(rename = "type")]
    pub io_type: String,
    /// What the value means, if stated.
    pub description: Option<String>,
}

/// A condition-style envelope entry (us1-spec §3 `preconditions`,
/// `postconditions` and `failure_conditions`). The referenced condition must
/// be defined in `Contract::conditions` and resolves exactly like the
/// condition references on obligations, permissions and prohibitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionReference {
    /// `condition_id` defined in `Contract::conditions`.
    pub condition: String,
    /// What this entry governs at its stage of execution, if stated.
    pub description: Option<String>,
}

/// An invariant entry (us1-spec §3 `invariants`): a condition that must hold
/// at every point the contract governs. Invariants are non-empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invariant {
    /// Stable invariant id within the contract.
    pub invariant_id: String,
    /// English statement of what must always hold; must be non-empty.
    pub expression: String,
}

/// A transition rule of the contract's own state machine (us1-spec §3
/// `transitions`; §6: operational contracts may define their own state
/// machines). Both states must come from the lifecycle state set, and every
/// transition names the authority that may perform it (spec §3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateTransition {
    /// State the transition starts from.
    pub from: LifecycleState,
    /// State the transition moves to.
    pub to: LifecycleState,
    /// Authority required to perform the transition.
    pub required_authority: AuthorityRole,
}

/// The general contract model: every field of the spec §3 table, extended
/// with the us1-spec §3 universal envelope fields. The envelope is common,
/// but not every contract contains every envelope field (us1-spec §3), so
/// the envelope fields are optional and default to empty; the spec §3
/// required fields stay required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    /// Stable identity.
    pub contract_id: String,
    /// Contract classification.
    pub contract_type: String,
    /// Human-readable name.
    pub title: String,
    /// Revision.
    pub version: String,
    /// Responsible authority; must identify one of the parties.
    pub owner: String,
    /// Participants.
    pub parties: Vec<Party>,
    /// What is covered.
    pub subject: String,
    /// Terms and meanings.
    pub definitions: Vec<Definition>,
    /// Typed input declarations (us1-spec §3 universal envelope).
    #[serde(default)]
    pub inputs: BTreeMap<String, IoDeclaration>,
    /// Typed output declarations (us1-spec §3 universal envelope).
    #[serde(default)]
    pub outputs: BTreeMap<String, IoDeclaration>,
    /// Conditions that must hold before the governed operation runs
    /// (us1-spec §3 universal envelope).
    #[serde(default)]
    pub preconditions: Vec<ConditionReference>,
    /// Required behaviour.
    pub obligations: Vec<Obligation>,
    /// Allowed behaviour.
    pub permissions: Vec<Permission>,
    /// Forbidden behaviour.
    pub prohibitions: Vec<Prohibition>,
    /// Conditions that must hold at every point the contract governs
    /// (us1-spec §3 universal envelope).
    #[serde(default)]
    pub invariants: Vec<Invariant>,
    /// Applicability.
    pub conditions: Vec<Condition>,
    /// Exclusions.
    pub exceptions: Vec<Exception>,
    /// Transition rules of the contract's own state machine (us1-spec §3
    /// universal envelope; §6).
    #[serde(default)]
    pub transitions: Vec<StateTransition>,
    /// Related contracts (typed relationships).
    pub dependencies: Vec<Dependency>,
    /// Supporting information.
    pub evidence: Vec<Evidence>,
    /// Conditions checked after the governed operation runs
    /// (us1-spec §3 universal envelope).
    #[serde(default)]
    pub postconditions: Vec<ConditionReference>,
    /// Conditions whose failure routes execution to failure handling
    /// (us1-spec §3 universal envelope).
    #[serde(default)]
    pub failure_conditions: Vec<ConditionReference>,
    /// Current status and transition history.
    pub lifecycle: Lifecycle,
    /// Start of validity (RFC 3339).
    pub effective_at: String,
    /// Optional expiry (RFC 3339).
    pub expires_at: Option<String>,
    /// Revocation conditions.
    pub revocation: Revocation,
    /// Validation requirements.
    pub validation: Validation,
}

/// An identifier: non-empty, starts alphanumeric, then alphanumerics or
/// `. _ : -`. Mirrors `common.schema.json#/$defs/identifier`.
pub fn is_valid_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
}

/// Minimal RFC 3339 shape check: leading `YYYY-MM-DD`.
fn is_date_prefixed(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn non_empty(s: &str) -> bool {
    !s.trim().is_empty()
}

fn all_unique(ids: &[&str]) -> bool {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.len() == ids.len()
}

impl Contract {
    /// All clause ids across obligations, permissions and prohibitions.
    pub fn clause_ids(&self) -> Vec<&str> {
        self.obligations
            .iter()
            .map(|o| o.obligation_id.as_str())
            .chain(self.permissions.iter().map(|p| p.permission_id.as_str()))
            .chain(self.prohibitions.iter().map(|p| p.prohibition_id.as_str()))
            .collect()
    }

    /// Structural validation of the whole contract. Deterministic: the same
    /// input always produces the same result (spec §15 Phase 5 gate).
    pub fn validate(&self) -> EicResult<()> {
        let id = self.contract_id.clone();
        let invalid = |reason: String| EicError::InvalidContract {
            contract_id: id.clone(),
            reason,
        };
        let dangling = |kind: &'static str, reference: String| EicError::DanglingReference {
            contract_id: id.clone(),
            kind,
            reference,
        };

        // --- identity fields -------------------------------------------
        if !is_valid_identifier(&self.contract_id) {
            return Err(invalid(format!(
                "contract_id must be a valid identifier, got '{}'",
                self.contract_id
            )));
        }
        for (field, value) in [
            ("contract_type", &self.contract_type),
            ("title", &self.title),
            ("version", &self.version),
            ("owner", &self.owner),
            ("subject", &self.subject),
        ] {
            if !non_empty(value) {
                return Err(invalid(format!("{field} must be non-empty")));
            }
        }

        // --- parties ----------------------------------------------------
        if self.parties.is_empty() {
            return Err(invalid("a contract must have at least one party".to_string()));
        }
        let party_ids: Vec<&str> = self.parties.iter().map(|p| p.party_id.as_str()).collect();
        for party in &self.parties {
            if !is_valid_identifier(&party.party_id) {
                return Err(invalid(format!(
                    "party_id must be a valid identifier, got '{}'",
                    party.party_id
                )));
            }
            if !non_empty(&party.role) {
                return Err(invalid(format!("party '{}' must have a role", party.party_id)));
            }
        }
        if !all_unique(&party_ids) {
            return Err(invalid("party_ids must be unique".to_string()));
        }
        // The owner is the responsible authority: it must be one of the parties.
        if !party_ids.contains(&self.owner.as_str()) {
            return Err(dangling("owner", self.owner.clone()));
        }

        // --- definitions ------------------------------------------------
        for definition in &self.definitions {
            if !non_empty(&definition.term) || !non_empty(&definition.meaning) {
                return Err(invalid(
                    "definitions must have non-empty term and meaning".to_string(),
                ));
            }
        }
        {
            let terms: Vec<&str> = self.definitions.iter().map(|d| d.term.as_str()).collect();
            if !all_unique(&terms) {
                return Err(invalid("definition terms must be unique".to_string()));
            }
        }

        // --- conditions, exceptions, evidence (referenced by clauses) ---
        let condition_ids: Vec<&str> = self.conditions.iter().map(|c| c.condition_id.as_str()).collect();
        for condition in &self.conditions {
            if !is_valid_identifier(&condition.condition_id) {
                return Err(invalid(format!(
                    "condition_id must be a valid identifier, got '{}'",
                    condition.condition_id
                )));
            }
            if !non_empty(&condition.expression) {
                return Err(invalid(format!(
                    "condition '{}' must have a non-empty expression",
                    condition.condition_id
                )));
            }
        }
        if !all_unique(&condition_ids) {
            return Err(invalid("condition_ids must be unique".to_string()));
        }

        let exception_ids: Vec<&str> = self.exceptions.iter().map(|e| e.exception_id.as_str()).collect();
        for exception in &self.exceptions {
            if !is_valid_identifier(&exception.exception_id) {
                return Err(invalid(format!(
                    "exception_id must be a valid identifier, got '{}'",
                    exception.exception_id
                )));
            }
            if !non_empty(&exception.description) {
                return Err(invalid(format!(
                    "exception '{}' must have a non-empty description",
                    exception.exception_id
                )));
            }
            if let Some(authority) = &exception.authority {
                if !party_ids.contains(&authority.as_str()) {
                    return Err(dangling("authority", authority.clone()));
                }
            }
        }
        if !all_unique(&exception_ids) {
            return Err(invalid("exception_ids must be unique".to_string()));
        }

        let evidence_ids: Vec<&str> = self.evidence.iter().map(|e| e.evidence_id.as_str()).collect();
        for evidence in &self.evidence {
            if !is_valid_identifier(&evidence.evidence_id) {
                return Err(invalid(format!(
                    "evidence_id must be a valid identifier, got '{}'",
                    evidence.evidence_id
                )));
            }
            if !non_empty(&evidence.description) {
                return Err(invalid(format!(
                    "evidence '{}' must have a non-empty description",
                    evidence.evidence_id
                )));
            }
        }
        if !all_unique(&evidence_ids) {
            return Err(invalid("evidence_ids must be unique".to_string()));
        }

        // --- clauses ----------------------------------------------------
        let clause_ids = self.clause_ids();
        if !all_unique(&clause_ids) {
            return Err(invalid(
                "clause ids must be unique across obligations, permissions and prohibitions"
                    .to_string(),
            ));
        }

        let check_clause = |clause_id: &str, clause: &Clause| -> EicResult<()> {
            if !non_empty(&clause.statement) || !non_empty(&clause.subject) || !non_empty(&clause.action)
            {
                return Err(invalid(format!(
                    "clause '{clause_id}' must have non-empty statement, subject and action"
                )));
            }
            for condition_ref in &clause.conditions {
                if !condition_ids.contains(&condition_ref.as_str()) {
                    return Err(dangling("condition", condition_ref.clone()));
                }
            }
            for exception_ref in &clause.exceptions {
                if !exception_ids.contains(&exception_ref.as_str()) {
                    return Err(dangling("exception", exception_ref.clone()));
                }
            }
            for evidence_ref in &clause.evidence {
                if !evidence_ids.contains(&evidence_ref.as_str()) {
                    return Err(dangling("evidence", evidence_ref.clone()));
                }
            }
            if let Some(authority) = &clause.authority {
                if !party_ids.contains(&authority.as_str()) {
                    return Err(dangling("authority", authority.clone()));
                }
            }
            Ok(())
        };

        for obligation in &self.obligations {
            if obligation.function != Vocabulary::Require {
                return Err(invalid(format!(
                    "obligation '{}' must use function REQUIRE, got {}",
                    obligation.obligation_id,
                    obligation.function.as_str()
                )));
            }
            check_clause(&obligation.obligation_id, &obligation.as_clause())?;
        }
        for permission in &self.permissions {
            if permission.function != Vocabulary::Permit {
                return Err(invalid(format!(
                    "permission '{}' must use function PERMIT, got {}",
                    permission.permission_id,
                    permission.function.as_str()
                )));
            }
            // spec §1: every permission has an authority.
            let Some(authority) = &permission.authority else {
                return Err(invalid(format!(
                    "permission '{}' must name its granting authority (spec §1: every permission has an authority)",
                    permission.permission_id
                )));
            };
            if !party_ids.contains(&authority.as_str()) {
                return Err(dangling("authority", authority.clone()));
            }
            check_clause(&permission.permission_id, &permission.as_clause())?;
        }
        for prohibition in &self.prohibitions {
            if prohibition.function != Vocabulary::Prohibit {
                return Err(invalid(format!(
                    "prohibition '{}' must use function PROHIBIT, got {}",
                    prohibition.prohibition_id,
                    prohibition.function.as_str()
                )));
            }
            check_clause(&prohibition.prohibition_id, &prohibition.as_clause())?;
        }

        // Exceptions must waive clauses that exist.
        for exception in &self.exceptions {
            if let Some(waives) = &exception.waives {
                if !clause_ids.contains(&waives.as_str()) {
                    return Err(dangling("clause", waives.clone()));
                }
            }
        }

        // --- dependencies -----------------------------------------------
        for dependency in &self.dependencies {
            if !is_valid_identifier(&dependency.target_contract_id) {
                return Err(invalid(format!(
                    "dependency target_contract_id must be a valid identifier, got '{}'",
                    dependency.target_contract_id
                )));
            }
            if dependency.target_contract_id == self.contract_id {
                return Err(invalid("a contract cannot depend on itself".to_string()));
            }
        }

        // --- lifecycle ----------------------------------------------------
        self.lifecycle.validate().map_err(|e| match e {
            // Attach the contract id to lifecycle errors.
            EicError::InvalidContract { reason, .. } => invalid(reason),
            other => other,
        })?;

        // --- validity window ---------------------------------------------
        if !is_date_prefixed(&self.effective_at) {
            return Err(invalid(format!(
                "effective_at must be an RFC 3339 date-time, got '{}'",
                self.effective_at
            )));
        }
        if let Some(expires_at) = &self.expires_at {
            if !is_date_prefixed(expires_at) {
                return Err(invalid(format!(
                    "expires_at must be an RFC 3339 date-time, got '{expires_at}'"
                )));
            }
            // RFC 3339 UTC strings sort chronologically; both timestamps in
            // EIC fixtures are written in Z form.
            if expires_at.as_str() < self.effective_at.as_str() {
                return Err(invalid("expires_at must not precede effective_at".to_string()));
            }
        }

        // --- revocation ----------------------------------------------------
        if !self.revocation.revocable && self.revocation.revoked_at.is_some() {
            return Err(invalid(
                "a non-revocable contract cannot have revoked_at set".to_string(),
            ));
        }
        for condition in &self.revocation.conditions {
            if !non_empty(condition) {
                return Err(invalid("revocation conditions must be non-empty".to_string()));
            }
        }
        let revoked = self.lifecycle.current_state == crate::lifecycle::LifecycleState::Revoked;
        let archived = self.lifecycle.current_state == crate::lifecycle::LifecycleState::Archived;
        if revoked && (self.revocation.revoked_at.is_none() || self.revocation.revoked_by.is_none()) {
            return Err(invalid(
                "a REVOKED contract must record revoked_at and revoked_by".to_string(),
            ));
        }
        if !revoked && !archived && self.revocation.revoked_at.is_some() {
            return Err(invalid(
                "revoked_at may only be set when the contract is REVOKED or ARCHIVED".to_string(),
            ));
        }

        // --- validation ------------------------------------------------------
        for requirement in &self.validation.requirements {
            if !non_empty(&requirement.validator) || !non_empty(&requirement.description) {
                return Err(invalid(
                    "validation requirements must have non-empty validator and description"
                        .to_string(),
                ));
            }
            for evidence_ref in &requirement.evidence_refs {
                if !evidence_ids.contains(&evidence_ref.as_str()) {
                    return Err(dangling("evidence", evidence_ref.clone()));
                }
            }
        }

        // --- universal envelope (us1-spec §3) ------------------------------
        // The envelope is common, but not every contract contains every
        // envelope field (us1-spec §3); the fields that are present must
        // still be well-formed.
        let check_io_declarations = |declarations: &BTreeMap<String, IoDeclaration>,
                                     kind: &str|
         -> EicResult<()> {
            for (name, declaration) in declarations {
                if name.trim().is_empty() {
                    return Err(invalid(format!("{kind} names must be non-empty")));
                }
                if !non_empty(&declaration.io_type) {
                    return Err(invalid(format!(
                        "{kind} '{name}' must declare a non-empty type"
                    )));
                }
                if let Some(description) = &declaration.description {
                    if !non_empty(description) {
                        return Err(invalid(format!(
                            "{kind} '{name}' description must be non-empty when present"
                        )));
                    }
                }
            }
            Ok(())
        };
        check_io_declarations(&self.inputs, "input")?;
        check_io_declarations(&self.outputs, "output")?;

        // Pre-, post- and failure conditions are condition-style entries:
        // their references resolve exactly like existing condition refs.
        let check_envelope_conditions = |entries: &[ConditionReference],
                                         stage: &str|
         -> EicResult<()> {
            for entry in entries {
                if !condition_ids.contains(&entry.condition.as_str()) {
                    return Err(dangling("condition", entry.condition.clone()));
                }
                if let Some(description) = &entry.description {
                    if !non_empty(description) {
                        return Err(invalid(format!(
                            "{stage} entry for condition '{}' must have a non-empty description when present",
                            entry.condition
                        )));
                    }
                }
            }
            Ok(())
        };
        check_envelope_conditions(&self.preconditions, "precondition")?;
        check_envelope_conditions(&self.postconditions, "postcondition")?;
        check_envelope_conditions(&self.failure_conditions, "failure condition")?;

        // Invariants are non-empty.
        let invariant_ids: Vec<&str> = self
            .invariants
            .iter()
            .map(|i| i.invariant_id.as_str())
            .collect();
        for invariant in &self.invariants {
            if !is_valid_identifier(&invariant.invariant_id) {
                return Err(invalid(format!(
                    "invariant_id must be a valid identifier, got '{}'",
                    invariant.invariant_id
                )));
            }
            if !non_empty(&invariant.expression) {
                return Err(invalid("invariants must be non-empty".to_string()));
            }
        }
        if !all_unique(&invariant_ids) {
            return Err(invalid("invariant_ids must be unique".to_string()));
        }

        // Transition rules must name states from the lifecycle state set
        // (us1-spec §3, §6). Serde already rejects unknown state names on
        // parsed contracts; this check states the rule for contracts built
        // programmatically.
        for transition in &self.transitions {
            let in_state_set = |state: LifecycleState| LifecycleState::ALL.contains(&state);
            if !in_state_set(transition.from) || !in_state_set(transition.to) {
                return Err(invalid(format!(
                    "transition rule must name states from the lifecycle state set, got {} -> {}",
                    transition.from.as_str(),
                    transition.to.as_str()
                )));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{AuthorityRole, LifecycleState, TransitionRecord};

    /// A minimal valid contract used as the base for validation tests.
    fn sample_contract() -> Contract {
        Contract {
            contract_id: "engine-ops-v1".to_string(),
            contract_type: "operating".to_string(),
            title: "Engine Operations".to_string(),
            version: "1.0.0".to_string(),
            owner: "system-owner".to_string(),
            parties: vec![Party {
                party_id: "system-owner".to_string(),
                role: "responsible authority".to_string(),
                name: None,
            }],
            subject: "Engine operation and safety".to_string(),
            definitions: Vec::new(),
            obligations: Vec::new(),
            permissions: Vec::new(),
            prohibitions: Vec::new(),
            conditions: Vec::new(),
            exceptions: Vec::new(),
            dependencies: Vec::new(),
            evidence: Vec::new(),
            lifecycle: Lifecycle::new_draft(),
            effective_at: "2026-12-20T00:00:00Z".to_string(),
            expires_at: Some("2027-12-20T00:00:00Z".to_string()),
            revocation: Revocation {
                revocable: true,
                conditions: Vec::new(),
                revoked_at: None,
                revoked_by: None,
                reason: None,
            },
            validation: Validation {
                requirements: Vec::new(),
            },
            inputs: BTreeMap::new(),
            outputs: BTreeMap::new(),
            preconditions: Vec::new(),
            invariants: Vec::new(),
            transitions: Vec::new(),
            postconditions: Vec::new(),
            failure_conditions: Vec::new(),
        }
    }

    #[test]
    fn sample_contract_is_valid() {
        assert!(sample_contract().validate().is_ok());
    }

    #[test]
    fn contract_has_all_twenty_section3_fields() {
        // Structural guard: every field of the spec §3 table exists.
        let contract = sample_contract();
        let _ = (
            contract.contract_id.as_str(),
            contract.contract_type.as_str(),
            contract.title.as_str(),
            contract.version.as_str(),
            contract.owner.as_str(),
            contract.parties.as_slice(),
            contract.subject.as_str(),
            contract.definitions.as_slice(),
            contract.obligations.as_slice(),
            contract.permissions.as_slice(),
            contract.prohibitions.as_slice(),
            contract.conditions.as_slice(),
            contract.exceptions.as_slice(),
            contract.dependencies.as_slice(),
            contract.evidence.as_slice(),
            &contract.lifecycle,
            contract.effective_at.as_str(),
            contract.expires_at,
            &contract.revocation,
            &contract.validation,
        );
    }

    #[test]
    fn owner_must_be_one_of_the_parties() {
        let mut contract = sample_contract();
        contract.owner = "ghost-authority".to_string();
        let err = contract.validate().expect_err("owner must be a party");
        assert!(matches!(err, EicError::DanglingReference { kind: "owner", .. }));
    }

    #[test]
    fn contract_id_must_be_a_valid_identifier() {
        let mut contract = sample_contract();
        contract.contract_id = "bad id with spaces".to_string();
        assert!(contract.validate().is_err());

        let mut contract = sample_contract();
        contract.contract_id = String::new();
        assert!(contract.validate().is_err());
    }

    #[test]
    fn permission_without_authority_is_rejected() {
        // spec §1: every permission has an authority.
        let mut contract = sample_contract();
        contract.permissions.push(Permission {
            permission_id: "perm-1".to_string(),
            function: Vocabulary::Permit,
            statement: "The operator may stop the engine.".to_string(),
            subject: "operator".to_string(),
            action: "stop_engine".to_string(),
            object: Some("engine".to_string()),
            conditions: Vec::new(),
            exceptions: Vec::new(),
            authority: None,
            evidence: Vec::new(),
            consequence: None,
        });
        let err = contract.validate().expect_err("permission needs authority");
        assert!(err.to_string().contains("every permission has an authority"));
    }

    #[test]
    fn clause_function_must_match_the_field() {
        let mut contract = sample_contract();
        // A REQUIRE smuggled into permissions must be rejected.
        contract.permissions.push(Permission {
            permission_id: "perm-1".to_string(),
            function: Vocabulary::Require,
            statement: "The engine must remain running.".to_string(),
            subject: "operator".to_string(),
            action: "keep_running".to_string(),
            object: None,
            conditions: Vec::new(),
            exceptions: Vec::new(),
            authority: Some("system-owner".to_string()),
            evidence: Vec::new(),
            consequence: None,
        });
        let err = contract.validate().expect_err("PERMIT field with REQUIRE");
        assert!(err.to_string().contains("must use function PERMIT"));
    }

    #[test]
    fn dangling_condition_reference_is_rejected() {
        let mut contract = sample_contract();
        contract.obligations.push(Obligation {
            obligation_id: "obl-1".to_string(),
            function: Vocabulary::Require,
            statement: "Record temperature hourly.".to_string(),
            subject: "operator".to_string(),
            action: "record_temperature".to_string(),
            object: None,
            conditions: vec!["no-such-condition".to_string()],
            exceptions: Vec::new(),
            authority: None,
            evidence: Vec::new(),
            consequence: None,
        });
        let err = contract.validate().expect_err("dangling condition");
        assert!(matches!(err, EicError::DanglingReference { kind: "condition", .. }));
    }

    #[test]
    fn exception_waiving_unknown_clause_is_rejected() {
        let mut contract = sample_contract();
        contract.exceptions.push(Exception {
            exception_id: "exc-1".to_string(),
            description: "Not applicable during shutdown.".to_string(),
            waives: Some("no-such-clause".to_string()),
            authority: None,
        });
        let err = contract.validate().expect_err("dangling waives");
        assert!(matches!(err, EicError::DanglingReference { kind: "clause", .. }));
    }

    #[test]
    fn expires_at_must_not_precede_effective_at() {
        let mut contract = sample_contract();
        contract.effective_at = "2026-12-20T00:00:00Z".to_string();
        contract.expires_at = Some("2025-01-01T00:00:00Z".to_string());
        let err = contract.validate().expect_err("expiry before start");
        assert!(err.to_string().contains("expires_at"));
    }

    #[test]
    fn revoked_state_requires_revocation_record() {
        // A legally revoked contract without revocation metadata is invalid.
        let mut contract = sample_contract();
        contract.lifecycle = Lifecycle {
            current_state: LifecycleState::Revoked,
            history: vec![
                TransitionRecord {
                    from: LifecycleState::Draft,
                    to: LifecycleState::Review,
                    authority: AuthorityRole::Owner,
                    actor: "owner".to_string(),
                    recorded_at: None,
                },
                TransitionRecord {
                    from: LifecycleState::Review,
                    to: LifecycleState::Approved,
                    authority: AuthorityRole::Approver,
                    actor: "approver".to_string(),
                    recorded_at: None,
                },
                TransitionRecord {
                    from: LifecycleState::Approved,
                    to: LifecycleState::Active,
                    authority: AuthorityRole::Owner,
                    actor: "owner".to_string(),
                    recorded_at: None,
                },
                TransitionRecord {
                    from: LifecycleState::Active,
                    to: LifecycleState::Revoked,
                    authority: AuthorityRole::Owner,
                    actor: "owner".to_string(),
                    recorded_at: None,
                },
            ],
        };
        let err = contract.validate().expect_err("REVOKED without revoked_at");
        assert!(err.to_string().contains("revoked_at"));

        // With the metadata present, the same contract is valid.
        contract.revocation.revoked_at = Some("2026-12-20T12:00:00Z".to_string());
        contract.revocation.revoked_by = Some("system-owner".to_string());
        contract.revocation.reason = Some("safety breach".to_string());
        assert!(contract.validate().is_ok());
    }

    #[test]
    fn self_dependency_is_rejected() {
        let mut contract = sample_contract();
        contract.dependencies.push(Dependency {
            target_contract_id: "engine-ops-v1".to_string(),
            relationship: RelationshipType::DependsOn,
            note: None,
        });
        let err = contract.validate().expect_err("self dependency");
        assert!(err.to_string().contains("cannot depend on itself"));
    }

    #[test]
    fn is_valid_identifier_rules() {
        assert!(is_valid_identifier("engine-ops-v1"));
        assert!(is_valid_identifier("a"));
        assert!(is_valid_identifier("A1._:-b"));
        assert!(!is_valid_identifier(""));
        assert!(!is_valid_identifier("-starts-with-dash"));
        assert!(!is_valid_identifier("has space"));
    }

    #[test]
    fn serde_rejects_unknown_fields() {
        // Structural parity with additionalProperties: false in the schemas.
        let json = r#"{
            "contract_id": "x1",
            "contract_type": "t",
            "title": "t",
            "version": "1",
            "owner": "p1",
            "parties": [{"party_id": "p1", "role": "r"}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "DRAFT", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": []},
            "validation": {"requirements": []},
            "sneaky_extra": true
        }"#;
        let result = serde_json::from_str::<Contract>(json);
        assert!(result.is_err(), "unknown field must be rejected");
    }

    // --- universal envelope (us1-spec §3) -------------------------------

    /// A contract carrying the full universal envelope validates, serialises
    /// and round-trips (us1-spec §3 envelope fields).
    #[test]
    fn envelope_round_trip_validates_and_serialises() {
        let mut inputs = BTreeMap::new();
        inputs.insert(
            "engine_id".to_string(),
            IoDeclaration {
                io_type: "identifier".to_string(),
                description: Some("The engine the operation governs.".to_string()),
            },
        );
        let mut outputs = BTreeMap::new();
        outputs.insert(
            "status".to_string(),
            IoDeclaration {
                io_type: "string".to_string(),
                description: None,
            },
        );

        let mut contract = sample_contract();
        contract.inputs = inputs;
        contract.outputs = outputs;
        contract.conditions.push(Condition {
            condition_id: "cond-production".to_string(),
            expression: "the plant is in production mode".to_string(),
            applies_to: None,
        });
        contract.preconditions.push(ConditionReference {
            condition: "cond-production".to_string(),
            description: Some("checked before the operation runs".to_string()),
        });
        contract.invariants.push(Invariant {
            invariant_id: "inv-temperature-bounded".to_string(),
            expression: "the engine temperature stays within its rated band".to_string(),
        });
        contract.transitions.push(StateTransition {
            from: LifecycleState::Active,
            to: LifecycleState::Suspended,
            required_authority: AuthorityRole::Operator,
        });
        contract.postconditions.push(ConditionReference {
            condition: "cond-production".to_string(),
            description: None,
        });
        contract.failure_conditions.push(ConditionReference {
            condition: "cond-production".to_string(),
            description: None,
        });

        contract
            .validate()
            .expect("a contract with the full envelope validates");

        let json = serde_json::to_string(&contract).expect("serialise");
        for field in [
            "inputs",
            "outputs",
            "preconditions",
            "invariants",
            "transitions",
            "postconditions",
            "failure_conditions",
        ] {
            assert!(json.contains(&format!("\"{field}\"")), "missing {field}");
        }
        // Transition rules serialise states in SCREAMING_SNAKE like the
        // other enums.
        assert!(json.contains("\"from\":\"ACTIVE\""));
        assert!(json.contains("\"to\":\"SUSPENDED\""));
        assert!(json.contains("\"required_authority\":\"OPERATOR\""));

        let back: Contract = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, contract);
    }

    /// us1-spec §3: the envelope is common, but not every contract contains
    /// every field — absent envelope fields default to empty.
    #[test]
    fn envelope_fields_default_to_empty_when_absent() {
        let json = r#"{
            "contract_id": "x1",
            "contract_type": "t",
            "title": "t",
            "version": "1",
            "owner": "p1",
            "parties": [{"party_id": "p1", "role": "r"}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "DRAFT", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": []},
            "validation": {"requirements": []}
        }"#;
        let contract: Contract = serde_json::from_str(json).expect("parses without envelope");
        assert!(contract.inputs.is_empty());
        assert!(contract.outputs.is_empty());
        assert!(contract.preconditions.is_empty());
        assert!(contract.invariants.is_empty());
        assert!(contract.transitions.is_empty());
        assert!(contract.postconditions.is_empty());
        assert!(contract.failure_conditions.is_empty());
        assert!(contract.validate().is_ok());
    }

    /// Envelope condition references resolve exactly like existing condition
    /// refs: a precondition naming an undefined condition is rejected.
    #[test]
    fn dangling_precondition_reference_is_rejected() {
        let mut contract = sample_contract();
        contract.preconditions.push(ConditionReference {
            condition: "no-such-condition".to_string(),
            description: None,
        });
        let err = contract.validate().expect_err("dangling precondition");
        assert!(matches!(err, EicError::DanglingReference { kind: "condition", .. }));

        // The same rule holds for postconditions and failure conditions.
        contract.preconditions.clear();
        contract.postconditions.push(ConditionReference {
            condition: "no-such-condition".to_string(),
            description: None,
        });
        assert!(matches!(
            contract.validate(),
            Err(EicError::DanglingReference { kind: "condition", .. })
        ));
        contract.postconditions.clear();
        contract.failure_conditions.push(ConditionReference {
            condition: "no-such-condition".to_string(),
            description: None,
        });
        assert!(matches!(
            contract.validate(),
            Err(EicError::DanglingReference { kind: "condition", .. })
        ));
    }

    /// Invariants must be non-empty.
    #[test]
    fn empty_invariant_is_rejected() {
        let mut contract = sample_contract();
        contract.invariants.push(Invariant {
            invariant_id: "inv-empty".to_string(),
            expression: "   ".to_string(),
        });
        let err = contract.validate().expect_err("empty invariant");
        assert!(err.to_string().contains("invariants must be non-empty"));
    }
}
