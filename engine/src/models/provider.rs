//! Model provider adapters (us1-spec §9 + the §8 Level 0 slice).
//!
//! This module implements the pipeline slice `Raw JSON → Validation`: a
//! [`ModelProvider`] produces **raw, unvalidated** JSON exactly as the
//! spec's `Input → LLM → Raw JSON → Validation → Decision → Action →
//! Outcome` pipeline defines it, and [`ProviderAdapter`] hands that raw
//! value to [`crate::models::validate_response`] **immediately** — the only
//! path a provider's output has into the engine runs through the
//! validation gate. Decision/Action belong to the kernel (later slices):
//! the adapter STOPS at a validated proposal.
//!
//! # THE PROPOSAL LAW AT THE ADAPTER BOUNDARY
//!
//! A validated response is a PROPOSAL, never an authorised action: it
//! carries no authority, no outcome, and there is deliberately no path
//! from raw JSON (or from [`ValidatedResponse`]) to any
//! [`crate::outcomes::ExecutionOutcome`] that skips the gate or the
//! kernel. Every type below preserves that law by construction.

use std::collections::HashMap;

use crate::models::{
    ModelRequest, ModelValidationError, Operation, ValidatedResponse, validate_response,
};

/// Why a [`ModelProvider`] failed before its raw output could be validated
/// (us1-spec §9).
///
/// `RawOutputInvalid` and `Unavailable` cannot be produced by
/// [`DeterministicProvider`] (its canned answers are already
/// `serde_json::Value`s); they exist for the network-backed providers of
/// later slices.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProviderError {
    /// The provider produced output that is not valid JSON at all (e.g. a
    /// truncated or non-JSON payload from a network-backed backend).
    #[error("provider raw output is invalid: {reason}")]
    RawOutputInvalid {
        /// Human-readable reason the raw output is not JSON.
        reason: String,
    },
    /// The provider does not serve the requested operation.
    #[error("provider does not support operation: {operation}")]
    UnsupportedOperation {
        /// The unsupported operation name, as requested.
        operation: String,
    },
    /// The provider backend is unreachable or not configured.
    #[error("provider unavailable: {provider}")]
    Unavailable {
        /// The name of the unavailable provider.
        provider: String,
    },
}

/// A source of raw model output — the spec pipeline's `LLM → Raw JSON`
/// step.
///
/// Implementors must be **pure functions of the request** so that tests are
/// deterministic (same request ⇒ same raw output). Network-backed providers
/// implement this trait in later slices; no network crate exists in this
/// workspace, and none is added by this module.
///
/// The return value is RAW JSON, unvalidated by construction: the only way
/// it reaches the engine is through
/// [`ProviderAdapter::execute_and_validate`], which runs the validation
/// gate immediately.
pub trait ModelProvider: std::fmt::Debug {
    /// Stable provider name (used by logs and, in a later slice, routing).
    fn name(&self) -> &str;

    /// Runs the model call and returns its RAW, unvalidated JSON output.
    fn execute_raw(&self, request: &ModelRequest) -> Result<serde_json::Value, ProviderError>;
}

/// The in-process canned provider: a pure lookup from [`Operation`] to a
/// canned raw JSON payload.
///
/// This is the test double for [`ProviderAdapter`], and the eventual
/// Level 0 provider (us1-spec §8.1 direct execution): for
/// fully-deterministic operations the whole pipeline runs with zero model
/// involvement. `same request ⇒ same raw output` holds by construction —
/// the canned value is cloned out verbatim.
///
/// The canned responses are stored keyed by operation and only ever
/// *looked up*, never iterated, so output determinism never depends on map
/// order. (`Operation` derives `Hash`/`Eq` but not `Ord`, so this is a
/// `HashMap`, not a `BTreeMap` — see the P5.2 notes.)
#[derive(Debug, Clone, Default)]
pub struct DeterministicProvider {
    responses: HashMap<Operation, serde_json::Value>,
}

impl DeterministicProvider {
    /// An empty provider: every operation is unsupported until canned.
    pub fn new() -> Self {
        Self {
            responses: HashMap::new(),
        }
    }

    /// Builder form of [`DeterministicProvider::set_response`].
    pub fn with_response(mut self, operation: Operation, raw: serde_json::Value) -> Self {
        self.set_response(operation, raw);
        self
    }

    /// Cans the raw JSON answer for one operation (overwrites any previous
    /// answer for that operation).
    pub fn set_response(&mut self, operation: Operation, raw: serde_json::Value) {
        self.responses.insert(operation, raw);
    }
}

