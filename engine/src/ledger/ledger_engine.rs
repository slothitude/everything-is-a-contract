//! Ledger engine (us1-spec §13): the append-only, hash-chained JSONL
//! record store and the memory-write gate.
//!
//! # File format
//!
//! The ledger is a UTF-8 JSONL file: one JSON object per line, with these
//! fields:
//!
//! | field       | meaning |
//! |-------------|---------|
//! | `seq`       | `u64`, from 1, increasing by exactly 1 per record |
//! | `ts_epoch`  | `u64` Unix seconds at append time |
//! | `kind`      | [`Kind`] variant name: `"MemoryWrite"`, `"Decision"`, `"Action"`, `"Approval"`, `"ContractChange"`, `"Verification"`, `"Failure"`, `"Outcome"` |
//! | `authority` | non-empty string naming who acts |
//! | `outcome`   | [`ExecutionOutcome`], serde SCREAMING_SNAKE_CASE: `"ALLOW"`, `"DENY"`, `"REQUIRE_APPROVAL"`, `"REQUIRE_CLARIFICATION"`, `"DEFER"`, `"ESCALATE"`, `"RETRY"`, `"ABORT"` |
//! | `payload`   | arbitrary JSON carrying the record's substance |
//! | `prev_hash` | the previous record's `hash`; sixty-four `'0'` characters for seq 1 ([`GENESIS_PREV_HASH`]) |
//! | `hash`      | lowercase hex SHA-256 over the canonical JSON of every field except `hash` |
//!
//! # Chain rule
//!
//! `hash = SHA-256(canonical JSON bytes of {seq, ts_epoch, kind, authority,
//! outcome, payload, prev_hash})`. The canonical bytes are produced by
//! serialising the fields through a `serde_json::Value`: with serde_json's
//! default features its object form is a `BTreeMap`, so keys are emitted in
//! sorted order regardless of how the value was constructed — the encoding
//! is deterministic across processes and platforms. Each record's
//! `prev_hash` is the previous record's `hash`, which makes the file
//! tamper-evident: editing any earlier line changes its recomputed hash and
//! breaks the chain from there on.
//!
//! # The memory-write gate
//!
//! [`Ledger::append_memory`] is the pre-kernel form of "models propose; the
//! kernel authorises": a memory write proceeds only on
//! [`ExecutionOutcome::Allow`]; any other outcome yields
//! [`LedgerError::UnauthorizedWrite`] and nothing is written.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::outcomes::ExecutionOutcome;

/// `prev_hash` of the first record: sixty-four `'0'` characters.
pub const GENESIS_PREV_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// What kind of event a ledger record captures. The serde representation is
/// the variant name verbatim (`"MemoryWrite"`, `"Decision"`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// A kernel-authorised write into memory.
    MemoryWrite,
    /// A decision being recorded.
    Decision,
    /// An action being taken.
    Action,
    /// An approval granted.
    Approval,
    /// A contract change being recorded.
    ContractChange,
    /// A verification result.
    Verification,
    /// A failure being recorded.
    Failure,
    /// An execution outcome being recorded.
    Outcome,
}

/// One append-only ledger record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Position in the chain, from 1, increasing by exactly 1.
    pub seq: u64,
    /// Unix seconds at append time.
    pub ts_epoch: u64,
    /// What kind of event this is.
    pub kind: Kind,
    /// Who acts; never empty.
    pub authority: String,
    /// The kernel outcome attached to the event.
    pub outcome: ExecutionOutcome,
    /// The record's substance.
    pub payload: serde_json::Value,
    /// The previous record's `hash`, or [`GENESIS_PREV_HASH`] for seq 1.
    pub prev_hash: String,
    /// SHA-256 (lowercase hex) over the canonical JSON of every other field.
    pub hash: String,
}

