use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use aho_corasick::AhoCorasick;
use vg_model::{
    Contradiction, EntityBundle, EntityId, EntitySpan, FactId, FileIntentBundle, FileIntentSpan,
    IndexedAcceptanceCriterion, IndexedCoveredInvariant, IndexedIntentShown, InferredTriple,
    OtherEvidence, RouteSection, SchemaViolation, TraceLink, VaultPage, fold_name,
    normalize_anchor, split_anchor_file,
};
use vg_store::{IntentEntry, IntentLayer, Ontology};

const LINKED_KINDS: [&str; 2] = ["I", "D"];
const MIN_NAME_CHARS: usize = 2;
const MANUAL_CHECK: &str = "수동:";

#[must_use]
pub fn parse_observed_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(iri, path)| !iri.is_empty() && !path.is_empty())
        .map(|(iri, path)| (iri.to_owned(), path.to_owned()))
        .collect()
}

fn normalize_place(place: &str) -> Option<String> {
    let path = place.split('#').next().unwrap_or("");
    let path = path.split(':').next().unwrap_or("");
    let mut path = path.trim();
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    (!path.is_empty()).then(|| path.to_owned())
}

fn is_outside_project(path: &str) -> bool {
    let trimmed = path.trim();
    let parsed = std::path::Path::new(trimmed);
    parsed.is_absolute()
        || trimmed.starts_with('/')
        || parsed.components().any(|part| {
            matches!(
                part,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
}

fn read_block_number(block: &str) -> Option<u32> {
    let digits = block.get(1..)?;
    (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
}

fn rank_shown(shown: &IndexedIntentShown) -> (usize, Reverse<&str>, u32, &str) {
    let kind = match shown.kind.as_str() {
        "I" => 0,
        "D" => 1,
        "M" => 2,
        _ => 3,
    };
    let number = read_block_number(&shown.block).unwrap_or(0);
    (kind, Reverse(shown.spec.as_str()), number, &shown.block)
}

fn read_field<'a>(item: &'a IntentEntry, wanted: &str) -> &'a str {
    item.fields
        .iter()
        .find(|(name, _)| name == wanted)
        .map_or("", |(_, value)| value.trim())
}

fn list_promised_place_keys(
    layer: &IntentLayer,
    replaced: &BTreeSet<&str>,
) -> BTreeSet<(String, String)> {
    let mut promised = BTreeSet::new();
    for item in &layer.items {
        if replaced.contains(item.iri.as_str()) {
            continue;
        }
        for place in &item.places {
            promised.insert((item.iri.clone(), place.clone()));
        }
        if item.kind == "I" && read_block_number(&item.block).is_some() {
            let label = if item.title.is_empty() {
                item.block.clone()
            } else {
                format!("{} {}", item.block, item.title)
            };
            promised.insert((item.iri.clone(), label));
        }
        if item.kind == "M" {
            let from = read_field(item, "from");
            let rel = read_field(item, "rel");
            let to = read_field(item, "to");
            if !from.is_empty() && !rel.is_empty() && !to.is_empty() {
                promised.insert((item.iri.clone(), format!("{from} {rel} {to}")));
            }
        }
    }
    promised
}

fn add_shown(
    table: &mut BTreeMap<String, Vec<IndexedIntentShown>>,
    path: String,
    shown: &IndexedIntentShown,
) {
    let list = table.entry(path).or_default();
    match list.iter_mut().find(|have| have.iri == shown.iri) {
        Some(have) if have.evidence_line.is_empty() => {
            have.evidence_line.clone_from(&shown.evidence_line);
            have.commit.clone_from(&shown.commit);
            have.other_files.clone_from(&shown.other_files);
            have.place.clone_from(&shown.place);
        }
        Some(_) => {}
        None => list.push(shown.clone()),
    }
}

pub(crate) fn build_file_intent_shown(
    layer: &IntentLayer,
    observed: &[(String, String)],
    traced: &[TraceLink],
) -> BTreeMap<String, Vec<IndexedIntentShown>> {
    let replaced: BTreeSet<&str> = layer
        .items
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    let mut table: BTreeMap<String, Vec<IndexedIntentShown>> = BTreeMap::new();
    let mut known: BTreeMap<&str, IndexedIntentShown> = BTreeMap::new();
    for item in &layer.items {
        if replaced.contains(item.iri.as_str()) {
            continue;
        }
        let shown = IndexedIntentShown {
            iri: item.iri.clone(),
            spec: item.spec.clone(),
            block: item.block.clone(),
            kind: item.kind.clone(),
            title: item.title.clone(),
            by: read_field(item, "by").to_owned(),
            source: item.source.clone(),
            place: String::new(),
            evidence_line: String::new(),
            commit: String::new(),
            other_files: Vec::new(),
        };
        for place in item
            .places
            .iter()
            .filter_map(|place| normalize_place(place))
        {
            add_shown(&mut table, place, &shown);
        }
        known.insert(item.iri.as_str(), shown);
    }

    let worked = layer.work.iter().flat_map(|work| {
        work.items
            .iter()
            .flat_map(|iri| work.files.iter().map(move |file| (iri, file)))
    });
    let observed_iter = observed.iter().map(|(iri, path)| (iri, path));
    for (iri, path) in worked.chain(observed_iter) {
        let Some(shown) = known.get(iri.as_str()) else {
            continue;
        };
        if !LINKED_KINDS.contains(&shown.kind.as_str()) {
            continue;
        }
        if let Some(path) = normalize_place(path) {
            add_shown(&mut table, path, shown);
        }
    }

    let worked_specs: BTreeSet<&str> = layer.work.iter().map(|work| work.spec.as_str()).collect();
    for item in &layer.items {
        if worked_specs.contains(item.spec.as_str()) || !known.contains_key(item.iri.as_str()) {
            continue;
        }
        let invariants: Vec<&IndexedIntentShown> = known
            .values()
            .filter(|shown| shown.kind == "I" && shown.spec == item.spec)
            .collect();
        for place in item
            .places
            .iter()
            .filter_map(|place| normalize_place(place))
            .filter(|place| !is_outside_project(place))
        {
            for shown in &invariants {
                add_shown(&mut table, place.clone(), shown);
            }
        }
    }

    if !traced.is_empty() {
        let promised_keys = list_promised_place_keys(layer, &replaced);
        let mut promised: Vec<(String, String, &TraceLink)> = traced
            .iter()
            .filter_map(|link| {
                let iri = link.item.format_iri();
                let path = normalize_place(&link.file)?;
                promised_keys
                    .contains(&(iri.clone(), link.place.clone()))
                    .then_some((iri, path, link))
            })
            .collect();
        promised.sort_by(|left, right| {
            (&left.2.place, &left.2.file, &left.2.evidence_line).cmp(&(
                &right.2.place,
                &right.2.file,
                &right.2.evidence_line,
            ))
        });
        for (iri, path, link) in &promised {
            let Some(shown) = known.get(iri.as_str()) else {
                continue;
            };
            let other_files = promised
                .iter()
                .filter(|(other_iri, other_path, other)| {
                    other_iri == iri && other.place == link.place && other_path != path
                })
                .map(|(_, other_path, other)| OtherEvidence {
                    file: other_path.clone(),
                    evidence_line: other.evidence_line.clone(),
                })
                .collect();
            let enriched = IndexedIntentShown {
                place: link.place.clone(),
                evidence_line: link.evidence_line.clone(),
                commit: link.commit.clone(),
                other_files,
                ..shown.clone()
            };
            add_shown(&mut table, path.clone(), &enriched);
        }
    }

    for list in table.values_mut() {
        list.sort_by(|left, right| rank_shown(left).cmp(&rank_shown(right)));
    }
    table
}

fn make_test_prefix(block: &str) -> String {
    let trimmed = block.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{}_", trimmed.to_lowercase())
    }
}

fn collect_acceptance_paths(item: &IntentEntry) -> Vec<String> {
    let mut is_manual = false;
    let mut paths = Vec::new();
    for check in &item.checks {
        if check.starts_with(MANUAL_CHECK) {
            is_manual = true;
        }
        let path_part = check.split('#').next().unwrap_or(check).trim();
        if is_manual || path_part.chars().any(char::is_whitespace) {
            continue;
        }
        let Some(path) = normalize_place(check) else {
            continue;
        };
        if !is_outside_project(path_part) && !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

pub(crate) fn build_file_acceptance(
    layer: &IntentLayer,
) -> BTreeMap<String, Vec<IndexedAcceptanceCriterion>> {
    let replaced: BTreeSet<&str> = layer
        .items
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    let invariants_by_iri: BTreeMap<&str, &IntentEntry> = layer
        .items
        .iter()
        .filter(|item| item.kind == "I" && !replaced.contains(item.iri.as_str()))
        .map(|item| (item.iri.as_str(), item))
        .collect();
    let mut table: BTreeMap<String, Vec<IndexedAcceptanceCriterion>> = BTreeMap::new();
    for item in &layer.items {
        if item.kind != "A" || replaced.contains(item.iri.as_str()) {
            continue;
        }
        let paths = collect_acceptance_paths(item);
        if paths.is_empty() {
            continue;
        }
        let mut seen_invariants = BTreeSet::new();
        let mut invariants = Vec::new();
        for covered_iri in &item.covers {
            if let Some(invariant) = invariants_by_iri.get(covered_iri.as_str())
                && seen_invariants.insert(invariant.iri.as_str())
            {
                invariants.push(IndexedCoveredInvariant {
                    block: invariant.block.clone(),
                    title: invariant.title.clone(),
                    prefix: make_test_prefix(&invariant.block),
                });
            }
        }
        invariants.sort_by(|left, right| {
            (
                read_block_number(&left.block).unwrap_or(0),
                left.block.as_str(),
            )
                .cmp(&(
                    read_block_number(&right.block).unwrap_or(0),
                    right.block.as_str(),
                ))
        });
        let criterion = IndexedAcceptanceCriterion {
            iri: item.iri.clone(),
            spec: item.spec.clone(),
            block: item.block.clone(),
            title: item.title.clone(),
            prefix: make_test_prefix(&item.block),
            invariants,
        };
        for path in paths {
            let list = table.entry(path).or_default();
            if !list.iter().any(|existing| existing.iri == criterion.iri) {
                list.push(criterion.clone());
            }
        }
    }
    for list in table.values_mut() {
        list.sort_by(|left, right| {
            (
                Reverse(left.spec.as_str()),
                read_block_number(&left.block).unwrap_or(0),
                left.block.as_str(),
            )
                .cmp(&(
                    Reverse(right.spec.as_str()),
                    read_block_number(&right.block).unwrap_or(0),
                    right.block.as_str(),
                ))
        });
    }
    table
}

fn is_one_plain_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase())
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn is_boundary_match(haystack: &str, start: usize, end: usize, name: &str) -> bool {
    let guard_start = name.chars().next().is_some_and(is_ascii_word);
    let guard_end = name.chars().next_back().is_some_and(is_ascii_word);
    let before = haystack[..start].chars().next_back();
    let after = haystack[end..].chars().next();
    let cut_before = guard_start && before.is_some_and(is_ascii_word);
    let cut_after = guard_end && after.is_some_and(is_ascii_word);
    !cut_before && !cut_after
}

fn resolve_id<'a>(redirects: &'a BTreeMap<EntityId, EntityId>, id: &'a EntityId) -> &'a EntityId {
    redirects.get(id).unwrap_or(id)
}

pub(crate) struct BundleInputs<'a> {
    pub ontology: &'a Ontology,
    pub redirects: &'a BTreeMap<EntityId, EntityId>,
    pub superseded: &'a BTreeSet<FactId>,
    pub inferred_triples: &'a [InferredTriple],
    pub violations: &'a [SchemaViolation],
    pub contradictions: &'a [Contradiction],
    pub vault_pages: &'a [VaultPage],
    pub file_intent_shown: &'a BTreeMap<String, Vec<IndexedIntentShown>>,
    pub file_acceptance: &'a BTreeMap<String, Vec<IndexedAcceptanceCriterion>>,
}

pub(crate) fn build_route_and_bundles(inputs: &BundleInputs<'_>) -> (RouteSection, Vec<u8>) {
    let mut id_to_idx: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut bundles: Vec<EntityBundle> = Vec::new();
    let mut neighbour_sets: Vec<BTreeSet<u32>> = Vec::new();

    for only_active in [true, false] {
        for entity in &inputs.ontology.entities {
            if entity.is_merged() == only_active {
                continue;
            }
            let canonical = resolve_id(inputs.redirects, &entity.id);
            let idx = if let Some(&existing) = id_to_idx.get(canonical) {
                existing
            } else {
                let next = u32::try_from(bundles.len()).unwrap_or(u32::MAX);
                id_to_idx.insert(canonical.clone(), next);
                bundles.push(EntityBundle {
                    entity: entity.clone(),
                    names: Vec::new(),
                    neighbours: Vec::new(),
                    facts: Vec::new(),
                    rules: Vec::new(),
                    pages: Vec::new(),
                    inferred_triples: Vec::new(),
                    violations: Vec::new(),
                    contradictions: Vec::new(),
                });
                neighbour_sets.push(BTreeSet::new());
                next
            };
            if let Some(bundle) = bundles.get_mut(idx as usize) {
                for name in entity.list_names() {
                    let folded = fold_name(name);
                    if !folded.is_empty() && !bundle.names.contains(&folded) {
                        bundle.names.push(folded);
                    }
                }
            }
        }
    }

    let mut entity_names: Vec<(String, u32, bool)> = Vec::new();
    let mut file_entity_map: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for entity in &inputs.ontology.entities {
        let canonical = resolve_id(inputs.redirects, &entity.id);
        let Some(&idx) = id_to_idx.get(canonical) else {
            continue;
        };
        for name in entity.list_names() {
            let folded = fold_name(name);
            if folded.chars().count() >= MIN_NAME_CHARS {
                entity_names.push((folded, idx, is_one_plain_word(name)));
            }
        }
        for anchor in &entity.anchors {
            let file = split_anchor_file(&normalize_anchor(anchor));
            if !file.is_empty() {
                let list = file_entity_map.entry(file).or_default();
                if !list.contains(&idx) {
                    list.push(idx);
                }
            }
        }
    }
    entity_names
        .sort_by(|a, b| (b.0.chars().count(), &a.0, a.1).cmp(&(a.0.chars().count(), &b.0, b.1)));
    entity_names.dedup();

    let needs_text_scan = inputs
        .ontology
        .facts
        .iter()
        .any(|fact| !inputs.superseded.contains(&fact.id) && fact.triple.is_none())
        || !inputs.ontology.rules.is_empty();

    let matcher = if needs_text_scan && !entity_names.is_empty() {
        let patterns: Vec<&str> = entity_names
            .iter()
            .map(|(name, _, _)| name.as_str())
            .collect();
        AhoCorasick::new(&patterns).ok()
    } else {
        None
    };

    let find_mentioned_indices = |text: &str| -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        let Some(ac) = &matcher else {
            return out;
        };
        let folded = fold_name(text);
        for found in ac.find_overlapping_iter(&folded) {
            if let Some((name, idx, _)) = entity_names.get(found.pattern().as_usize())
                && is_boundary_match(&folded, found.start(), found.end(), name)
            {
                out.insert(*idx);
            }
        }
        out
    };

    let mut fact_owners: BTreeMap<&FactId, Vec<u32>> = BTreeMap::new();
    for fact in &inputs.ontology.facts {
        if inputs.superseded.contains(&fact.id) {
            continue;
        }
        match &fact.triple {
            Some(triple) => {
                let sub = resolve_id(inputs.redirects, &triple.subject);
                let obj = resolve_id(inputs.redirects, &triple.object);
                let sub_idx = id_to_idx.get(sub).copied();
                let obj_idx = id_to_idx.get(obj).copied();
                let mut owners = Vec::new();
                if let Some(s) = sub_idx {
                    if let Some(bundle) = bundles.get_mut(s as usize) {
                        bundle.facts.push(fact.clone());
                    }
                    owners.push(s);
                }
                if let Some(o) = obj_idx
                    && Some(o) != sub_idx
                {
                    if let Some(bundle) = bundles.get_mut(o as usize) {
                        bundle.facts.push(fact.clone());
                    }
                    owners.push(o);
                }
                if let (Some(s), Some(o)) = (sub_idx, obj_idx)
                    && s != o
                {
                    if let Some(set) = neighbour_sets.get_mut(s as usize) {
                        set.insert(o);
                    }
                    if let Some(set) = neighbour_sets.get_mut(o as usize) {
                        set.insert(s);
                    }
                }
                fact_owners.insert(&fact.id, owners);
            }
            None => {
                let owners: Vec<u32> = find_mentioned_indices(&fact.statement)
                    .into_iter()
                    .collect();
                for &idx in &owners {
                    if let Some(bundle) = bundles.get_mut(idx as usize) {
                        bundle.facts.push(fact.clone());
                    }
                }
                fact_owners.insert(&fact.id, owners);
            }
        }
    }

    for stored in inputs.ontology.rules.values() {
        for idx in find_mentioned_indices(&stored.statement) {
            if let Some(bundle) = bundles.get_mut(idx as usize) {
                bundle.rules.push(stored.rule.clone());
            }
        }
    }

    for page in inputs.vault_pages {
        let mut seen = BTreeSet::new();
        for mention in page.list_linked() {
            let canonical = resolve_id(inputs.redirects, mention);
            if let Some(&idx) = id_to_idx.get(canonical)
                && seen.insert(idx)
                && let Some(bundle) = bundles.get_mut(idx as usize)
            {
                bundle.pages.push(page.clone());
            }
        }
    }

    for triple in inputs.inferred_triples {
        if let Some(&s) = id_to_idx.get(resolve_id(inputs.redirects, &triple.subject))
            && let Some(bundle) = bundles.get_mut(s as usize)
        {
            bundle.inferred_triples.push(triple.clone());
        }
        if let Some(&o) = id_to_idx.get(resolve_id(inputs.redirects, &triple.object))
            && triple.object != triple.subject
            && let Some(bundle) = bundles.get_mut(o as usize)
        {
            bundle.inferred_triples.push(triple.clone());
        }
    }

    for violation in inputs.violations {
        if let Some(owners) = fact_owners.get(&violation.fact_id) {
            for &idx in owners {
                if let Some(bundle) = bundles.get_mut(idx as usize) {
                    bundle.violations.push(violation.clone());
                }
            }
        }
    }

    for contradiction in inputs.contradictions {
        for subject in &contradiction.subjects {
            let head = subject.split(" | ").next().unwrap_or(subject).trim();
            if let Ok(entity_id) = EntityId::make(head) {
                let canonical = resolve_id(inputs.redirects, &entity_id);
                if let Some(&idx) = id_to_idx.get(canonical)
                    && let Some(bundle) = bundles.get_mut(idx as usize)
                    && !bundle.contradictions.contains(contradiction)
                {
                    bundle.contradictions.push(contradiction.clone());
                }
            }
        }
    }

    for (bundle, neighbours) in bundles.iter_mut().zip(neighbour_sets) {
        bundle.neighbours = neighbours.into_iter().collect();
    }

    let mut blob = Vec::new();
    let mut entity_spans = Vec::with_capacity(bundles.len());
    for bundle in &bundles {
        let has_memory = !bundle.facts.is_empty()
            || !bundle.rules.is_empty()
            || !bundle.pages.is_empty()
            || !bundle.inferred_triples.is_empty()
            || !bundle.violations.is_empty()
            || !bundle.contradictions.is_empty();
        let bytes = postcard::to_allocvec(bundle).unwrap_or_default();
        let offset = u64::try_from(blob.len()).unwrap_or(0);
        let len = u32::try_from(bytes.len()).unwrap_or(0);
        blob.extend_from_slice(&bytes);
        entity_spans.push(EntitySpan {
            id: bundle.entity.id.clone(),
            offset,
            len,
            has_memory,
        });
    }

    let all_intent_paths: BTreeSet<&str> = inputs
        .file_intent_shown
        .keys()
        .chain(inputs.file_acceptance.keys())
        .map(String::as_str)
        .collect();
    let mut file_intents = Vec::with_capacity(all_intent_paths.len());
    for path in all_intent_paths {
        let intent_bundle = FileIntentBundle {
            items: inputs
                .file_intent_shown
                .get(path)
                .cloned()
                .unwrap_or_default(),
            acceptance: inputs
                .file_acceptance
                .get(path)
                .cloned()
                .unwrap_or_default(),
        };
        let bytes = postcard::to_allocvec(&intent_bundle).unwrap_or_default();
        let offset = u64::try_from(blob.len()).unwrap_or(0);
        let len = u32::try_from(bytes.len()).unwrap_or(0);
        blob.extend_from_slice(&bytes);
        file_intents.push(FileIntentSpan {
            path: path.to_owned(),
            offset,
            len,
        });
    }

    let route = RouteSection {
        entity_names,
        entity_spans,
        file_entities: file_entity_map.into_iter().collect(),
        file_intents,
    };
    (route, blob)
}
