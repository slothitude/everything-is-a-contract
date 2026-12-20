//! Interpretation fixtures (spec.md Phase 1: initial interpretation examples
//! covering obligations, permissions, prohibitions, conditions, exceptions
//! and authority).
//!
//! Each fixture file in `contracts/fixtures/` pairs English statements with
//! their structured representations ([`Statement`]). These fixtures are the
//! evidence for the Phase 1 acceptance gate.

use crate::error::{EicError, EicResult};
use crate::statement::InterpretedStatement;
use crate::vocabulary::Vocabulary;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The six acceptance categories for interpretation fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FixtureCategory {
    Obligations,
    Permissions,
    Prohibitions,
    Conditions,
    Exceptions,
    Authority,
}

impl FixtureCategory {
    /// All six categories.
    pub const ALL: [FixtureCategory; 6] = [
        FixtureCategory::Obligations,
        FixtureCategory::Permissions,
        FixtureCategory::Prohibitions,
        FixtureCategory::Conditions,
        FixtureCategory::Exceptions,
        FixtureCategory::Authority,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            FixtureCategory::Obligations => "OBLIGATIONS",
            FixtureCategory::Permissions => "PERMISSIONS",
            FixtureCategory::Prohibitions => "PROHIBITIONS",
            FixtureCategory::Conditions => "CONDITIONS",
            FixtureCategory::Exceptions => "EXCEPTIONS",
            FixtureCategory::Authority => "AUTHORITY",
        }
    }

    /// The vocabulary functions expected in this category's fixtures
    /// (categories that constrain function/field presence per category).
    pub fn expected_function(&self) -> Option<Vocabulary> {
        match self {
            FixtureCategory::Obligations => Some(Vocabulary::Require),
            FixtureCategory::Permissions => Some(Vocabulary::Permit),
            FixtureCategory::Prohibitions => Some(Vocabulary::Prohibit),
            FixtureCategory::Conditions => Some(Vocabulary::Condition),
            // Exceptions may waive any kind of clause; authority statements
            // use PERMIT/REVOKE/REQUIRE. No single-function expectation.
            FixtureCategory::Exceptions => None,
            FixtureCategory::Authority => None,
        }
    }
}

/// One interpretation fixture: English statements plus structured
/// representations for one acceptance category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub fixture_id: String,
    pub category: FixtureCategory,
    pub description: String,
    pub statements: Vec<InterpretedStatement>,
}