/// All errors produced by the ledger.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// A memory write was attempted without an ALLOW outcome: models
    /// propose, the kernel authorises, and the ledger refuses to record a
    /// write the kernel did not authorise.
    #[error(
        "unauthorised memory write by '{authority}': outcome {} is not ALLOW",
        outcome.as_str()
    )]
    UnauthorizedWrite {
        /// Who attempted the write.
        authority: String,
        /// The non-ALLOW outcome that was refused.
        outcome: ExecutionOutcome,
    },

    /// A record's `prev_hash` does not match the previous record's `hash`.
    #[error("chain mismatch at seq {seq}: expected prev_hash {expected_prev}, found {actual_prev}")]
    ChainMismatch {
        /// Position of the broken link.
        seq: u64,
        /// The `prev_hash` the chain requires at this position.
        expected_prev: String,
        /// The `prev_hash` the record actually carries.
        actual_prev: String,
    },

    /// A line failed to parse, or its stored `hash` does not match the
    /// recomputed hash of its fields.
    #[error("corrupt record at seq {seq}: {detail}")]
    CorruptRecord {
        /// Position of the corrupt record.
        seq: u64,
        /// What exactly is wrong with it.
        detail: String,
    },

    /// An append named no authority.
    #[error("authority must be a non-empty string")]
    EmptyAuthority,

    /// The system clock is before the Unix epoch, so no `ts_epoch` can be
    /// assigned.
    #[error("system clock is before the Unix epoch: {0}")]
    Clock(String),

    /// Filesystem failure while reading or appending the ledger file.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON parsing or serde rejection while reading a ledger line.
    #[error("JSON/serde error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Result of verifying a hash chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainReport {
    /// Number of records examined.
    pub records: usize,
    /// Seq of the first record that fails hash or link verification, if any.
    pub first_bad_seq: Option<u64>,
    /// True when every examined record's hash and link verify.
    pub ok: bool,
}

/// SHA-256 of `bytes`, as lowercase hex (64 characters).
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{:02x}", byte);
    }
    hex
}

/// Canonical JSON bytes of every field that determines a record's `hash`:
/// all fields except `hash`, serialised through a `serde_json::Value` so
/// that object keys are emitted in `BTreeMap` (sorted) order. See the
/// module docs for why this is deterministic.
pub fn canonical_record_bytes(record: &Record) -> Vec<u8> {
    let value = json!({
        "seq": record.seq,
        "ts_epoch": record.ts_epoch,
        "kind": record.kind,
        "authority": record.authority,
        "outcome": record.outcome,
        "payload": record.payload,
        "prev_hash": record.prev_hash,
    });
    serde_json::to_vec(&value).expect("serialising a Value cannot fail")
}

/// Recomputes the `hash` a record must carry.
fn hash_record(record: &Record) -> String {
    sha256_hex(&canonical_record_bytes(record))
}

/// Recomputes every hash and link over `records` and reports the first
/// failure, if any.
fn audit_chain(records: &[Record]) -> ChainReport {
    let mut prev_hash = GENESIS_PREV_HASH.to_string();
    for (index, record) in records.iter().enumerate() {
        let seq = index as u64 + 1;
        let link_ok = record.seq == seq && record.prev_hash == prev_hash;
        let hash_ok = record.hash == hash_record(record);
        if !link_ok || !hash_ok {
            return ChainReport {
                records: records.len(),
                first_bad_seq: Some(seq),
                ok: false,
            };
        }
        prev_hash = record.hash.clone();
    }
    ChainReport {
        records: records.len(),
        first_bad_seq: None,
        ok: true,
    }
}

/// An append-only, hash-chained JSONL ledger backed by one file.
#[derive(Debug, Clone)]
pub struct Ledger {
    path: PathBuf,
    records: Vec<Record>,
}

