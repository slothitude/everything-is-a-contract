//! Boot verification (spec.md §5, §5.1): the Environment Canary in code.
//!
//! The four foundational contracts stay independent: each instance file
//! loads and validates on its own, and the only cross-contract logic —
//! fragment extraction and phrase reconstruction — lives here, in the boot
//! assembler (plan.md Phase 2).
//!
//! The sequence follows spec §5.1 exactly:
//!
//! 1. Load the four contracts from an instances directory.
//! 2. Verify required contract availability.
//! 3. Extract the three canary fragments from the `canary_fragment`
//!    definitions entries.
//! 4. Reconstruct the phrase in Lore → OF-OF Card → Personality order.
//! 5. Compare against the exact expected phrase.
//! 6. Verify the environment capabilities the Environment Canary contract
//!    declares: a check is VERIFIED only with runtime evidence; checks with
//!    no runtime evidence are reported UNVERIFIED, never silently passed
//!    (spec §4.4: an instruction being present does not prove that a
//!    capability is available).
//! 7. Report: on a missing, altered or out-of-order fragment the verdict is
//!    CANARY DEAD and the report says why — the system must never pretend
//!    verification succeeded.
//!
//! If verification succeeds, the first user-visible response begins with
//! the exact phrase ([`BootReport::first_response_prefix`]). The canary
//! checks prompt assembly and contract presence only; it does not prove
//! semantic understanding or behavioural compliance (spec §5.1).

use crate::classes::EXPECTED_CANARY_PHRASE;
use crate::contract::loader::contracts_dir;
use crate::contract::Contract;
use serde::Serialize;
use std::path::Path;

/// The term of the definitions entry carrying a canary fragment (spec §5).
const CANARY_FRAGMENT_TERM: &str = "canary_fragment";

/// The prefix of the environment contract's declared capability checks
/// (spec §4.4): definitions keyed `capability:<name>`.
const CAPABILITY_TERM_PREFIX: &str = "capability:";

/// One required contract slot: its role in the boot, the contract id the
/// slot requires, and the instance file expected to carry it.
struct ContractSlot {
    role: &'static str,
    expected_contract_id: &'static str,
    file_name: &'static str,
}

/// The four required foundational contracts (spec §4), in boot order: the
/// three fragment carriers first, then the Environment Canary (verification
/// only; no fragment).
const CONTRACT_SLOTS: [ContractSlot; 4] = [
    ContractSlot {
        role: "Lore",
        expected_contract_id: "lore-contract-v1",
        file_name: "lore_contract.json",
    },
    ContractSlot {
        role: "OF-OF Card",
        expected_contract_id: "of-of-contract-v1",
        file_name: "of_of_contract.json",
    },
    ContractSlot {
        role: "Personality / Avatar",
        expected_contract_id: "personality-contract-v1",
        file_name: "personality_contract.json",
    },
    ContractSlot {
        role: "Environment Canary",
        expected_contract_id: "environment-canary-v1",
        file_name: "environment_contract.json",
    },
];

/// Number of fragment carriers among [`CONTRACT_SLOTS`] (Lore, OF-OF Card,
/// Personality / Avatar). The Environment Canary verifies but carries no
/// fragment (spec §5).
const FRAGMENT_CARRIERS: usize = 3;

// ---------------------------------------------------------------------------
// Report types (spec §5.1 step 7)
// ---------------------------------------------------------------------------

/// Boot status of one required contract (spec §5.1 steps 1–2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContractLoadState {
    /// Parsed successfully; validation not yet run. This is the intermediate
    /// stage between §5.1's load step and its verify step; a finished report
    /// shows the terminal state ([`ContractLoadState::Validated`],
    /// [`ContractLoadState::Failed`] or [`ContractLoadState::Missing`]).
    Loaded,
    /// Parsed and validated: the required contract is available and intact.
    Validated,
    /// Present but unusable; the detail says why (unreadable, unparsable,
    /// wrong identity, validation failure).
    Failed(String),
    /// The instance file was not found.
    Missing,
}

/// Per-contract boot status, in boot order (Lore, OF-OF Card, Personality /
/// Avatar, Environment Canary).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContractBootStatus {
    /// The role this slot plays in the boot (spec §4).
    pub role: &'static str,
    /// The contract id the slot requires.
    pub expected_contract_id: &'static str,
    /// The instance file the slot was loaded from.
    pub file_name: &'static str,
    pub state: ContractLoadState,
}

/// Status of one declared environment capability check (spec §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CapabilityStatus {
    /// Runtime evidence gathered during this boot demonstrated the check.
    Verified,
    /// No runtime evidence exists at boot. Reported explicitly, never
    /// silently passed (spec §4.4).
    Unverified,
    /// Runtime evidence contradicts the declared capability.
    Failed,
}

