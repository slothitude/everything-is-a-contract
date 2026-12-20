//! The compile-once contract registry with versioning and dependency-aware
//! staleness (US1-P2B, us1-spec §4).
//!
//! The registry is the storage layer between the compiler
//! ([`crate::contract::compiler`]) and the runtime kernel: it keeps every
//! successfully compiled [`CompiledContract`] together with the exact
//! source [`Contract`] it was compiled from, and serves the *latest*
//! generation of each `contract_id`.
//!
//! # us1-spec §4 mapping
//!
//! - **"Compile once, execute many times."** — registration is keyed by
//!   `(contract_id, compiled_from_hash)`. Registering the same source
//!   twice hits the cache: the stored artifact is returned unchanged, no
//!   second copy is created, and [`ContractRegistry::cache_hits`]
//!   increments.
//! - **"A change to a contract creates a new version and triggers
//!   validation and recompilation of affected dependencies."** — any
//!   source change (a version bump included) changes
//!   `compiled_from_hash`, which registers as a *new generation* while the
//!   old generation remains stored as immutable history. Each artifact
//!   records a snapshot of its declared dependencies' hashes at compile
//!   time; when a dependency's latest generation later differs from that
//!   snapshot, the dependent is reported stale
//!   ([`ContractRegistry::get_stale`]) and can be brought current again
//!   with [`ContractRegistry::revalidate`], which recompiles the stored
//!   source against the new dependency generation.
//! - **"Unchanged contracts retain their compiled representation."** —
//!   artifacts are immutable once stored; a cache hit re-serves the
//!   originally compiled representation without recompiling it into a new
//!   slot, and versions never overwrite each other.
//!
//! # Dependency snapshots
//!
//! References in the IR (`condition_ref`, `invariant_ref`, `clause_ref`)
//! are indices into the arrays of their exact source revision (see the
//! "Reference invariant" in [`crate::contract::ir`]), so every artifact
//! must stay paired with its own source `Contract` — which this registry
//! guarantees. The same pairing discipline extends to *dependencies*: at
//! registration time the registry records, for every declared
//! [`Dependency`](crate::contract::Dependency), the hash of the currently
//! registered latest artifact of that dependency id (`None` when no
//! generation of it is registered). The snapshot lives in a side table
//! keyed by `(contract_id, compiled_from_hash)`; `CompiledContract` itself
//! is never mutated. Staleness is always evaluated against the *current*
//! latest-generation map, so it can never drift from the registry state.

use crate::contract::compiler::compile;
use crate::contract::ir::CompiledContract;
use crate::contract::Contract;
use std::collections::BTreeMap;
use thiserror::Error;

/// Why a contract could not enter the registry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RegistryError {
    /// The contract failed compilation, so nothing was stored (us1-spec
    /// §4: a contract that fails compilation must never become
    /// executable). The compiler error is stringified — the registry
    /// treats the compiler's diagnostics as an opaque message. (The field
    /// is named `detail` rather than `source` because thiserror reserves
    /// `source` for `std::error::Error` causes, which a `String` is not.)
    #[error("contract '{contract_id}' failed to compile and was not registered: {detail}")]
    CompilationFailed {
        /// The contract that failed to compile.
        contract_id: String,
        /// The compiler's diagnostic, as text.
        detail: String,
    },

    /// No generation of this contract id is registered.
    #[error("contract '{contract_id}' is not registered")]
    NotFound {
        /// The id that has no registration.
        contract_id: String,
    },
}

/// One artifact slot: `(contract_id, compiled_from_hash)`. Every source
/// revision is its own slot; a version bump lands in a new slot and the
/// old slot remains stored as immutable history.
type ArtifactKey = (String, String);

/// What the registry stores per artifact slot: the compiled IR, the exact
/// source `Contract` it was compiled from (IR references are indices into
/// that revision's arrays), and the dependency hash snapshot taken at
/// compile time.
#[derive(Debug)]
struct Stored {
    /// The compiled artifact (immutable once stored).
    artifact: CompiledContract,
    /// The exact source revision backing `artifact`.
    source: Contract,
    /// Declared dependency id → hash of that dependency's latest
    /// registered generation at compile time (`None` when the dependency
    /// had no registered generation).
    dependency_snapshot: BTreeMap<String, Option<String>>,
}

