//! Model routing across execution levels (us1-spec §8 "Three execution levels" + §9).
//!
//! US1 §8 defines three execution levels: **Level 0** — direct execution
//! (deterministic, no model consulted), **Level 1** — small-model
//! interpretation, **Level 2** — complex reasoning. Models are interchangeable
//! reasoning providers; [`ModelRouter`] selects the tier and the provider per
//! operation.
//!
//! # THE ROUTING LAW
//!
//! A route is a **provider selection, never an authorised action and never an
//! execution outcome**. Whatever the routed provider returns is raw model
//! output that MUST flow through [`ProviderAdapter::execute_and_validate`]
//! (the validation gate) before it exists as a [`ValidatedResponse`]
//! proposal, and only the kernel (`crate::kernel`) may turn a proposal into
//! an outcome. Routing changes *which* model is consulted — it cannot bypass
//! the gate.
//!
//! When [`ModelRouter::route`] returns [`None`] there is no provider for the
//! operation: the runtime falls back to **Level 0 direct execution** through
//! the contract registry — no model is consulted at all.

use serde::{Deserialize, Serialize};

use crate::models::provider::{ModelFlowError, ModelProvider, ProviderAdapter, ProviderError};
use crate::models::request::{ModelRequest, Operation};
use crate::models::response::ValidatedResponse;

/// The three execution levels of us1-spec §8 "Three execution levels".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionLevel {
    /// §8 Level 0 — direct execution: deterministic, no model consulted.
    Direct,
    /// §8 Level 1 — small-model interpretation.
    Assisted,
    /// §8 Level 2 — complex reasoning.
    Reasoned,
}

impl ExecutionLevel {
    /// The wire-canonical SCREAMING_SNAKE_CASE name (matches the serde
    /// representation).
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionLevel::Direct => "DIRECT",
            ExecutionLevel::Assisted => "ASSISTED",
            ExecutionLevel::Reasoned => "REASONED",
        }
    }
}

/// One routing slot: a provider bound to an execution level and an operation
/// set. An empty `operations` list is a catch-all for that level.
#[derive(Debug)]
pub struct RouteEntry<'a> {
    /// The execution level this provider serves.
    pub level: ExecutionLevel,
    /// The interchangeable reasoning provider to consult (see the routing
    /// law: its output is raw until the gate validates it).
    pub provider: &'a dyn ModelProvider,
    /// Operations routed here; empty = catch-all for the level.
    pub operations: Vec<Operation>,
}

/// The routed answer: a **provider selection, not an execution outcome**.
///
/// Whatever the provider returns is raw model output and remains a proposal
/// until it passes `ProviderAdapter::execute_and_validate` and is then turned
/// into an outcome by the kernel. A `RoutedModel` carries no authority, no
/// decision, and no permission.
#[derive(Debug)]
pub struct RoutedModel<'a> {
    /// The execution level the routed provider serves.
    pub level: ExecutionLevel,
    /// The provider selected for this request (still gated — see the routing
    /// law).
    pub provider: &'a dyn ModelProvider,
}

/// Selects the execution level and provider for a model request
/// (us1-spec §8/§9).
///
/// Registration order is priority. Routing is a simple, deterministic
/// two-pass match over the entries:
///
/// 1. the first entry (in registration order) that lists the request's
///    operation explicitly wins;
/// 2. otherwise the first catch-all entry (empty `operations`, at any level)
///    wins;
/// 3. otherwise there is no route ([`None`]) — the caller falls back to
///    Level 0 direct execution through the contract registry.
///
/// THE ROUTING LAW: this router never authorises anything. Its only output
/// is a provider reference; the routed provider's raw output still goes
/// through [`ProviderAdapter::execute_and_validate`] and then the kernel.
#[derive(Debug)]
pub struct ModelRouter<'a> {
    entries: Vec<RouteEntry<'a>>,
}

impl<'a> ModelRouter<'a> {
    /// An empty router: every operation is unrouted (Level 0 fallback).
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Appends a routing entry. Registration order is priority: the first
    /// entry listing an operation explicitly wins, and the first catch-all
    /// (empty `operations`) covers whatever no explicit entry claimed.
    pub fn register(
        &mut self,
        level: ExecutionLevel,
        provider: &'a dyn ModelProvider,
        operations: &[Operation],
    ) {
        self.entries.push(RouteEntry {
            level,
            provider,
            operations: operations.to_vec(),
        });
    }