impl Ledger {
    /// Loads the ledger file at `path` and verifies the whole chain,
    /// refusing a corrupt file with a typed error. A path that does not
    /// exist yet opens an empty ledger; the file is created by the first
    /// append. Use [`Ledger::verify_file`] to inspect a chain that may be
    /// corrupt without refusing it.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Ledger, LedgerError> {
        let path = path.as_ref().to_path_buf();
        let mut records: Vec<Record> = Vec::new();
        if path.exists() {
            let content = fs::read_to_string(&path)?;
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let seq = records.len() as u64 + 1;
                let record: Record = serde_json::from_str(line)
                    .map_err(|e| LedgerError::CorruptRecord {
                        seq,
                        detail: e.to_string(),
                    })?;
                if record.seq != seq {
                    return Err(LedgerError::CorruptRecord {
                        seq,
                        detail: format!(
                            "record declares seq {}, but its position in the file is {seq}",
                            record.seq
                        ),
                    });
                }
                let expected_prev = records
                    .last()
                    .map(|r| r.hash.clone())
                    .unwrap_or_else(|| GENESIS_PREV_HASH.to_string());
                if record.prev_hash != expected_prev {
                    return Err(LedgerError::ChainMismatch {
                        seq,
                        expected_prev,
                        actual_prev: record.prev_hash,
                    });
                }
                let recomputed = hash_record(&record);
                if recomputed != record.hash {
                    return Err(LedgerError::CorruptRecord {
                        seq,
                        detail: format!(
                            "stored hash {} does not match recomputed hash {recomputed}",
                            record.hash
                        ),
                    });
                }
                records.push(record);
            }
        }
        Ok(Ledger { path, records })
    }

    /// Appends one record, assigning `seq`, `ts_epoch`, `prev_hash` and
    /// `hash`, writing the JSON line to disk, and returning the stored
    /// record.
    pub fn append(
        &mut self,
        kind: Kind,
        authority: &str,
        outcome: ExecutionOutcome,
        payload: serde_json::Value,
    ) -> Result<Record, LedgerError> {
        if authority.trim().is_empty() {
            return Err(LedgerError::EmptyAuthority);
        }
        let ts_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| LedgerError::Clock(e.to_string()))?
            .as_secs();
        let mut record = Record {
            seq: self.records.len() as u64 + 1,
            ts_epoch,
            kind,
            authority: authority.to_string(),
            outcome,
            payload,
            prev_hash: self
                .records
                .last()
                .map(|r| r.hash.clone())
                .unwrap_or_else(|| GENESIS_PREV_HASH.to_string()),
            hash: String::new(),
        };
        record.hash = hash_record(&record);
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{}", serde_json::to_string(&record)?)?;
        self.records.push(record.clone());
        Ok(record)
    }

    /// THE KERNEL GATE: appends a [`Kind::MemoryWrite`] record and proceeds
    /// only on [`ExecutionOutcome::Allow`]. Any other outcome is refused
    /// with [`LedgerError::UnauthorizedWrite`] and nothing is written —
    /// the pre-kernel form of "models propose; the kernel authorises".
    pub fn append_memory(
        &mut self,
        authority: &str,
        outcome: ExecutionOutcome,
        payload: serde_json::Value,
    ) -> Result<Record, LedgerError> {
        if !matches!(outcome, ExecutionOutcome::Allow) {
            return Err(LedgerError::UnauthorizedWrite {
                authority: authority.to_string(),
                outcome,
            });
        }
        self.append(Kind::MemoryWrite, authority, outcome, payload)
    }

    /// Recomputes every hash and link over the records held in memory.
    pub fn verify_chain(&self) -> Result<ChainReport, LedgerError> {
        Ok(audit_chain(&self.records))
    }

    /// Verifies the chain stored in `path` without keeping a [`Ledger`]. A
    /// missing file is a clean [`LedgerError::Io`]; a line that fails to
    /// parse is reported through `first_bad_seq` rather than an error.
    pub fn verify_file<P: AsRef<Path>>(path: P) -> Result<ChainReport, LedgerError> {
        let content = fs::read_to_string(path.as_ref())?;
        let mut records: Vec<Record> = Vec::new();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<Record>(line) {
                Ok(record) => records.push(record),
                Err(_) => {
                    let seq = records.len() as u64 + 1;
                    return Ok(ChainReport {
                        records: records.len(),
                        first_bad_seq: Some(seq),
                        ok: false,
                    });
                }
            }
        }
        Ok(audit_chain(&records))
    }

    /// All records, in seq order.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Iterates over the records in seq order.
    pub fn iter(&self) -> std::slice::Iter<'_, Record> {
        self.records.iter()
    }

    /// Every record of the given `kind`.
    pub fn filter(&self, kind: Kind) -> Vec<&Record> {
        self.records.iter().filter(|r| r.kind == kind).collect()
    }

    /// Number of records.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// True when the ledger holds no records.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The backing JSONL file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Rust test processes cannot write to `std::env::temp_dir()` on this
    /// machine; fixtures live under the crate's target directory instead.
    fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("ledger-tests")
    }

    fn fixture_path(name: &str) -> PathBuf {
        let dir = fixture_dir();
        std::fs::create_dir_all(&dir).expect("create ledger-tests fixture dir");
        dir.join(name)
    }

    /// A fixture path that does not exist yet.
    fn fresh(name: &str) -> PathBuf {
        let path = fixture_path(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn genesis_prev_hash_is_sixty_four_zeros() {
        assert_eq!(GENESIS_PREV_HASH.len(), 64);
        assert!(GENESIS_PREV_HASH.bytes().all(|b| b == b'0'));
    }

    #[test]
    fn genesis_and_three_appends_form_a_verified_chain() {
        let path = fresh("chain-basic.jsonl");
        let mut ledger = Ledger::open(&path).expect("open fresh ledger");
        let first = ledger
            .append(Kind::Decision, "us1-kernel", ExecutionOutcome::Allow, json!({"step": 1}))
            .expect("append 1");
        let second = ledger
            .append(Kind::Action, "us1-kernel", ExecutionOutcome::Allow, json!({"step": 2}))
            .expect("append 2");
        let memory = ledger
            .append_memory("us1-kernel", ExecutionOutcome::Allow, json!({"memory": "gate passed"}))
            .expect("memory append");

        assert_eq!(first.seq, 1);
        assert_eq!(second.seq, 2);
        assert_eq!(memory.seq, 3);
        assert_eq!(first.prev_hash, GENESIS_PREV_HASH);
        assert_eq!(second.prev_hash, first.hash);
        assert_eq!(memory.prev_hash, second.hash);
        assert_eq!(memory.kind, Kind::MemoryWrite);

        let report = ledger.verify_chain().expect("verify_chain");
        assert!(report.ok);
        assert_eq!(report.records, 3);
        assert_eq!(report.first_bad_seq, None);
        assert_eq!(ledger.filter(Kind::MemoryWrite).len(), 1);
        assert_eq!(ledger.iter().count(), 3);
    }

    #[test]
    fn tampered_payload_is_reported_not_silently_accepted() {
        let path = fresh("chain-tamper.jsonl");
        {
            let mut ledger = Ledger::open(&path).expect("open");
            ledger
                .append(Kind::Decision, "us1", ExecutionOutcome::Allow, json!({"payload": "alpha-original"}))
                .expect("append 1");
            ledger
                .append(Kind::Outcome, "us1", ExecutionOutcome::Allow, json!({"payload": "beta-original"}))
                .expect("append 2");
        }
        let mut on_disk = std::fs::read_to_string(&path).expect("read ledger file");
        on_disk = on_disk.replacen("alpha-original", "alpha-tampered", 1);
        std::fs::write(&path, on_disk).expect("write tampered file");

        let report = Ledger::verify_file(&path).expect("verify_file reads the file");
        assert!(!report.ok);
        assert_eq!(report.first_bad_seq, Some(1));
        assert!(Ledger::open(&path).is_err(), "open must refuse a corrupt chain");
    }

    #[test]
    fn memory_gate_writes_only_on_allow() {
        let path = fresh("chain-gate.jsonl");
        let mut ledger = Ledger::open(&path).expect("open");
        ledger
            .append(Kind::Decision, "us1", ExecutionOutcome::Allow, json!({"gate": "closed"}))
            .expect("seed record");
        let before = std::fs::read_to_string(&path).expect("read ledger file");

        let err = ledger
            .append_memory("us1-kernel", ExecutionOutcome::Deny, json!({"proposal": "sneaky"}))
            .expect_err("a DENY outcome must not authorise a memory write");
        match &err {
            LedgerError::UnauthorizedWrite { authority, outcome } => {
                assert_eq!(authority, "us1-kernel");
                assert_eq!(*outcome, ExecutionOutcome::Deny);
            }
            other => panic!("expected UnauthorizedWrite, got {other:?}"),
        }
        assert_eq!(ledger.len(), 1, "nothing may enter memory");
        assert_eq!(
            std::fs::read_to_string(&path).expect("read ledger file"),
            before,
            "the file must be unchanged"
        );

        let written = ledger
            .append_memory("us1-kernel", ExecutionOutcome::Allow, json!({"proposal": "legitimate"}))
            .expect("an ALLOW outcome authorises the write");
        assert_eq!(written.kind, Kind::MemoryWrite);
        assert_eq!(written.seq, 2);
        assert!(Ledger::verify_file(&path).expect("verify file").ok);
    }

    #[test]
    fn reopening_from_disk_restores_identical_records() {
        let path = fresh("chain-reopen.jsonl");
        let mut ledger = Ledger::open(&path).expect("open");
        ledger
            .append(Kind::Approval, "user", ExecutionOutcome::Allow, json!({"approved": true}))
            .expect("append");
        ledger
            .append_memory("us1-kernel", ExecutionOutcome::Allow, json!({"slice": "memory"}))
            .expect("memory append");
        let expected = ledger.records().to_vec();

        let reopened = Ledger::open(&path).expect("reopen from disk");
        assert_eq!(reopened.records(), expected.as_slice());
        assert_eq!(reopened.len(), 2);
        assert!(reopened.verify_chain().expect("verify_chain").ok);
    }

    #[test]
    fn empty_authority_is_rejected() {
        let path = fresh("chain-authority.jsonl");
        let mut ledger = Ledger::open(&path).expect("open");
        assert!(matches!(
            ledger.append(Kind::Action, "", ExecutionOutcome::Allow, json!({})),
            Err(LedgerError::EmptyAuthority)
        ));
        assert!(matches!(
            ledger.append_memory("   ", ExecutionOutcome::Allow, json!({})),
            Err(LedgerError::EmptyAuthority)
        ));
        assert!(ledger.is_empty());
    }

    #[test]
    fn memory_instances_load_and_validate_through_the_existing_loader() {
        let instances = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("contracts")
            .join("instances");
        for name in [
            "memory-contract-v1.json",
            "memory-loop-gate-accepted.json",
            "memory-superseded-plan-order.json",
        ] {
            let path = instances.join(name);
            let contract = crate::loader::load_contract_file(&path)
                .unwrap_or_else(|e| panic!("{name} failed to load: {e}"));
            assert_eq!(contract.contract_type, "memory", "{name} must be typed 'memory'");
        }
    }

    #[test]
    fn verifying_a_missing_file_is_a_clean_io_error() {
        let path = fixture_dir().join("does-not-exist.jsonl");
        let _ = std::fs::remove_file(&path);
        match Ledger::verify_file(&path) {
            Err(LedgerError::Io(_)) => {}
            other => panic!("expected LedgerError::Io, got {other:?}"),
        }
    }
}