/// The result of one declared capability check, with its evidence detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CapabilityResult {
    /// The declared check name, without the `capability:` prefix.
    pub capability: String,
    pub status: CapabilityStatus,
    /// The runtime evidence, or why evidence is absent.
    pub detail: String,
}

/// The canary verdict (spec §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CanaryVerdict {
    /// All four contracts validated and the phrase reconstructed exactly.
    CanaryAlive,
    /// Verification failed; the report says why. The system must not pretend
    /// verification succeeded.
    CanaryDead,
}

impl CanaryVerdict {
    /// Canonical SCREAMING_SNAKE name, matching the serde representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            CanaryVerdict::CanaryAlive => "CANARY_ALIVE",
            CanaryVerdict::CanaryDead => "CANARY_DEAD",
        }
    }
}

/// The boot verification report (spec §5.1 step 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BootReport {
    /// True only when the reconstruction matched the expected phrase exactly.
    pub phrase_ok: bool,
    /// The reconstructed phrase; empty when verification failed.
    pub reconstructed: String,
    /// The exact expected phrase (spec §5).
    pub expected: String,
    /// Per-contract statuses, in boot order.
    pub contracts: Vec<ContractBootStatus>,
    /// Results of the declared environment capability checks (spec §4.4), in
    /// declaration order. Empty when the Environment Canary contract is
    /// absent, since no checks are declared.
    pub capabilities: Vec<CapabilityResult>,
    pub verdict: CanaryVerdict,
    /// Why verification failed; empty when alive.
    pub failure_reasons: Vec<String>,
}

impl BootReport {
    /// The exact first-response prefix: the phrase only when the canary is
    /// alive; empty when dead — the system must not pretend verification
    /// succeeded (spec §5.1).
    pub fn first_response_prefix(&self) -> String {
        match self.verdict {
            CanaryVerdict::CanaryAlive => EXPECTED_CANARY_PHRASE.to_string(),
            CanaryVerdict::CanaryDead => String::new(),
        }
    }

    /// Human-readable report (spec §5.1 step 7): verdict, phrase outcome,
    /// per-contract statuses, capability results and failure reasons.
    pub fn summary(&self) -> String {
        let mut lines = Vec::new();
        lines.push(match self.verdict {
            CanaryVerdict::CanaryAlive => "CANARY ALIVE".to_string(),
            CanaryVerdict::CanaryDead => "CANARY DEAD".to_string(),
        });
        lines.push(format!("phrase_ok: {}", self.phrase_ok));
        lines.push(format!("reconstructed: '{}'", self.reconstructed));
        lines.push(format!("expected: '{}'", self.expected));
        for contract in &self.contracts {
            lines.push(format!(
                "contract {} ({}): {}",
                contract.role,
                contract.file_name,
                state_text(&contract.state)
            ));
        }
        for capability in &self.capabilities {
            lines.push(format!(
                "capability {}: {} — {}",
                capability.capability,
                match capability.status {
                    CapabilityStatus::Verified => "VERIFIED",
                    CapabilityStatus::Unverified => "UNVERIFIED",
                    CapabilityStatus::Failed => "FAILED",
                },
                capability.detail
            ));
        }
        if self.failure_reasons.is_empty() {
            lines.push("failure reasons: none".to_string());
        } else {
            lines.push("failure reasons:".to_string());
            for reason in &self.failure_reasons {
                lines.push(format!("  - {reason}"));
            }
        }
        lines.join("\n")
    }
}

// ---------------------------------------------------------------------------
// Loading (spec §5.1 steps 1–2)
// ---------------------------------------------------------------------------

/// The outcome of loading one instance file.
struct SlotLoad {
    state: ContractLoadState,
    contract: Option<Contract>,
    /// True when the file exists but could not be read (a permission-class
    /// failure, distinct from a missing file). Feeds the `permissions`
    /// capability check.
    read_failed: bool,
    /// True when the file was read successfully. Feeds the `permissions`
    /// capability check.
    read_ok: bool,
}

