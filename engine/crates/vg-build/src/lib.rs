//! Layer 4: building the ontology.
//!
//! This crate chunks a document, extracts with a generative model, filters,
//! then publishes or queues for review. It also handles approval, rejection
//! and statements of the user. It is the only layer that calls a model.

mod chunk;
mod edit;
mod error;
mod extract;
mod filter;
mod http;
mod merge;
mod pipeline;
mod review;

pub use chunk::{ChunkOptions, chunk};
pub use edit::{RuleEdit, edit_proposal, edit_rule, retire_rule};
pub use error::BuildError;
pub use extract::{ChatModel, extract};
pub use filter::{Rejected, RuleTester, self_test, validate_rule};
pub use http::{HttpChatModel, HttpEmbedder, served_models};
pub use merge::{Embedder, EmbeddingMerger, TermMerger, cosine};
pub use pipeline::{BuildReport, Builder, content_hash};
/// The reasoner `vg build` uses by default.
pub type DefaultReasoner = vg_reason::OwlRlReasoner;
pub use review::{StateOutcome, Stated, announce_pending, approve, reject, state};
