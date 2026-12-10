mod checker;
mod error;
mod file_index;
mod gate;
mod intent;
mod intent_places;
mod lookup;

pub use checker::{RuleChecker, ShaclChecker, ShapeViolation};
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
pub use intent_places::{
    INTENT_LINKS, INTENT_PLACES, INTENT_PLACES_FORMAT, IntentPlaces, IntentShown,
    list_place_sources, normalize_place, parse_observed_links,
};
pub use lookup::{Lookup, look_up, look_up_for_a_path, look_up_for_a_prompt};
