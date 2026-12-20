//! Append-only, hash-chained ledger and the memory-write gate (us1-spec
//! §13, MA half of the Memory Slice). See [`ledger_engine`] for the full
//! on-disk format specification; this module re-exports the complete
//! public surface for `engine::ledger`.

mod ledger_engine;

pub use ledger_engine::{
    canonical_record_bytes, sha256_hex, ChainReport, Kind, Ledger, LedgerError, Record,
    GENESIS_PREV_HASH,
};
