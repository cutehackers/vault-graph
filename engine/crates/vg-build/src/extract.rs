use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use vg_model::{
    Entity, EntityId, Evidence, Fact, Frame, Kind, KindId, Proposal, ProposalId, ProposalItem,
    ProposalSubmission, ProposedEntity, ProposedFact, RelationSchema, Triple, fold_name,
    normalize_anchor,
};
use vg_store::{IntentEntry, IntentLayer, Ontology, Store, format_date, read_clock};

use crate::extract_http::LocalModelClient;
use crate::frame::{find_frame_problem, replay_rejections};
use crate::propose::verify_source_quote;
use crate::review::log;
use crate::{BuildError, Rejected};

pub const DEFAULT_EXTRACT_BASE_URL: &str = "http://127.0.0.1:8080/v1";
pub const DEFAULT_EXTRACT_MODEL: &str = "local";
const DEFAULT_TIMEOUT_SECONDS: u64 = 120;
const CHUNK_CHAR_LIMIT: usize = 16_000;
const SHORTEST_PLURAL_BASE: usize = 4;

pub trait DocumentExtractor {
    fn extract_draft(
        &self,
        document_path: &str,
        text: &str,
        frame: &Frame,
    ) -> Result<ProposalSubmission, BuildError>;
}

pub struct LocalModelExtractor {
    base_url: String,
    model: String,
    api_key: Option<String>,
    timeout_seconds: u64,
}

impl LocalModelExtractor {
    #[must_use]
    pub fn make(base_url: Option<String>, model: Option<String>, api_key: Option<String>) -> Self {
        let base_url = base_url
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_EXTRACT_BASE_URL.to_owned());
        let model = model
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_EXTRACT_MODEL.to_owned());
        Self {
            base_url,
            model,
            api_key,
            timeout_seconds: DEFAULT_TIMEOUT_SECONDS,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ModelEntityDraft {
    label: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    kinds: Vec<String>,
    #[serde(default)]
    anchors: Vec<String>,
    #[serde(default)]
    quote: String,
}

#[derive(Debug, Deserialize)]
struct ModelFactDraft {
    #[serde(default)]
    statement: String,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    predicate: Option<String>,
    #[serde(default)]
    object: Option<String>,
    #[serde(default)]
    quote: String,
}

#[derive(Debug, Deserialize)]
struct ModelDraftPayload {
    #[serde(default)]
    entities: Vec<ModelEntityDraft>,
    #[serde(default)]
    facts: Vec<ModelFactDraft>,
    #[serde(default)]
    relationships: Vec<ModelFactDraft>,
}

fn strip_code_fence(text: &str) -> &str {
    let trimmed = text.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let after_lang = after_open
            .find('\n')
            .map_or(after_open, |index| &after_open[index + 1..]);
        if let Some(before_close) = after_lang.strip_suffix("```") {
            return before_close.trim();
        }
    }
    trimmed
}

