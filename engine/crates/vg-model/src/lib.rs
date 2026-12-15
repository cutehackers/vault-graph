mod call;
mod error;
mod ids;
mod index;
mod intent;
mod item;
mod proposal;
mod state;
pub mod trace;
pub mod turtle_export;

pub use call::{ToolCall, Verdict, Violation};
pub use error::ModelError;
pub use ids::{
    ActionId, EntityId, FactId, KindId, ProposalId, RelationId, RuleId, Slug, shorten_hash,
};
pub use index::{
    CompactGate, CompiledGraph, Contradiction, EntityBundle, EntitySpan, FileIntentBundle,
    FileIntentSpan, GRAPH_INDEX_LAYOUT, GateSection, IndexedAcceptanceCriterion,
    IndexedCoveredInvariant, IndexedIntentItem, IndexedIntentShown, InferenceReport,
    InferredTriple, MemorySection, OtherEvidence, RouteSection, SchemaViolation,
    SchemaViolationKind, fold_name, normalize_anchor, split_anchor_file,
};
pub use intent::{
    BlockKind, IntentId, IntentPutSubmission, LightSpecBlock, LightSpecField, SPEC_EXPORT_FORMAT,
    SpecBlock, SpecExport, SpecExportError, SpecField, WorkRecord, build_put_export, is_spec_id,
    make_spec_export_schema, read_spec_export,
};
pub use item::{
    ActionDefinition, Basis, Constraint, Entity, Evidence, Fact, Frame, Kind, RelationSchema, Rule,
    RuleRecord, Source, Triple, normalize_predicate,
};
pub use proposal::{
    ConstraintKind, ProposalSubmission, ProposedEntity, ProposedFact, ProposedKind, ProposedMerge,
    ProposedRelation, RuleDraft, make_proposal_schema,
};
pub use state::{
    Approval, Approver, CodeVerified, EXAMPLES_SHOWN, HeldFact, Judgment, Proposal, ProposalItem,
    Published, SettledLinks, VaultCache, VaultPage, VerifiedQuote,
};
pub use trace::TraceLink;
pub use turtle_export::export_turtle;
