//! Typed errors for the EIC contract engine.
//!
//! Every rejection is a typed error: illegal lifecycle transitions,
//! unauthorised lifecycle transitions, structurally invalid contracts,
//! invalid interpretation fixtures, and duplicate instance registrations
//! each have their own variant (spec §16.3: authority is explicit).

use crate::lifecycle::AuthorityRole;
use thiserror::Error;

/// All errors produced by the EIC engine.
#[derive(Debug, Error)]
pub enum EicError {
    /// Filesystem failure while loading a file.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON parsing or serde rejection (unknown field, missing field,
    /// unknown enum variant such as an unknown lifecycle state).
    #[error("JSON/serde error: {0}")]
    Json(#[from] serde_json::Error),

    /// The contract parsed but violates a structural rule.
    #[error("invalid contract '{contract_id}': {reason}")]
    InvalidContract { contract_id: String, reason: String },

    /// A reference (condition, exception, evidence, authority, clause) does
    /// not resolve to anything defined in the contract.
    #[error("dangling reference in contract '{contract_id}': {kind} '{reference}' does not resolve")]
    DanglingReference {
        contract_id: String,
        kind: &'static str,
        reference: String,
    },

    /// A lifecycle transition that is not in the permitted-transition table.
    #[error("illegal lifecycle transition {from} -> {to}")]
    IllegalTransition { from: String, to: String },

    /// A lifecycle transition that is permitted but attempted by an actor
    /// holding the wrong authority.
    #[error(
        "unauthorised lifecycle transition {from} -> {to}: requires {} authority, acting authority was {}",
        required.as_str(),
        actual.as_str()
    )]
    UnauthorisedTransition {
        from: String,
        to: String,
        required: AuthorityRole,
        actual: AuthorityRole,
    },

    /// A fixture parsed but violates the structural rules for interpretation
    /// fixtures.
    #[error("invalid fixture '{fixture_id}': {reason}")]
    InvalidFixture { fixture_id: String, reason: String },

    /// An instance id is already registered in the instance registry.
    #[error("duplicate instance id '{0}'")]
    DuplicateInstance(String),

    /// The referenced contract class does not exist.
    #[error("unknown contract class '{0}'")]
    UnknownClass(String),
}

/// Convenience alias used throughout the engine.
pub type EicResult<T> = Result<T, EicError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn illegal_transition_error_is_typed_and_readable() {
        let err = EicError::IllegalTransition {
            from: "DRAFT".to_string(),
            to: "ACTIVE".to_string(),
        };
        assert!(err.to_string().contains("DRAFT -> ACTIVE"));
    }

    #[test]
    fn unauthorised_transition_error_names_required_authority() {
        let err = EicError::UnauthorisedTransition {
            from: "REVIEW".to_string(),
            to: "APPROVED".to_string(),
            required: AuthorityRole::Approver,
            actual: AuthorityRole::Owner,
        };
        let text = err.to_string();
        assert!(text.contains("requires APPROVER"));
        assert!(text.contains("OWNER"));
    }
}
