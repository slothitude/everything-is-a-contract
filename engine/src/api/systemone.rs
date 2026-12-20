//! US1:find (MB half of the Memory Slice): natural-language search over
//! contract instances and the hash-chained ledger.
//!
//! # Matching model (MVP, honest)
//!
//! This is deliberately *lexical* matching: no embeddings, no fuzzy
//! relevance, no semantic similarity. A query matches a candidate source
//! when (a) the whole normalized query appears as a contiguous substring of
//! one of the candidate's text fields ("exact"), or (b) every query term of
//! three or more characters appears somewhere in the candidate's text
//! ("keyword"). Relevance scores are fixed field priorities, not learned
//! weights. Anything this search cannot find, it reports as no result — it
//! never guesses.
//!
//! # Gates applied before and during the search
//!
//! 1. **Verification gate**: the ledger file is verified with
//!    [`Ledger::verify_file`] semantics *first*. If the chain is corrupt,
//!    the search returns [`FindStatus::VerificationFailed`] and searches
//!    nothing — contract instances included — so tampered data is never
//!    silently searched. A missing ledger file is an empty ledger, noted in
//!    the coverage note, not an error.
//! 2. **Retention gate**: contracts whose lifecycle *current* state is
//!    EXPIRED, REVOKED or ARCHIVED are excluded unless
//!    [`FindOptions::include_expired`]; the exclusion count is reported.
//! 3. **Conflict gate**: contract results are grouped by subject meaning;
//!    a group of two or more with no `decision_status` of "accepted"
//!    yields [`FindStatus::Ambiguous`] (results still returned, subjects
//!    named in the coverage note). A group containing an accepted decision
//!    is normal [`FindStatus::Results`]; groups of one, contracts without a
//!    decision status, and ledger records never trigger ambiguity.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::ledger::{Ledger, Record};
use crate::lifecycle::LifecycleState;
use crate::loader::load_contract_file;

/// Relevance credited to an exact match inside a ledger record's `payload`.
/// The contract field priorities are specified (subject 1.0, title 0.8,
/// definitions/evidence 0.6); the ledger payload has no specified priority,
/// so it is graded like other content text, at 0.6.
const LEDGER_PAYLOAD_PRIORITY: f64 = 0.6;

/// How many characters an excerpt may span.
const EXCERPT_MAX_CHARS: usize = 200;

/// How much leading context an excerpt keeps before the first match.
const EXCERPT_LEAD_CHARS: usize = 30;

/// Options for [`us1_find`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FindOptions {
    /// Maximum number of results returned (applied after sorting).
    pub limit: usize,
    /// When false (the default), contracts whose lifecycle current state is
    /// EXPIRED, REVOKED or ARCHIVED are excluded from the search.
    pub include_expired: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        FindOptions {
            limit: 20,
            include_expired: false,
        }
    }
}

/// Overall status of a find.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindStatus {
    /// Normal results.
    Results,
    /// Competing decisions on the same subject with no accepted one; the
    /// results are still returned, the coverage note names the subjects.
    Ambiguous,
    /// Nothing matched (or nothing was left to search).
    NoResults,
    /// The ledger failed hash-chain verification; nothing was searched.
    VerificationFailed,
}

/// Where a result came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    /// A contract instance JSON file.
    Contract,
    /// A ledger JSONL record.
    LedgerRecord,
}

/// How the query matched the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    /// The whole normalized query is a contiguous substring of the matched
    /// field.
    Exact,
    /// Every query term (length ≥ 3) appears somewhere in the candidate
    /// text.
    Keyword,
}

