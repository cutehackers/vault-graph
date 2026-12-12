mod checker;
pub mod code_facts;
mod code_graph;
mod error;
mod file_index;
mod gate;
mod import_resolve;
mod intent;
mod intent_check;
mod intent_places;
mod invariant_check;
mod lookup;
mod new_link_review;
mod new_links;
mod relation_check;
mod test_report;
mod trace_drift;
mod trace_shape;
pub mod why;

pub use checker::{RuleChecker, ShaclChecker, ShapeViolation};
pub use code_facts::{
    AstGrepReader, CodeReadError, CodeReader, Definition, FileFacts, LanguageSupport, Link,
    LinkKind, NameAt, OutlineRulesError,
};
pub use error::VerifyError;
pub use file_index::{
    FILE_INDEX, FILE_INDEX_FORMAT, FileIndex, FileIndexError, Fingerprint, IndexedConflict,
    NamedTerms, PathAnswer, build_file_index, list_fingerprint_sources,
};
pub use gate::{Gate, find_hand_written_rule, is_blocking};
pub use intent::{
    IntentReport, RelationFinding, RelationVerdict, Unresolved, check_relations,
    split_relation_name,
};
pub use intent_check::{IntentFinding, IntentVerdict, check_intent, check_intent_items};
pub use intent_places::{
    INTENT_LINKS, INTENT_PLACES, INTENT_PLACES_FORMAT, IntentPlaces, IntentShown, OtherEvidence,
    list_place_sources, normalize_place, parse_observed_links,
};
pub use invariant_check::check_invariants;
pub use lookup::{Lookup, look_up, look_up_for_a_path, look_up_for_a_prompt};
pub use new_link_review::{
    FrameFit, NewLinkReview, ReviewGroup, ReviewLine, SettledPair, list_new_link_review,
    list_new_link_review_with_files,
};
pub use new_links::{NewLink, ProjectState, find_new_links};
pub use relation_check::{CONCEPT_MAP_FILE, DesignRelation, check_design_relations};
pub use test_report::{TestCase, TestOutcome, TestReport, TestReportError, read_junit_report};
pub use trace_drift::{
    PromisedPlace, TraceJudgment, TraceState, judge_trace_links, list_promised_places,
    split_item_name,
};
pub use trace_shape::{check_trace_shape, find_broken_links};
pub use vg_model::SettledLinks;
