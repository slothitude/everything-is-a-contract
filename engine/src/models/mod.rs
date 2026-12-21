//! Model request/response schemas (us1-spec §9).
//!
//! US1 treats models as interchangeable reasoning providers. The standard
//! interaction is `Input → LLM → Raw JSON → Validation → Decision → Action →
//! Outcome`: a model's raw JSON never touches execution directly —
//! [`response::validate_response`] checks structure and the applicable
//! contractual conditions **before** a model response influences execution.
//!
//! # THE PROPOSAL LAW
//!
//! A validated model response is a **proposal**, not an authorised action.
//! It carries **no authority, no outcome, no permission** — see
//! [`response::ValidatedResponse`]. There is deliberately no path from a
//! `ValidatedResponse` to any `crate::outcomes::ExecutionOutcome` without
//! going through the kernel (`crate::kernel`).

pub mod provider;
pub mod request;
pub mod response;
pub mod router;

pub use provider::{DeterministicProvider, ModelFlowError, ModelProvider, ProviderAdapter, ProviderError};
pub use request::{ModelRequest, Operation};
pub use response::{ModelResponse, ModelValidationError, ValidatedResponse, validate_response};
pub use router::{ExecutionLevel, ModelRouter, RouteEntry, RoutedModel};