impl Fixture {
    /// Structural validation: id and description non-empty, at least one
    /// statement, and per-category consistency of the interpretations.
    pub fn validate(&self) -> EicResult<()> {
        if self.fixture_id.trim().is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: self.fixture_id.clone(),
                reason: "fixture_id must be non-empty".to_string(),
            });
        }
        if self.description.trim().is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: self.fixture_id.clone(),
                reason: "description must be non-empty".to_string(),
            });
        }
        if self.statements.is_empty() {
            return Err(EicError::InvalidFixture {
                fixture_id: self.fixture_id.clone(),
                reason: "a fixture must contain at least one statement".to_string(),
            });
        }
        for (i, statement) in self.statements.iter().enumerate() {
            statement.validate().map_err(|e| match e {
                EicError::InvalidFixture { reason, .. } => EicError::InvalidFixture {
                    fixture_id: self.fixture_id.clone(),
                    reason: format!("statement {i}: {reason}"),
                },
                other => other,
            })?;
            // Category consistency (the Phase 1 gate mapping):
            if let Some(expected) = self.category.expected_function() {
                if statement.interpretation.function != expected {
                    return Err(EicError::InvalidFixture {
                        fixture_id: self.fixture_id.clone(),
                        reason: format!(
                            "statement {i} in category {} must use function {}, got {}",
                            self.category.as_str(),
                            expected.as_str(),
                            statement.interpretation.function.as_str()
                        ),
                    });
                }
            }
            match self.category {
                // Exceptions: every statement must carry at least one exception.
                FixtureCategory::Exceptions => {
                    if statement.interpretation.exceptions.is_empty() {
                        return Err(EicError::InvalidFixture {
                            fixture_id: self.fixture_id.clone(),
                            reason: format!(
                                "statement {i} in category EXCEPTIONS must carry an exception"
                            ),
                        });
                    }
                }
                // Authority: every statement must name its authority.
                FixtureCategory::Authority => {
                    if statement.interpretation.authority.is_none() {
                        return Err(EicError::InvalidFixture {
                            fixture_id: self.fixture_id.clone(),
                            reason: format!(
                                "statement {i} in category AUTHORITY must name an authority"
                            ),
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Load and validate one fixture file.
pub fn load_fixture_file(path: &Path) -> EicResult<Fixture> {
    let text = std::fs::read_to_string(path)?;
    let fixture: Fixture = serde_json::from_str(&text)?;
    fixture.validate()?;
    Ok(fixture)
}

/// The repo's `contracts/fixtures/` directory.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crate lives in <repo>/engine")
        .join("contracts")
        .join("fixtures")
}

/// Load and validate every `*.json` fixture in a directory, in sorted
/// file-name order.
pub fn load_fixtures_dir(dir: &Path) -> EicResult<Vec<Fixture>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut fixtures = Vec::with_capacity(paths.len());
    for path in &paths {
        fixtures.push(load_fixture_file(path)?);
    }
    Ok(fixtures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::statement::Statement;
    use std::collections::HashSet;

    /// Every fixture in contracts/fixtures/ loads and validates.
    #[test]
    fn every_fixture_loads_and_validates() {
        let fixtures = load_fixtures_dir(&fixtures_dir()).expect("fixtures load");
        assert!(!fixtures.is_empty(), "expected interpretation fixtures");
        for fixture in &fixtures {
            fixture
                .validate()
                .unwrap_or_else(|e| panic!("fixture {} failed: {e}", fixture.fixture_id));
        }
    }

    /// The six acceptance categories are all covered by fixtures.
    #[test]
    fn all_six_acceptance_categories_are_covered() {
        let fixtures = load_fixtures_dir(&fixtures_dir()).expect("fixtures load");
        let categories: HashSet<FixtureCategory> =
            fixtures.iter().map(|f| f.category).collect();
        for category in FixtureCategory::ALL {
            assert!(
                categories.contains(&category),
                "no fixture covers category {}",
                category.as_str()
            );
        }
        assert_eq!(categories.len(), 6, "unexpected extra categories present");
    }

    /// Gate mapping: category determines expected function; exception and
    /// authority fixtures carry the fields that prove representation.
    #[test]
    fn fixtures_demonstrate_the_six_representations() {
        let fixtures = load_fixtures_dir(&fixtures_dir()).expect("fixtures load");
        for fixture in &fixtures {
            for statement in &fixture.statements {
                let interp = &statement.interpretation;
                if let Some(expected) = fixture.category.expected_function() {
                    assert_eq!(
                        interp.function, expected,
                        "fixture {} statement '{}'",
                        fixture.fixture_id, statement.english
                    );
                }
            }
        }
        let exceptions_fixture = fixtures
            .iter()
            .find(|f| f.category == FixtureCategory::Exceptions)
            .expect("exceptions fixture");
        assert!(
            exceptions_fixture
                .statements
                .iter()
                .all(|s| !s.interpretation.exceptions.is_empty()),
            "every exceptions statement carries an exception"
        );
        let authority_fixture = fixtures
            .iter()
            .find(|f| f.category == FixtureCategory::Authority)
            .expect("authority fixture");
        assert!(
            authority_fixture
                .statements
                .iter()
                .all(|s| s.interpretation.authority.is_some()),
            "every authority statement names an authority"
        );
    }

    #[test]
    fn fixture_rejects_wrong_function_for_category() {
        let fixture = Fixture {
            fixture_id: "test-wrong-function".to_string(),
            category: FixtureCategory::Obligations,
            description: "wrong function".to_string(),
            statements: vec![InterpretedStatement {
                english: "The operator may stop the engine.".to_string(),
                interpretation: Statement {
                    function: Vocabulary::Permit, // wrong for OBLIGATIONS
                    subject: "operator".to_string(),
                    action: "stop_engine".to_string(),
                    object: Some("engine".to_string()),
                    conditions: Vec::new(),
                    exceptions: Vec::new(),
                    authority: None,
                    evidence_refs: Vec::new(),
                    consequence: None,
                },
            }],
        };
        let err = fixture.validate().expect_err("PERMIT inside OBLIGATIONS");
        assert!(matches!(err, EicError::InvalidFixture { .. }));
    }

    #[test]
    fn fixture_rejects_empty_statements() {
        let fixture = Fixture {
            fixture_id: "test-empty".to_string(),
            category: FixtureCategory::Conditions,
            description: "no statements".to_string(),
            statements: Vec::new(),
        };
        assert!(fixture.validate().is_err());
    }

    #[test]
    fn fixture_categories_are_six() {
        assert_eq!(FixtureCategory::ALL.len(), 6);
    }
}
