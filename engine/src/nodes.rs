//! Typed node structure (spec.md §9).
//!
//! The system must not depend on an enormous unstructured prompt; it needs a
//! structured representation. This module defines the 20 initial node types
//! from spec §9 plus a [`NodeEntry`] graph container. Class definitions live
//! in [`crate::classes`]; concrete contract instances live in
//! [`crate::instances`] — classes and instances are distinguished, per §9.

use crate::relationship::RelationshipType;
use crate::vocabulary::Vocabulary;
use serde::{Deserialize, Serialize};

/// The 20 initial node types (spec §9, in list order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NodeType {
    Contract,
    Rule,
    Identity,
    Definition,
    Relationship,
    Obligation,
    Permission,
    Constraint,
    Condition,
    Reference,
    Evidence,
    Capability,
    Canary,
    Validator,
    Boot,
    Loop,
    Iteration,
    Decision,
    Outcome,
    Retrieval,
}

impl NodeType {
    /// All 20 node types, in spec §9 order.
    pub const ALL: [NodeType; 20] = [
        NodeType::Contract,
        NodeType::Rule,
        NodeType::Identity,
        NodeType::Definition,
        NodeType::Relationship,
        NodeType::Obligation,
        NodeType::Permission,
        NodeType::Constraint,
        NodeType::Condition,
        NodeType::Reference,
        NodeType::Evidence,
        NodeType::Capability,
        NodeType::Canary,
        NodeType::Validator,
        NodeType::Boot,
        NodeType::Loop,
        NodeType::Iteration,
        NodeType::Decision,
        NodeType::Outcome,
        NodeType::Retrieval,
    ];

    /// The spec §9 name of the node type.
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::Contract => "ContractNode",
            NodeType::Rule => "RuleNode",
            NodeType::Identity => "IdentityNode",
            NodeType::Definition => "DefinitionNode",
            NodeType::Relationship => "RelationshipNode",
            NodeType::Obligation => "ObligationNode",
            NodeType::Permission => "PermissionNode",
            NodeType::Constraint => "ConstraintNode",
            NodeType::Condition => "ConditionNode",
            NodeType::Reference => "ReferenceNode",
            NodeType::Evidence => "EvidenceNode",
            NodeType::Capability => "CapabilityNode",
            NodeType::Canary => "CanaryNode",
            NodeType::Validator => "ValidatorNode",
            NodeType::Boot => "BootNode",
            NodeType::Loop => "LoopNode",
            NodeType::Iteration => "IterationNode",
            NodeType::Decision => "DecisionNode",
            NodeType::Outcome => "OutcomeNode",
            NodeType::Retrieval => "RetrievalNode",
        }
    }
}

// ---------------------------------------------------------------------------
// The 20 node structs (spec §9). Every node has a stable node_id.
// ---------------------------------------------------------------------------

/// A contract instance in the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractNode {
    pub node_id: String,
    pub contract_id: String,
}

/// A rule derived from a contractual function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleNode {
    pub node_id: String,
    pub rule_id: String,
    pub function: Vocabulary,
    pub statement: String,
}

/// A participant identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityNode {
    pub node_id: String,
    pub identity_id: String,
    pub role: String,
}

/// A defined term and its meaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionNode {
    pub node_id: String,
    pub term: String,
    pub meaning: String,
}

/// A typed edge between two node or contract references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationshipNode {
    pub node_id: String,
    pub from_ref: String,
    pub relationship: RelationshipType,
    pub to_ref: String,
}

/// A required behaviour reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationNode {
    pub node_id: String,
    pub obligation_ref: String,
}

/// An allowed behaviour reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionNode {
    pub node_id: String,
    pub permission_ref: String,
}

/// A structural constraint that is not a plain obligation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstraintNode {
    pub node_id: String,
    pub expression: String,
    pub binding_ref: Option<String>,
}

/// When a rule applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionNode {
    pub node_id: String,
    pub condition_ref: String,
    pub expression: String,
}

/// A pointer to another contract, document or node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceNode {
    pub node_id: String,
    pub target: String,
}

/// Supporting information for decisions and validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceNode {
    pub node_id: String,
    pub evidence_ref: String,
    pub source: Option<String>,
}

/// A declared capability of the runtime environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityNode {
    pub node_id: String,
    pub capability: String,
    pub verified: bool,
}

/// One canary fragment and its position (spec §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanaryNode {
    pub node_id: String,
    pub holder: String,
    pub fragment: String,
    /// 1-based reconstruction position (Lore → OF-OF → Personality).
    pub position: u8,
}

/// A deterministic validator the engine can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidatorNode {
    pub node_id: String,
    pub validator: String,
    pub description: String,
}

/// One step of the boot sequence (spec §5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootNode {
    pub node_id: String,
    pub step: u32,
    pub description: String,
}

/// A governed loop identity (spec §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoopNode {
    pub node_id: String,
    pub loop_id: String,
    pub objective: String,
}

/// One recorded iteration of a loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IterationNode {
    pub node_id: String,
    pub loop_ref: String,
    pub iteration: u32,
}

