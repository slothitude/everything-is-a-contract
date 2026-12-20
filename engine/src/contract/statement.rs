//! Interpreted statements (spec.md §2 / §2.2).
//!
//! The interpretation pipeline (spec §2.2) receives English input, identifies
//! its contractual function, and extracts parties, terms, conditions,
//! exceptions, authority and consequences. `Statement` is the structured
//! result of those steps; interpretation fixtures
//! (`contracts/fixtures/`) pair English statements with one of these.

use crate::error::{EicError, EicResult};
use crate::vocabulary::Vocabulary;
use serde::{Deserialize, Serialize};

/// A structured interpretation of one English statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Statement {
    /// The contractual function identified in the statement (§2.1).
    pub function: Vocabulary,
    /// Who the statement binds, entitles or describes.
    pub subject: String,
    /// The governed action.
    pub action: String,
    /// The thing acted upon, if any.
    pub object: Option<String>,
    /// When the rule applies (§2: the interpreter identifies conditions).
    pub conditions: Vec<String>,
    /// Exclusions (§2: the interpreter identifies exceptions).
    pub exceptions: Vec<String>,
    /// Authority behind the statement (§2: the interpreter identifies authority).
    pub authority: Option<String>,
    /// References to supporting evidence.
    pub evidence_refs: Vec<String>,
    /// Consequence of breach or exercise, if stated.
    pub consequence: Option<String>,
}

impl Statement {
    /// Structural validation: subject and action must be non-empty and every
    /// condition, exception and evidence reference must be non-empty.
    pub fn validate(&self) -> EicResult<()> {
        if self.subject.trim().is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: String::from("<statement>"),
                reason: "subject must be non-empty".to_string(),
            });
        }
        if self.action.trim().is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: String::from("<statement>"),
                reason: "action must be non-empty".to_string(),
            });
        }
        for condition in &self.conditions {
            if condition.trim().is_empty() {
                return Err(EicError::InvalidFixture {
                    fixture_id: String::from("<statement>"),
                    reason: "conditions must be non-empty strings".to_string(),
                });
            }
        }
        for exception in &self.exceptions {
            if exception.trim().is_empty() {
                return Err(EicError::InvalidFixture {
                    fixture_id: String::from("<statement>"),
                    reason: "exceptions must be non-empty strings".to_string(),
                });
            }
        }
        for evidence in &self.evidence_refs {
            if evidence.trim().is_empty() {
                return Err(EicError::InvalidFixture {
                    fixture_id: String::from("<statement>"),
                    reason: "evidence_refs must be non-empty strings".to_string(),
                });
            }
        }
        Ok(())
    }
}

/// One fixture entry: the English statement plus its structured
/// interpretation (spec §2: English as the contractual interface).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterpretedStatement {
    pub english: String,
    pub interpretation: Statement,
}

impl InterpretedStatement {
    /// Structural validation of the pair.
    pub fn validate(&self) -> EicResult<()> {
        if self.english.trim().is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: String::from("<statement>"),
                reason: "english must be non-empty".to_string(),
            });
        }
        self.interpretation.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Statement {
        Statement {
            function: Vocabulary::Require,
            subject: "operator".to_string(),
            action: "keep_engine_running".to_string(),
            object: Some("engine".to_string()),
            conditions: Vec::new(),
            exceptions: Vec::new(),
            authority: Some("operations_lead".to_string()),
            evidence_refs: Vec::new(),
            consequence: Some("stopping is a breach".to_string()),
        }
    }

    #[test]
    fn valid_statement_passes() {
        assert!(sample().validate().is_ok());
    }

    #[test]
    fn empty_subject_is_rejected() {
        let mut s = sample();
        s.subject = "  ".to_string();
        assert!(s.validate().is_err());
    }

    #[test]
    fn empty_condition_entry_is_rejected() {
        let mut s = sample();
        s.conditions = vec![String::from("ok"), String::from(" ")];
        assert!(s.validate().is_err());
    }

    #[test]
    fn serde_uses_vocabulary_names() {
        let json = serde_json::to_string(&sample()).expect("serialise");
        assert!(json.contains("\"function\":\"REQUIRE\""));
        let back: Statement = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, sample());
    }
}
