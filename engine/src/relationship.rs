//! Typed contract relationships (spec.md §3.1).
//!
//! Ownership and reference are different (spec §3.1): a reference does not
//! give another contract authority to redefine the referenced information.
//! `OWNS` carries that authority; `REFERENCES` never does.

use serde::{Deserialize, Serialize};

/// The 13 relationship types (spec §3.1, in table order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RelationshipType {
    /// The source owns the target (authority to define it).
    Owns,
    /// The source points at the target without any authority over it.
    References,
    /// The source establishes the meaning of the target.
    Defines,
    /// The source governs the target's conduct.
    Governs,
    /// The source depends on the target being satisfied.
    DependsOn,
    /// The source authorises the target.
    Authorizes,
    /// The source delegates authority to the target.
    DelegatesTo,
    /// The source requires the target.
    Requires,
    /// The source prohibits the target.
    Prohibits,
    /// The source replaces the target.
    Supersedes,
    /// The source and target cannot both hold.
    ConflictsWith,
    /// The source is verified by the target.
    VerifiedBy,
    /// The source expires with the target.
    ExpiresWith,
}

impl RelationshipType {
    /// All 13 types, in spec §3.1 order.
    pub const ALL: [RelationshipType; 13] = [
        RelationshipType::Owns,
        RelationshipType::References,
        RelationshipType::Defines,
        RelationshipType::Governs,
        RelationshipType::DependsOn,
        RelationshipType::Authorizes,
        RelationshipType::DelegatesTo,
        RelationshipType::Requires,
        RelationshipType::Prohibits,
        RelationshipType::Supersedes,
        RelationshipType::ConflictsWith,
        RelationshipType::VerifiedBy,
        RelationshipType::ExpiresWith,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            RelationshipType::Owns => "OWNS",
            RelationshipType::References => "REFERENCES",
            RelationshipType::Defines => "DEFINES",
            RelationshipType::Governs => "GOVERNS",
            RelationshipType::DependsOn => "DEPENDS_ON",
            RelationshipType::Authorizes => "AUTHORIZES",
            RelationshipType::DelegatesTo => "DELEGATES_TO",
            RelationshipType::Requires => "REQUIRES",
            RelationshipType::Prohibits => "PROHIBITS",
            RelationshipType::Supersedes => "SUPERSEDES",
            RelationshipType::ConflictsWith => "CONFLICTS_WITH",
            RelationshipType::VerifiedBy => "VERIFIED_BY",
            RelationshipType::ExpiresWith => "EXPIRES_WITH",
        }
    }

    /// True only for relationships that grant authority over the target.
    ///
    /// spec §3.1: ownership and reference are different. A reference does
    /// not give another contract authority to redefine the referenced
    /// information — so `REFERENCES` is deliberately absent here.
    pub fn grants_authority(&self) -> bool {
        matches!(
            self,
            RelationshipType::Owns
                | RelationshipType::Governs
                | RelationshipType::Authorizes
                | RelationshipType::DelegatesTo
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec §3.1: exactly 13 relationship types.
    #[test]
    fn relationships_have_exactly_thirteen_variants() {
        assert_eq!(RelationshipType::ALL.len(), 13);
    }

    #[test]
    fn every_variant_has_a_unique_name() {
        let mut names: Vec<&'static str> =
            RelationshipType::ALL.iter().map(|r| r.as_str()).collect();
        names.sort();
        let unique = names.len();
        names.dedup();
        assert_eq!(unique, names.len(), "duplicate relationship names: {names:?}");
    }

    #[test]
    fn ownership_and_reference_are_distinguishable() {
        // spec §3.1: OWNS carries authority, REFERENCES never does.
        assert!(RelationshipType::Owns.grants_authority());
        assert!(!RelationshipType::References.grants_authority());
    }

    #[test]
    fn serde_round_trips_every_variant() {
        for r in RelationshipType::ALL {
            let json = serde_json::to_string(&r).expect("serialise");
            assert_eq!(json, format!("\"{}\"", r.as_str()));
            let back: RelationshipType = serde_json::from_str(&json).expect("deserialise");
            assert_eq!(back, r);
        }
    }

    #[test]
    fn serde_rejects_unknown_relationships() {
        assert!(serde_json::from_str::<RelationshipType>("\"IS_FRIEND_OF\"").is_err());
    }
}
