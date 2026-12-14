use std::collections::{BTreeMap, BTreeSet};

use vg_model::{KindId, SettledLinks};
use vg_store::{ConceptMap, IntentLayer, Ontology};

use crate::intent::find_entity;
use crate::new_links::{NewLink, list_placed_concepts, list_spec_pairs, order_pair};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SettledPair {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FrameFit {
    Outside,
    Unchecked,
    Inside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewLine {
    pub number: usize,
    pub link: NewLink,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGroup {
    pub frame: FrameFit,
    pub lines: Vec<ReviewLine>,
}

impl ReviewGroup {
    #[must_use]
    pub fn list_concepts(&self) -> Vec<(&str, &[ReviewLine])> {
        self.lines
            .chunk_by(|left, right| left.link.from == right.link.from)
            .filter_map(|lines| lines.first().map(|first| (first.link.from.as_str(), lines)))
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewLinkReview {
    pub groups: Vec<ReviewGroup>,
    pub waiting: Vec<SettledPair>,
    pub hidden: usize,
    pub unmapped: Vec<SettledPair>,
}

fn find_kinds(ontology: &Ontology, concept: &str) -> Result<Vec<KindId>, String> {
    let Some(entity) = find_entity(ontology, concept) else {
        return Err(format!("no entity is named {concept}"));
    };
    let kinds = ontology.list_expanded_kinds_of(&entity.id);
    if kinds.is_empty() {
        return Err(format!("the entity {concept} has no kind"));
    }
    Ok(kinds)
}

fn judge_frame(ontology: &Ontology, link: &NewLink) -> (FrameFit, Vec<String>) {
    match (
        find_kinds(ontology, &link.from),
        find_kinds(ontology, &link.to),
    ) {
        (Ok(from_kinds), Ok(to_kinds)) => {
            let defined = ontology.relation_schemas.iter().any(|schema| {
                !schema.forbidden
                    && ((from_kinds.contains(&schema.from) && to_kinds.contains(&schema.to))
                        || (to_kinds.contains(&schema.from) && from_kinds.contains(&schema.to)))
            });
            let frame = if defined {
                FrameFit::Inside
            } else {
                FrameFit::Outside
            };
            (frame, Vec::new())
        }
        (from, to) => {
            let reasons = [from.err(), to.err()].into_iter().flatten().collect();
            (FrameFit::Unchecked, reasons)
        }
    }
}

fn order_settled(pairs: &BTreeSet<(String, String)>) -> BTreeMap<(String, String), SettledPair> {
    let mut ordered = BTreeMap::new();
    for (from, to) in pairs {
        ordered
            .entry(order_pair(from, to))
            .or_insert_with(|| SettledPair {
                from: from.clone(),
                to: to.clone(),
            });
    }
    ordered
}

fn has_concept(map: &ConceptMap, concept: &str) -> bool {
    map.lines.iter().any(|line| line.concept == concept)
}

fn list_unique_links(links: &[NewLink]) -> BTreeMap<(String, String), &NewLink> {
    let mut unique: BTreeMap<(String, String), &NewLink> = BTreeMap::new();
    for link in links {
        unique
            .entry(order_pair(&link.from, &link.to))
            .and_modify(|kept| {
                if link < *kept {
                    *kept = link;
                }
            })
            .or_insert(link);
    }
    unique
}

fn number_groups(mut judged: Vec<(FrameFit, &NewLink, Vec<String>)>) -> Vec<ReviewGroup> {
    judged.sort_by(|left, right| {
        (left.0, &left.1.from, &left.1.to).cmp(&(right.0, &right.1.from, &right.1.to))
    });
    let mut groups: Vec<ReviewGroup> = Vec::new();
    for (number, (frame, link, reasons)) in (1..).zip(judged) {
        let line = ReviewLine {
            number,
            link: link.clone(),
            reasons,
        };
        match groups.last_mut() {
            Some(group) if group.frame == frame => group.lines.push(line),
            _ => groups.push(ReviewGroup {
                frame,
                lines: vec![line],
            }),
        }
    }
    groups
}

#[must_use]
pub fn list_new_link_review(
    links: &[NewLink],
    ontology: &Ontology,
    settled: &SettledLinks,
    layer: &IntentLayer,
    map: &ConceptMap,
) -> NewLinkReview {
    list_new_link_review_with_files(links, ontology, settled, layer, map, &|_| false)
}

#[must_use]
pub fn list_new_link_review_with_files(
    links: &[NewLink],
    ontology: &Ontology,
    settled: &SettledLinks,
    layer: &IntentLayer,
    map: &ConceptMap,
    is_file: &dyn Fn(&str) -> bool,
) -> NewLinkReview {
    let approved = list_spec_pairs(layer);
    let detail = order_settled(&settled.detail);
    let waiting = order_settled(&settled.waiting);
    let mut hidden = 0;
    let mut judged = Vec::new();
    for (key, link) in list_unique_links(links) {
        if approved.contains(&key) || waiting.contains_key(&key) {
            continue;
        }
        if detail.contains_key(&key) {
            hidden += 1;
            continue;
        }
        let (frame, reasons) = judge_frame(ontology, link);
        judged.push((frame, link, reasons));
    }
    let places = list_placed_concepts(layer);
    let placed: BTreeSet<&str> = places.values().flatten().copied().collect();
    let is_known =
        |concept: &str| has_concept(map, concept) || placed.contains(concept) || is_file(concept);
    let is_mapped = |pair: &SettledPair| is_known(&pair.from) && is_known(&pair.to);
    let is_named_since = |pair: &SettledPair| {
        places.contains_key(pair.from.as_str()) || places.contains_key(pair.to.as_str())
    };
    let mut waiting_lines: Vec<SettledPair> = waiting
        .iter()
        .filter(|(key, pair)| !approved.contains(*key) && is_mapped(pair) && !is_named_since(pair))
        .map(|(_, pair)| pair.clone())
        .collect();
    waiting_lines.sort();
    let mut unmapped: Vec<SettledPair> = waiting
        .iter()
        .chain(detail.iter().filter(|(key, _)| !waiting.contains_key(*key)))
        .filter(|(_, pair)| !is_mapped(pair))
        .map(|(_, pair)| pair.clone())
        .collect();
    unmapped.sort();
    NewLinkReview {
        groups: number_groups(judged),
        waiting: waiting_lines,
        hidden,
        unmapped,
    }
}
