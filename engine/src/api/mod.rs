//! Public agent-facing API (us1-spec §14 `api/`; MB half of the Memory
//! Slice).
//!
//! [`systemone`] implements US1:find: natural-language search over contract
//! instances and the hash-chained ledger, gated on ledger verification.

mod systemone;

pub use systemone::{
    us1_find, FindOptions, FindResponse, FindResult, FindStatus, MatchKind, SourceType,
};