/// §5.1 step 1: load one contract instance file. Structural validation is
/// deliberately deferred to [`validate_slot`] so the load and verify steps
/// stay distinct.
fn load_slot(dir: &Path, slot: &ContractSlot) -> SlotLoad {
    let path = dir.join(slot.file_name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // A missing file is an availability failure, not a parse error.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return SlotLoad {
                state: ContractLoadState::Missing,
                contract: None,
                read_failed: false,
                read_ok: false,
            };
        }
        Err(e) => {
            return SlotLoad {
                state: ContractLoadState::Failed(format!("read failed: {e}")),
                contract: None,
                read_failed: true,
                read_ok: false,
            };
        }
    };
    let contract: Contract = match serde_json::from_str(&text) {
        Ok(contract) => contract,
        Err(e) => {
            return SlotLoad {
                state: ContractLoadState::Failed(format!("parse failed: {e}")),
                contract: None,
                read_failed: false,
                read_ok: true,
            };
        }
    };
    // Availability means the *required* contract, not just a file: an
    // instance file carrying a different contract id does not satisfy
    // the slot (spec §5.1 step 2).
    if contract.contract_id != slot.expected_contract_id {
        return SlotLoad {
            state: ContractLoadState::Failed(format!(
                "identity mismatch: expected contract id '{}', found '{}'",
                slot.expected_contract_id, contract.contract_id
            )),
            contract: None,
            read_failed: false,
            read_ok: true,
        };
    }
    SlotLoad {
        state: ContractLoadState::Loaded,
        contract: Some(contract),
        read_failed: false,
        read_ok: true,
    }
}

/// §5.1 step 2: validate a loaded contract. A validated contract is
/// available and intact; a validation failure is reported with its reason.
fn validate_slot(load: SlotLoad) -> (ContractLoadState, Option<Contract>) {
    match (load.state, load.contract) {
        (ContractLoadState::Loaded, Some(contract)) => match contract.validate() {
            Ok(()) => (ContractLoadState::Validated, Some(contract)),
            Err(e) => (
                ContractLoadState::Failed(format!("validation failed: {e}")),
                None,
            ),
        },
        (state, contract) => (state, contract),
    }
}

// ---------------------------------------------------------------------------
// Fragments and phrase reconstruction (spec §5, §5.1 steps 3–5)
// ---------------------------------------------------------------------------

/// §5.1 step 3: the fragment a contract carries in its `canary_fragment`
/// definition, if any (spec §5). The Environment Canary carries none.
fn fragment_of(contract: &Contract) -> Option<String> {
    contract
        .definitions
        .iter()
        .find(|d| d.term == CANARY_FRAGMENT_TERM)
        .map(|d| d.meaning.clone())
}

/// Whether `order` visits each fragment carrier exactly once.
fn is_valid_order(order: &[usize; 3]) -> bool {
    let mut seen = [false; FRAGMENT_CARRIERS];
    for &index in order {
        if index >= FRAGMENT_CARRIERS || seen[index] {
            return false;
        }
        seen[index] = true;
    }
    true
}

// ---------------------------------------------------------------------------
// Declared environment capabilities (spec §4.4, §5.1 step 6)
// ---------------------------------------------------------------------------

/// The declared capability check names carried by the Environment Canary
/// contract as `capability:<name>` definitions (spec §4.4), in declaration
/// order.
fn declared_capabilities(environment: &Contract) -> Vec<String> {
    environment
        .definitions
        .iter()
        .filter_map(|d| d.term.strip_prefix(CAPABILITY_TERM_PREFIX))
        .map(|name| name.to_string())
        .collect()
}

/// The runtime evidence gathered during one boot, used to evaluate the
/// declared capability checks. A check is VERIFIED only with runtime
/// evidence; checks with no evidence are UNVERIFIED, never silently passed
/// (spec §4.4).
struct CapabilityEvidence<'a> {
    dir: &'a Path,
    dir_exists: bool,
    dir_readable: bool,
    json_files: usize,
    statuses: &'a [ContractBootStatus],
    /// Present-but-unusable contracts, as "role: detail".
    integrity_failures: &'a [String],
    /// Instance files successfully read during the load step.
    files_read: usize,
    /// Instance files that existed but could not be read.
    read_errors: usize,
    /// The assembled phrase, when reconstruction produced one.
    candidate: Option<&'a str>,
    phrase_ok: bool,
    /// Failure reasons recorded for this boot so far.
    failure_reasons: &'a [String],
}

impl CapabilityEvidence<'_> {
    fn validated_count(&self) -> usize {
        self.statuses
            .iter()
            .filter(|s| s.state == ContractLoadState::Validated)
            .count()
    }
}

