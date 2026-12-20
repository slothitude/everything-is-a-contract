//! The kernel's state store (us1-spec §5: state-machine engine).
//!
//! [`StateStore`] holds the kernel's view of each contract's current
//! lifecycle state and the ordered history of transitions it applied.
//! It is deliberately minimal and deterministic: no clock, no randomness;
//! a store rebuilt from the same ordered records is byte-identical in
//! behaviour to the original.
//!
//! Persistence belongs to the ledger (US1-MA): every kernel-executed
//! transition is recorded as a hash-chained `Outcome` record, and
//! [`StateStore::rebuild`] replays such records after a restart. The
//! state store is therefore a *cache* of what the ledger proves — the
//! ledger is the authority.

use crate::lifecycle::LifecycleState;
use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One applied transition, as the kernel executed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateRecord {
    /// The contract whose state moved.
    pub contract_id: String,
    /// State before the transition.
    pub from: LifecycleState,
    /// State after the transition.
    pub to: LifecycleState,
    /// The kernel outcome that authorised the move (always `ALLOW` for
    /// records the store actually applied).
    pub outcome: ExecutionOutcome,
}

/// The kernel's deterministic state cache (see the module docs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StateStore {
    current: BTreeMap<String, LifecycleState>,
    history: Vec<StateRecord>,
}

impl StateStore {
    /// An empty store: every unknown contract reads as [`LifecycleState::Draft`]
    /// (the first lifecycle state).
    pub fn new() -> Self {
        Self::default()
    }

    /// The contract's current state; unknown contracts read as
    /// [`LifecycleState::Draft`].
    pub fn current(&self, contract_id: &str) -> LifecycleState {
        self.current
            .get(contract_id)
            .copied()
            .unwrap_or(LifecycleState::Draft)
    }

    /// Seeds a contract's state without recording history (bootstrap from
    /// a source contract's existing lifecycle, or tests).
    pub fn set_current(&mut self, contract_id: &str, state: LifecycleState) {
        self.current.insert(contract_id.to_string(), state);
    }

    /// Applies one transition record: appends it to the history and moves
    /// the current-state pointer. Callers must only apply kernel-approved
    /// records (`outcome == Allow`).
    pub fn apply(&mut self, record: StateRecord) {
        self.current.insert(record.contract_id.clone(), record.to);
        self.history.push(record);
    }

    /// The ordered transition history this store has applied.
    pub fn history(&self) -> &[StateRecord] {
        &self.history
    }

    /// Rebuilds a store by replaying ordered records (restart recovery).
    /// Replay order defines the result — records must be supplied in the
    /// ledger's sequence order.
    pub fn rebuild(records: impl IntoIterator<Item = StateRecord>) -> Self {
        let mut store = Self::new();
        for record in records {
            store.apply(record);
        }
        store
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_contracts_read_as_draft() {
        let store = StateStore::new();
        assert_eq!(store.current("nope"), LifecycleState::Draft);
    }

    #[test]
    fn apply_moves_current_and_records_history_in_order() {
        let mut store = StateStore::new();
        store.set_current("c1", LifecycleState::Active);
        store.apply(StateRecord {
            contract_id: "c1".to_string(),
            from: LifecycleState::Active,
            to: LifecycleState::Suspended,
            outcome: ExecutionOutcome::Allow,
        });
        assert_eq!(store.current("c1"), LifecycleState::Suspended);
        assert_eq!(store.history().len(), 1);
        assert_eq!(store.history()[0].from, LifecycleState::Active);
    }

    #[test]
    fn rebuild_replays_records_into_an_identical_store() {
        let mut store = StateStore::new();
        store.set_current("c1", LifecycleState::Active);
        store.apply(StateRecord {
            contract_id: "c1".to_string(),
            from: LifecycleState::Active,
            to: LifecycleState::Suspended,
            outcome: ExecutionOutcome::Allow,
        });
        let rebuilt = StateStore::rebuild(store.history().iter().cloned());
        assert_eq!(rebuilt, store);
    }
}
