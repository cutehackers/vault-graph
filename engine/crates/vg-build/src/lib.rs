mod chunk;
mod correct;
mod edit;
mod error;
mod extract;
mod filter;
mod frame;
mod http;
mod merge;
mod pipeline;
mod review;
pub mod vault;

pub use chunk::{ChunkOptions, chunk};
pub use correct::{Correction, Edge, Quote, Recorded, correct, undo};
pub use edit::{RuleEdit, edit_proposal, edit_rule, retire_rule};
pub use error::BuildError;
pub use extract::{ChatModel, extract};
pub use filter::{Rejected, RuleTester, self_test, validate_rule};
pub use frame::{
    FrameOptions, FrameReport, KindJudgment, Rejections, Settled, TermToJudge, cluster,
    frame_problem, judge_kinds, propose_definitions, propose_frame, propose_kinds, rejections,
    settle_facts, untyped_terms,
};
pub use http::{HttpChatModel, HttpEmbedder, served_models};
pub use merge::{Embedder, EmbeddingMerger, TermMerger, cosine};
pub use pipeline::{BuildReport, Builder, content_hash};
pub type DefaultReasoner = vg_reason::OwlRlReasoner;
pub use review::{
    BatchDecision, BatchOutcome, StateOutcome, Stated, approve, approve_batch, approve_with, batch,
    batch_shown_at, judged, pending_to_ask, reject, show_batch, state,
};
