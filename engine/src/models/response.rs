//! Model response schemas and the validation gate (us1-spec §9).
//!
//! `Input → LLM → Raw JSON → [`validate_response`] `→ Decision → Action →
//! Outcome`. The gate checks structure and the applicable contractual
//! conditions **before** a model response influences execution: hard
//! violations are [`ModelValidationError`]s; soft issues become the
//! [`ValidatedResponse::warnings`] of the accepted proposal.

use serde::{Deserialize, Serialize};

use crate::models::request::Operation;

/// A model's raw response, accepted by the validation gate (us1-spec §9).
///
/// This is the exact shape of the spec's model-response example:
/// `operation` names one of the nine standard operations, `result` is the
/// operation's typed payload (JSON, schema owned by the operation), and the
/// remaining fields are the model's transparency data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResponse {
    /// Which of the nine standard operations this response answers.
    pub operation: Operation,
    /// The operation's typed result payload (JSON).
    pub result: serde_json::Value,
    /// Evidence the model cites for its result.
    pub evidence: Vec<String>,
    /// Points where the model is unsure about its own result.
    pub uncertainties: Vec<String>,
    /// Contracts the model proposes for kernel review (never enacted
    /// directly — see the proposal law on [`ValidatedResponse`]).
    pub proposed_contracts: Vec<serde_json::Value>,
    /// Whether the model believes this needs escalation. Advisory only:
    /// escalation authority belongs to the kernel, never to the model.
    pub requires_escalation: bool,
}

/// # THE PROPOSAL LAW
///
/// A validated model response is a **PROPOSAL, not an authorised action**.
/// It carries **no authority, no outcome, no permission** — every field it
/// holds is inert data. There is deliberately **no path** from a
/// `ValidatedResponse` to any `crate::outcomes::ExecutionOutcome` without
/// going through the kernel (`crate::kernel`); the type system reflects
/// this: the struct has no outcome/authority/decision field, no
/// `impl From<ValidatedResponse> for ExecutionOutcome`, and serializing it
/// yields exactly the six proposal keys — nothing else can hide in it.
/// Only the kernel may turn a proposal into an outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedResponse {
    /// The validated proposal data.
    pub response: ModelResponse,
    /// Soft issues the gate accepted with a note (e.g. an empty `result`
    /// object). Hard issues are errors, never warnings.
    pub warnings: Vec<String>,
}

impl Serialize for ValidatedResponse {
    /// Serializes as the underlying [`ModelResponse`] — exactly the six
    /// proposal keys, flat. (Proposal law: a validated response is pure
    /// data; nothing but proposal data may leak into its wire shape.)
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.response.serialize(serializer)
    }
}

/// A raw model response rejected by the validation gate (us1-spec §9).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelValidationError {
    /// `operation` is not one of the nine standard operations.
    #[error("unknown operation: {got:?}")]
    UnknownOperation {
        /// The rejected operation name as received.
        got: String,
    },
    /// A top-level field outside the closed response envelope.
    #[error("unknown field: {field:?}")]
    UnknownField {
        /// The first offending field name.
        field: String,
    },
    /// A required top-level field is absent.
    #[error("missing field: {field:?}")]
    MissingField {
        /// The absent field name.
        field: String,
    },
    /// A present field has the wrong JSON type.
    #[error("type mismatch on field {field:?}: expected {expected}")]
    TypeMismatch {
        /// The mistyped field name.
        field: String,
        /// The expected JSON type name ("string", "object", "bool", ...).
        expected: String,
    },
    /// The raw response is not a JSON object at all.
    #[error("model response must be a JSON object")]
    NotAnObject,
}

