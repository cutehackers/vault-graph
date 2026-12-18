mod bash_ast;
pub mod code_facts;
mod code_graph;
mod error;
mod gate;
mod import_resolve;
mod intent;
mod intent_check;
mod invariant_check;
mod new_link_review;
mod new_links;
pub mod query;
mod relation_check;
mod scip;
mod structural_check;
mod test_report;
mod topology_audit;
mod trace_drift;
mod trace_shape;

pub use bash_ast::{BashCommand, extract_bash_commands};
pub use code_facts::{
    AstGrepReader, CacheStats, CodeFactsSnapshot, CodeReadError, CodeReader, Definition, FileFacts,
    LanguageSupport, Link, LinkKind, NameAt, OutlineRulesError, ReExport, SnapshotCodeReader,
    TestFact, compute_sha256,
};
pub use code_graph::EdgeOrigin;
pub use error::VerifyError;
pub use gate::{Gate, is_blocking, is_blocking_with_gate};
pub use intent::{
    IntentReport, RelationFinding, RelationVerdict, Unresolved, check_relations,
    split_relation_name,
};
pub use intent_check::{
    IntentFinding, IntentVerdict, ProofStrength, VerifyOptions, check_intent, check_intent_items,
    check_intent_with_options, check_intent_with_scip,
};
pub use invariant_check::{
    PlanOptions, check_invariants, check_invariants_with_assertions, check_invariants_with_options,
    list_impacted_tests, list_impacted_tests_with_options, list_report_watched_files,
};
pub use new_link_review::{
    FrameFit, NewLinkPolicy, NewLinkReview, ReviewGroup, ReviewLine, SettledPair,
    list_new_link_review, list_new_link_review_with_files, list_new_link_review_with_policy,
    list_new_link_review_with_scope,
};
pub use new_links::{
    NewLink, NewLinkScan, ProjectState, find_new_links, scan_new_links_with_scip,
    scan_new_links_with_scope,
};
pub use query::{
    INTENT_LINKS, QueryContext, QueryIntentItem, QueryResult, ReplacedItem, has_mention,
    is_current_vault_page, list_enclosing_definitions, normalize_place, query_file_bundles,
    query_graph,
};
pub use relation_check::{
    CONCEPT_MAP_FILE, DesignRelation, check_design_relations, check_design_relations_with_scip,
};
pub use scip::{ScipArrow, ScipError, ScipImplementation, ScipIndex};
pub use structural_check::check_structural_invariants;
pub use test_report::{TestCase, TestOutcome, TestReport, TestReportError, read_junit_report};
pub use topology_audit::{
    TopologyAudit, TopologyFinding, TopologyKind, TopologyOptions, audit_topology,
};
pub use trace_drift::{
    PromisedPlace, TraceJudgeOptions, TraceJudgment, TraceState, is_trace_evidence_alive,
    judge_trace_links, judge_trace_links_with_options, judge_trace_links_with_reader,
    list_promised_places, split_item_name,
};
pub use trace_shape::{ShapeViolation, check_trace_links, check_trace_shape, find_broken_links};
pub use vg_model::SettledLinks;
