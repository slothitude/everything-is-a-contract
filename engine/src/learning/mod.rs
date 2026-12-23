//! Learning (us1-spec §12): reinforcement learning integration.
//!
//! §12 verbatim, honoured across this module:
//! - Reinforcement learning improves the model's ability to select useful
//!   contractual behaviour. **It does not determine the system's authority.**
//! - The learner operates inside a contractual environment:
//!   STATE → MODEL POLICY → PROPOSED ACTION → CONTRACT VALIDATOR →
//!   AUTHORISED EXECUTION → ENVIRONMENT RESULT → CONTRACT EVALUATION →
//!   REWARD → POLICY IMPROVEMENT.
//! - Reward dimensions may include correctness, efficiency, goal completion,
//!   evidence quality, appropriate abstention, low unnecessary model usage,
//!   successful verification, avoidance of invalid transitions.
//! - **Contract validity is a hard gate, not merely a reward penalty.** The
//!   learner may propose better policies; it cannot silently rewrite
//!   governing contracts.
//!
//! This slice (P7.1) is the contractual environment + reward layer:
//!
//! - [`episode`] — the §12 episode record (STATE → … → CONTRACT EVALUATION
//!   with the REWARD attached) and its JSONL training-corpus format.
//! - [`rewards`] — the §12 reward dimensions observable from a kernel
//!   outcome alone, with the validity hard gate.
//! - [`evaluator`] — the §12 CONTRACT EVALUATION step, layered additively
//!   over the §7 contract-impact bridge.
//!
//! P7.2 adds [`dataset`] — deterministic §12 dataset generation: the
//! JSONL training corpus (the SFT/RL input) swept over fact assignments
//! and evaluated through the REAL pipeline, with no randomness anywhere,
//! so identical sweeps produce byte-identical corpora.
//!
//! Rewards shape FUTURE model training (P7 SFT/RL); they never feed back
//! into execution authority — kernel decisions are unchanged by any reward
//! value, and the learner consumes episodes only: it NEVER edits contracts.

pub mod dataset;
pub mod episode;
pub mod evaluator;
pub mod rewards;

pub use dataset::{SweepResult, SweepSpec, generate_sweep, sweep_for_contract, write_corpus};
pub use episode::EpisodeRecord;
pub use evaluator::EpisodeEvaluator;
pub use rewards::{RewardBreakdown, reward_for};