/// The validation gate between a model's raw JSON and the engine
/// (us1-spec §9).
///
/// Checks structure and the applicable contractual conditions **before**
/// the response may influence execution: the raw value must be an object;
/// `operation` must be one of the nine standard operations; unknown
/// top-level fields are rejected (a response cannot smuggle in an
/// `authority` — or any other — field); `result` must be present and an
/// object; `evidence`/`uncertainties` are optional arrays of strings;
/// `proposed_contracts` is an optional array; `requires_escalation` is an
/// optional bool defaulting to `false`.
///
/// Soft issues (currently only an empty `result` object) are accepted as
/// [`ValidatedResponse::warnings`]; hard issues above are
/// [`ModelValidationError`]s.
///
/// PROPOSAL LAW: what this returns is a proposal only — no authority, no
/// outcome, no permission. Turning it into an [`crate::outcomes::
/// ExecutionOutcome`] is the kernel's job (`crate::kernel`), and the only
/// job of the kernel.
pub fn validate_response(raw: &serde_json::Value) -> Result<ValidatedResponse, ModelValidationError> {
    const KNOWN_FIELDS: [&str; 6] = [
        "operation",
        "result",
        "evidence",
        "uncertainties",
        "proposed_contracts",
        "requires_escalation",
    ];

    let obj = raw.as_object().ok_or(ModelValidationError::NotAnObject)?;

    let operation = match obj.get("operation") {
        None => {
            return Err(ModelValidationError::MissingField {
                field: "operation".to_string(),
            })
        }
        Some(value) => match value.as_str() {
            None => {
                return Err(ModelValidationError::TypeMismatch {
                    field: "operation".to_string(),
                    expected: "string".to_string(),
                })
            }
            Some(name) => Operation::parse(name).ok_or_else(|| ModelValidationError::UnknownOperation {
                got: name.to_string(),
            })?,
        },
    };

    for key in obj.keys() {
        if !KNOWN_FIELDS.contains(&key.as_str()) {
            return Err(ModelValidationError::UnknownField { field: key.clone() });
        }
    }

    let result = match obj.get("result") {
        None => {
            return Err(ModelValidationError::MissingField {
                field: "result".to_string(),
            })
        }
        Some(value) => {
            if !value.is_object() {
                return Err(ModelValidationError::TypeMismatch {
                    field: "result".to_string(),
                    expected: "object".to_string(),
                });
            }
            value.clone()
        }
    };

    let evidence = string_list(obj, "evidence")?;
    let uncertainties = string_list(obj, "uncertainties")?;

    let proposed_contracts = match obj.get("proposed_contracts") {
        None => Vec::new(),
        Some(value) => match value.as_array() {
            None => {
                return Err(ModelValidationError::TypeMismatch {
                    field: "proposed_contracts".to_string(),
                    expected: "array".to_string(),
                })
            }
            Some(items) => items.clone(),
        },
    };

    let requires_escalation = match obj.get("requires_escalation") {
        None => false,
        Some(value) => match value.as_bool() {
            None => {
                return Err(ModelValidationError::TypeMismatch {
                    field: "requires_escalation".to_string(),
                    expected: "bool".to_string(),
                })
            }
            Some(flag) => flag,
        },
    };

    let mut warnings = Vec::new();
    if result.as_object().map_or(false, |o| o.is_empty()) {
        warnings.push("empty result".to_string());
    }

    Ok(ValidatedResponse {
        response: ModelResponse {
            operation,
            result,
            evidence,
            uncertainties,
            proposed_contracts,
            requires_escalation,
        },
        warnings,
    })
}

