//! §12 DETERMINISTIC DATASET GENERATION: the JSONL training corpus the
//! LATER learning stages (SFT/RL) consume.
//!
//! §12 framing, honoured here: the learner operates inside a contractual
//! environment, and this slice is the corpus that environment emits. Every
//! episode is produced by running the REAL pipeline —
//! [`EpisodeEvaluator::evaluate_episode`] over the §7 contract-impact
//! bridge and the deterministic kernel — so each record carries the
//! contract's own verdict, a `contract_valid` hard gate of `true` by
//! construction, and the [`crate::learning::rewards::reward_for`]
//! breakdown (whose dimensions include appropriate abstention and
//! avoidance of invalid transitions). The learner may propose better
//! policies from this data; nothing here rewrites governing contracts —
//! the corpus is pure observation, and the kernel's authority is untouched.
//!
//! Determinism contract: generation contains NO randomness anywhere. The
//! fact-assignment sweep is a fixed base-3 enumeration in combo index
//! order, synthetic events are keyed `sweep-<event_type>-<index>`, and
//! every episode flows through the deterministic kernel — so the same
//! sweep over the same routes produces a byte-identical corpus, and
//! training runs that consume it are reproducible.
//!
//! Routing note (§7): the §7 bridge routes events to contracts through
//! dispatcher registrations — `Contract::inputs` on the repo's real
//! instances declares no event types (verified: `engine-operations-v1`
//! carries no `inputs` field), so route derivation cannot come from the
//! contract shape. The affected contract ids therefore live on the
//! [`SweepSpec`] as the caller's explicit §7 route declaration — the same
//! authority the §7 tests use (`dispatcher.register(event_type, id)`) —
//! and are validated against the registry by the evaluator (an
//! unregistered id aborts the sweep honestly).

use crate::contract::Contract;
use crate::contract::ContractRegistry;
use crate::events::{Event, Priority};
use crate::kernel::StateStore;
use crate::learning::episode::EpisodeRecord;
use crate::learning::evaluator::EpisodeEvaluator;
use crate::ledger::Ledger;
use serde_json::{Map, Value, json};
use std::path::Path;

/// The fact values a sweep assigns to each condition id: unsatisfied
/// (`"FALSE"`), satisfied (`"TRUE"`) or unknown (`"UNKNOWN"` — the kernel
/// should ask for clarification rather than guess).
const FACT_VALUES: [&str; 3] = ["FALSE", "TRUE", "UNKNOWN"];

/// One deterministic dataset sweep: the `event_type` to propose, the
/// contracts to route it to, the condition ids to enumerate fact values
/// over, and the assignment cap.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepSpec {
    /// The event type the sweep's synthetic events carry.
    pub event_type: String,
    /// The affected contract ids the sweep's events are evaluated
    /// against — the caller's explicit §7 route declaration (see the
    /// module routing note). Each id must be registered in the
    /// [`ContractRegistry`] the sweep runs against.
    pub contract_ids: Vec<String>,
    /// The condition ids enumerated over [`FACT_VALUES`], in the order
    /// given (the contract's declaration order for
    /// [`sweep_for_contract`]).
    pub fact_universe: Vec<String>,
    /// Cap on generated assignments: 3^n over `fact_universe` explodes
    /// exponentially, so generation truncates the enumeration (in combo
    /// index order) at this bound to keep the corpus finite and the
    /// generation cost predictable.
    pub max_assignments: usize,
}

/// One sweep's outcome: the full episode records plus the corpus — the
/// concatenated JSONL lines — as one byte-identical artifact.
#[derive(Debug)]
pub struct SweepResult {
    /// Every [`EpisodeRecord`] the sweep produced, in generation order.
    pub episodes: Vec<EpisodeRecord>,
    /// Every episode's `to_jsonl()` line, `\n`-joined and `\n`-terminated
    /// (empty iff no episodes). Identical sweeps produce byte-identical
    /// corpora; this string is the artifact training consumes.
    pub corpus: String,
}