/// §5.1 step 6: evaluate one declared capability check against the runtime
/// evidence of this boot. An unknown declared check is reported UNVERIFIED
/// rather than silently passed.
fn evaluate_capability(name: &str, ev: &CapabilityEvidence<'_>) -> CapabilityResult {
    let (status, detail) = match name {
        // Evidence: the load and validation results of this boot.
        "contract_availability" => {
            let validated = ev.validated_count();
            let total = ev.statuses.len();
            if validated == total {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "all {total} foundational contracts loaded and validated from {}",
                        ev.dir.display()
                    ),
                )
            } else {
                let unavailable: Vec<String> = ev
                    .statuses
                    .iter()
                    .filter(|s| s.state != ContractLoadState::Validated)
                    .map(|s| format!("{} ({})", s.role, state_text(&s.state)))
                    .collect();
                (
                    CapabilityStatus::Failed,
                    format!(
                        "{validated}/{total} required contracts not available: {}",
                        unavailable.join(", ")
                    ),
                )
            }
        }
        // Evidence: validation results plus the fragment reconstruction.
        "contract_integrity" => {
            if !ev.integrity_failures.is_empty() {
                (
                    CapabilityStatus::Failed,
                    format!(
                        "present contract(s) failed to load or validate: {}",
                        ev.integrity_failures.join("; ")
                    ),
                )
            } else if ev.validated_count() == ev.statuses.len() {
                if ev.phrase_ok {
                    (
                        CapabilityStatus::Verified,
                        "all four contracts validated and the canary phrase reconstructed exactly"
                            .to_string(),
                    )
                } else {
                    (
                        CapabilityStatus::Failed,
                        format!(
                            "phrase reconstruction mismatch indicates altered or out-of-order fragments (assembled '{}')",
                            ev.candidate.unwrap_or("")
                        ),
                    )
                }
            } else {
                (
                    CapabilityStatus::Unverified,
                    format!(
                        "integrity not fully checkable: {} of {} required contracts absent or unloaded",
                        ev.statuses.len() - ev.validated_count(),
                        ev.statuses.len()
                    ),
                )
            }
        }
        // Evidence: the directory metadata and listing of this boot.
        "runtime_context" => {
            if ev.dir_exists && ev.dir_readable {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "instances directory '{}' exists and is readable",
                        ev.dir.display()
                    ),
                )
            } else if ev.dir_exists {
                (
                    CapabilityStatus::Failed,
                    format!(
                        "instances directory '{}' exists but could not be listed",
                        ev.dir.display()
                    ),
                )
            } else {
                (
                    CapabilityStatus::Failed,
                    format!(
                        "instances directory '{}' does not exist as a directory",
                        ev.dir.display()
                    ),
                )
            }
        }
        // Evidence: the directory listing of this boot.
        "available_files" => {
            if ev.dir_readable {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "directory listing obtained: {} instance JSON file(s) present",
                        ev.json_files
                    ),
                )
            } else {
                (
                    CapabilityStatus::Failed,
                    "directory listing unavailable, so the available files cannot be established"
                        .to_string(),
                )
            }
        }
        // No probe runs at boot: reported UNVERIFIED, never silently passed
        // (spec §4.4: an instruction being present does not prove that a
        // capability is available).
        "available_tools" => (
            CapabilityStatus::Unverified,
            "declared check with no runtime probe at engine boot; a tool inventory cannot be demonstrated"
                .to_string(),
        ),
        // Evidence: the instance file reads of this boot.
        "permissions" => {
            if ev.read_errors > 0 {
                (
                    CapabilityStatus::Failed,
                    format!("{} instance file read(s) failed at boot", ev.read_errors),
                )
            } else if ev.files_read > 0 {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "read access confirmed for {} instance file(s); write access not probed",
                        ev.files_read
                    ),
                )
            } else {
                (
                    CapabilityStatus::Unverified,
                    "no instance file was read, so read permission has no runtime evidence"
                        .to_string(),
                )
            }
        }
        // No probe runs at boot.
        "model_provider_capabilities" => (
            CapabilityStatus::Unverified,
            "no model or provider probe runs at engine boot; declared capability not demonstrated"
                .to_string(),
        ),
        // Limitation records are instructions, not evidence of the current
        // limitation state.
        "known_limitations" => (
            CapabilityStatus::Unverified,
            "limitation records are instructions, not evidence; this boot produced no probe of the current limitation state"
                .to_string(),
        ),
        // Evidence: the deterministic validator ran during this boot.
        "validation_status" => {
            if !ev.integrity_failures.is_empty() {
                (
                    CapabilityStatus::Failed,
                    format!(
                        "deterministic validation rejected: {}",
                        ev.integrity_failures.join("; ")
                    ),
                )
            } else if ev.validated_count() > 0 {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "deterministic validator ran on {} contract(s); all passed",
                        ev.validated_count()
                    ),
                )
            } else {
                (
                    CapabilityStatus::Unverified,
                    "no contract was validated, so the validator produced no runtime evidence"
                        .to_string(),
                )
            }
        }
        // Evidence: this report's own recorded reasons.
        "failure_reporting" => {
            if ev.failure_reasons.is_empty() {
                (
                    CapabilityStatus::Unverified,
                    "no boot failure occurred, so failure reporting has no runtime evidence at this boot"
                        .to_string(),
                )
            } else {
                (
                    CapabilityStatus::Verified,
                    format!(
                        "{} boot problem(s) detected and reported with reasons",
                        ev.failure_reasons.len()
                    ),
                )
            }
        }
        // A declared check with no known probe: honest UNVERIFIED.
        other => (
            CapabilityStatus::Unverified,
            format!(
                "declared check '{other}' has no runtime probe at this boot; reported rather than silently passed"
            ),
        ),
    };
    CapabilityResult {
        capability: name.to_string(),
        status,
        detail,
    }
}