/// A decision, with the authority that made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionNode {
    pub node_id: String,
    pub decision: String,
    pub authority: Option<String>,
}

/// The observed outcome of an action or iteration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeNode {
    pub node_id: String,
    pub outcome: String,
    pub success: bool,
}

/// A retrieval result reference (spec §8: provenance matters).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetrievalNode {
    pub node_id: String,
    pub query: String,
    pub source_ref: String,
}

/// Any node, tagged by type. Covers all 20 node structs exhaustively.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeEntry {
    Contract(ContractNode),
    Rule(RuleNode),
    Identity(IdentityNode),
    Definition(DefinitionNode),
    Relationship(RelationshipNode),
    Obligation(ObligationNode),
    Permission(PermissionNode),
    Constraint(ConstraintNode),
    Condition(ConditionNode),
    Reference(ReferenceNode),
    Evidence(EvidenceNode),
    Capability(CapabilityNode),
    Canary(CanaryNode),
    Validator(ValidatorNode),
    Boot(BootNode),
    Loop(LoopNode),
    Iteration(IterationNode),
    Decision(DecisionNode),
    Outcome(OutcomeNode),
    Retrieval(RetrievalNode),
}

impl NodeEntry {
    /// The node's stable id.
    pub fn node_id(&self) -> &str {
        match self {
            NodeEntry::Contract(n) => &n.node_id,
            NodeEntry::Rule(n) => &n.node_id,
            NodeEntry::Identity(n) => &n.node_id,
            NodeEntry::Definition(n) => &n.node_id,
            NodeEntry::Relationship(n) => &n.node_id,
            NodeEntry::Obligation(n) => &n.node_id,
            NodeEntry::Permission(n) => &n.node_id,
            NodeEntry::Constraint(n) => &n.node_id,
            NodeEntry::Condition(n) => &n.node_id,
            NodeEntry::Reference(n) => &n.node_id,
            NodeEntry::Evidence(n) => &n.node_id,
            NodeEntry::Capability(n) => &n.node_id,
            NodeEntry::Canary(n) => &n.node_id,
            NodeEntry::Validator(n) => &n.node_id,
            NodeEntry::Boot(n) => &n.node_id,
            NodeEntry::Loop(n) => &n.node_id,
            NodeEntry::Iteration(n) => &n.node_id,
            NodeEntry::Decision(n) => &n.node_id,
            NodeEntry::Outcome(n) => &n.node_id,
            NodeEntry::Retrieval(n) => &n.node_id,
        }
    }

    /// The node's §9 type.
    pub fn node_type(&self) -> NodeType {
        match self {
            NodeEntry::Contract(_) => NodeType::Contract,
            NodeEntry::Rule(_) => NodeType::Rule,
            NodeEntry::Identity(_) => NodeType::Identity,
            NodeEntry::Definition(_) => NodeType::Definition,
            NodeEntry::Relationship(_) => NodeType::Relationship,
            NodeEntry::Obligation(_) => NodeType::Obligation,
            NodeEntry::Permission(_) => NodeType::Permission,
            NodeEntry::Constraint(_) => NodeType::Constraint,
            NodeEntry::Condition(_) => NodeType::Condition,
            NodeEntry::Reference(_) => NodeType::Reference,
            NodeEntry::Evidence(_) => NodeType::Evidence,
            NodeEntry::Capability(_) => NodeType::Capability,
            NodeEntry::Canary(_) => NodeType::Canary,
            NodeEntry::Validator(_) => NodeType::Validator,
            NodeEntry::Boot(_) => NodeType::Boot,
            NodeEntry::Loop(_) => NodeType::Loop,
            NodeEntry::Iteration(_) => NodeType::Iteration,
            NodeEntry::Decision(_) => NodeType::Decision,
            NodeEntry::Outcome(_) => NodeType::Outcome,
            NodeEntry::Retrieval(_) => NodeType::Retrieval,
        }
    }
}

/// A flat, ordered graph of typed nodes (Phase 4's editor tree will build on
/// this structure).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeGraph {
    pub nodes: Vec<NodeEntry>,
}

impl NodeGraph {
    pub fn new() -> Self {
        NodeGraph { nodes: Vec::new() }
    }

