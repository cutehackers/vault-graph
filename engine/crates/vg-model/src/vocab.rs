pub const VG: &str = "urn:vg:ns:";
pub const PARAM: &str = "urn:vg:param:";
pub const REL: &str = "urn:vg:rel:";
pub const CURRENT_CALL: &str = "urn:vg:call:current";

pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
pub const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
pub const RDFS_SUBCLASS_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
pub const SH_TARGET_CLASS: &str = "http://www.w3.org/ns/shacl#targetClass";

pub const TERM: &str = "urn:vg:ns:Term";
pub const ACTION: &str = "urn:vg:ns:Action";
pub const RULE: &str = "urn:vg:ns:Rule";
pub const FACT: &str = "urn:vg:ns:Fact";
pub const ALIAS: &str = "urn:vg:ns:alias";
pub const TOOL: &str = "urn:vg:ns:tool";
pub const FIELD: &str = "urn:vg:ns:field";
pub const PATTERN: &str = "urn:vg:ns:pattern";
pub const STATEMENT: &str = "urn:vg:ns:statement";
pub const QUOTE: &str = "urn:vg:ns:quote";
pub const SOURCE: &str = "urn:vg:ns:source";
pub const BLOCKED_EXAMPLE: &str = "urn:vg:ns:blockedExample";
pub const ALLOWED_EXAMPLE: &str = "urn:vg:ns:allowedExample";
pub const ALTERNATIVE: &str = "urn:vg:ns:alternative";
pub const ANYWHERE: &str = "urn:vg:ns:anywhere";
pub const EXCEPTION: &str = "urn:vg:ns:exception";
pub const DEFINITION: &str = "urn:vg:ns:definition";
pub const BASIS: &str = "urn:vg:ns:basis";
pub const KIND_CLASS: &str = "urn:vg:ns:Kind";
pub const RELATION_DEFINITION: &str = "urn:vg:ns:RelationDefinition";
pub const KIND: &str = "urn:vg:ns:kind";
pub const DESCRIPTION: &str = "urn:vg:ns:description";
pub const PREDICATE: &str = "urn:vg:ns:predicate";
pub const SUBJECT: &str = "urn:vg:ns:subject";
pub const OBJECT: &str = "urn:vg:ns:object";
pub const FROM: &str = "urn:vg:ns:from";
pub const TO: &str = "urn:vg:ns:to";
pub const VALID_FROM: &str = "urn:vg:ns:validFrom";
pub const SUPERSEDES: &str = "urn:vg:ns:supersedes";
pub const CONFIRMED: &str = "urn:vg:ns:confirmed";
pub const SOURCE_KIND: &str = "urn:vg:ns:sourceKind";
pub const INTENT_ITEM: &str = "urn:vg:ns:IntentItem";
pub const SPEC: &str = "urn:vg:ns:spec";
pub const BLOCK_ID: &str = "urn:vg:ns:blockId";
pub const BLOCK_KIND: &str = "urn:vg:ns:blockKind";
pub const SOURCE_FILE: &str = "urn:vg:ns:sourceFile";
pub const LINE: &str = "urn:vg:ns:line";
pub const HASH: &str = "urn:vg:ns:hash";
pub const TEXT: &str = "urn:vg:ns:text";
pub const BASED_ON: &str = "urn:vg:ns:basedOn";
pub const DEPENDS_ON: &str = "urn:vg:ns:dependsOn";
pub const COVERS: &str = "urn:vg:ns:covers";
pub const DECIDES: &str = "urn:vg:ns:decides";
pub const AT: &str = "urn:vg:ns:at";
pub const FIELDS: &str = "urn:vg:ns:fields";
pub const NAME: &str = "urn:vg:ns:name";
pub const VALUE: &str = "urn:vg:ns:value";
pub const WORK_RECORD: &str = "urn:vg:ns:WorkRecord";
pub const IMPLEMENTS: &str = "urn:vg:ns:implements";
pub const CHANGES_FILE: &str = "urn:vg:ns:changesFile";
pub const INTENT_LINKS: [&str; 5] = [BASED_ON, DEPENDS_ON, COVERS, DECIDES, SUPERSEDES];

pub const HEADER: &str = "@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
@prefix vg: <urn:vg:ns:> .\n";
