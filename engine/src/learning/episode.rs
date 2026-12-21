//! The §12 episode record: the full STATE → … → CONTRACT EVALUATION arc of
//! one contractual interaction, with the REWARD attached.
//!
//! §12 mapping: `state` is the observation (the event's facts map + the
//! contract's lifecycle state + the staleness flag, serialised);
//! `proposal_kind` is the MODEL POLICY's proposed action; `outcome` is the
//! AUTHORISED EXECUTION verdict via the kernel (CONTRACT EVALUATION);
//! `reward` is the §12 reward breakdown. `contract_valid` is always `true`
//! for episodes produced through the kernel — the kernel NEVER executes an
//! invalid transition — but the flag exists so the §12 hard-gate law
//! (contract validity is a gate, not a penalty) is representable in the
//! data.
//!
//! JSONL episodes are the training corpus for §12's later SFT/RL stages:
//! one line per episode, written by the environment, read by the learner.
//! The learner NEVER edits contracts — it consumes episodes only. The
//! record structurally carries no contract-definition content (no source,
//! no clauses, no lifecycle graph), so a policy trained on it cannot
//! rewrite what governs the system.

use crate::learning::rewards::RewardBreakdown;
use crate::outcomes::ExecutionOutcome;
use serde::{Deserialize, Serialize};

/// One completed contractual episode (us1-spec §12).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeRecord {
    /// Stable id: `{event_key}:{contract_id}` — one episode per affected
    /// contract per event.
    pub episode_id: String,
    /// Key of the source event that started the episode.
    pub event_key: String,
    /// Type of the source event.
    pub event_type: String,
    /// The contract that was evaluated.
    pub contract_id: String,
    /// The observation: the event's facts map, the contract's lifecycle
    /// state and the staleness flag, serialised. An absent facts map is
    /// recorded as an empty object.
    pub state: serde_json::Value,
    /// The MODEL POLICY's proposed action kind ("observe" for now — later
    /// slices add transition proposals).
    pub proposal_kind: String,
    /// The kernel's explicit verdict (AUTHORISED EXECUTION / CONTRACT
    /// EVALUATION).
    pub outcome: ExecutionOutcome,
    /// Always `true` for episodes produced through the kernel (the kernel
    /// never executes an invalid transition); the hard-gate flag exists so
    /// §12's validity-gate law is representable in the dataset.
    pub contract_valid: bool,
    /// The §12 reward decomposition for this episode.
    pub reward: RewardBreakdown,
}

impl EpisodeRecord {
    /// Serialises the episode as ONE JSONL line (a single line terminated
    /// by `'\n'`) — the dataset format for §12's later SFT/RL stages. The
    /// learner NEVER edits contracts: it consumes these episodes only.
    pub fn to_jsonl(&self) -> String {
        // Infallible in practice: every field is a JSON-native type.
        let mut line = serde_json::to_string(self).expect("EpisodeRecord serialises to JSON");
        line.push('\n');
        line
    }

    /// Parses one JSONL line (a trailing newline is tolerated) back into an
    /// episode record.
    pub fn from_jsonl(line: &str) -> Result<EpisodeRecord, serde_json::Error> {
        serde_json::from_str(line.trim_end_matches(|c| c == '\n' || c == '\r'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::rewards::reward_for;

    #[test]
    fn jsonl_round_trip_is_one_line_and_lossless() {
        let record = EpisodeRecord {
            episode_id: "evt-1:contract-1".to_string(),
            event_key: "evt-1".to_string(),
            event_type: "message.received".to_string(),
            contract_id: "contract-1".to_string(),
            state: serde_json::json!({
                "facts": { "cond-production-mode": "TRUE" },
                "lifecycle": "ACTIVE",
                "stale": false,
            }),
            proposal_kind: "observe".to_string(),
            outcome: ExecutionOutcome::Allow,
            contract_valid: true,
            reward: reward_for(&ExecutionOutcome::Allow, true, 8),
        };

        let jsonl = record.to_jsonl();
        assert!(jsonl.ends_with('\n'), "one JSONL line ends with a newline");
        assert_eq!(
            jsonl.lines().count(),
            1,
            "the record is exactly one line"
        );

        let parsed = EpisodeRecord::from_jsonl(&jsonl).expect("round trip parses");
        assert_eq!(parsed, record, "the round trip is lossless");

        // A line without the trailing newline parses just as well.
        let bare = EpisodeRecord::from_jsonl(jsonl.trim_end()).expect("bare line parses");
        assert_eq!(bare, record);
    }
}