/// Reads an optional top-level array-of-strings field.
fn string_list(
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<Vec<String>, ModelValidationError> {
    match obj.get(field) {
        None => Ok(Vec::new()),
        Some(value) => match value.as_array() {
            None => Err(ModelValidationError::TypeMismatch {
                field: field.to_string(),
                expected: "array".to_string(),
            }),
            Some(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    match item.as_str() {
                        None => {
                            return Err(ModelValidationError::TypeMismatch {
                                field: field.to_string(),
                                expected: "string".to_string(),
                            })
                        }
                        Some(s) => out.push(s.to_string()),
                    }
                }
                Ok(out)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The model-response example from us1-spec §9, verbatim.
    const SPEC_EXAMPLE: &str = r#"{
  "operation": "classify",
  "result": { "category": "task_update", "confidence": 0.96 },
  "evidence": [],
  "uncertainties": [],
  "proposed_contracts": [],
  "requires_escalation": false
}"#;

    #[test]
    fn spec_example_parses_and_validates() {
        let raw: serde_json::Value =
            serde_json::from_str(SPEC_EXAMPLE).expect("spec example is valid JSON");
        let validated = validate_response(&raw).expect("spec example must validate");
        assert_eq!(validated.response.operation, Operation::Classify);
        assert!(!validated.response.requires_escalation);
        assert!(validated.warnings.is_empty());
    }

    #[test]
    fn unknown_operation_is_rejected() {
        let raw = serde_json::json!({"operation": "dream", "result": {"ok": true}});
        assert_eq!(
            validate_response(&raw).unwrap_err(),
            ModelValidationError::UnknownOperation {
                got: "dream".to_string(),
            }
        );
    }

    #[test]
    fn unknown_top_level_field_is_rejected() {
        // "authority" is exactly the field that would violate the proposal
        // law — the gate must reject it before it can influence anything.
        let raw = serde_json::json!({
            "operation": "classify",
            "result": {"category": "task_update"},
            "authority": "owner",
        });
        assert_eq!(
            validate_response(&raw).unwrap_err(),
            ModelValidationError::UnknownField {
                field: "authority".to_string(),
            }
        );
    }

    #[test]
    fn missing_operation_is_rejected() {
        let raw = serde_json::json!({"result": {"category": "task_update"}});
        assert_eq!(
            validate_response(&raw).unwrap_err(),
            ModelValidationError::MissingField {
                field: "operation".to_string(),
            }
        );
    }

    #[test]
    fn requires_escalation_must_be_bool() {
        let raw = serde_json::json!({
            "operation": "verify",
            "result": {"verdict": true},
            "requires_escalation": "yes",
        });
        assert_eq!(
            validate_response(&raw).unwrap_err(),
            ModelValidationError::TypeMismatch {
                field: "requires_escalation".to_string(),
                expected: "bool".to_string(),
            }
        );
    }

    #[test]
    fn valid_response_round_trips_through_wire_format() {
        let raw = serde_json::json!({
            "operation": "plan",
            "result": {"steps": ["load", "evaluate"]},
            "evidence": ["fixture:nda", "clause:3.1"],
            "uncertainties": ["clause 3.1 scope"],
            "proposed_contracts": [{"name": "review-nda"}],
            "requires_escalation": true,
        });
        let validated = validate_response(&raw).expect("valid response");

        let wire = serde_json::to_string(&validated.response).expect("serialise");
        let reparsed: ModelResponse = serde_json::from_str(&wire).expect("deserialise");
        assert_eq!(validated.response, reparsed);

        let raw_again: serde_json::Value = serde_json::from_str(&wire).expect("valid JSON");
        assert_eq!(validate_response(&raw_again).expect("revalidate"), validated);
    }

    /// THE PROPOSAL LAW, as an executable assertion: a `ValidatedResponse`
    /// serializes to exactly the six proposal keys — there is no room for
    /// an "authority", "outcome", or "decision_status" field to hide in the
    /// type. (A `ValidatedResponse → ExecutionOutcome` conversion cannot
    /// even be *attempted*: no such impl exists, so code trying it fails to
    /// compile.)
    #[test]
    fn proposal_law_validated_response_carries_only_data() {
        let raw: serde_json::Value =
            serde_json::from_str(SPEC_EXAMPLE).expect("spec example is valid JSON");
        let validated = validate_response(&raw).expect("spec example must validate");

        let json =
            serde_json::to_value(&validated).expect("ValidatedResponse serializes as pure data");
        let obj = json.as_object().expect("serialized shape must be an object");

        const LAWFUL_KEYS: [&str; 6] = [
            "operation",
            "result",
            "evidence",
            "uncertainties",
            "proposed_contracts",
            "requires_escalation",
        ];
        for key in obj.keys() {
            assert!(
                LAWFUL_KEYS.contains(&key.as_str()),
                "ValidatedResponse leaked a non-proposal key: {key}"
            );
        }
        for forbidden in ["authority", "outcome", "decision_status"] {
            assert!(
                !obj.contains_key(forbidden),
                "proposal law violated by key: {forbidden}"
            );
        }
    }

    #[test]
    fn all_nine_operations_parse() {
        let expected = [
            (Operation::Observe, "observe"),
            (Operation::Classify, "classify"),
            (Operation::Decide, "decide"),
            (Operation::Choose, "choose"),
            (Operation::Score, "score"),
            (Operation::Plan, "plan"),
            (Operation::Critique, "critique"),
            (Operation::Verify, "verify"),
            (Operation::Explain, "explain"),
        ];
        assert_eq!(expected.len(), Operation::ALL.len());
        for (op, name) in expected {
            assert_eq!(Operation::parse(name), Some(op), "parse failed for {name}");
            assert_eq!(op.as_str(), name);
            let wire = serde_json::to_string(&op).expect("serialise");
            assert_eq!(wire, format!("\"{name}\""));
        }
        assert_eq!(Operation::parse("dream"), None);
        assert_eq!(Operation::parse("Classify"), None);
    }

    #[test]
    fn empty_result_is_a_warning_not_an_error() {
        let raw = serde_json::json!({"operation": "explain", "result": {}});
        let validated = validate_response(&raw).expect("structurally valid");
        assert_eq!(validated.warnings, vec!["empty result".to_string()]);
    }
}