/// One search hit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FindResult {
    /// Stable identifier: `<source_id>::<field_name>`.
    pub result_id: String,
    /// The contract id, or `ledger-seq-<n>` for ledger records.
    pub source_id: String,
    /// Whether this is a contract instance or a ledger record.
    pub source_type: SourceType,
    /// Unix seconds, for ledger records only.
    pub ts_epoch: Option<u64>,
    /// Up to [`EXCERPT_MAX_CHARS`] of the matched field around the first
    /// match. Deliberately a plain slice of the source text (no ellipsis
    /// decoration) so it round-trips as a literal substring of the file.
    pub excerpt: String,
    /// `<source_id> :: <field_name>`.
    pub context: String,
    /// Exact matches use the field priority (subject 1.0, title 0.8,
    /// definitions/evidence/payload 0.6); keyword matches use
    /// `0.5 × matched_terms / total_terms`.
    pub relevance: f64,
    /// Exact or keyword match.
    pub match_kind: MatchKind,
    /// The contract's `decision_status` definition meaning, if declared.
    pub decision_status: Option<String>,
    /// The contract's `subject` definition meaning, if declared.
    pub subject: Option<String>,
    /// For contracts, the instance file path; for ledger records,
    /// `<ledger path>#seq=<n>`.
    pub provenance: String,
}

/// The full outcome of a find: status, results, and an honest coverage
/// note describing what was and was not searched.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FindResponse {
    /// Overall status.
    pub status: FindStatus,
    /// Matching results, sorted by relevance (ties: newest first), at most
    /// `options.limit` of them.
    pub results: Vec<FindResult>,
    /// Human-readable account of the search: ledger verification state,
    /// retention exclusions, unloadable files, ambiguous subjects.
    pub coverage_note: String,
}

