//! The contractual language vocabulary (spec.md §2.1).
//!
//! English is the contractual interface; the vocabulary is the fixed set of
//! 12 contractual functions an interpreter may assign to an English
//! statement. The engine treats this set as closed: there are exactly 12
//! variants and nothing else.

use serde::{Deserialize, Serialize};

/// The 12 contractual functions (spec §2.1, in table order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Vocabulary {
    /// Claims something is true.
    Assert,
    /// Establishes a term's meaning.
    Define,
    /// Establishes a status or identity.
    Declare,
    /// Establishes an obligation.
    Require,
    /// Establishes an allowed action.
    Permit,
    /// Establishes a forbidden action.
    Prohibit,
    /// Requests an action or response.
    Request,
    /// Records a promise or undertaking.
    Commit,
    /// Defines when a rule applies.
    Condition,
    /// Withdraws permission or commitment.
    Revoke,
    /// Requires evidence or validation.
    Verify,
    /// Defines conflict resolution.
    Resolve,
}

impl Vocabulary {
    /// All 12 functions, in spec §2.1 table order.
    pub const ALL: [Vocabulary; 12] = [
        Vocabulary::Assert,
        Vocabulary::Define,
        Vocabulary::Declare,
        Vocabulary::Require,
        Vocabulary::Permit,
        Vocabulary::Prohibit,
        Vocabulary::Request,
        Vocabulary::Commit,
        Vocabulary::Condition,
        Vocabulary::Revoke,
        Vocabulary::Verify,
        Vocabulary::Resolve,
    ];

    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Vocabulary::Assert => "ASSERT",
            Vocabulary::Define => "DEFINE",
            Vocabulary::Declare => "DECLARE",
            Vocabulary::Require => "REQUIRE",
            Vocabulary::Permit => "PERMIT",
            Vocabulary::Prohibit => "PROHIBIT",
            Vocabulary::Request => "REQUEST",
            Vocabulary::Commit => "COMMIT",
            Vocabulary::Condition => "CONDITION",
            Vocabulary::Revoke => "REVOKE",
            Vocabulary::Verify => "VERIFY",
            Vocabulary::Resolve => "RESOLVE",
        }
    }

    /// The meaning column from spec §2.1.
    pub fn meaning(&self) -> &'static str {
        match self {
            Vocabulary::Assert => "Claims something is true.",
            Vocabulary::Define => "Establishes a term's meaning.",
            Vocabulary::Declare => "Establishes a status or identity.",
            Vocabulary::Require => "Establishes an obligation.",
            Vocabulary::Permit => "Establishes an allowed action.",
            Vocabulary::Prohibit => "Establishes a forbidden action.",
            Vocabulary::Request => "Requests an action or response.",
            Vocabulary::Commit => "Records a promise or undertaking.",
            Vocabulary::Condition => "Defines when a rule applies.",
            Vocabulary::Revoke => "Withdraws permission or commitment.",
            Vocabulary::Verify => "Requires evidence or validation.",
            Vocabulary::Resolve => "Defines conflict resolution.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec §2.1: the vocabulary has exactly 12 functions.
    #[test]
    fn vocabulary_has_exactly_twelve_variants() {
        assert_eq!(Vocabulary::ALL.len(), 12);
    }

    #[test]
    fn every_variant_has_a_unique_name() {
        let mut names: Vec<&'static str> = Vocabulary::ALL.iter().map(|v| v.as_str()).collect();
        names.sort();
        let unique = names.len();
        names.dedup();
        assert_eq!(unique, names.len(), "duplicate vocabulary names: {names:?}");
        assert_eq!(
            names,
            vec![
                "ASSERT", "COMMIT", "CONDITION", "DECLARE", "DEFINE", "PERMIT", "PROHIBIT",
                "REQUEST", "REQUIRE", "RESOLVE", "REVOKE", "VERIFY",
            ]
        );
    }

    #[test]
    fn every_variant_has_a_meaning() {
        for v in Vocabulary::ALL {
            assert!(!v.meaning().is_empty(), "{} has no meaning text", v.as_str());
        }
    }

    #[test]
    fn serde_round_trips_every_variant() {
        for v in Vocabulary::ALL {
            let json = serde_json::to_string(&v).expect("serialise");
            assert_eq!(json, format!("\"{}\"", v.as_str()));
            let back: Vocabulary = serde_json::from_str(&json).expect("deserialise");
            assert_eq!(back, v);
        }
    }

    #[test]
    fn serde_rejects_functions_outside_the_vocabulary() {
        // "OBLIGATION" is the Phase-0 word for it; §2.1 replaces it with REQUIRE.
        let result = serde_json::from_str::<Vocabulary>("\"OBLIGATION\"");
        assert!(result.is_err());
    }
}