impl ModelProvider for DeterministicProvider {
    fn name(&self) -> &str {
        "deterministic"
    }

    fn execute_raw(&self, request: &ModelRequest) -> Result<serde_json::Value, ProviderError> {
        match self.responses.get(&request.operation) {
            Some(raw) => Ok(raw.clone()),
            None => Err(ProviderError::UnsupportedOperation {
                operation: request.operation.as_str().to_string(),
            }),
        }
    }
}

/// The two failure halves of the pipeline slice `Raw JSON → Validation`.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelFlowError {
    /// The provider failed before producing usable raw JSON.
    #[error("provider failed: {0}")]
    Provider(#[from] ProviderError),
    /// The validation gate rejected the provider's raw output.
    #[error("validation gate rejected the response: {0}")]
    Validation(#[from] ModelValidationError),
}

/// The glue between a [`ModelProvider`] and the validation gate.
///
/// # LEVEL 0 (us1-spec §8.1 direct execution)
///
/// Level 0 uses a [`DeterministicProvider`] so the full pipeline runs with
/// zero model involvement; Levels 1/2 plug other [`ModelProvider`]
/// implementors in later slices. There is no routing table yet — the
/// caller chooses the provider explicitly.
///
/// # THE PROPOSAL LAW AT THE BOUNDARY
///
/// [`ProviderAdapter::execute_and_validate`] is the ONLY path from raw
/// provider output into the engine, and it calls
/// [`crate::models::validate_response`] immediately: there is deliberately
/// NO path from raw JSON to execution that skips the gate. What comes out
/// is a proposal ([`ValidatedResponse`]) with no authority and no outcome —
/// turning a proposal into an action/outcome stays the kernel's job
/// (later slices).
pub struct ProviderAdapter<'a> {
    provider: &'a dyn ModelProvider,
}

impl<'a> ProviderAdapter<'a> {
    /// Wraps any model provider.
    pub fn new(provider: &'a dyn ModelProvider) -> Self {
        Self { provider }
    }

