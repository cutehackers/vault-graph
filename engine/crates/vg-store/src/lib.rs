mod concepts;
mod config;
mod error;
mod graph_index;
mod intent;
mod ontology;
mod records;
mod store;
mod trace;

pub use concepts::{ConceptLine, ConceptMap, is_pattern_match, read_concept_text};
pub use config::{
    Config, DEFAULT_MAX_CALLEE_HOPS, DEFAULT_TIER1_MAX_HOPS, HooksConfig, LocalConfig,
    MAX_CALLEE_HOPS, MAX_TIER1_MAX_HOPS, MIN_CALLEE_HOPS, MIN_TIER1_MAX_HOPS, NewLinksConfig,
    ProofFloor, ReviewConfig, StopMode, TraceConfig, VaultRef, VerifyConfig,
};
pub use error::StoreError;
pub use graph_index::{
    BinaryGraphIndex, BundleReader, GRAPH_INDEX_FILE, GRAPH_INDEX_MAGIC, GRAPH_INDEX_VERSION,
    GraphIndex, HEADER_BYTES, IndexHeader,
};
pub use intent::{
    IntentEntitySync, IntentEntry, IntentImport, IntentLayer, IntentLink, WorkEntry,
    read_intent_text, resolve_intent_reference, write_intent_file,
};
pub use ontology::{FrameVerdict, Ontology, StoredRule, Texts};
pub use records::{ChangeRecord, PromptRecord, VerdictRecord, format_date, read_clock};
pub use store::{
    CODE_FACTS_CACHE_FILE, ENTITIES_FILE, FACTS_FILE, FRAME_FILE, JUDGMENTS_FILE, OriginalProblem,
    RULES_FILE, Sharing, Snapshot, Store,
};
pub use trace::read_trace_text;
