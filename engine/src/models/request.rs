//! Model request schemas (us1-spec §9).
//!
//! A [`ModelRequest`] is the structured payload a caller hands to a model
//! provider: which of the nine standard [`Operation`]s to run, the
//! operation-specific `input` (kept as raw JSON — the operation schemas are
//! the provider's concern, not the engine's), and the wire
//! `schema_version`.

use serde::{Deserialize, Serialize};

/// The nine standard SystemOne operations (us1-spec §9, exact names).
///
/// Serialized on the wire as the spec's snake_case names (e.g.
/// `"classify"`), matching the model-response example in the spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Observe,
    Classify,
    Decide,
    Choose,
    Score,
    Plan,
    Critique,
    Verify,
    Explain,
}

impl Operation {
    /// All nine operations, in us1-spec §9 listed order. `as_str` matches
    /// exhaustively over the enum (no wildcard arm), so adding a variant is
    /// a compile error until this table is extended.
    pub const ALL: [Operation; 9] = [
        Operation::Observe,
        Operation::Classify,
        Operation::Decide,
        Operation::Choose,
        Operation::Score,
        Operation::Plan,
        Operation::Critique,
        Operation::Verify,
        Operation::Explain,
    ];

    /// Parses the spec's snake_case wire name (e.g. `"classify"`) into an
    /// [`Operation`]; `None` for anything outside the closed set of nine.
    pub fn parse(name: &str) -> Option<Operation> {
        Operation::ALL.iter().copied().find(|op| op.as_str() == name)
    }

    /// The spec's snake_case wire name of this operation (e.g.
    /// `"classify"`), matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Operation::Observe => "observe",
            Operation::Classify => "classify",
            Operation::Decide => "decide",
            Operation::Choose => "choose",
            Operation::Score => "score",
            Operation::Plan => "plan",
            Operation::Critique => "critique",
            Operation::Verify => "verify",
            Operation::Explain => "explain",
        }
    }
}

/// A structured request sent to a model provider (us1-spec §9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    /// Caller-chosen correlation id, echoed by provider infrastructure.
    pub request_id: String,
    /// Which of the nine standard operations the model should perform.
    pub operation: Operation,
    /// The operation's typed input, as JSON (schema owned by the operation).
    pub input: serde_json::Value,
    /// Wire schema version of this request envelope.
    pub schema_version: u32,
}

impl ModelRequest {
    /// Builds a current-version (`schema_version: 1`) request.
    pub fn new(
        request_id: impl Into<String>,
        operation: Operation,
        input: serde_json::Value,
    ) -> Self {
        Self {
            request_id: request_id.into(),
            operation,
            input,
            schema_version: 1,
        }
    }
}