    /// Runs the provider, then IMMEDIATELY validates its raw output.
    ///
    /// Provider failure maps to [`ModelFlowError::Provider`]; gate
    /// rejection maps to [`ModelFlowError::Validation`]. On success the
    /// result is a PROPOSAL only — no authority, no outcome, no path to
    /// [`crate::outcomes::ExecutionOutcome`].
    pub fn execute_and_validate(
        &self,
        request: &ModelRequest,
    ) -> Result<ValidatedResponse, ModelFlowError> {
        let raw = self.provider.execute_raw(request)?;
        validate_response(&raw).map_err(ModelFlowError::Validation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The model-response example from us1-spec §9, verbatim.
    const SPEC_CLASSIFY: &str = r#"{
  "operation": "classify",
  "result": { "category": "task_update", "confidence": 0.96 },
  "evidence": [],
  "uncertainties": [],
  "proposed_contracts": [],
  "requires_escalation": false
}"#;

    fn spec_classify_raw() -> serde_json::Value {
        serde_json::from_str(SPEC_CLASSIFY).expect("spec example is valid JSON")
    }

    fn request_for(operation: Operation) -> ModelRequest {
        ModelRequest {
            request_id: format!("req-{}", operation.as_str()),
            operation,
            input: serde_json::json!({}),
            schema_version: 1,
        }
    }

    #[test]
    fn canned_spec_classify_flows_through_the_gate() {
        let provider =
            DeterministicProvider::new().with_response(Operation::Classify, spec_classify_raw());
        let adapter = ProviderAdapter::new(&provider);
        let request = request_for(Operation::Classify);

        let validated = adapter
            .execute_and_validate(&request)
            .expect("the spec §9 classify example must flow through the gate");

        assert_eq!(validated.response.operation, Operation::Classify);
        assert!(!validated.response.requires_escalation);
        assert!(validated.warnings.is_empty());
    }

    #[test]
    fn unsupported_operation_surfaces_as_provider_error() {
        let provider =
            DeterministicProvider::new().with_response(Operation::Classify, spec_classify_raw());
        let adapter = ProviderAdapter::new(&provider);

        let error = adapter
            .execute_and_validate(&request_for(Operation::Decide))
            .expect_err("nothing is canned for decide");

        assert_eq!(
            error,
            ModelFlowError::Provider(ProviderError::UnsupportedOperation {
                operation: "decide".to_string(),
            })
        );
    }

    #[test]
    fn malformed_raw_json_is_caught_by_the_gate() {
        // A provider whose raw output is not a JSON object at all.
        let string_provider = DeterministicProvider::new()
            .with_response(Operation::Observe, serde_json::json!("I am not an object"));
        let error = ProviderAdapter::new(&string_provider)
            .execute_and_validate(&request_for(Operation::Observe))
            .expect_err("a bare string must not pass the gate");
        assert_eq!(
            error,
            ModelFlowError::Validation(ModelValidationError::NotAnObject)
        );

        // A provider whose raw output is an object missing "operation".
        let incomplete_provider = DeterministicProvider::new()
            .with_response(Operation::Observe, serde_json::json!({ "result": {} }));
        let error = ProviderAdapter::new(&incomplete_provider)
            .execute_and_validate(&request_for(Operation::Observe))
            .expect_err("an object without \"operation\" must not pass the gate");
        assert_eq!(
            error,
            ModelFlowError::Validation(ModelValidationError::MissingField {
                field: "operation".to_string(),
            })
        );
    }

    #[test]
    fn provider_cannot_smuggle_authority_past_the_gate() {
        // THE LAW AT THE BOUNDARY: the provider's raw JSON carries an extra
        // "authority" field — exactly the shape of a model claiming powers
        // it must never have. The adapter must surface the gate rejection;
        // no path exists around validate_response.
        let mut raw = spec_classify_raw();
        raw.as_object_mut()
            .expect("spec example is an object")
            .insert("authority".to_string(), serde_json::json!("owner"));
        let provider = DeterministicProvider::new().with_response(Operation::Classify, raw);
        let adapter = ProviderAdapter::new(&provider);

        let error = adapter
            .execute_and_validate(&request_for(Operation::Classify))
            .expect_err("an authority-claiming response must be rejected by the gate");

        assert_eq!(
            error,
            ModelFlowError::Validation(ModelValidationError::UnknownField {
                field: "authority".to_string(),
            })
        );
    }

    #[test]
    fn escalation_is_proposal_metadata_only() {
        let raw = serde_json::json!({
            "operation": "plan",
            "result": { "steps": ["load", "evaluate"] },
            "requires_escalation": true,
        });
        let provider = DeterministicProvider::new().with_response(Operation::Plan, raw);
        let adapter = ProviderAdapter::new(&provider);

        let validated = adapter
            .execute_and_validate(&request_for(Operation::Plan))
            .expect("a structurally valid escalation response must flow");

        // Escalation propagates as proposal metadata — advisory only.
        assert!(validated.response.requires_escalation);
        assert!(validated.warnings.is_empty());

        // ...and NOTHING happens automatically: the struct serialises to
        // exactly the six proposal keys — there is no outcome/authority
        // field on ValidatedResponse for an automatic action to live in.
        let wire = serde_json::to_value(&validated).expect("ValidatedResponse serialises");
        let obj = wire.as_object().expect("serialised shape is an object");
        const PROPOSAL_KEYS: [&str; 6] = [
            "operation",
            "result",
            "evidence",
            "uncertainties",
            "proposed_contracts",
            "requires_escalation",
        ];
        assert_eq!(obj.len(), PROPOSAL_KEYS.len());
        for key in obj.keys() {
            assert!(
                PROPOSAL_KEYS.contains(&key.as_str()),
                "non-proposal key leaked: {key}"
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
    fn deterministic_provider_is_deterministic() {
        let raw = serde_json::json!({
            "operation": "verify",
            "result": { "verdict": true },
            "evidence": ["fixture:clause-3"],
        });
        let provider = DeterministicProvider::new().with_response(Operation::Verify, raw);
        let adapter = ProviderAdapter::new(&provider);
        let request = request_for(Operation::Verify);

        let raw_a = provider.execute_raw(&request).expect("first raw");
        let raw_b = provider.execute_raw(&request).expect("second raw");
        assert_eq!(raw_a, raw_b, "same request must give identical raw JSON");

        let flow_a = adapter.execute_and_validate(&request).expect("first flow");
        let flow_b = adapter.execute_and_validate(&request).expect("second flow");
        assert_eq!(
            flow_a, flow_b,
            "same request must give identical proposals"
        );
    }

    #[test]
    fn all_nine_operations_flow_when_canned() {
        let mut provider = DeterministicProvider::new();
        for op in Operation::ALL {
            provider.set_response(
                op,
                serde_json::json!({ "operation": op.as_str(), "result": {} }),
            );
        }
        let adapter = ProviderAdapter::new(&provider);

        for op in Operation::ALL {
            let validated = adapter
                .execute_and_validate(&request_for(op))
                .expect("each canned operation must flow through the gate");
            assert_eq!(validated.response.operation, op);
        }
    }
}
