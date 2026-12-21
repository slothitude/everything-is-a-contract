//! Public agent-facing API (us1-spec §14 `api/`; MB half of the Memory
//! Slice).
//!
//! [`systemone`] implements US1:find: natural-language search over contract
//! instances and the hash-chained ledger, gated on ledger verification.
//! [`chat`] implements the §10 chat communication fabric: participants,
//! message contracts, communication permissions and routing — under the law
//! that communication and authority remain separate.

mod chat;
mod systemone;

pub use chat::{
    policy_from_contract, receive, ChatError, ChatMessage, CommunicationPolicy, Participant,
    ParticipantKind, ReceivedMessage,
};
pub use systemone::{
    us1_find, FindOptions, FindResponse, FindResult, FindStatus, MatchKind, SourceType,
};