    pub fn push(&mut self, node: NodeEntry) {
        self.nodes.push(node);
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn find(&self, node_id: &str) -> Option<&NodeEntry> {
        self.nodes.iter().find(|n| n.node_id() == node_id)
    }

    pub fn of_type(&self, node_type: NodeType) -> Vec<&NodeEntry> {
        self.nodes.iter().filter(|n| n.node_type() == node_type).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec §9 lists exactly 20 node types.
    #[test]
    fn there_are_exactly_twenty_node_types() {
        assert_eq!(NodeType::ALL.len(), 20);
    }

    #[test]
    fn node_type_names_match_spec_section9() {
        let expected = [
            "ContractNode",
            "RuleNode",
            "IdentityNode",
            "DefinitionNode",
            "RelationshipNode",
            "ObligationNode",
            "PermissionNode",
            "ConstraintNode",
            "ConditionNode",
            "ReferenceNode",
            "EvidenceNode",
            "CapabilityNode",
            "CanaryNode",
            "ValidatorNode",
            "BootNode",
            "LoopNode",
            "IterationNode",
            "DecisionNode",
            "OutcomeNode",
            "RetrievalNode",
        ];
        for (i, node_type) in NodeType::ALL.iter().enumerate() {
            assert_eq!(node_type.as_str(), expected[i]);
        }
    }

    #[test]
    fn node_entry_covers_all_node_types() {
        let graph = NodeGraph {
            nodes: vec![
                NodeEntry::Contract(ContractNode {
                    node_id: "n1".to_string(),
                    contract_id: "c1".to_string(),
                }),
                NodeEntry::Rule(RuleNode {
                    node_id: "n2".to_string(),
                    rule_id: "r1".to_string(),
                    function: Vocabulary::Require,
                    statement: "s".to_string(),
                }),
                NodeEntry::Identity(IdentityNode {
                    node_id: "n3".to_string(),
                    identity_id: "i1".to_string(),
                    role: "operator".to_string(),
                }),
                NodeEntry::Definition(DefinitionNode {
                    node_id: "n4".to_string(),
                    term: "engine".to_string(),
                    meaning: "the machine".to_string(),
                }),
                NodeEntry::Relationship(RelationshipNode {
                    node_id: "n5".to_string(),
                    from_ref: "c1".to_string(),
                    relationship: RelationshipType::Governs,
                    to_ref: "c2".to_string(),
                }),
                NodeEntry::Obligation(ObligationNode {
                    node_id: "n6".to_string(),
                    obligation_ref: "obl-1".to_string(),
                }),
                NodeEntry::Permission(PermissionNode {
                    node_id: "n7".to_string(),
                    permission_ref: "perm-1".to_string(),
                }),
                NodeEntry::Constraint(ConstraintNode {
                    node_id: "n8".to_string(),
                    expression: "x <= 1".to_string(),
                    binding_ref: None,
                }),
                NodeEntry::Condition(ConditionNode {
                    node_id: "n9".to_string(),
                    condition_ref: "cond-1".to_string(),
                    expression: "engine overheats".to_string(),
                }),
                NodeEntry::Reference(ReferenceNode {
                    node_id: "n10".to_string(),
                    target: "doc-1".to_string(),
                }),
                NodeEntry::Evidence(EvidenceNode {
                    node_id: "n11".to_string(),
                    evidence_ref: "ev-1".to_string(),
                    source: None,
                }),
                NodeEntry::Capability(CapabilityNode {
                    node_id: "n12".to_string(),
                    capability: "file-read".to_string(),
                    verified: true,
                }),
                NodeEntry::Canary(CanaryNode {
                    node_id: "n13".to_string(),
                    holder: "Lore".to_string(),
                    fragment: "supercalifra".to_string(),
                    position: 1,
                }),
                NodeEntry::Validator(ValidatorNode {
                    node_id: "n14".to_string(),
                    validator: "schema".to_string(),
                    description: "d".to_string(),
                }),
                NodeEntry::Boot(BootNode {
                    node_id: "n15".to_string(),
                    step: 1,
                    description: "Load contracts".to_string(),
                }),
                NodeEntry::Loop(LoopNode {
                    node_id: "n16".to_string(),
                    loop_id: "l1".to_string(),
                    objective: "o".to_string(),
                }),
                NodeEntry::Iteration(IterationNode {
                    node_id: "n17".to_string(),
                    loop_ref: "l1".to_string(),
                    iteration: 1,
                }),
                NodeEntry::Decision(DecisionNode {
                    node_id: "n18".to_string(),
                    decision: "proceed".to_string(),
                    authority: None,
                }),
                NodeEntry::Outcome(OutcomeNode {
                    node_id: "n19".to_string(),
                    outcome: "done".to_string(),
                    success: true,
                }),
                NodeEntry::Retrieval(RetrievalNode {
                    node_id: "n20".to_string(),
                    query: "q".to_string(),
                    source_ref: "s1".to_string(),
                }),
            ],
        };
        assert_eq!(graph.len(), 20);
        // Every node type is represented exactly once by the enum variants.
        for node_type in NodeType::ALL {
            assert_eq!(graph.of_type(node_type).len(), 1, "missing {node_type:?}");
        }
        assert_eq!(graph.find("n13").map(|n| n.node_type()), Some(NodeType::Canary));
        assert_eq!(graph.find("n13").map(|n| n.node_id()), Some("n13"));
    }

    #[test]
    fn nodes_round_trip_through_serde() {
        let graph = NodeGraph {
            nodes: vec![NodeEntry::Canary(CanaryNode {
                node_id: "n13".to_string(),
                holder: "Lore".to_string(),
                fragment: "supercalifra".to_string(),
                position: 1,
            })],
        };
        let json = serde_json::to_string(&graph).expect("serialise");
        assert!(json.contains("\"Canary\""));
        let back: NodeGraph = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, graph);
    }
}
