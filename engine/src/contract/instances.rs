//! Contract instances (spec.md §9: "Distinguish class definitions from
//! contract instances").
//!
//! An [`ContractInstance`] is a *concrete* contract bound to a class from
//! [`crate::classes`], validated at registration time. The registry is the
//! `instances/` counterpart of the §9 conceptual layout.

use crate::classes::find_class;
use crate::contract::Contract;
use crate::error::{EicError, EicResult};

/// A concrete contract instance bound to its class definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractInstance {
    /// Stable instance identity (spec §9 `instances/` names them, e.g.
    /// `lore_instance`).
    pub instance_id: String,
    /// The class this instance realises (`crate::classes`).
    pub class_id: String,
    /// The validated contract content.
    pub contract: Contract,
}

/// Registry of concrete contract instances.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstanceRegistry {
    instances: Vec<ContractInstance>,
}

impl InstanceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a contract as an instance of a class.
    ///
    /// The class must exist (`crate::classes::find_class`), the contract
    /// must pass structural validation, and the instance id must be unique.
    pub fn register(
        &mut self,
        instance_id: impl Into<String>,
        class_id: &str,
        contract: Contract,
    ) -> EicResult<&ContractInstance> {
        let class = find_class(class_id).ok_or_else(|| EicError::UnknownClass(class_id.to_string()))?;
        contract.validate()?;
        let instance_id = instance_id.into();
        if instance_id.trim().is_empty() {
            return Err(EicError::InvalidContract {
                contract_id: contract.contract_id.clone(),
                reason: "instance_id must be non-empty".to_string(),
            });
        }
        if self.instances.iter().any(|i| i.instance_id == instance_id) {
            return Err(EicError::DuplicateInstance(instance_id));
        }
        self.instances.push(ContractInstance {
            instance_id: instance_id.clone(),
            class_id: class.class_id.to_string(),
            contract,
        });
        Ok(self.instances.last().expect("just pushed"))
    }

    /// Look up an instance by id.
    pub fn get(&self, instance_id: &str) -> Option<&ContractInstance> {
        self.instances.iter().find(|i| i.instance_id == instance_id)
    }

    /// All instances of a given class.
    pub fn instances_of_class(&self, class_id: &str) -> Vec<&ContractInstance> {
        self.instances.iter().filter(|i| i.class_id == class_id).collect()
    }

    /// All instances, in registration order.
    pub fn all(&self) -> &[ContractInstance] {
        &self.instances
    }

    pub fn len(&self) -> usize {
        self.instances.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{Party, Revocation, Validation};
    use std::collections::BTreeMap;

    fn minimal_contract() -> Contract {
        Contract {
            contract_id: "lore-instance-v1".to_string(),
            contract_type: "lore".to_string(),
            title: "Lore".to_string(),
            version: "1.0.0".to_string(),
            owner: "system-root".to_string(),
            parties: vec![Party {
                party_id: "system-root".to_string(),
                role: "responsible authority".to_string(),
                name: None,
            }],
            subject: "Identity, meaning and continuity".to_string(),
            definitions: Vec::new(),
            obligations: Vec::new(),
            permissions: Vec::new(),
            prohibitions: Vec::new(),
            conditions: Vec::new(),
            exceptions: Vec::new(),
            dependencies: Vec::new(),
            evidence: Vec::new(),
            lifecycle: crate::lifecycle::Lifecycle::new_draft(),
            effective_at: "2026-12-20T00:00:00Z".to_string(),
            expires_at: None,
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
    fn register_and_retrieve_instance() {
        let mut registry = InstanceRegistry::new();
        registry
            .register("lore_instance", "LoreContract", minimal_contract())
            .expect("register lore_instance");
        let found = registry.get("lore_instance").expect("instance present");
        assert_eq!(found.class_id, "LoreContract");
        assert_eq!(found.contract.contract_id, "lore-instance-v1");
        assert_eq!(registry.instances_of_class("LoreContract").len(), 1);
        assert_eq!(registry.instances_of_class("LoopContract").len(), 0);
    }

    #[test]
    fn duplicate_instance_id_is_rejected() {
        let mut registry = InstanceRegistry::new();
        registry
            .register("lore_instance", "LoreContract", minimal_contract())
            .expect("first registration");
        let err = registry
            .register("lore_instance", "LoreContract", minimal_contract())
            .expect_err("duplicate must be rejected");
        assert!(matches!(err, EicError::DuplicateInstance(_)));
    }

    #[test]
    fn unknown_class_is_rejected() {
        let mut registry = InstanceRegistry::new();
        let err = registry
            .register("x_instance", "NopeContract", minimal_contract())
            .expect_err("unknown class must be rejected");
        assert!(matches!(err, EicError::UnknownClass(_)));
    }

    #[test]
    fn invalid_contract_is_rejected_at_registration() {
        let mut registry = InstanceRegistry::new();
        let mut bad = minimal_contract();
        bad.parties.clear(); // structurally invalid: no parties
        let err = registry
            .register("bad_instance", "LoreContract", bad)
            .expect_err("invalid contract must be rejected");
        assert!(matches!(err, EicError::InvalidContract { .. }));
        assert!(registry.is_empty());
    }
}
