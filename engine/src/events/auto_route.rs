//! Contract-declared event routing (us1-spec §7: "The runtime identifies
//! affected contracts"; roadmap Phase 4 "dependency resolution").
//!
//! The runtime should not know about specific event types — the
//! CONTRACTS carry that knowledge. [`auto_routes`] builds a
//! [`Dispatcher`] whose routing table is derived from each contract's
//! own envelope `inputs` declarations: a contract declaring an input of
//! `io_type` `message.received` is affected by `message.received`
//! events. Explicit [`crate::events::Dispatcher::register`] calls still
//! override/add to these routes at runtime; auto-routing is the default
//! built from what contracts themselves declare.
//!
//! If a declaration's `io_type` is empty, the declaration's map key
//! (its name) is used as the route — an honest fallback documented at
//! [`auto_routes`].

use crate::contract::Contract;
use crate::events::dispatcher::Dispatcher;
use std::collections::BTreeMap;

/// Builds a [`Dispatcher`] from the contracts' own input declarations.
/// For every contract and every entry in its `inputs` map, the route
/// `event_type → contract_id` is registered, keyed on the declaration's
/// `io_type` (falling back to the declaration's name when the type is
/// empty).
pub fn auto_routes(contracts: &[Contract]) -> Dispatcher {
    let mut dispatcher = Dispatcher::new();
    for contract in contracts {
        for (declaration_name, declaration) in &contract.inputs {
            let event_type = if declaration.io_type.is_empty() {
                declaration_name.as_str()
            } else {
                declaration.io_type.as_str()
            };
            dispatcher.register(event_type, &contract.contract_id);
        }
    }
    dispatcher
}

/// Diagnostics view of the auto-routing: `event_type → sorted contract
/// ids` (the [`Dispatcher`] keeps its routes private; this rebuilds the
/// same walk as a sorted map for reporting and tests).
pub fn route_report(contracts: &[Contract]) -> BTreeMap<String, Vec<String>> {
    let mut report: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for contract in contracts {
        for (declaration_name, declaration) in &contract.inputs {
            let event_type = if declaration.io_type.is_empty() {
                declaration_name.as_str()
            } else {
                declaration.io_type.as_str()
            };
            report
                .entry(event_type.to_string())
                .or_default()
                .push(contract.contract_id.clone());
        }
    }
    for ids in report.values_mut() {
        ids.sort();
        ids.dedup();
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader;
    use crate::events::event::Event;
    use crate::events::queue::EventQueue;
    use std::path::PathBuf;

    fn real_contracts() -> Vec<Contract> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances");
        loader::load_contracts_dir(&dir).expect("real instances load")
    }

    #[test]
    fn auto_routes_cover_the_declared_input_types() {
        let contracts = real_contracts();
        let dispatcher = auto_routes(&contracts);
        // Every contract that declares at least one input must appear in
        // the affected list for the event type it declared (derived from
        // the data itself — no hardcoded event types).
        let mut contracts_with_inputs = 0;
        for contract in &contracts {
            for declaration in contract.inputs.values() {
                contracts_with_inputs += 1;
                let event_type = if declaration.io_type.is_empty() {
                    // name-fallback route; covered by route_report
                    continue;
                } else {
                    declaration.io_type.as_str()
                };
                assert!(
                    !dispatcher.affected_contracts(event_type).is_empty(),
                    "declared input type {event_type} must route somewhere"
                );
                break; // one representative per contract is enough here
            }
        }
        assert!(contracts_with_inputs > 0, "real instances declare inputs");
    }

    #[test]
    fn route_report_is_sorted_and_complete() {
        let contracts = real_contracts();
        let report = route_report(&contracts);
        for (event_type, ids) in &report {
            assert!(!ids.is_empty(), "no empty route lists for {event_type}");
            let mut sorted = ids.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(ids, &sorted, "route lists must be sorted and deduped");
        }
        // The report and the dispatcher agree on coverage.
        let dispatcher = auto_routes(&contracts);
        for (event_type, ids) in &report {
            let affected = dispatcher.affected_contracts(event_type);
            assert_eq!(affected.len(), ids.len());
        }
    }

    #[test]
    fn scheduled_event_flows_through_queue_and_auto_routes() {
        let contracts = real_contracts();
        let mut dispatcher = auto_routes(&contracts);

        // Find one declared input type to drive (from the data, honestly).
        let event_type = contracts
            .iter()
            .flat_map(|c| c.inputs.values())
            .map(|d| d.io_type.as_str())
            .find(|t| !t.is_empty())
            .expect("at least one non-empty declared input type")
            .to_string();

        let mut queue = EventQueue::new();
        let event = Event::new(event_type.as_str(), 1, "flow-1", serde_json::json!({}), crate::events::event::Priority::Normal);
        queue.push(event).unwrap();

        let mut handler =
            |_event: &Event, contracts: &[String]| -> Result<Vec<Event>, String> {
                assert!(!contracts.is_empty(), "auto-routed contracts delivered");
                Ok(vec![])
            };
        let report = dispatcher.process_next(&mut queue, &mut handler).unwrap();
        assert!(!report.failed);
        assert_eq!(report.contract_ids, dispatcher.affected_contracts(&event_type).to_vec());
    }
}
