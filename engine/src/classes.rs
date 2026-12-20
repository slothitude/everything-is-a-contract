//! Contract classes (spec.md §9: "Distinguish class definitions from
//! contract instances").
//!
//! A [`ContractClass`] is a *definition* of a kind of contract — what the
//! class governs, which node type represents it, and (for the three
//! foundational prompt contracts) its canary fragment (spec §5).
//! Concrete contract instances live in [`crate::instances`].

use crate::nodes::NodeType;

/// A class definition (spec §9 `classes/` block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractClass {
    /// Stable class id, e.g. `LoreContract`.
    pub class_id: &'static str,
    /// Human-readable name.
    pub title: &'static str,
    /// The §9 node type that represents this class.
    pub node_type: NodeType,
    /// Canary fragment carried by this class, if any (spec §5).
    pub canary_fragment: Option<&'static str>,
    /// What this class governs or answers.
    pub description: &'static str,
}

/// The canonical class definitions, in spec §9 `classes/` order.
pub fn canonical_classes() -> &'static [ContractClass] {
    &[
        ContractClass {
            class_id: "ContractNode",
            title: "Contract",
            node_type: NodeType::Contract,
            canary_fragment: None,
            description: "Base class of all contracts: identity, parties, terms and lifecycle.",
        },
        ContractClass {
            class_id: "LoreContract",
            title: "Lore Contract",
            node_type: NodeType::Contract,
            canary_fragment: Some("supercalifra"),
            description: "Identity, meaning and continuity (spec §4.1).",
        },
        ContractClass {
            class_id: "OperatingRules",
            title: "OF-OF Card Contract",
            node_type: NodeType::Contract,
            canary_fragment: Some("gilisticexpia"),
            description: "Rules of engagement and operating conduct (spec §4.2).",
        },
        ContractClass {
            class_id: "PersonalityContract",
            title: "Personality / Avatar Contract",
            node_type: NodeType::Contract,
            canary_fragment: Some("lidocious"),
            description: "Expression and interaction (spec §4.3).",
        },
        ContractClass {
            class_id: "EnvironmentContract",
            title: "Environment Canary Contract",
            node_type: NodeType::Contract,
            // spec §5: verification only; no additional fragment.
            canary_fragment: None,
            description: "Verifies the actual operating environment (spec §4.4).",
        },
        ContractClass {
            class_id: "LoopContract",
            title: "Loop Contract",
            node_type: NodeType::Contract,
            canary_fragment: None,
            description: "Governs the cycle of work (spec §6).",
        },
    ]
}

/// Find a class by id.
pub fn find_class(class_id: &str) -> Option<&'static ContractClass> {
    canonical_classes().iter().find(|c| c.class_id == class_id)
}

/// Reconstruct the canary phrase in Lore → OF-OF → Personality order
/// (spec §5). Only classes carrying fragments contribute.
pub fn canary_reconstruction() -> String {
    canonical_classes()
        .iter()
        .filter_map(|c| c.canary_fragment)
        .collect()
}

/// The exact expected canary phrase (spec §5).
pub const EXPECTED_CANARY_PHRASE: &str = "supercalifragilisticexpialidocious";

#[cfg(test)]
mod tests {
    use super::*;

    /// spec §9 `classes/` names six class definitions.
    #[test]
    fn there_are_six_canonical_classes() {
        assert_eq!(canonical_classes().len(), 6);
        let ids: Vec<&str> = canonical_classes().iter().map(|c| c.class_id).collect();
        assert_eq!(
            ids,
            vec![
                "ContractNode",
                "LoreContract",
                "OperatingRules",
                "PersonalityContract",
                "EnvironmentContract",
                "LoopContract",
            ]
        );
    }

    #[test]
    fn canary_fragments_match_spec_section5() {
        assert_eq!(find_class("LoreContract").unwrap().canary_fragment, Some("supercalifra"));
        assert_eq!(
            find_class("OperatingRules").unwrap().canary_fragment,
            Some("gilisticexpia")
        );
        assert_eq!(
            find_class("PersonalityContract").unwrap().canary_fragment,
            Some("lidocious")
        );
        // Environment verifies only; it carries no fragment (spec §5).
        assert_eq!(find_class("EnvironmentContract").unwrap().canary_fragment, None);
        assert_eq!(find_class("LoopContract").unwrap().canary_fragment, None);
    }

    #[test]
    fn reconstruction_matches_exact_phrase() {
        assert_eq!(canary_reconstruction(), EXPECTED_CANARY_PHRASE);
    }

    #[test]
    fn unknown_class_lookup_fails_cleanly() {
        assert!(find_class("NopeContract").is_none());
    }
}