// ---------------------------------------------------------------------------
// The boot assembler (spec §5.1)
// ---------------------------------------------------------------------------

/// Boot verification over an instances directory, in the spec order
/// Lore → OF-OF Card → Personality (spec §5).
pub fn boot_verify(dir: impl AsRef<Path>) -> BootReport {
    boot_verify_with_order(dir, [0, 1, 2])
}

/// Boot verification over the repo's own instances directory, resolved from
/// the crate manifest the same way the contract loader resolves
/// `contracts/` (`CARGO_MANIFEST_DIR`).
pub fn boot_verify_repo() -> BootReport {
    boot_verify(contracts_dir().join("instances"))
}

/// Boot verification with an explicit fragment assembly order over the
/// carrier slots (0 = Lore, 1 = OF-OF Card, 2 = Personality / Avatar).
/// Production boot uses the spec order `[0, 1, 2]` via [`boot_verify`]; the
/// explicit order exists so the out-of-order CANARY DEAD path (spec §5.1)
/// can be exercised and diagnosed.
pub fn boot_verify_with_order(dir: impl AsRef<Path>, order: [usize; 3]) -> BootReport {
    let dir = dir.as_ref();

    // Runtime evidence gathered along the way (feeds the capability checks).
    let dir_exists = std::fs::metadata(dir)
        .map(|meta| meta.is_dir())
        .unwrap_or(false);
    let dir_readable = dir_exists && std::fs::read_dir(dir).is_ok();
    let json_files = if dir_readable {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| {
                        let path = entry.path();
                        path.is_file()
                            && path.extension().and_then(|x| x.to_str()) == Some("json")
                    })
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    // §5.1 step 1: load the four contracts.
    let loads: Vec<SlotLoad> = CONTRACT_SLOTS.iter().map(|slot| load_slot(dir, slot)).collect();
    let files_read = loads.iter().filter(|load| load.read_ok).count();
    let read_errors = loads.iter().filter(|load| load.read_failed).count();

    // §5.1 step 2: verify availability (validate each loaded contract).
    let mut statuses: Vec<ContractBootStatus> = Vec::with_capacity(CONTRACT_SLOTS.len());
    let mut contracts: Vec<Option<Contract>> = Vec::with_capacity(CONTRACT_SLOTS.len());
    let mut integrity_failures: Vec<String> = Vec::new();
    for (slot, load) in CONTRACT_SLOTS.iter().zip(loads.into_iter()) {
        let (state, contract) = validate_slot(load);
        if let ContractLoadState::Failed(detail) = &state {
            integrity_failures.push(format!("{}: {}", slot.role, detail));
        }
        statuses.push(ContractBootStatus {
            role: slot.role,
            expected_contract_id: slot.expected_contract_id,
            file_name: slot.file_name,
            state,
        });
        contracts.push(contract);
    }

    let mut failure_reasons: Vec<String> = Vec::new();

    // Availability reasons.
    for status in &statuses {
        match &status.state {
            ContractLoadState::Validated | ContractLoadState::Loaded => {}
            ContractLoadState::Failed(detail) => {
                failure_reasons.push(format!("{} contract unusable: {}", status.role, detail))
            }
            ContractLoadState::Missing => failure_reasons.push(format!(
                "{} contract is missing (expected instance file '{}')",
                status.role, status.file_name
            )),
        }
    }

    // §5.1 step 3: extract the three fragments from the carriers.
    let mut fragments: [Option<String>; FRAGMENT_CARRIERS] = [None, None, None];
    for (index, contract) in contracts.iter().take(FRAGMENT_CARRIERS).enumerate() {
        if let Some(contract) = contract {
            fragments[index] = fragment_of(contract);
        }
    }
    for (index, fragment) in fragments.iter().enumerate() {
        if fragment.is_none() {
            let role = CONTRACT_SLOTS[index].role;
            if contracts[index].is_some() {
                failure_reasons.push(format!(
                    "{role} contract carries no '{CANARY_FRAGMENT_TERM}' definition, so its fragment is unavailable"
                ));
            } else {
                failure_reasons
                    .push(format!("{role} fragment is unavailable because the contract did not load"));
            }
        }
    }

    // §5.1 step 4: reconstruct the phrase in the declared order.
    let mut candidate: Option<String> = None;
    if !is_valid_order(&order) {
        failure_reasons.push(format!(
            "invalid fragment reconstruction order {order:?}: it must visit each carrier exactly once"
        ));
    } else if fragments.iter().all(Option::is_some) {
        candidate = Some(order.iter().map(|&i| fragments[i].as_deref().unwrap_or("")).collect());
    }

    // §5.1 step 5: compare against the exact expected phrase.
    let phrase_ok = candidate.as_deref() == Some(EXPECTED_CANARY_PHRASE);
    if let Some(assembled) = &candidate {
        if !phrase_ok {
            failure_reasons.push(format!(
                "reconstructed phrase '{assembled}' does not match the expected phrase '{EXPECTED_CANARY_PHRASE}' (a fragment may be altered or the assembly order wrong)"
            ));
        }
    }

    // §5.1 step 6: verify the declared environment capabilities. The checks
    // are *declared* by the Environment Canary contract itself; each is
    // evaluated against the runtime evidence of this boot.
    let declared: Vec<String> = match &contracts[FRAGMENT_CARRIERS] {
        Some(environment) => declared_capabilities(environment),
        None => {
            failure_reasons.push(
                "Environment Canary contract is absent, so no declared capability checks can run"
                    .to_string(),
            );
            Vec::new()
        }
    };
    let evidence = CapabilityEvidence {
        dir,
        dir_exists,
        dir_readable,
        json_files,
        statuses: &statuses,
        integrity_failures: &integrity_failures,
        files_read,
        read_errors,
        candidate: candidate.as_deref(),
        phrase_ok,
        failure_reasons: &failure_reasons,
    };
    let capabilities: Vec<CapabilityResult> = declared
        .iter()
        .map(|name| evaluate_capability(name, &evidence))
        .collect();

    // §5.1 step 7: the verdict. CANARY_ALIVE only when every required
    // contract validated and the phrase reconstructed exactly; otherwise
    // CANARY DEAD with the reasons — never a pretended success.
    let all_validated = statuses
        .iter()
        .all(|status| status.state == ContractLoadState::Validated);
    let verdict = if all_validated && phrase_ok {
        CanaryVerdict::CanaryAlive
    } else {
        if failure_reasons.is_empty() {
            failure_reasons.push("boot verification failed without a specific reason".to_string());
        }
        CanaryVerdict::CanaryDead
    };

    BootReport {
        phrase_ok,
        // The phrase is reported only on a fully successful boot: a dead
        // verdict (e.g. a required contract missing while the surviving
        // fragments still assemble) must never let the report pretend
        // verification succeeded (spec §5.1).
        reconstructed: if verdict == CanaryVerdict::CanaryAlive {
            candidate.unwrap_or_default()
        } else {
            String::new()
        },
        expected: EXPECTED_CANARY_PHRASE.to_string(),
        contracts: statuses,
        capabilities,
        verdict,
        failure_reasons,
    }
}

