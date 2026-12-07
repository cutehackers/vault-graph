//! IRIs of the engine vocabulary and of the standards it uses.

/// Namespace of the engine vocabulary.
pub const VG: &str = "urn:vg:ns:";
/// Namespace of action parameters.
pub const PARAM: &str = "urn:vg:param:";
/// Namespace of relation names.
pub const REL: &str = "urn:vg:rel:";
/// The node that stands for the tool call being checked.
pub const CURRENT_CALL: &str = "urn:vg:call:current";

/// `rdf:type`.
pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
/// `rdfs:label`.
pub const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
/// `rdfs:subClassOf`.
pub const RDFS_SUBCLASS_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
/// `sh:targetClass`.
pub const SH_TARGET_CLASS: &str = "http://www.w3.org/ns/shacl#targetClass";

/// Class of concepts.
pub const CONCEPT: &str = "urn:vg:ns:Concept";
/// Class of action definitions.
pub const ACTION: &str = "urn:vg:ns:Action";
/// Class of rules.
pub const RULE: &str = "urn:vg:ns:Rule";
/// Class of facts.
pub const FACT: &str = "urn:vg:ns:Fact";
/// Another name of a concept.
pub const ALIAS: &str = "urn:vg:ns:alias";
/// Tool name of an action definition.
pub const TOOL: &str = "urn:vg:ns:tool";
/// Input field of an action definition.
pub const FIELD: &str = "urn:vg:ns:field";
/// Regular expression of an action definition.
pub const PATTERN: &str = "urn:vg:ns:pattern";
/// Sentence of a rule or fact.
pub const STATEMENT: &str = "urn:vg:ns:statement";
/// Quote of the evidence.
pub const QUOTE: &str = "urn:vg:ns:quote";
/// Source of the evidence.
pub const SOURCE: &str = "urn:vg:ns:source";
/// Input text a rule must block.
pub const BLOCKED_EXAMPLE: &str = "urn:vg:ns:blockedExample";
/// Input text a rule must let pass.
pub const ALLOWED_EXAMPLE: &str = "urn:vg:ns:allowedExample";
/// What to do instead of the action a rule forbids.
pub const ALTERNATIVE: &str = "urn:vg:ns:alternative";
/// Marks an action whose pattern matches anywhere in the text.
pub const ANYWHERE: &str = "urn:vg:ns:anywhere";
/// The rule as JSON, so the engine can read it back for editing.
pub const DEFINITION: &str = "urn:vg:ns:definition";
/// How the item came to exist.
pub const BASIS: &str = "urn:vg:ns:basis";

/// Prefix declarations written at the top of every original file.
pub const HEADER: &str = "@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
@prefix vg: <urn:vg:ns:> .\n";
