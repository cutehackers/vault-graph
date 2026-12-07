//! Layer 1: data structures and vocabulary of the vg engine.
//!
//! This crate defines every data structure once. It renders items as Turtle
//! and SHACL text with pure functions. It never touches files or the network.

mod call;
mod error;
mod extraction;
mod ids;
mod item;
mod state;
pub mod turtle;
pub mod vocab;

pub use call::{ToolCall, Verdict, Violation};
pub use error::ModelError;
pub use extraction::{
    ConstraintKind, ExtractedConcept, ExtractedRelation, Extraction, RuleDraft, extraction_schema,
};
pub use ids::{ActionId, ConceptId, FactId, ProposalId, RuleId, Slug};
pub use item::{ActionDef, Basis, Concept, Constraint, Evidence, Fact, Relation, Rule, Source};
pub use state::{
    Approval, Approver, CodeVerified, Proposal, ProposalItem, Published, VerifiedQuote,
};