    /// Routes `request` to a provider: the first entry listing
    /// `request.operation` explicitly (registration order), else the first
    /// catch-all entry at any level.
    ///
    /// Returns [`None`] when no entry matches — the documented fallback is
    /// Level 0 direct execution through the contract registry; no model is
    /// consulted.
    pub fn route(&self, request: &ModelRequest) -> Option<RoutedModel<'_>> {
        let op = request.operation;
        if let Some(entry) = self.entries.iter().find(|e| e.operations.contains(&op)) {
            return Some(RoutedModel {
                level: entry.level,
                provider: entry.provider,
            });
        }
        self.entries
            .iter()
            .find(|e| e.operations.is_empty())
            .map(|e| RoutedModel {
                level: e.level,
                provider: e.provider,
            })
    }

    /// Convenience: routes, then runs the routed provider through the gate
    /// (`ProviderAdapter::execute_and_validate`), pairing the execution
    /// level with the validated proposal. The returned pair is still only a
    /// proposal — the kernel authorises outcomes, never the router.
    ///
    /// An unrouted operation is `Err(ModelFlowError::Provider(
    /// ProviderError::Unavailable))` naming the operation; the caller may
    /// fall back to Level 0 direct execution through the contract registry.
    pub fn execute_routed(
        &self,
        request: &ModelRequest,
    ) -> Result<(ExecutionLevel, ValidatedResponse), ModelFlowError> {
        match self.route(request) {
            Some(routed) => {
                let validated =
                    ProviderAdapter::new(routed.provider).execute_and_validate(request)?;
                Ok((routed.level, validated))
            }
            None => Err(ModelFlowError::Provider(ProviderError::Unavailable {
                provider: format!(
                    "router: no provider registered for operation {}",
                    request.operation.as_str()
                ),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::provider::DeterministicProvider;
    use crate::models::response::ModelValidationError;
    use serde_json::json;

    fn request(operation: Operation) -> ModelRequest {
        ModelRequest::new("router-test", operation, json!({}))
    }

    /// Unwraps a routed execution without relying on `Debug` bounds.
    fn expect_routed(
        outcome: Result<(ExecutionLevel, ValidatedResponse), ModelFlowError>,
    ) -> (ExecutionLevel, ValidatedResponse) {
        match outcome {
            Ok(pair) => pair,
            Err(_) => panic!("expected the routed execution to pass the gate"),
        }
    }

    #[test]
    fn registration_order_wins() {
        let first = DeterministicProvider::new();
        let second = DeterministicProvider::new();
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Direct, &first, &[Operation::Classify]);
        router.register(ExecutionLevel::Assisted, &second, &[Operation::Classify]);

        let routed = router
            .route(&request(Operation::Classify))
            .expect("a Classify route must exist");
        assert_eq!(routed.level, ExecutionLevel::Direct);
    }

    #[test]
    fn specific_entry_beats_catch_all() {
        let catch_all = DeterministicProvider::new();
        let scorer = DeterministicProvider::new();
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Direct, &catch_all, &[]);
        router.register(ExecutionLevel::Assisted, &scorer, &[Operation::Score]);

        let classify_route = router
            .route(&request(Operation::Classify))
            .expect("the catch-all covers Classify");
        assert_eq!(classify_route.level, ExecutionLevel::Direct);

        let score_route = router
            .route(&request(Operation::Score))
            .expect("the specific Score entry must win");
        assert_eq!(score_route.level, ExecutionLevel::Assisted);
    }

    #[test]
    fn unrouted_operation_returns_none() {
        let observer = DeterministicProvider::new();
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Direct, &observer, &[Operation::Observe]);

        // No provider covers Decide: the documented fallback is Level 0
        // direct execution through the contract registry.
        assert!(router.route(&request(Operation::Decide)).is_none());
    }

    #[test]
    fn execute_routed_flows_through_the_gate() {
        let provider = DeterministicProvider::new().with_response(
            Operation::Classify,
            json!({
                "operation": "classify",
                "result": {"category": "task_update", "confidence": 0.96},
            }),
        );
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Direct, &provider, &[Operation::Classify]);

        let (level, validated) =
            expect_routed(router.execute_routed(&request(Operation::Classify)));
        assert_eq!(level, ExecutionLevel::Direct);
        assert_eq!(validated.response.operation, Operation::Classify);
    }

    #[test]
    fn the_law_holds_at_the_router() {
        // Raw output smuggling an "authority" field: routing picked the
        // provider, but the gate still rejects the response. A route is a
        // provider selection — it cannot bypass validation.
        let provider = DeterministicProvider::new().with_response(
            Operation::Classify,
            json!({
                "operation": "classify",
                "result": {"category": "task_update", "confidence": 0.96},
                "authority": "owner",
            }),
        );
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Direct, &provider, &[Operation::Classify]);

        match router.execute_routed(&request(Operation::Classify)) {
            Err(ModelFlowError::Validation(ModelValidationError::UnknownField { field })) => {
                assert_eq!(field, "authority");
            }
            _ => panic!("expected the validation gate to reject the smuggled authority field"),
        }
    }

    #[test]
    fn all_nine_operations_route_when_canned() {
        let mut provider = DeterministicProvider::new();
        for op in Operation::ALL {
            provider.set_response(op, json!({"operation": op.as_str(), "result": {}}));
        }
        let mut router = ModelRouter::new();
        router.register(ExecutionLevel::Reasoned, &provider, &[]);

        for op in Operation::ALL {
            let (level, validated) = expect_routed(router.execute_routed(&request(op)));
            assert_eq!(
                level,
                ExecutionLevel::Reasoned,
                "wrong level for {}",
                op.as_str()
            );
            assert_eq!(
                validated.response.operation, op,
                "wrong operation for {}",
                op.as_str()
            );
        }
    }

    #[test]
    fn unavailable_without_route() {
        let router = ModelRouter::new();

        match router.execute_routed(&request(Operation::Score)) {
            Err(ModelFlowError::Provider(ProviderError::Unavailable { provider })) => {
                assert!(
                    provider.contains("score"),
                    "the error must name the unrouted operation: {provider}"
                );
            }
            _ => panic!("expected Provider(Unavailable) when nothing is registered"),
        }
    }
}