/// The outcome of one registration (or revalidation): the artifact now
/// served for the contract, whether it came from the compile-once cache,
/// and which declared dependencies have changed under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Registration {
    /// The compiled artifact for the (latest) generation involved.
    pub artifact: CompiledContract,
    /// `true` when the artifact was served from the compile-once cache
    /// (identical source revision already registered); `false` when the
    /// artifact was freshly compiled and stored as a new generation.
    pub from_cache: bool,
    /// Contract ids this contract declares as dependencies whose currently
    /// registered latest generation differs from the snapshot taken at
    /// compile time. Sorted, duplicate-free.
    pub stale_dependencies: Vec<String>,
}

/// Compile-once storage of compiled contracts with versioning and
/// dependency-aware staleness (us1-spec §4).
///
/// Every successfully registered source revision is kept forever, paired
/// with its artifact; [`ContractRegistry::get`] serves the latest
/// generation of a `contract_id`. A failed compilation never stores
/// anything.
#[derive(Debug, Default)]
pub struct ContractRegistry {
    /// Every stored generation, keyed by `(contract_id,
    /// compiled_from_hash)`.
    artifacts: BTreeMap<ArtifactKey, Stored>,
    /// `contract_id` → `compiled_from_hash` of the latest generation.
    latest: BTreeMap<String, String>,
    /// Registrations served from the cache without storing a new
    /// generation.
    cache_hits: usize,
    /// Registrations (and revalidations) that compiled and stored afresh.
    cache_misses: usize,
}