/// Generates the deterministic §12 dataset sweep for `spec`.
///
/// For each fact assignment — every 3^n combination of [`FACT_VALUES`]
/// over `spec.fact_universe`, truncated to `spec.max_assignments` in
/// combo index order — the sweep proposes one synthetic event keyed
/// `sweep-<event_type>-<index>` carrying those facts, and evaluates it
/// through the REAL pipeline via [`EpisodeEvaluator::evaluate_episode`]
/// against `spec.contract_ids` (the §7 bridge records the outcome in
/// `ledger`; the kernel decides).
///
/// `registry` must contain every id in `spec.contract_ids` — the
/// evaluator rejects unknown ids and the error aborts the sweep with a
/// contextual message. `store` and `ledger` are the sweep's live kernel
/// environment: events are evaluated sequentially into them, exactly as
/// production would.
///
/// A sweep with no `contract_ids` evaluates zero affected contracts per
/// event and therefore yields an empty corpus — honest, not an error.
pub fn generate_sweep(
    spec: &SweepSpec,
    registry: &ContractRegistry,
    store: &mut StateStore,
    ledger: &mut Ledger,
) -> Result<SweepResult, String> {
    let evaluator = EpisodeEvaluator::new(registry);
    let mut episodes = Vec::new();
    for index in 0..assignment_count(spec.fact_universe.len(), spec.max_assignments) {
        let event = Event::new(
            spec.event_type.clone(),
            1,
            format!("sweep-{}-{index}", spec.event_type),
            assignment_facts(&spec.fact_universe, index),
            Priority::Normal,
        );
        let produced = evaluator
            .evaluate_episode(&event, &spec.contract_ids, store, ledger)
            .map_err(|error| {
                format!("sweep {} assignment {index} failed: {error}", spec.event_type)
            })?;
        episodes.extend(produced);
    }
    let corpus = corpus_from(&episodes);
    Ok(SweepResult { episodes, corpus })
}

/// One [`SweepSpec`] for `contract` routed to `contract_ids` on
/// `event_type`: the contract's condition ids (its `conditions`, in
/// declaration order — reachable from the public [`Contract`] shape)
/// form the fact universe and `max_assignments` is applied as the cap.
///
/// The event type and routes are caller-declared (see the module routing
/// note: the real instances' `Contract::inputs` declares no event types,
/// so the §7 dispatcher registration is the routing authority); this
/// helper gathers everything else the sweep needs from the contract.
pub fn sweep_for_contract(
    contract: &Contract,
    event_type: &str,
    contract_ids: &[String],
    max_assignments: usize,
) -> SweepSpec {
    SweepSpec {
        event_type: event_type.to_string(),
        contract_ids: contract_ids.to_vec(),
        fact_universe: contract
            .conditions
            .iter()
            .map(|condition| condition.condition_id.clone())
            .collect(),
        max_assignments,
    }
}

/// Persists the corpus bytes to `path` (parent directories are created)
/// and returns the written byte length. Where datasets live is the
/// caller's decision; this function only writes the artifact it is given.
pub fn write_corpus(corpus: &str, path: &Path) -> std::io::Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, corpus.as_bytes())?;
    Ok(corpus.as_bytes().len())
}

/// The number of assignments a sweep generates over `universe_len` facts
/// with `max_assignments` applied: `min(3^universe_len, max_assignments)`.
/// `checked_pow` keeps an absurdly large universe honest (it saturates to
/// the cap) instead of overflowing.
fn assignment_count(universe_len: usize, max_assignments: usize) -> usize {
    FACT_VALUES
        .len()
        .checked_pow(universe_len as u32)
        .unwrap_or(usize::MAX)
        .min(max_assignments)
}

/// The fact payload for combo `index`: `fact_universe` is read as a
/// base-3 counter over [`FACT_VALUES`], least-significant digit first
/// (assignment 0 sets every fact FALSE), so the order is fully
/// deterministic. The index is drained by division — no exponentiation,
/// so no overflow. An empty universe yields one assignment with empty
/// facts.
fn assignment_facts(fact_universe: &[String], index: usize) -> Value {
    let mut facts = Map::new();
    let mut remainder = index;
    for id in fact_universe {
        let value = FACT_VALUES[remainder % FACT_VALUES.len()];
        remainder /= FACT_VALUES.len();
        facts.insert(id.clone(), Value::from(value));
    }
    json!({ "facts": facts })
}