fn split_document_chunks(text: &str, max_chars: usize) -> Vec<String> {
    if text.chars().count() <= max_chars {
        return vec![text.to_owned()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for paragraph in text.split("\n\n") {
        if !current.is_empty()
            && current.chars().count() + paragraph.chars().count() + 2 > max_chars
        {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(paragraph);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn build_extraction_prompts(document_path: &str, chunk: &str, frame: &Frame) -> (String, String) {
    let mut kind_names: BTreeSet<String> =
        frame.kinds.iter().map(|kind| kind.id.to_string()).collect();
    for extra in ["concept", "data-structure", "spec-document"] {
        kind_names.insert(extra.to_owned());
    }
    let mut relation_names: BTreeSet<String> = frame
        .relations
        .iter()
        .filter(|schema| !schema.forbidden)
        .map(|schema| format!("{} ({} -> {})", schema.predicate, schema.from, schema.to))
        .collect();
    for extra in [
        "uses (concept -> concept)",
        "documents (spec-document -> concept)",
        "belongs to (concept -> module)",
    ] {
        relation_names.insert(extra.to_owned());
    }
    let system_prompt = "Extract verifiable domain entities and relations from the document. Return strict JSON with keys `entities` and `facts`. Every entity needs `label`, `aliases`, `kinds`, `anchors`, and an exact verbatim `quote` copied from the document (not a heading). Every fact needs `subject`, `predicate`, `object`, `statement`, and an exact verbatim `quote` (not a heading or code block).".to_owned();
    let kinds_list: Vec<String> = kind_names.into_iter().collect();
    let relations_list: Vec<String> = relation_names.into_iter().collect();
    let user_prompt = format!(
        "Document path: {document_path}\nAllowed kinds: {}\nAllowed relations: {}\n\nDocument:\n{chunk}",
        kinds_list.join(", "),
        relations_list.join(", ")
    );
    (system_prompt, user_prompt)
}

impl DocumentExtractor for LocalModelExtractor {
    fn extract_draft(
        &self,
        document_path: &str,
        text: &str,
        frame: &Frame,
    ) -> Result<ProposalSubmission, BuildError> {
        let client = LocalModelClient {
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            timeout_seconds: self.timeout_seconds,
        };
        let mut combined = ProposalSubmission::default();
        for chunk in split_document_chunks(text, CHUNK_CHAR_LIMIT) {
            let (system_prompt, user_prompt) =
                build_extraction_prompts(document_path, &chunk, frame);
            let content = client.post_chat_completion(&system_prompt, &user_prompt)?;
            let parsed: ModelDraftPayload = serde_json::from_str(strip_code_fence(&content))
                .map_err(|err| {
                    BuildError::Extraction(format!("model response is not valid draft JSON: {err}"))
                })?;
            for entity in parsed.entities {
                combined.entities.push(ProposedEntity {
                    label: entity.label,
                    aliases: entity.aliases,
                    kinds: entity.kinds,
                    anchors: entity.anchors,
                    source_path: document_path.to_owned(),
                    quote: entity.quote,
                });
            }
            for fact in parsed.facts.into_iter().chain(parsed.relationships) {
                let statement = if fact.statement.trim().is_empty() {
                    match (&fact.subject, &fact.predicate, &fact.object) {
                        (Some(sub), Some(pred), Some(obj)) => format!("{sub} {pred} {obj}"),
                        _ => String::new(),
                    }
                } else {
                    fact.statement
                };
                combined.facts.push(ProposedFact {
                    statement,
                    subject: fact.subject,
                    predicate: fact.predicate,
                    object: fact.object,
                    source_path: document_path.to_owned(),
                    quote: fact.quote,
                });
            }
        }
        Ok(combined)
    }
}

#[derive(Debug, Deserialize)]
struct OntoEvidence {
    #[serde(default)]
    document: String,
    #[serde(default)]
    quote: String,
    #[serde(default)]
    verified: bool,
}

#[derive(Debug, Deserialize)]
struct OntoEntity {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    evidence: Vec<OntoEvidence>,
}

#[derive(Debug, Deserialize)]
struct OntoRelationship {
    source: String,
    predicate: String,
    target: String,
    #[serde(default)]
    factuality: Option<String>,
    #[serde(default)]
    evidence: Vec<OntoEvidence>,
}

#[derive(Debug, Deserialize)]
struct OntoOntology {
    #[serde(default)]
    entities: Vec<OntoEntity>,
    #[serde(default)]
    relationships: Vec<OntoRelationship>,
}

#[derive(Debug, Deserialize)]
struct OntoWrapper {
    ontology: OntoOntology,
}

fn find_project_file_by_basename(root: &Path, name: &str) -> Option<String> {
    let mut matches = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name();
            let text = file_name.to_string_lossy();
            if text.starts_with('.') || text == "target" || text == "node_modules" {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if text == name
                && let Ok(rel) = path.strip_prefix(root)
            {
                matches.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    if matches.len() == 1 {
        matches.into_iter().next()
    } else {
        None
    }
}

fn resolve_onto_source_path(
    project_dir: &Path,
    document: &str,
    fallback_document: Option<&str>,
) -> String {
    let trimmed = normalize_anchor(document);
    if !trimmed.is_empty() && project_dir.join(&trimmed).is_file() {
        return trimmed;
    }
    if let Some(fallback) = fallback_document
        .map(normalize_anchor)
        .filter(|path| !path.is_empty() && project_dir.join(path).is_file())
    {
        return fallback;
    }
    if !trimmed.is_empty()
        && let Some(found) = find_project_file_by_basename(project_dir, &trimmed)
    {
        return found;
    }
    if let Some(fallback) = fallback_document.filter(|path| !path.trim().is_empty()) {
        return normalize_anchor(fallback);
    }
    trimmed
}

fn pick_onto_evidence(evidence: &[OntoEvidence]) -> Option<&OntoEvidence> {
    evidence
        .iter()
        .find(|item| item.verified && !item.quote.trim().is_empty())
        .or_else(|| evidence.iter().find(|item| !item.quote.trim().is_empty()))
}

pub fn convert_onto_json(
    json_text: &str,
    project_dir: &Path,
    fallback_document: Option<&str>,
) -> Result<(ProposalSubmission, Vec<Rejected>), BuildError> {
    let ontology = if let Ok(wrapper) = serde_json::from_str::<OntoWrapper>(json_text) {
        wrapper.ontology
    } else {
        serde_json::from_str::<OntoOntology>(json_text).map_err(|err| {
            BuildError::Extraction(format!("cannot parse onto ontology JSON: {err}"))
        })?
    };

    let mut submission = ProposalSubmission::default();
    let mut skipped = Vec::new();
    for entity in ontology.entities {
        let Some(cite) = pick_onto_evidence(&entity.evidence) else {
            skipped.push(Rejected {
                what: format!("entity {}", entity.name),
                reason: "onto entity has no evidence quote".to_owned(),
            });
            continue;
        };
        let source_path = resolve_onto_source_path(project_dir, &cite.document, fallback_document);
        let kinds = match entity
            .kind
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            Some(kind) => vec![kind.to_owned()],
            None => vec![String::from("concept")],
        };
        submission.entities.push(ProposedEntity {
            label: entity.name,
            aliases: entity.aliases,
            kinds,
            anchors: Vec::new(),
            source_path,
            quote: cite.quote.clone(),
        });
    }

    for relation in ontology.relationships {
        if relation.factuality.as_deref() == Some("negated") {
            skipped.push(Rejected {
                what: format!(
                    "fact {} {} {}",
                    relation.source, relation.predicate, relation.target
                ),
                reason: "negated onto relationship is skipped".to_owned(),
            });
            continue;
        }
        let Some(cite) = pick_onto_evidence(&relation.evidence) else {
            skipped.push(Rejected {
                what: format!(
                    "fact {} {} {}",
                    relation.source, relation.predicate, relation.target
                ),
                reason: "onto relationship has no evidence quote".to_owned(),
            });
            continue;
        };
        let source_path = resolve_onto_source_path(project_dir, &cite.document, fallback_document);
        submission.facts.push(ProposedFact {
            statement: format!(
                "{} {} {}",
                relation.source, relation.predicate, relation.target
            ),
            subject: Some(relation.source),
            predicate: Some(relation.predicate),
            object: Some(relation.target),
            source_path,
            quote: cite.quote.clone(),
        });
    }

    Ok((submission, skipped))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeCandidate {
    pub source: EntityId,
    pub target: EntityId,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtractReport {
    pub queued: Vec<(ProposalId, String)>,
    pub merged_with_existing: Vec<(String, EntityId)>,
    pub merge_candidates: Vec<MergeCandidate>,
    pub filtered_out_entities: usize,
    pub filtered_out_relations: usize,
    pub rejected: Vec<Rejected>,
}

struct DraftEntity {
    label: String,
    aliases: Vec<String>,
    kinds: Vec<KindId>,
    anchors: Vec<String>,
    evidence: Evidence,
}

fn read_kind_set(kinds: &[KindId]) -> BTreeSet<KindId> {
    kinds.iter().cloned().collect()
}

fn has_word_mention(haystack_folded: &str, name_folded: &str) -> bool {
    let clean = name_folded.trim();
    if clean.chars().count() < 2 {
        return false;
    }
    let guard_start = clean
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let guard_end = clean
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let mut from = 0usize;
    while let Some(offset) = haystack_folded[from..].find(clean) {
        let start = from + offset;
        let end = start + clean.len();
        let before = haystack_folded[..start].chars().next_back();
        let after = haystack_folded[end..].chars().next();
        let cut_before = guard_start && before.is_some_and(|c| c.is_ascii_alphanumeric());
        let cut_after = guard_end && after.is_some_and(|c| c.is_ascii_alphanumeric());
        if !cut_before && !cut_after {
            return true;
        }
        from = start
            + haystack_folded[start..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
    }
    false
}

fn extract_path_anchors(project_dir: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for raw in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '`' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';')
    }) {
        let candidate = normalize_anchor(raw.trim_end_matches(['.', ':', '!', '?']));
        if candidate.is_empty() || !candidate.contains('/') {
            continue;
        }
        let file_part = candidate.split('#').next().unwrap_or("");
        if !file_part.is_empty()
            && project_dir.join(file_part).is_file()
            && !found.contains(&candidate)
        {
            found.push(candidate);
        }
    }
    found
}

fn list_live_intents(layer: &IntentLayer) -> Vec<&IntentEntry> {
    let replaced: BTreeSet<&str> = layer
        .items
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    layer
        .items
        .iter()
        .filter(|item| !replaced.contains(item.iri.as_str()))
        .collect()
}

fn is_verifiable_concept(
    draft: &DraftEntity,
    ontology: &Ontology,
    live_intents: &[&IntentEntry],
) -> bool {
    if !draft.anchors.is_empty() {
        return true;
    }
    let names: Vec<String> = std::iter::once(draft.label.as_str())
        .chain(draft.aliases.iter().map(String::as_str))
        .map(fold_name)
        .filter(|name| !name.is_empty())
        .collect();
    for entity in ontology.list_active_entities() {
        if !entity.anchors.is_empty()
            && entity
                .list_names()
                .any(|existing| names.contains(&fold_name(existing)))
        {
            return true;
        }
    }
    let folded_rules: Vec<String> = ontology
        .rules
        .values()
        .map(|rule| fold_name(&rule.statement))
        .collect();
    for rule_text in &folded_rules {
        if names.iter().any(|name| has_word_mention(rule_text, name)) {
            return true;
        }
    }
    let is_spec_document = draft
        .kinds
        .iter()
        .any(|kind| kind.read_text() == "spec-document");
    let source_path = match &draft.evidence.source {
        vg_model::Source::Document { path } => normalize_anchor(path),
        _ => String::new(),
    };
    for item in live_intents {
        if is_spec_document
            && !source_path.is_empty()
            && normalize_anchor(&item.source) == source_path
        {
            return true;
        }
        if item.kind == "M" {
            for (field, value) in &item.fields {
                if (field == "from" || field == "to") && names.contains(&fold_name(value)) {
                    return true;
                }
            }
        }
        if item.kind == "I" {
            let mut joined = format!("{} {}", item.title, item.places.join(" "));
            for verify in &item.verifies {
                joined.push(' ');
                joined.push_str(verify);
            }
            for (_, value) in &item.fields {
                joined.push(' ');
                joined.push_str(value);
            }
            let folded_item = fold_name(&joined);
            if names
                .iter()
                .any(|name| has_word_mention(&folded_item, name))
            {
                return true;
            }
        }
    }
    false
}

fn find_document_kind_definition(id: &KindId) -> Option<Kind> {
    match id.read_text() {
        "concept" => Some(Kind {
            id: id.clone(),
            label: String::from("Concept"),
            description: String::from(
                "A term from a spec or document that is tied to code, a rule, or an approved relation",
            ),
            parent: None,
        }),
        "data-structure" => Some(Kind {
            id: id.clone(),
            label: String::from("Data Structure"),
            description: String::from("A type, table, or map that code reads or writes"),
            parent: KindId::make("concept").ok(),
        }),
        "spec-document" => Some(Kind {
            id: id.clone(),
            label: String::from("Spec Document"),
            description: String::from(
                "A spec, decision record, or backlog item that states what the project decided",
            ),
            parent: None,
        }),
        _ => None,
    }
}

fn find_document_relation_definition(predicate: &str) -> Option<(KindId, KindId, &'static str)> {
    match fold_name(predicate).as_str() {
        "uses" => Some((
            KindId::make("concept").ok()?,
            KindId::make("concept").ok()?,
            "A concept reads, calls, or depends on another concept",
        )),
        "documents" => Some((
            KindId::make("spec-document").ok()?,
            KindId::make("concept").ok()?,
            "A document states a decision or rule about a concept",
        )),
        "belongs to" => Some((
            KindId::make("concept").ok()?,
            KindId::make("module").ok()?,
            "A concept lives in a core module",
        )),
        _ => None,
    }
}

fn read_alnum_skeleton(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_singular_plural_pair(left: &str, right: &str) -> bool {
    let (shorter, longer) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    shorter.chars().count() >= SHORTEST_PLURAL_BASE && longer.strip_suffix('s') == Some(shorter)
}

fn find_close_pair_reason(draft: &DraftEntity, existing: &Entity) -> Option<&'static str> {
    let draft_label_folded = fold_name(&draft.label);
    let existing_names: Vec<String> = existing.list_names().map(fold_name).collect();
    if existing_names.contains(&draft_label_folded) {
        return Some("same folded name with different kind");
    }
    if draft
        .aliases
        .iter()
        .map(|alias| fold_name(alias))
        .any(|alias| existing_names.contains(&alias))
    {
        return Some("alias matches existing entity name");
    }
    if draft
        .anchors
        .iter()
        .any(|anchor| existing.anchors.iter().any(|known| known == anchor))
    {
        return Some("shares code anchor with existing entity");
    }
    let draft_skeleton = read_alnum_skeleton(&draft.label);
    for existing_name in existing.list_names() {
        let existing_skeleton = read_alnum_skeleton(existing_name);
        if !draft_skeleton.is_empty()
            && (draft_skeleton == existing_skeleton
                || is_singular_plural_pair(&draft_skeleton, &existing_skeleton))
        {
            return Some("close spelling to existing entity");
        }
    }
    None
}

fn choose_unique_entity_id(
    label: &str,
    kinds: &[KindId],
    taken_ids: &mut BTreeSet<EntityId>,
) -> Result<EntityId, BuildError> {
    let base = EntityId::make(label)?;
    if taken_ids.insert(base.clone()) {
        return Ok(base);
    }
    if let Some(first_kind) = kinds.first() {
        let with_kind = EntityId::make(&format!("{label} {first_kind}"))?;
        if taken_ids.insert(with_kind.clone()) {
            return Ok(with_kind);
        }
    }
    for suffix in 2u32.. {
        let candidate = EntityId::make(&format!("{label} {suffix}"))?;
        if taken_ids.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
    Ok(base)
}

fn queue_proposal(
    store: &Store,
    proposal_id: ProposalId,
    item: ProposalItem,
    kind_name: &str,
    seen_proposal_ids: &mut BTreeSet<ProposalId>,
    report: &mut ExtractReport,
) -> Result<(), BuildError> {
    if !seen_proposal_ids.insert(proposal_id.clone()) {
        return Ok(());
    }
    let proposal = Proposal {
        id: proposal_id.clone(),
        created_at: read_clock(),
        announced: false,
        item,
    };
    let summary = proposal.summarize();
    store.save_proposal(&proposal)?;
    log(
        store,
        "proposed",
        kind_name,
        proposal_id.read_text(),
        "document_extract",
    )?;
    report.queued.push((proposal_id, summary));
    Ok(())
}

pub fn extract_from_submission(
    store: &Store,
    project_dir: &Path,
    submission: ProposalSubmission,
    default_source: Option<&str>,
) -> Result<ExtractReport, BuildError> {
    let ontology = store.load()?;
    let intent_layer = store.read_intent_layer()?;
    let live_intents = list_live_intents(&intent_layer);
    let rejected_history = replay_rejections(store)?;
    let mut report = ExtractReport::default();
    let mut seen_proposal_ids = BTreeSet::new();

    let mut preview_ontology = ontology.clone();
    let mut known_kinds: BTreeSet<KindId> =
        ontology.kinds.iter().map(|kind| kind.id.clone()).collect();
    let mut deduped: Vec<DraftEntity> = Vec::new();
    let mut used_doc_kinds: BTreeSet<KindId> = BTreeSet::new();

    for entity in submission.entities {
        let what = format!("entity {}", entity.label);
        let label = entity.label.trim().to_owned();
        if label.is_empty() {
            report.rejected.push(Rejected {
                what,
                reason: "entity label is empty".to_owned(),
            });
            continue;
        }
        let source_path = if entity.source_path.trim().is_empty() {
            default_source.unwrap_or("").to_owned()
        } else {
            entity.source_path.clone()
        };
        let evidence = match verify_source_quote(project_dir, &source_path, &entity.quote, false) {
            Ok(evidence) => evidence,
            Err(reason) => {
                report.rejected.push(Rejected { what, reason });
                continue;
            }
        };
        let mut kinds = Vec::new();
        let mut missing_kind = None;
        for kind_name in &entity.kinds {
            let Ok(kind_id) = KindId::make(kind_name) else {
                missing_kind = Some(kind_name.clone());
                break;
            };
            if known_kinds.contains(&kind_id) || find_document_kind_definition(&kind_id).is_some() {
                if !kinds.contains(&kind_id) {
                    kinds.push(kind_id.clone());
                }
                if !known_kinds.contains(&kind_id) {
                    used_doc_kinds.insert(kind_id);
                }
            } else {
                missing_kind = Some(kind_name.clone());
                break;
            }
        }
        if let Some(missing) = missing_kind {
            report.rejected.push(Rejected {
                what,
                reason: format!("kind `{missing}` is not defined in frame.toml"),
            });
            continue;
        }
        let mut aliases = Vec::new();
        for alias in entity.aliases {
            let clean = alias.trim().to_owned();
            if !clean.is_empty() && clean != label && !aliases.contains(&clean) {
                aliases.push(clean);
            }
        }
        let mut anchors = Vec::new();
        for anchor in entity.anchors {
            let clean = normalize_anchor(&anchor);
            if !clean.is_empty() && !anchors.contains(&clean) {
                anchors.push(clean);
            }
        }
        for anchor in extract_path_anchors(project_dir, &format!("{label} {}", entity.quote)) {
            if !anchors.contains(&anchor) {
                anchors.push(anchor);
            }
        }
        let folded = fold_name(&label);
        let kind_set = read_kind_set(&kinds);
        if let Some(existing) = deduped
            .iter_mut()
            .find(|item| fold_name(&item.label) == folded && read_kind_set(&item.kinds) == kind_set)
        {
            for alias in aliases {
                if alias != existing.label && !existing.aliases.contains(&alias) {
                    existing.aliases.push(alias);
                }
            }
            for anchor in anchors {
                if !existing.anchors.contains(&anchor) {
                    existing.anchors.push(anchor);
                }
            }
            continue;
        }
        deduped.push(DraftEntity {
            label,
            aliases,
            kinds,
            anchors,
            evidence,
        });
    }

    let mut kept_entities = Vec::new();
    let mut kept_names: BTreeSet<String> = BTreeSet::new();
    let mut filtered_names: BTreeSet<String> = BTreeSet::new();
    for draft in deduped {
        if is_verifiable_concept(&draft, &ontology, &live_intents) {
            kept_names.insert(fold_name(&draft.label));
            for alias in &draft.aliases {
                kept_names.insert(fold_name(alias));
            }
            kept_entities.push(draft);
        } else {
            filtered_names.insert(fold_name(&draft.label));
            for alias in &draft.aliases {
                filtered_names.insert(fold_name(alias));
            }
            report.filtered_out_entities += 1;
        }
    }

    let mut needed_doc_kinds = BTreeSet::new();
    for draft in &kept_entities {
        for kind_id in &draft.kinds {
            if used_doc_kinds.contains(kind_id) {
                needed_doc_kinds.insert(kind_id.clone());
            }
        }
    }
    if needed_doc_kinds
        .iter()
        .any(|id| id.read_text() == "data-structure")
        && let Ok(concept_id) = KindId::make("concept")
        && !known_kinds.contains(&concept_id)
    {
        needed_doc_kinds.insert(concept_id);
    }
    for kind_id in needed_doc_kinds {
        if rejected_history.kinds.contains(kind_id.read_text()) {
            continue;
        }
        if let Some(kind) = find_document_kind_definition(&kind_id) {
            known_kinds.insert(kind.id.clone());
            preview_ontology.kinds.push(kind.clone());
            let proposal_id = ProposalId::make(&format!("kind {}", kind.id))?;
            queue_proposal(
                store,
                proposal_id,
                ProposalItem::Kind {
                    proposed: kind,
                    members: Vec::new(),
                    examples: Vec::new(),
                },
                "kind",
                &mut seen_proposal_ids,
                &mut report,
            )?;
        }
    }

    let mut taken_ids: BTreeSet<EntityId> = ontology
        .entities
        .iter()
        .map(|entity| entity.id.clone())
        .collect();
    let mut resolved_names: BTreeMap<String, EntityId> = BTreeMap::new();
    let mut queued_entities: Vec<Entity> = Vec::new();

    for draft in kept_entities {
        let draft_folded = fold_name(&draft.label);
        let draft_kinds = read_kind_set(&draft.kinds);
        let exact_match = ontology
            .list_active_entities()
            .find(|existing| {
                existing
                    .list_names()
                    .any(|name| fold_name(name) == draft_folded)
                    && read_kind_set(&existing.kinds) == draft_kinds
            })
            .cloned();

        if let Some(existing) = exact_match {
            report
                .merged_with_existing
                .push((draft.label.clone(), existing.id.clone()));
            resolved_names
                .entry(draft_folded)
                .or_insert_with(|| existing.id.clone());
            for alias in &draft.aliases {
                resolved_names
                    .entry(fold_name(alias))
                    .or_insert_with(|| existing.id.clone());
            }
            let adds_alias = draft.aliases.iter().any(|alias| {
                let folded = fold_name(alias);
                !existing.list_names().any(|name| fold_name(name) == folded)
            });
            let adds_anchor = draft
                .anchors
                .iter()
                .any(|anchor| !existing.anchors.contains(anchor));
            if adds_alias || adds_anchor {
                let updated_draft = Entity {
                    id: existing.id.clone(),
                    label: draft.label,
                    aliases: draft.aliases,
                    kinds: draft.kinds,
                    anchors: draft.anchors,
                    evidence: draft.evidence,
                    merged_into: None,
                };
                if !rejected_history
                    .entities
                    .contains(updated_draft.id.read_text())
                {
                    preview_ontology.entities.push(updated_draft.clone());
                    let proposal_id = ProposalId::make(&format!("entity {}", updated_draft.id))?;
                    queue_proposal(
                        store,
                        proposal_id,
                        ProposalItem::Entity {
                            entity: updated_draft,
                        },
                        "entity",
                        &mut seen_proposal_ids,
                        &mut report,
                    )?;
                }
            }
            continue;
        }

        let new_id = choose_unique_entity_id(&draft.label, &draft.kinds, &mut taken_ids)?;
        if rejected_history.entities.contains(new_id.read_text()) {
            report.rejected.push(Rejected {
                what: format!("entity {}", draft.label),
                reason: "a person rejected this entity before".to_owned(),
            });
            continue;
        }

        let mut close_targets: Vec<(EntityId, &'static str)> = Vec::new();
        for existing in ontology
            .list_active_entities()
            .chain(queued_entities.iter())
        {
            if let Some(reason) = find_close_pair_reason(&draft, existing) {
                close_targets.push((existing.id.clone(), reason));
            }
        }

        resolved_names
            .entry(draft_folded)
            .or_insert_with(|| new_id.clone());
        for alias in &draft.aliases {
            resolved_names
                .entry(fold_name(alias))
                .or_insert_with(|| new_id.clone());
        }

        let built = Entity {
            id: new_id.clone(),
            label: draft.label,
            aliases: draft.aliases,
            kinds: draft.kinds,
            anchors: draft.anchors,
            evidence: draft.evidence,
            merged_into: None,
        };
        queued_entities.push(built.clone());
        preview_ontology.entities.push(built.clone());
        let entity_proposal_id = ProposalId::make(&format!("entity {}", built.id))?;
        queue_proposal(
            store,
            entity_proposal_id,
            ProposalItem::Entity { entity: built },
            "entity",
            &mut seen_proposal_ids,
            &mut report,
        )?;

        for (target_id, reason) in close_targets {
            let merge_id = ProposalId::make(&format!("merge {} into {target_id}", new_id))?;
            queue_proposal(
                store,
                merge_id,
                ProposalItem::Merge {
                    source: new_id.clone(),
                    target: target_id.clone(),
                    reason: reason.to_owned(),
                },
                "merge",
                &mut seen_proposal_ids,
                &mut report,
            )?;
            report.merge_candidates.push(MergeCandidate {
                source: new_id.clone(),
                target: target_id,
                reason: reason.to_owned(),
            });
        }
    }

    let mut seen_relations: BTreeSet<String> = preview_ontology
        .relation_schemas
        .iter()
        .map(|schema| schema.id.read_text().to_owned())
        .collect();
    let mut validation_ontology = preview_ontology.clone();
    let mut candidate_doc_schemas: BTreeMap<String, RelationSchema> = BTreeMap::new();
    for fact_draft in &submission.facts {
        let Some(predicate) = fact_draft.predicate.as_deref() else {
            continue;
        };
        let Some((from, to, description)) = find_document_relation_definition(predicate) else {
            continue;
        };
        if !known_kinds.contains(&from) || !known_kinds.contains(&to) {
            continue;
        }
        let Ok(mut schema) = RelationSchema::make(predicate.trim(), &from, &to) else {
            continue;
        };
        let schema_id = schema.id.read_text().to_owned();
        let pred_key = fold_name(predicate);
        if seen_relations.contains(&schema_id)
            || candidate_doc_schemas.contains_key(&pred_key)
            || rejected_history.relations.contains(schema_id.as_str())
        {
            continue;
        }
        schema.description = description.to_owned();
        validation_ontology.relation_schemas.push(schema.clone());
        candidate_doc_schemas.insert(pred_key, schema);
    }

    for fact_draft in submission.facts {
        let statement = fact_draft.statement.trim();
        let what = format!("fact {statement}");
        if statement.is_empty() {
            report.rejected.push(Rejected {
                what: String::from("fact"),
                reason: "fact statement is empty".to_owned(),
            });
            continue;
        }
        let has_triple = fact_draft.subject.is_some()
            || fact_draft.predicate.is_some()
            || fact_draft.object.is_some();
        if has_triple {
            let (Some(sub_name), Some(pred), Some(obj_name)) = (
                fact_draft.subject.as_deref(),
                fact_draft.predicate.as_deref(),
                fact_draft.object.as_deref(),
            ) else {
                report.rejected.push(Rejected {
                    what,
                    reason: "a relation fact needs subject, predicate and object".to_owned(),
                });
                continue;
            };
            let sub_folded = fold_name(sub_name);
            let obj_folded = fold_name(obj_name);
            let resolve = |raw: &str, folded: &str| {
                resolved_names.get(folded).cloned().or_else(|| {
                    preview_ontology
                        .find_named_entity(raw)
                        .or_else(|| preview_ontology.find_anchored_entity(raw))
                        .map(|entity| entity.id.clone())
                })
            };
            let sub_id = resolve(sub_name, &sub_folded);
            let obj_id = resolve(obj_name, &obj_folded);
            if sub_id.is_none() || obj_id.is_none() {
                if (filtered_names.contains(&sub_folded) && !kept_names.contains(&sub_folded))
                    || (filtered_names.contains(&obj_folded) && !kept_names.contains(&obj_folded))
                {
                    report.filtered_out_relations += 1;
                    continue;
                }
                report.rejected.push(Rejected {
                    what,
                    reason: format!("unknown entity in `{sub_name}` / `{obj_name}`"),
                });
                continue;
            }
            let (Some(subject), Some(object)) = (sub_id, obj_id) else {
                continue;
            };
            let source_path = if fact_draft.source_path.trim().is_empty() {
                default_source.unwrap_or("").to_owned()
            } else {
                fact_draft.source_path.clone()
            };
            let evidence =
                match verify_source_quote(project_dir, &source_path, &fact_draft.quote, true) {
                    Ok(evidence) => evidence,
                    Err(reason) => {
                        report.rejected.push(Rejected { what, reason });
                        continue;
                    }
                };
            if subject == object {
                report.rejected.push(Rejected {
                    what,
                    reason: "subject and object must be different entities".to_owned(),
                });
                continue;
            }
            let clean_pred = pred.trim();
            if clean_pred.is_empty() {
                report.rejected.push(Rejected {
                    what,
                    reason: "relation predicate is empty".to_owned(),
                });
                continue;
            }
            let triple = Triple {
                subject,
                predicate: clean_pred.to_owned(),
                object,
            };
            if let Some((reason, _)) = find_frame_problem(&validation_ontology, &triple) {
                report.rejected.push(Rejected { what, reason });
                continue;
            }
            let mut built = match Fact::make_from_triple(triple, statement.to_owned(), evidence) {
                Ok(fact) => fact,
                Err(err) => {
                    report.rejected.push(Rejected {
                        what,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            built.valid_from = Some(format_date(read_clock()));
            if rejected_history.facts.contains(built.id.read_text()) {
                report.rejected.push(Rejected {
                    what,
                    reason: "a person rejected this fact before".to_owned(),
                });
                continue;
            }
            let pred_key = fold_name(clean_pred);
            if let Some(schema) = candidate_doc_schemas.remove(&pred_key)
                && seen_relations.insert(schema.id.read_text().to_owned())
            {
                preview_ontology.relation_schemas.push(schema.clone());
                let schema_proposal_id = ProposalId::make(&format!("relation {}", schema.id))?;
                queue_proposal(
                    store,
                    schema_proposal_id,
                    ProposalItem::RelationSchema {
                        schema,
                        examples: Vec::new(),
                        seen: 1,
                    },
                    "relation_schema",
                    &mut seen_proposal_ids,
                    &mut report,
                )?;
            }
            let proposal_id = ProposalId::make(&format!("fact {}", built.id))?;
            queue_proposal(
                store,
                proposal_id,
                ProposalItem::Fact { fact: built },
                "fact",
                &mut seen_proposal_ids,
                &mut report,
            )?;
        } else {
            let source_path = if fact_draft.source_path.trim().is_empty() {
                default_source.unwrap_or("").to_owned()
            } else {
                fact_draft.source_path.clone()
            };
            let evidence =
                match verify_source_quote(project_dir, &source_path, &fact_draft.quote, true) {
                    Ok(evidence) => evidence,
                    Err(reason) => {
                        report.rejected.push(Rejected { what, reason });
                        continue;
                    }
                };
            let mut built = match Fact::wrap_stated(statement, evidence) {
                Ok(fact) => fact,
                Err(err) => {
                    report.rejected.push(Rejected {
                        what,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            built.valid_from = Some(format_date(read_clock()));
            if rejected_history.facts.contains(built.id.read_text()) {
                report.rejected.push(Rejected {
                    what,
                    reason: "a person rejected this fact before".to_owned(),
                });
                continue;
            }
            let proposal_id = ProposalId::make(&format!("fact {}", built.id))?;
            queue_proposal(
                store,
                proposal_id,
                ProposalItem::Fact { fact: built },
                "fact",
                &mut seen_proposal_ids,
                &mut report,
            )?;
        }
    }

    Ok(report)
}

pub fn extract_document(
    store: &Store,
    project_dir: &Path,
    document_path: &str,
    extractor: &dyn DocumentExtractor,
) -> Result<ExtractReport, BuildError> {
    let clean_path = normalize_anchor(document_path);
    if clean_path.is_empty() {
        return Err(BuildError::Extraction("document path is empty".to_owned()));
    }
    let full = project_dir.join(&clean_path);
    let text = std::fs::read_to_string(&full).map_err(|err| {
        BuildError::Extraction(format!("cannot read document `{clean_path}`: {err}"))
    })?;
    let ontology = store.load()?;
    let frame = Frame {
        kinds: ontology.kinds,
        relations: ontology.relation_schemas,
    };
    let submission = extractor.extract_draft(&clean_path, &text, &frame)?;
    extract_from_submission(store, project_dir, submission, Some(&clean_path))
}