impl ContractRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Compile `contract` and store it. Compile-first: on a
    /// [`CompileError`](crate::contract::CompileError) nothing is stored
    /// and [`RegistryError::CompilationFailed`] is returned — a failed
    /// contract never becomes executable.
    ///
    /// - Same `(contract_id, compiled_from_hash)` already present → cache
    ///   hit: the *stored* artifact is returned (`from_cache: true`), no
    ///   new generation is created, history is untouched.
    /// - New hash for the id → cache miss: the artifact is stored as the
    ///   latest generation of the id (the previous generation remains
    ///   stored), with a fresh dependency snapshot.
    ///
    /// The one compile per call is what produces the cache key
    /// (`compiled_from_hash`): the registry never re-implements the
    /// compiler's canonical hashing, it keys on the compiler's output.
    pub fn register(&mut self, contract: Contract) -> Result<Registration, RegistryError> {
        let compiled = compile(&contract).map_err(|e| RegistryError::CompilationFailed {
            contract_id: contract.contract_id.clone(),
            detail: e.to_string(),
        })?;
        let key: ArtifactKey = (
            compiled.contract_id.clone(),
            compiled.compiled_from_hash.clone(),
        );

        // Cache hit: identical source revision already registered. Serve
        // the stored artifact; the stored revision — artifact, source and
        // dependency snapshot — is history and stays exactly as it was
        // first registered.
        if self.artifacts.contains_key(&key) {
            self.cache_hits += 1;
            let stale = self.latest_staleness(&key);
            let artifact = self
                .artifacts
                .get(&key)
                .expect("key checked above")
                .artifact
                .clone();
            return Ok(Registration {
                artifact,
                from_cache: true,
                stale_dependencies: stale,
            });
        }

        // Cache miss: a genuinely new source revision. Snapshot the
        // dependency generation *before* this contract becomes latest
        // (its own id moving to a new hash must not affect its snapshot).
        self.cache_misses += 1;
        let dependency_snapshot = self.dependency_snapshot(&contract);
        self.artifacts.insert(
            key.clone(),
            Stored {
                artifact: compiled.clone(),
                source: contract,
                dependency_snapshot,
            },
        );
        self.latest.insert(key.0.clone(), key.1.clone());

        let stale = self.latest_staleness(&key);
        Ok(Registration {
            artifact: compiled,
            from_cache: false,
            stale_dependencies: stale,
        })
    }

    /// The latest registered generation of `contract_id`, if any.
    pub fn get(&self, contract_id: &str) -> Option<&CompiledContract> {
        self.latest_entry(contract_id).map(|stored| &stored.artifact)
    }

    /// The exact source revision behind [`ContractRegistry::get`] — IR
    /// references are indices into this revision's arrays, so a runtime
    /// kernel must interpret the artifact against this source.
    pub fn latest_source(&self, contract_id: &str) -> Option<&Contract> {
        self.latest_entry(contract_id).map(|stored| &stored.source)
    }

    /// Declared dependency ids whose registered latest generation no
    /// longer matches the snapshot taken when the latest artifact of
    /// `contract_id` was compiled. Empty when the id is unregistered or
    /// nothing has drifted.
    pub fn get_stale(&self, contract_id: &str) -> Vec<String> {
        self.latest_entry(contract_id)
            .map(|stored| self.staleness_of(stored))
            .unwrap_or_default()
    }

    /// Recompilation of an affected dependent (us1-spec §4: "triggers
    /// validation and recompilation of affected dependencies"): recompiles
    /// the *stored source* of the latest generation of `contract_id`
    /// against the current dependency generation, refreshing its
    /// dependency snapshot.
    ///
    /// The recompiled bytes are identical (compilation is deterministic
    /// and the source is unchanged), so the artifact slot — and therefore
    /// history — does not move; only the snapshot is brought current,
    /// which clears staleness. Reported as `from_cache: false`: this is a
    /// genuine recompilation (re-resolution and re-validation), not a
    /// cache serve, and it counts as a cache miss.
    pub fn revalidate(&mut self, contract_id: &str) -> Result<Registration, RegistryError> {
        let hash = self
            .latest
            .get(contract_id)
            .ok_or_else(|| RegistryError::NotFound {
                contract_id: contract_id.to_string(),
            })?
            .clone();
        let key: ArtifactKey = (contract_id.to_string(), hash);

        // Clone the stored source out first; compilation must not borrow
        // the registry mutably.
        let source = self
            .artifacts
            .get(&key)
            .ok_or_else(|| RegistryError::NotFound {
                contract_id: contract_id.to_string(),
            })?
            .source
            .clone();

        let compiled = compile(&source).map_err(|e| RegistryError::CompilationFailed {
            contract_id: contract_id.to_string(),
            detail: e.to_string(),
        })?;

        self.cache_misses += 1;
        let dependency_snapshot = self.dependency_snapshot(&source);
        if let Some(stored) = self.artifacts.get_mut(&key) {
            stored.dependency_snapshot = dependency_snapshot;
        }

        let stale = self.latest_staleness(&key);
        Ok(Registration {
            artifact: compiled,
            from_cache: false,
            stale_dependencies: stale,
        })
    }

    /// How many registrations were served from the compile-once cache.
    pub fn cache_hits(&self) -> usize {
        self.cache_hits
    }

    /// How many registrations (and revalidations) compiled afresh.
    pub fn cache_misses(&self) -> usize {
        self.cache_misses
    }

    /// How many artifact generations are stored (every registered source
    /// revision, across all versions of all contracts).
    pub fn len(&self) -> usize {
        self.artifacts.len()
    }

    /// Whether no artifact is stored.
    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty()
    }

    /// The latest-generation slot for `contract_id`, if any.
    fn latest_entry(&self, contract_id: &str) -> Option<&Stored> {
        self.latest
            .get(contract_id)
            .and_then(|hash| self.artifacts.get(&(contract_id.to_string(), hash.clone())))
    }

    /// Snapshot of the dependency generation at compile time: declared
    /// dependency id → hash of its currently registered latest artifact
    /// (`None` when the dependency has no registered generation).
    fn dependency_snapshot(&self, contract: &Contract) -> BTreeMap<String, Option<String>> {
        contract
            .dependencies
            .iter()
            .map(|dependency| {
                (
                    dependency.target_contract_id.clone(),
                    self.latest.get(&dependency.target_contract_id).cloned(),
                )
            })
            .collect()
    }

    /// Dependency ids of `stored` whose snapshot no longer matches the
    /// current latest-generation map. Computed on demand, so it can never
    /// drift from the registry state.
    fn staleness_of(&self, stored: &Stored) -> Vec<String> {
        stored
            .dependency_snapshot
            .iter()
            .filter(|(dependency_id, snapshot)| {
                self.latest.get(dependency_id.as_str()) != snapshot.as_ref()
            })
            .map(|(dependency_id, _)| dependency_id.clone())
            .collect()
    }

    /// Staleness of the artifact slot `key`.
    fn latest_staleness(&self, key: &ArtifactKey) -> Vec<String> {
        self.artifacts
            .get(key)
            .map(|stored| self.staleness_of(stored))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::loader::{load_contract_file, load_contracts_dir};
    use crate::contract::{ConditionReference, Contract};
    use std::path::PathBuf;

    /// The repo's real instance directory (engine/../contracts/instances).
    fn instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances")
    }

    /// A small real instance: memory-loop-gate-accepted, which declares a
    /// dependency on engine-operations-v1 (proven by the compiler tests).
    fn memory_loop_gate() -> Contract {
        load_contract_file(&instances_dir().join("memory-loop-gate-accepted.json"))
            .expect("load memory-loop-gate-accepted.json")
    }

    /// The real dependency target: engine-operations-v1.
    fn engine_operations() -> Contract {
        load_contract_file(&instances_dir().join("engine-operations-v1.json"))
            .expect("load engine-operations-v1.json")
    }

    /// A new version string: increments the last dot-separated numeric
    /// component, appending ".1" when the version has none.
    fn bump_version(version: &str) -> String {
        match version.rsplit_once('.') {
            Some((head, tail)) if tail.parse::<u64>().is_ok() => {
                format!("{head}.{}", tail.parse::<u64>().expect("checked above") + 1)
            }
            _ => format!("{version}.1"),
        }
    }

    /// us1-spec §4: every repo instance registers and is retrievable as
    /// the latest generation of its id.
    #[test]
    fn all_repo_instances_register_and_are_retrievable() {
        let contracts = load_contracts_dir(&instances_dir()).expect("load instances dir");
        assert!(
            contracts.len() >= 8,
            "expected the 8 repo instances, got {}",
            contracts.len()
        );
        let expected = contracts.len();

        let mut registry = ContractRegistry::new();
        for contract in contracts {
            let registration = registry
                .register(contract)
                .unwrap_or_else(|e| panic!("instance must register, got {e}"));
            assert!(!registration.from_cache, "first sight is a miss");
            let artifact = registry
                .get(&registration.artifact.contract_id)
                .expect("just registered");
            assert_eq!(artifact, &registration.artifact);
        }
        assert_eq!(registry.len(), expected);
        assert_eq!(registry.cache_misses(), expected);
        assert_eq!(registry.cache_hits(), 0);
    }

    /// us1-spec §4: "Compile once, execute many times." Registering the
    /// same contract object twice hits the cache and serves the stored
    /// artifact.
    #[test]
    fn registering_the_same_source_twice_compiles_once() {
        let mut registry = ContractRegistry::new();
        let first = registry
            .register(memory_loop_gate())
            .expect("first registration");
        assert!(!first.from_cache);

        let second = registry
            .register(memory_loop_gate())
            .expect("second registration");
        assert!(second.from_cache, "identical source is a cache hit");
        assert_eq!(second.artifact, first.artifact);

        assert_eq!(registry.cache_hits(), 1);
        assert_eq!(registry.cache_misses(), 1);
        assert_eq!(registry.len(), 1, "a hit stores no second copy");
    }

    /// us1-spec §4: a change creates a new version — new hash, new stored
    /// generation — and `get` serves the latest while the old generation
    /// remains stored as immutable history.
    #[test]
    fn a_new_version_is_a_new_generation_and_get_serves_the_latest() {
        let mut registry = ContractRegistry::new();
        let v1 = registry
            .register(memory_loop_gate())
            .expect("register v1");

        let mut bumped = memory_loop_gate();
        bumped.version = bump_version(&bumped.version);
        let v2 = registry.register(bumped).expect("register v2");

        assert!(!v2.from_cache, "a genuinely new source revision is a miss");
        assert_ne!(
            v1.artifact.compiled_from_hash,
            v2.artifact.compiled_from_hash,
            "the version bump changed the source hash"
        );
        assert_eq!(registry.cache_misses(), 2);

        // get() serves the LATEST generation...
        let latest = registry
            .get(&v2.artifact.contract_id)
            .expect("latest generation");
        assert_eq!(latest, &v2.artifact);
        assert_eq!(latest.compiled_from_hash, v2.artifact.compiled_from_hash);
        assert_eq!(latest.version, v2.artifact.version);

        // ...while the previous revision remains stored as history.
        assert_eq!(registry.len(), 2);
    }

    /// us1-spec §4: "a change to a contract ... triggers validation and
    /// recompilation of affected dependencies" — using the repo's real
    /// dependency pair (memory-loop-gate-accepted depends on
    /// engine-operations-v1). B's new generation makes A stale;
    /// revalidating A recompiles (re-resolves against the new dependency
    /// generation), clears staleness and changes no bytes.
    #[test]
    fn dependency_change_marks_dependent_stale_and_revalidation_clears_it() {
        let mut registry = ContractRegistry::new();

        let dependency = registry
            .register(engine_operations())
            .expect("register engine-operations-v1");
        let dependent = registry
            .register(memory_loop_gate())
            .expect("register memory-loop-gate-accepted");
        let dependent_id = dependent.artifact.contract_id.clone();

        // A was compiled against B's current generation: nothing stale.
        assert!(dependent.stale_dependencies.is_empty());
        assert!(registry.get_stale(&dependent_id).is_empty());

        // B changes (new version → new hash): A's snapshot no longer
        // matches the registered latest generation of B.
        let mut bumped = engine_operations();
        bumped.version = bump_version(&bumped.version);
        let new_dependency = registry.register(bumped).expect("register B v2");
        assert!(!new_dependency.from_cache);
        assert_ne!(
            dependency.artifact.compiled_from_hash,
            new_dependency.artifact.compiled_from_hash
        );

        let before = registry.get(&dependent_id).expect("A still latest").clone();
        assert_eq!(
            registry.get_stale(&dependent_id),
            vec!["engine-operations-v1".to_string()],
            "B's change makes its dependent stale"
        );

        // Recompilation of the affected dependent: re-resolves against the
        // new dependency generation — a real compile, not a cache serve —
        // yet the artifact bytes are unchanged and history does not move.
        let revalidated = registry.revalidate(&dependent_id).expect("revalidate A");
        assert!(!revalidated.from_cache);
        assert!(revalidated.stale_dependencies.is_empty());
        assert_eq!(
            revalidated.artifact, before,
            "recompilation re-resolves, it does not mutate history"
        );
        assert!(registry.get_stale(&dependent_id).is_empty());
        assert_eq!(registry.get(&dependent_id), Some(&revalidated.artifact));
        assert_eq!(
            registry.latest_source(&dependent_id).expect("source kept").contract_id,
            dependent_id,
            "the artifact stays paired with its exact source revision"
        );
    }

    /// us1-spec §4: a contract that fails compilation must never become
    /// executable — nothing is stored, and a previously registered
    /// generation of the same id keeps being served.
    #[test]
    fn a_failed_compile_is_never_stored() {
        let mut registry = ContractRegistry::new();
        let good = registry
            .register(memory_loop_gate())
            .expect("good registration");
        assert_eq!(registry.len(), 1);

        let mut broken = memory_loop_gate();
        broken.postconditions.push(ConditionReference {
            condition: "no-such-condition".to_string(),
            description: None,
        });
        let err = registry
            .register(broken)
            .expect_err("a dangling postcondition must not register");
        assert!(
            matches!(
                &err,
                RegistryError::CompilationFailed { contract_id, .. }
                    if contract_id == "memory-loop-gate-accepted"
            ),
            "got: {err:?}"
        );

        // Nothing was stored, and the good generation is still the latest.
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.cache_misses(), 1, "the failed attempt stored nothing");
        assert_eq!(registry.get("memory-loop-gate-accepted"), Some(&good.artifact));
    }

    /// Snapshot consistency: `get_stale` tracks the dependency generation
    /// exactly — empty while current, naming B after B's bump, empty again
    /// after revalidation.
    #[test]
    fn snapshot_consistency_tracks_the_dependency_generation() {
        let mut registry = ContractRegistry::new();
        registry
            .register(engine_operations())
            .expect("register engine-operations-v1");
        let dependent = registry
            .register(memory_loop_gate())
            .expect("register memory-loop-gate-accepted");
        let dependent_id = dependent.artifact.contract_id.clone();
        assert!(
            registry.get_stale(&dependent_id).is_empty(),
            "freshly registered against the current generation"
        );

        let mut bumped = engine_operations();
        bumped.version = bump_version(&bumped.version);
        registry.register(bumped).expect("register engine-operations-v1 v2");
        assert_eq!(
            registry.get_stale(&dependent_id),
            vec!["engine-operations-v1".to_string()],
            "the dependency bump makes the dependent stale"
        );

        registry.revalidate(&dependent_id).expect("revalidate");
        assert!(
            registry.get_stale(&dependent_id).is_empty(),
            "revalidation re-snapshots against the new generation"
        );
    }
}