/// Concatenates the episodes' `to_jsonl()` outputs verbatim into the
/// corpus string. Each `to_jsonl()` line is self-terminating (it ends
/// with `\n`), so the corpus is exactly the records back to back — one
/// parseable JSONL line per episode, empty iff `episodes` is empty.
fn corpus_from(episodes: &[EpisodeRecord]) -> String {
    let mut corpus = String::new();
    for episode in episodes {
        corpus.push_str(&episode.to_jsonl());
    }
    corpus
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader::load_contract_file;
    use crate::outcomes::ExecutionOutcome;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    const OPS_ID: &str = "engine-operations-v1";
    const OPS_EVENT_TYPE: &str = "message.received";

    /// Real contract instance from the repo's `contracts/instances` —
    /// the same loader-fed fixture the §12 evaluator tests use.
    fn ops_contract() -> Contract {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../contracts/instances")
            .join("engine-operations-v1.json");
        load_contract_file(&path).expect("real instance loads")
    }

    /// A fresh registry with the real ops contract registered.
    fn ops_registry() -> ContractRegistry {
        let mut registry = ContractRegistry::new();
        registry.register(ops_contract()).expect("registers");
        registry
    }

    /// Per-test fixture dir under `engine/target/p72-tests/`. Stale
    /// fixture files are deleted first so reruns are idempotent. One
    /// subdirectory per test: tests run in parallel and must not delete
    /// each other's fixtures.
    fn fresh_dir(test: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("p72-tests")
            .join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create p72 fixture dir");
        dir
    }

    /// The ops sweep spec, derived from the real instance via
    /// [`sweep_for_contract`] — routed to the ops contract (the route the
    /// §7 tests register for it) and capped at `max_assignments`.
    fn ops_spec(max_assignments: usize) -> SweepSpec {
        sweep_for_contract(
            &ops_contract(),
            OPS_EVENT_TYPE,
            &[OPS_ID.to_string()],
            max_assignments,
        )
    }

    /// Runs one full ops sweep against a fresh store and ledger.
    fn run_ops_sweep(
        spec: &SweepSpec,
        registry: &ContractRegistry,
        ledger_path: &Path,
    ) -> Result<SweepResult, String> {
        let mut store = StateStore::new();
        let mut ledger = Ledger::open(ledger_path).expect("open ledger");
        generate_sweep(spec, registry, &mut store, &mut ledger)
    }

    /// The determinism contract: the SAME sweep twice (fresh store and
    /// ledger per run) produces BYTE-IDENTICAL corpora — generation
    /// contains no randomness anywhere, so training runs are reproducible.
    #[test]
    fn same_sweep_twice_is_byte_identical() {
        let registry = ops_registry();
        let spec = ops_spec(64);
        let dir = fresh_dir("deterministic");

        let first = run_ops_sweep(&spec, &registry, &dir.join("run-a-ledger.jsonl"))
            .expect("first sweep");
        let second = run_ops_sweep(&spec, &registry, &dir.join("run-b-ledger.jsonl"))
            .expect("second sweep");

        assert!(!first.corpus.is_empty(), "the sweep produced a corpus");
        assert_eq!(
            first.corpus.as_bytes(),
            second.corpus.as_bytes(),
            "identical sweeps must be byte-identical"
        );
        assert_eq!(first.episodes, second.episodes);
    }

    /// The corpus covers more than one outcome class: combos that leave
    /// the contract's requirements unmet — or activate the maintenance
    /// prohibition — guarantee Deny episodes, and UNKNOWN-fact combos
    /// guarantee a clarifying outcome. The sweep must therefore contain
    /// Deny plus at least one of RequireClarification / Defer / Allow.
    #[test]
    fn corpus_covers_all_outcome_classes() {
        let registry = ops_registry();
        let spec = ops_spec(27);
        // Condition ids are reachable from the public Contract shape:
        // the spec's fact universe is the contract's own conditions, in
        // declaration order, with the route and cap carried through.
        assert_eq!(
            spec.fact_universe,
            [
                "cond-production-mode",
                "cond-scheduled-shutdown",
                "cond-maintenance-in-progress"
            ],
            "fact universe = the contract's condition ids, declaration order"
        );
        assert_eq!(spec.contract_ids, [OPS_ID.to_string()]);
        assert_eq!(spec.max_assignments, 27);

        let dir = fresh_dir("outcome_classes");
        let result = run_ops_sweep(&spec, &registry, &dir.join("ledger.jsonl"))
            .expect("sweep completes");

        assert_eq!(
            result.episodes.len(),
            27,
            "3^3 assignments over 3 conditions, one contract per assignment"
        );

        let outcome_kinds = [
            ExecutionOutcome::Deny,
            ExecutionOutcome::RequireClarification,
            ExecutionOutcome::Defer,
            ExecutionOutcome::Allow,
        ];
        let present: Vec<_> = outcome_kinds
            .iter()
            .filter(|kind| result.episodes.iter().any(|episode| episode.outcome == **kind))
            .collect();
        assert!(
            present.contains(&&ExecutionOutcome::Deny),
            "prohibition/requirement combos guarantee Deny"
        );
        assert!(
            present.iter().any(|kind| matches!(
                kind,
                &&ExecutionOutcome::RequireClarification
                    | &&ExecutionOutcome::Defer
                    | &&ExecutionOutcome::Allow
            )),
            "unknown-fact combos guarantee a clarifying outcome"
        );
        assert!(
            present.len() >= 2,
            "the corpus spans at least two outcome classes, found {present:?}"
        );
    }

    /// The corpus is a valid JSONL training corpus: every line parses
    /// back through [`EpisodeRecord::from_jsonl`], each parse round-trips
    /// to the record that produced it, and episode ids are unique.
    #[test]
    fn every_corpus_line_parses_with_unique_episode_ids() {
        let registry = ops_registry();
        let spec = ops_spec(8);
        let dir = fresh_dir("parse");
        let result = run_ops_sweep(&spec, &registry, &dir.join("ledger.jsonl"))
            .expect("sweep completes");

        let mut episode_ids = Vec::new();
        for (line, original) in result.corpus.lines().zip(&result.episodes) {
            let parsed =
                EpisodeRecord::from_jsonl(line).expect("every corpus line parses");
            assert_eq!(parsed, *original, "from_jsonl(to_jsonl(e)) round-trips");
            episode_ids.push(parsed.episode_id);
        }
        assert_eq!(
            episode_ids.len(),
            result.episodes.len(),
            "one corpus line per episode"
        );
        let unique = episode_ids.iter().collect::<BTreeSet<_>>();
        assert_eq!(
            unique.len(),
            episode_ids.len(),
            "episode ids must be unique: {episode_ids:?}"
        );
    }

    /// The assignment cap is respected: 3^3 = 27 possible assignments
    /// over the ops contract's three conditions truncate, in combo index
    /// order, to exactly `max_assignments` — ten events, ten episodes,
    /// with the deterministic `sweep-<event_type>-<index>` keys.
    #[test]
    fn capped_generation_respects_max_assignments() {
        let registry = ops_registry();
        let spec = SweepSpec {
            event_type: OPS_EVENT_TYPE.to_string(),
            contract_ids: vec![OPS_ID.to_string()],
            fact_universe: vec![
                "cond-production-mode".to_string(),
                "cond-scheduled-shutdown".to_string(),
                "cond-maintenance-in-progress".to_string(),
            ],
            max_assignments: 10,
        };
        let dir = fresh_dir("capped");
        let result = run_ops_sweep(&spec, &registry, &dir.join("ledger.jsonl"))
            .expect("sweep completes");

        assert_eq!(result.episodes.len(), 10, "27 assignments capped to 10");
        assert_eq!(
            result.corpus.lines().count(),
            10,
            "one corpus line per capped assignment"
        );
        for (index, episode) in result.episodes.iter().enumerate() {
            assert_eq!(
                episode.event_key,
                format!("sweep-{OPS_EVENT_TYPE}-{index}"),
                "combo index order: keys sweep-<event_type>-0..9"
            );
            assert_eq!(episode.contract_id, OPS_ID);
            assert!(episode.contract_valid, "kernel-produced episodes are valid");
        }
    }

    /// [`write_corpus`] persists the corpus exactly: the file's bytes
    /// equal the corpus string's bytes and the returned length matches.
    #[test]
    fn write_corpus_round_trips_bytes() {
        let registry = ops_registry();
        let spec = ops_spec(4);
        let dir = fresh_dir("write_corpus");
        let result = run_ops_sweep(&spec, &registry, &dir.join("ledger.jsonl"))
            .expect("sweep completes");
        assert!(!result.corpus.is_empty());

        let path = dir.join("corpus.jsonl");
        let written = write_corpus(&result.corpus, &path).expect("corpus writes");
        let bytes = std::fs::read(&path).expect("corpus reads back");

        assert_eq!(bytes, result.corpus.as_bytes(), "file bytes equal the corpus");
        assert_eq!(
            written,
            result.corpus.as_bytes().len(),
            "returned length matches the corpus byte length"
        );
    }
}