/// US1:find — search contract instances in `instances_dir` and ledger
/// records in `ledger_path` for `query`.
///
/// The ledger verification gate runs first: a corrupt chain aborts the
/// whole search with [`FindStatus::VerificationFailed`].
pub fn us1_find(
    query: &str,
    instances_dir: &Path,
    ledger_path: &Path,
    options: FindOptions,
) -> FindResponse {
    let normalized_query = normalize_text(query);
    let terms: Vec<String> = normalized_query
        .split(' ')
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_string)
        .collect();
    let term_refs: Vec<&str> = terms.iter().map(String::as_str).collect();

    let mut notes: Vec<String> = Vec::new();

    // ---------------------------------------------------------------------
    // Gate 1: ledger verification, before anything is searched.
    // ---------------------------------------------------------------------
    let ledger_records: Vec<Record> = if !ledger_path.exists() {
        notes.push(format!(
            "ledger absent (no file at {}); searched contract instances only",
            ledger_path.display()
        ));
        Vec::new()
    } else {
        match Ledger::verify_file(ledger_path) {
            Ok(report) if report.ok => match Ledger::open(ledger_path) {
                Ok(ledger) => {
                    notes.push(format!("ledger verified: {} record(s)", ledger.len()));
                    ledger.records().to_vec()
                }
                Err(e) => return verification_failed(format!("open failed: {e}"), None),
            },
            Ok(report) => return verification_failed(
                "verification reported the chain corrupt".to_string(),
                report.first_bad_seq,
            ),
            Err(e) => return verification_failed(format!("verification error: {e}"), None),
        }
    };

    // ---------------------------------------------------------------------
    // Load contract instances.
    // ---------------------------------------------------------------------
    let mut candidates: Vec<ContractCandidate> = Vec::new();
    let mut unloadable = 0usize;
    if !instances_dir.exists() {
        notes.push(format!("instances dir absent: {}", instances_dir.display()));
    } else if let Ok(entries) = fs::read_dir(instances_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match load_contract_file(&path) {
                Ok(contract) => {
                    let mut subject_meaning = None;
                    let mut decision_status = None;
                    let mut definition_meanings = Vec::new();
                    for definition in &contract.definitions {
                        definition_meanings.push(definition.meaning.clone());
                        if definition.term == "subject" {
                            subject_meaning = Some(definition.meaning.clone());
                        } else if definition.term == "decision_status" {
                            decision_status = Some(definition.meaning.clone());
                        }
                    }
                    candidates.push(ContractCandidate {
                        contract_id: contract.contract_id.clone(),
                        title: contract.title.clone(),
                        subject_meaning,
                        decision_status,
                        definition_meanings,
                        evidence_descriptions: contract
                            .evidence
                            .iter()
                            .map(|item| item.description.clone())
                            .collect(),
                        current_state: contract.lifecycle.current_state,
                        file_path: path,
                    });
                }
                Err(e) => {
                    unloadable += 1;
                    notes.push(format!(
                        "instance file failed to load and was skipped: {}: {e}",
                        path.display()
                    ));
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Gate 2: retention.
    // ---------------------------------------------------------------------
    let mut excluded_by_retention = 0usize;
    let mut retained: Vec<ContractCandidate> = Vec::new();
    for candidate in candidates {
        let expired_like = matches!(
            candidate.current_state,
            LifecycleState::Expired | LifecycleState::Revoked | LifecycleState::Archived
        );
        if expired_like && !options.include_expired {
            excluded_by_retention += 1;
        } else {
            retained.push(candidate);
        }
    }
    notes.push(format!(
        "instances scanned: {} contract(s) searchable{}, {} excluded by retention{}",
        retained.len(),
        if options.include_expired {
            " (include_expired: kept EXPIRED/REVOKED/ARCHIVED too)"
        } else {
            ""
        },
        excluded_by_retention,
        if unloadable > 0 {
            format!(", {unloadable} instance file(s) unloadable (see skipped notes)")
        } else {
            String::new()
        },
    ));

    // ---------------------------------------------------------------------
    // Match contracts.
    // ---------------------------------------------------------------------
    let mut results: Vec<FindResult> = Vec::new();
    for candidate in &retained {
        let mut fields: Vec<TextField<'_>> = Vec::new();
        if let Some(subject) = &candidate.subject_meaning {
            fields.push(TextField {
                name: "subject",
                text: subject,
                priority: 1.0,
            });
        }
        fields.push(TextField {
            name: "title",
            text: &candidate.title,
            priority: 0.8,
        });
        for meaning in &candidate.definition_meanings {
            fields.push(TextField {
                name: "definitions",
                text: meaning,
                priority: 0.6,
            });
        }
        for description in &candidate.evidence_descriptions {
            fields.push(TextField {
                name: "evidence",
                text: description,
                priority: 0.6,
            });
        }
        if let Some((match_kind, relevance, field_name, excerpt)) =
            best_match(&normalized_query, &term_refs, &fields)
        {
            results.push(FindResult {
                result_id: format!("{}::{field_name}", candidate.contract_id),
                source_id: candidate.contract_id.clone(),
                source_type: SourceType::Contract,
                ts_epoch: None,
                excerpt,
                context: format!("{} :: {field_name}", candidate.contract_id),
                relevance,
                match_kind,
                decision_status: candidate.decision_status.clone(),
                subject: candidate.subject_meaning.clone(),
                provenance: candidate.file_path.display().to_string(),
            });
        }
    }

    // ---------------------------------------------------------------------
    // Match ledger records (payload text; no grouping, no retention).
    // ---------------------------------------------------------------------
    for record in &ledger_records {
        let payload_text =
            serde_json::to_string(&record.payload).expect("serialising a Value cannot fail");
        let fields = [TextField {
            name: "payload",
            text: payload_text.as_str(),
            priority: LEDGER_PAYLOAD_PRIORITY,
        }];
        if let Some((match_kind, relevance, field_name, excerpt)) =
            best_match(&normalized_query, &term_refs, &fields)
        {
            let source_id = format!("ledger-seq-{}", record.seq);
            results.push(FindResult {
                result_id: format!("{source_id}::{field_name}"),
                source_id,
                source_type: SourceType::LedgerRecord,
                ts_epoch: Some(record.ts_epoch),
                excerpt,
                context: format!("ledger-seq-{} :: {field_name}", record.seq),
                relevance,
                match_kind,
                decision_status: None,
                subject: None,
                provenance: format!("{}#seq={}", ledger_path.display(), record.seq),
            });
        }
    }

    // ---------------------------------------------------------------------
    // Gate 3: conflicting decisions on one subject.
    // ---------------------------------------------------------------------
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for result in &results {
        if result.source_type != SourceType::Contract {
            continue;
        }
        if let (Some(subject), Some(status)) = (&result.subject, &result.decision_status) {
            groups
                .entry(subject.as_str())
                .or_default()
                .push(status.as_str());
        }
    }
    let ambiguous_subjects: Vec<&str> = groups
        .iter()
        .filter(|(_, statuses)| {
            statuses.len() >= 2 && !statuses.iter().any(|s| s.eq_ignore_ascii_case("accepted"))
        })
        .map(|(subject, _)| *subject)
        .collect();

    let status = if results.is_empty() {
        FindStatus::NoResults
    } else if !ambiguous_subjects.is_empty() {
        FindStatus::Ambiguous
    } else {
        FindStatus::Results
    };
    if !ambiguous_subjects.is_empty() {
        notes.push(format!(
            "ambiguous: subject(s) with multiple competing decisions and no accepted one: {}",
            ambiguous_subjects.join("; ")
        ));
    }
    if status == FindStatus::NoResults {
        notes.push("no candidates matched the query".to_string());
    }

    sort_results(&mut results);
    results.truncate(options.limit);

    FindResponse {
        status,
        results,
        coverage_note: notes.join("; "),
    }
}

/// The verification-gate failure response: nothing searched, first bad seq
/// (when known) reported.
fn verification_failed(detail: String, first_bad_seq: Option<u64>) -> FindResponse {
    let seq_note = match first_bad_seq {
        Some(seq) => format!("first bad seq: {seq}"),
        None => "no specific seq identified".to_string(),
    };
    FindResponse {
        status: FindStatus::VerificationFailed,
        results: Vec::new(),
        coverage_note: format!("ledger chain corrupt ({seq_note}); {detail}; nothing was searched"),
    }
}

/// Sorts by relevance descending; ties by `ts_epoch` descending (contracts,
/// which have none, sort last); then by `source_id` for determinism.
fn sort_results(results: &mut [FindResult]) {
    results.sort_by(|a, b| {
        b.relevance
            .partial_cmp(&a.relevance)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| match (a.ts_epoch, b.ts_epoch) {
                (Some(x), Some(y)) => y.cmp(&x),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.source_id.cmp(&b.source_id))
    });
}

/// Lowercase and collapse whitespace.
fn normalize_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// One searchable text field with its exact-match priority.
struct TextField<'a> {
    name: &'static str,
    text: &'a str,
    priority: f64,
}

/// Finds the best match over `fields`: an exact contiguous-substring match
/// on the highest-priority field wins; otherwise, if every query term
/// appears somewhere in the combined candidate text, a keyword match.
fn best_match<'a>(
    normalized_query: &str,
    terms: &[&str],
    fields: &[TextField<'a>],
) -> Option<(MatchKind, f64, &'static str, String)> {
    // Exact pass, in field-priority order.
    if !normalized_query.is_empty() {
        for field in fields {
            if normalize_text(field.text).contains(normalized_query) {
                let excerpt = excerpt_around(field.text, normalized_query, EXCERPT_MAX_CHARS);
                return Some((MatchKind::Exact, field.priority, field.name, excerpt));
            }
        }
    }
    // Keyword pass: every term must appear somewhere in the candidate text.
    // Partial term matches do not count.
    if !terms.is_empty() {
        let candidate = fields
            .iter()
            .map(|f| normalize_text(f.text))
            .collect::<Vec<_>>()
            .join(" ");
        let matched = terms.iter().filter(|t| candidate.contains(**t)).count();
        if matched == terms.len() {
            let anchor = terms[0];
            let anchor_field = fields
                .iter()
                .find(|f| normalize_text(f.text).contains(anchor));
            let excerpt = match anchor_field {
                Some(field) => excerpt_around(field.text, anchor, EXCERPT_MAX_CHARS),
                None => first_n_chars(
                    fields.first().map(|f| f.text).unwrap_or(""),
                    EXCERPT_MAX_CHARS,
                ),
            };
            let field_name = anchor_field.map_or("candidate", |f| f.name);
            let relevance = 0.5 * (matched as f64 / terms.len() as f64);
            return Some((MatchKind::Keyword, relevance, field_name, excerpt));
        }
    }
    None
}

/// Up to `max_chars` of `text` starting a little before the first
/// case-insensitive occurrence of `needle`. A plain slice — no decoration —
/// so the excerpt stays a literal substring of the source file.
fn excerpt_around(text: &str, needle: &str, max_chars: usize) -> String {
    let lower = text.to_lowercase();
    if let Some(pos) = lower.find(&needle.to_lowercase()) {
        // Byte-window math is only sound when lowercasing preserved length
        // (true for ASCII and most content here); otherwise fall through to
        // a simple prefix.
        if lower.len() == text.len() {
            let start = snap_to_char_boundary(text, pos.saturating_sub(EXCERPT_LEAD_CHARS));
            return text[start..].chars().take(max_chars).collect();
        }
    }
    first_n_chars(text, max_chars)
}

/// Walks a byte index back to the nearest UTF-8 character boundary.
fn snap_to_char_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The first `max_chars` characters of `text`.
fn first_n_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// The searchable facts of one loaded contract instance.
struct ContractCandidate {
    contract_id: String,
    title: String,
    /// Meaning of the definitions entry with `term == "subject"`.
    subject_meaning: Option<String>,
    /// Meaning of the definitions entry with `term == "decision_status"`.
    decision_status: Option<String>,
    /// Every definition meaning (subject and decision_status included).
    definition_meanings: Vec<String>,
    /// Every evidence description.
    evidence_descriptions: Vec<String>,
    /// The lifecycle current state, for the retention gate.
    current_state: LifecycleState,
    file_path: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Kind;
    use crate::outcomes::ExecutionOutcome;
    use serde_json::json;
    use std::fs;

    /// Rust test processes cannot write to `std::env::temp_dir()` on this
    /// machine; fixtures live under the crate's target directory instead.
    fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("find-tests")
    }

    fn fixture_path(name: &str) -> PathBuf {
        let dir = fixture_dir();
        fs::create_dir_all(&dir).expect("create find-tests fixture dir");
        dir.join(name)
    }

    /// A fixture ledger path that does not exist yet: an empty ledger for
    /// the purposes of `us1_find` (no error, just a coverage note).
    fn fresh_ledger(name: &str) -> PathBuf {
        let path = fixture_path(name);
        let _ = fs::remove_file(&path);
        path
    }

    fn synthetic_dir(name: &str) -> PathBuf {
        let dir = fixture_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create synthetic instance dir");
        dir
    }

    fn repo_instances_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances")
    }

    /// A loader-valid memory instance modelled on
    /// `contracts/instances/memory-loop-gate-accepted.json`.
    fn instance_json(
        contract_id: &str,
        title: &str,
        decision_status: &str,
        subject_meaning: &str,
        evidence_text: &str,
    ) -> serde_json::Value {
        json!({
            "contract_id": contract_id,
            "contract_type": "memory",
            "title": title,
            "version": "1.0.0",
            "owner": "us1",
            "parties": [
                { "party_id": "us1", "role": "kernel authority", "name": "US1 Kernel" },
                { "party_id": "user", "role": "principal", "name": "User" }
            ],
            "subject": format!("Memory record: {subject_meaning}."),
            "definitions": [
                { "term": "decision_status", "meaning": decision_status, "defined_by": "us1" },
                { "term": "subject", "meaning": subject_meaning, "defined_by": "us1" }
            ],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [
                { "target_contract_id": "engine-operations-v1", "relationship": "REFERENCES", "note": "References the governing engine operations contract family." }
            ],
            "evidence": [
                { "evidence_id": "ev-find", "description": evidence_text, "source": "file://engine/src/api/systemone.rs", "recorded_at": "2026-12-20T00:00:00Z" }
            ],
            "lifecycle": {
                "current_state": "ACTIVE",
                "history": [
                    { "from": "DRAFT", "to": "REVIEW", "authority": "OWNER", "actor": "us1", "recorded_at": "2026-12-20T15:00:00Z" },
                    { "from": "REVIEW", "to": "APPROVED", "authority": "APPROVER", "actor": "user", "recorded_at": "2026-12-20T15:05:00Z" },
                    { "from": "APPROVED", "to": "ACTIVE", "authority": "OWNER", "actor": "us1", "recorded_at": "2026-12-20T15:10:00Z" }
                ]
            },
            "effective_at": "2026-12-20T15:10:00Z",
            "expires_at": null,
            "revocation": { "revocable": true, "conditions": [], "revoked_at": null, "revoked_by": null, "reason": null },
            "validation": { "requirements": [ { "validator": "schema-conformance", "description": "Validate against contracts/schema/contract.schema.json on every revision.", "evidence_refs": [] } ] }
        })
    }

    fn write_instance(
        dir: &Path,
        file_name: &str,
        contract_id: &str,
        decision_status: &str,
        subject_meaning: &str,
    ) {
        let value = instance_json(
            contract_id,
            &format!("Memory Record: {subject_meaning}"),
            decision_status,
            subject_meaning,
            &format!("Evidence that {subject_meaning} was recorded.",),
        );
        fs::write(
            dir.join(file_name),
            serde_json::to_string_pretty(&value).expect("serialise instance"),
        )
        .expect("write synthetic instance");
    }

    /// A synthetic instance whose lifecycle history ends in a legal
    /// ACTIVE→EXPIRED transition (authority SYSTEM).
    fn write_expired_instance(dir: &Path, file_name: &str) {
        let mut value = instance_json(
            "find-expired-record",
            "Memory Record: Retired sensor calibration protocol",
            "superseded",
            "Retired sensor calibration protocol",
            "Evidence that the retired sensor calibration record was archived by expiry.",
        );
        value["lifecycle"] = json!({
            "current_state": "EXPIRED",
            "history": [
                { "from": "DRAFT", "to": "REVIEW", "authority": "OWNER", "actor": "us1", "recorded_at": "2026-12-20T15:00:00Z" },
                { "from": "REVIEW", "to": "APPROVED", "authority": "APPROVER", "actor": "user", "recorded_at": "2026-12-20T15:05:00Z" },
                { "from": "APPROVED", "to": "ACTIVE", "authority": "OWNER", "actor": "us1", "recorded_at": "2026-12-20T15:10:00Z" },
                { "from": "ACTIVE", "to": "EXPIRED", "authority": "SYSTEM", "actor": "us1", "recorded_at": "2026-12-20T16:00:00Z" }
            ]
        });
        value["effective_at"] = json!("2026-12-01T00:00:00Z");
        value["expires_at"] = json!("2026-12-19T00:00:00Z");
        fs::write(
            dir.join(file_name),
            serde_json::to_string_pretty(&value).expect("serialise instance"),
        )
        .expect("write expired instance");
    }

    #[test]
    fn finds_the_repo_loop_gate_contract_with_accepted_status() {
        let ledger = fresh_ledger("absent-ledger-1.jsonl");
        let response =
            us1_find("loop contract gate", &repo_instances_dir(), &ledger, FindOptions::default());
        assert_eq!(response.status, FindStatus::Results, "{}", response.coverage_note);
        assert!(!response.results.is_empty());
        let top = &response.results[0];
        assert_eq!(top.source_id, "memory-loop-gate-accepted");
        assert_eq!(top.decision_status.as_deref(), Some("accepted"));
        assert_eq!(top.source_type, SourceType::Contract);
        assert_eq!(top.match_kind, MatchKind::Exact);
        assert_eq!(top.subject.as_deref(), Some("Loop Contract gate passed"));
    }

    #[test]
    fn provenance_round_trips_to_a_real_file() {
        let ledger = fresh_ledger("absent-ledger-2.jsonl");
        let response =
            us1_find("loop contract gate", &repo_instances_dir(), &ledger, FindOptions::default());
        assert_eq!(response.status, FindStatus::Results);
        let top = &response.results[0];
        assert_eq!(top.source_id, "memory-loop-gate-accepted");
        let provenance = Path::new(&top.provenance);
        assert!(
            provenance.exists(),
            "provenance must name a real file: {}",
            top.provenance
        );
        let content = fs::read_to_string(provenance).expect("read the provenance file");
        assert!(
            content.contains(&top.excerpt),
            "excerpt {:#?} must be a literal substring of {}",
            top.excerpt,
            top.provenance
        );
    }

    #[test]
    fn finds_ledger_memory_records_with_seq_provenance() {
        let ledger = fresh_ledger("ledger-budget.jsonl");
        {
            let mut gate = Ledger::open(&ledger).expect("open fresh ledger");
            gate.append_memory(
                "us1-kernel",
                ExecutionOutcome::Allow,
                json!({"note": "phase 4 budget approved"}),
            )
            .expect("the ALLOW outcome authorises the memory write");
        }
        let dir = synthetic_dir("ledger-only-instances");
        let response =
            us1_find("phase 4 budget approved", &dir, &ledger, FindOptions::default());
        assert_eq!(response.status, FindStatus::Results, "{}", response.coverage_note);
        assert_eq!(response.results.len(), 1);
        let result = &response.results[0];
        assert_eq!(result.source_type, SourceType::LedgerRecord);
        assert_eq!(result.match_kind, MatchKind::Exact);
        assert!(result.ts_epoch.is_some());
        assert!(
            result.provenance.contains("seq=1"),
            "provenance must name the seq: {}",
            result.provenance
        );
        assert!(result.decision_status.is_none());
        assert!(result.subject.is_none());
    }

    #[test]
    fn same_subject_without_any_accepted_decision_is_ambiguous() {
        let dir = synthetic_dir("ambig-instances");
        write_instance(
            &dir,
            "ambig-proposal.json",
            "find-ambig-proposal",
            "proposal",
            "Quantum flux capacitor alignment protocol",
        );
        write_instance(
            &dir,
            "ambig-rejected.json",
            "find-ambig-rejected",
            "rejected",
            "Quantum flux capacitor alignment protocol",
        );
        let ledger = fresh_ledger("absent-ledger-3.jsonl");
        let response = us1_find(
            "quantum flux capacitor alignment",
            &dir,
            &ledger,
            FindOptions::default(),
        );
        assert_eq!(response.status, FindStatus::Ambiguous);
        assert_eq!(response.results.len(), 2, "results are still returned");
        assert!(
            response.coverage_note.contains("Quantum flux capacitor alignment protocol"),
            "coverage note must name the subject: {}",
            response.coverage_note
        );
    }

    #[test]
    fn accepted_sibling_prevents_ambiguity_and_both_statuses_return() {
        let dir = synthetic_dir("accepted-instances");
        write_instance(
            &dir,
            "acc-accepted.json",
            "find-acc-accepted",
            "accepted",
            "Warp manifold alignment protocol",
        );
        write_instance(
            &dir,
            "acc-superseded.json",
            "find-acc-superseded",
            "superseded",
            "Warp manifold alignment protocol",
        );
        let ledger = fresh_ledger("absent-ledger-4.jsonl");
        let response =
            us1_find("warp manifold alignment", &dir, &ledger, FindOptions::default());
        assert_eq!(response.status, FindStatus::Results);
        assert_eq!(response.results.len(), 2);
        let mut statuses: Vec<&str> = response
            .results
            .iter()
            .filter_map(|r| r.decision_status.as_deref())
            .collect();
        statuses.sort_unstable();
        assert_eq!(statuses, vec!["accepted", "superseded"]);
    }

    #[test]
    fn retention_excludes_expired_contracts_unless_asked() {
        let dir = synthetic_dir("retention-instances");
        write_expired_instance(&dir, "expired-record.json");
        let ledger = fresh_ledger("absent-ledger-5.jsonl");

        let default_response =
            us1_find("retired sensor calibration", &dir, &ledger, FindOptions::default());
        assert_eq!(default_response.status, FindStatus::NoResults);
        assert!(default_response.results.is_empty());
        assert!(
            default_response.coverage_note.contains("excluded"),
            "coverage note must report the retention exclusion: {}",
            default_response.coverage_note
        );

        let include = FindOptions {
            include_expired: true,
            ..FindOptions::default()
        };
        let response = us1_find("retired sensor calibration", &dir, &ledger, include);
        assert_eq!(response.status, FindStatus::Results, "{}", response.coverage_note);
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].source_id, "find-expired-record");
    }

    #[test]
    fn tampered_ledger_blocks_the_search_entirely() {
        let ledger = fresh_ledger("ledger-tamper.jsonl");
        {
            let mut chain = Ledger::open(&ledger).expect("open fresh ledger");
            chain
                .append(
                    Kind::Decision,
                    "us1",
                    ExecutionOutcome::Allow,
                    json!({"payload": "alpha-original"}),
                )
                .expect("append 1");
            chain
                .append(
                    Kind::Outcome,
                    "us1",
                    ExecutionOutcome::Allow,
                    json!({"payload": "beta-original"}),
                )
                .expect("append 2");
        }
        // Corrupt exactly one payload character on disk: the recomputed
        // hash can no longer match, so the chain breaks at seq 1.
        let mut on_disk = fs::read_to_string(&ledger).expect("read ledger file");
        on_disk = on_disk.replacen("alpha-original", "alpha-originam", 1);
        fs::write(&ledger, &on_disk).expect("write tampered ledger file");

        // A contract instance that WOULD match the query if the gate were
        // missing: returning it would mean searching over tampered data.
        let dir = synthetic_dir("tamper-instances");
        write_instance(
            &dir,
            "tamper-canary.json",
            "find-tamper-canary",
            "accepted",
            "alpha searchable canary",
        );

        let response = us1_find("alpha", &dir, &ledger, FindOptions::default());
        assert_eq!(response.status, FindStatus::VerificationFailed);
        assert!(
            response.results.is_empty(),
            "nothing may be searched over tampered data"
        );
        assert!(
            response.coverage_note.contains("first bad seq: 1"),
            "first_bad_seq must be reported: {}",
            response.coverage_note
        );
    }

    #[test]
    fn no_matches_yields_noresults_with_a_coverage_note() {
        let dir = synthetic_dir("empty-instances");
        write_instance(
            &dir,
            "unrelated.json",
            "find-unrelated",
            "accepted",
            "Garden irrigation scheduling protocol",
        );
        let ledger = fresh_ledger("absent-ledger-6.jsonl");
        let response = us1_find(
            "zzqxj wandering mammoth",
            &dir,
            &ledger,
            FindOptions::default(),
        );
        assert_eq!(response.status, FindStatus::NoResults);
        assert!(response.results.is_empty());
        assert!(
            !response.coverage_note.is_empty(),
            "coverage note must explain the empty result: {}",
            response.coverage_note
        );
    }
}