/// Human-readable text of a load state, used in summaries and details.
fn state_text(state: &ContractLoadState) -> String {
    match state {
        ContractLoadState::Loaded => "loaded, not validated".to_string(),
        ContractLoadState::Validated => "validated".to_string(),
        ContractLoadState::Failed(detail) => format!("failed ({detail})"),
        ContractLoadState::Missing => "missing".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The repo instances directory: read-only source for temp copies. The
    /// repo instance files are never modified by these tests.
    fn repo_instances_dir() -> PathBuf {
        contracts_dir().join("instances")
    }

    static TEMP_DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// The root directory for boot-test temp copies: `std::env::temp_dir()`
    /// by default. On environments where the test process is denied writes
    /// there (this machine: os error 5 for Rust processes), the crate's
    /// git-ignored `target/` directory is the fallback. Either way the area
    /// is disposable build/test output and the repo instance files are
    /// never modified.
    fn temp_test_root() -> PathBuf {
        let os_temp = std::env::temp_dir().join("eic-boot-tests");
        if fs::create_dir_all(&os_temp).is_ok() {
            return os_temp;
        }
        let fallback =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("boot-tests");
        fs::create_dir_all(&fallback).unwrap_or_else(|e| {
            panic!(
                "cannot create a temp test root: '{}' denied and '{}' failed: {e}",
                os_temp.display(),
                fallback.display()
            )
        });
        fallback
    }

    /// A unique temp directory for negative boot tests (spec §5.1 CANARY
    /// DEAD paths), under [`temp_test_root`].
    fn unique_temp_dir(label: &str) -> PathBuf {
        let n = TEMP_DIR_COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let dir = temp_test_root().join(format!(
            "eic-boot-test-{}-{label}-{n}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)
            .unwrap_or_else(|e| panic!("create temp dir {}: {e}", dir.display()));
        dir
    }

    /// Copy the given instance files from the repo into `dir`.
    fn copy_instances(dir: &Path, file_names: &[&str]) {
        for name in file_names {
            let source = repo_instances_dir().join(name);
            let target = dir.join(name);
            fs::copy(&source, &target)
                .unwrap_or_else(|e| panic!("copy {name} into temp dir failed: {e}"));
        }
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    fn status_of<'a>(report: &'a BootReport, role: &str) -> &'a ContractBootStatus {
        report
            .contracts
            .iter()
            .find(|status| status.role == role)
            .unwrap_or_else(|| panic!("no boot status for role {role}"))
    }

    fn capability_of<'a>(report: &'a BootReport, name: &str) -> &'a CapabilityResult {
        report
            .capabilities
            .iter()
            .find(|capability| capability.capability == name)
            .unwrap_or_else(|| panic!("no capability result for {name}"))
    }

    const ALL_FOUR: [&str; 4] = [
        "lore_contract.json",
        "of_of_contract.json",
        "personality_contract.json",
        "environment_contract.json",
    ];

    /// §5.1 alive path over the real repo instances: all four contracts
    /// validate, the phrase reconstructs exactly, and every declared
    /// capability is reported explicitly — VERIFIED with evidence or
    /// UNVERIFIED with a reason, never a silent pass.
    #[test]
    fn alive_path_over_repo_instances() {
        let report = boot_verify_repo();
        assert_eq!(report.verdict, CanaryVerdict::CanaryAlive);
        assert!(report.phrase_ok);
        assert_eq!(report.reconstructed, "supercalifragilisticexpialidocious");
        assert_eq!(report.expected, "supercalifragilisticexpialidocious");
        assert_eq!(
            report.first_response_prefix(),
            "supercalifragilisticexpialidocious"
        );
        assert!(
            report.failure_reasons.is_empty(),
            "reasons: {:?}",
            report.failure_reasons
        );
        for contract in &report.contracts {
            assert_eq!(
                contract.state,
                ContractLoadState::Validated,
                "role {}",
                contract.role
            );
        }

        // All ten §4.4 checks are declared by the environment contract and
        // every one is reported with a detail.
        assert_eq!(report.capabilities.len(), 10);
        for name in [
            "contract_availability",
            "contract_integrity",
            "runtime_context",
            "available_files",
            "available_tools",
            "permissions",
            "model_provider_capabilities",
            "known_limitations",
            "validation_status",
            "failure_reporting",
        ] {
            let capability = capability_of(&report, name);
            assert!(
                matches!(
                    capability.status,
                    CapabilityStatus::Verified | CapabilityStatus::Unverified
                ),
                "{name} must not be FAILED on the alive path: {capability:?}"
            );
            assert!(!capability.detail.is_empty(), "{name} must carry a detail");
        }
        // Checks with runtime evidence are VERIFIED...
        for name in [
            "contract_availability",
            "contract_integrity",
            "runtime_context",
            "available_files",
            "permissions",
            "validation_status",
        ] {
            assert_eq!(
                capability_of(&report, name).status,
                CapabilityStatus::Verified,
                "{name}"
            );
        }
        // ...and checks with no runtime evidence are UNVERIFIED, not passed.
        for name in [
            "available_tools",
            "model_provider_capabilities",
            "known_limitations",
            "failure_reporting",
        ] {
            assert_eq!(
                capability_of(&report, name).status,
                CapabilityStatus::Unverified,
                "{name}"
            );
        }
        assert!(report.summary().contains("CANARY ALIVE"));
    }

    /// Missing Lore instance → CANARY DEAD, with the reason reported and no
    /// pretended success.
    #[test]
    fn missing_lore_instance_is_canary_dead() {
        let dir = unique_temp_dir("missing-lore");
        copy_instances(
            &dir,
            &["of_of_contract.json", "personality_contract.json", "environment_contract.json"],
        );

        let report = boot_verify(&dir);
        assert_eq!(report.verdict, CanaryVerdict::CanaryDead);
        assert!(!report.phrase_ok);
        assert!(report.reconstructed.is_empty());
        assert!(report.first_response_prefix().is_empty());
        assert_eq!(status_of(&report, "Lore").state, ContractLoadState::Missing);
        assert!(
            report
                .failure_reasons
                .iter()
                .any(|reason| reason.contains("Lore") && reason.contains("missing")),
            "reasons: {:?}",
            report.failure_reasons
        );
        assert_eq!(
            capability_of(&report, "contract_availability").status,
            CapabilityStatus::Failed
        );
        cleanup(&dir);
    }

    /// An altered OF-OF fragment (wrong case) → CANARY DEAD, even though the
    /// altered contract still validates: the fragment is content, so the
    /// canary detects the alteration through the phrase, not through
    /// structural validation.
    #[test]
    fn altered_of_of_fragment_is_canary_dead() {
        let dir = unique_temp_dir("altered-of-of");
        copy_instances(&dir, &ALL_FOUR);
        let path = dir.join("of_of_contract.json");
        let text = fs::read_to_string(&path).expect("read temp copy");
        let altered = text.replace("\"gilisticexpia\"", "\"Gilisticexpia\"");
        assert_ne!(text, altered, "the fragment value must appear in the file");
        fs::write(&path, altered).expect("write altered temp copy");

        let report = boot_verify(&dir);
        assert_eq!(report.verdict, CanaryVerdict::CanaryDead);
        assert!(!report.phrase_ok);
        assert!(report.reconstructed.is_empty());
        assert!(report.first_response_prefix().is_empty());
        assert_eq!(
            status_of(&report, "OF-OF Card").state,
            ContractLoadState::Validated
        );
        assert!(
            report
                .failure_reasons
                .iter()
                .any(|reason| reason.contains("does not match")),
            "reasons: {:?}",
            report.failure_reasons
        );
        assert_eq!(
            capability_of(&report, "contract_integrity").status,
            CapabilityStatus::Failed
        );
        cleanup(&dir);
    }

    /// Out-of-order reconstruction (Personality → Lore → OF-OF) → mismatch →
    /// CANARY DEAD, while the same instances assemble alive in the spec
    /// order — proving only the order changed.
    #[test]
    fn out_of_order_reconstruction_is_canary_dead() {
        let dir = unique_temp_dir("out-of-order");
        copy_instances(&dir, &ALL_FOUR);

        let report = boot_verify_with_order(&dir, [2, 0, 1]);
        assert_eq!(report.verdict, CanaryVerdict::CanaryDead);
        assert!(!report.phrase_ok);
        assert!(report.reconstructed.is_empty());
        assert!(report.first_response_prefix().is_empty());
        assert!(
            report
                .failure_reasons
                .iter()
                .any(|reason| reason.contains("does not match")),
            "reasons: {:?}",
            report.failure_reasons
        );

        let ordered = boot_verify(&dir);
        assert_eq!(ordered.verdict, CanaryVerdict::CanaryAlive);
        cleanup(&dir);
    }

    /// Missing Environment Canary contract → CANARY DEAD, and no declared
    /// capability checks can run — which is itself reported rather than
    /// silently passed.
    #[test]
    fn missing_environment_contract_is_canary_dead() {
        let dir = unique_temp_dir("missing-environment");
        copy_instances(
            &dir,
            &["lore_contract.json", "of_of_contract.json", "personality_contract.json"],
        );

        let report = boot_verify(&dir);
        assert_eq!(report.verdict, CanaryVerdict::CanaryDead);
        // The three surviving fragments still assemble the phrase, so
        // phrase_ok is true — the boot fails on availability of the
        // required Environment Canary contract, not on the phrase. The dead
        // verdict suppresses the phrase everywhere it could be mistaken for
        // success (spec §5.1).
        assert!(report.phrase_ok);
        assert!(report.reconstructed.is_empty());
        assert!(report.first_response_prefix().is_empty());
        assert_eq!(
            status_of(&report, "Environment Canary").state,
            ContractLoadState::Missing
        );
        assert!(
            report.capabilities.is_empty(),
            "no declared checks exist without the environment contract"
        );
        assert!(
            report
                .failure_reasons
                .iter()
                .any(|reason| reason.contains("Environment Canary")),
            "reasons: {:?}",
            report.failure_reasons
        );
        cleanup(&dir);
    }

    /// The three repo fragments concatenate to the exact expected phrase in
    /// the spec order (spec §5 fragments table).
    #[test]
    fn repo_fragments_reconstruct_the_exact_phrase() {
        let mut fragments: Vec<String> = Vec::new();
        for file_name in ["lore_contract.json", "of_of_contract.json", "personality_contract.json"] {
            let contract = crate::contract::loader::load_contract_file(
                &repo_instances_dir().join(file_name),
            )
            .unwrap_or_else(|e| panic!("{file_name} must load: {e}"));
            fragments.push(
                fragment_of(&contract)
                    .unwrap_or_else(|| panic!("{file_name} must carry a canary fragment")),
            );
        }
        assert_eq!(
            fragments.concat(),
            EXPECTED_CANARY_PHRASE,
            "fragments: {fragments:?}"
        );
    }

    /// Every declared check name in the environment contract is one the
    /// boot verifier knows how to report on; an unknown declared name would
    /// come back UNVERIFIED, never silently passed.
    #[test]
    fn every_declared_capability_is_reported() {
        let report = boot_verify_repo();
        let environment = crate::contract::loader::load_contract_file(
            &repo_instances_dir().join("environment_contract.json"),
        )
        .expect("environment contract loads");
        let declared = declared_capabilities(&environment);
        assert_eq!(declared.len(), report.capabilities.len());
        for name in &declared {
            assert!(
                report.capabilities.iter().any(|c| &c.capability == name),
                "declared check {name} has no result"
            );
        }
    }
}
