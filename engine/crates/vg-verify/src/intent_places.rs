use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vg_model::TraceLink;
use vg_store::{IntentLayer, Store};

use crate::file_index::Fingerprint;
use crate::intent_check::is_outside_project;
use crate::trace_drift::list_promised_places;

pub const INTENT_LINKS: &str = "intent-links";

pub const INTENT_PLACES: &str = "intent-places";

pub const INTENT_PLACES_FORMAT: u32 = 4;

const LINKED_KINDS: [&str; 2] = ["I", "D"];

#[must_use]
pub fn list_place_sources(store: &Store) -> Vec<PathBuf> {
    let mut paths = store.list_intent_files().unwrap_or_default();
    paths.push(store.locate_cache_file(INTENT_LINKS));
    paths.extend(store.list_trace_files().unwrap_or_default());
    paths
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentShown {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub evidence_line: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub commit: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_files: Vec<OtherEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherEvidence {
    pub file: String,
    pub evidence_line: String,
}

impl IntentShown {
    fn rank(&self) -> (usize, Reverse<&str>, u32, &str) {
        let kind = match self.kind.as_str() {
            "I" => 0,
            "D" => 1,
            "M" => 2,
            _ => 3,
        };
        let number = self
            .block
            .get(1..)
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0);
        (kind, Reverse(self.spec.as_str()), number, &self.block)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntentPlaces {
    table: BTreeMap<String, Vec<IntentShown>>,
}

#[must_use]
pub fn normalize_place(place: &str) -> Option<String> {
    let path = place.split('#').next().unwrap_or("");
    let path = path.split(':').next().unwrap_or("");
    let mut path = path.trim();
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    (!path.is_empty()).then(|| path.to_owned())
}

#[must_use]
pub fn parse_observed_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(iri, path)| !iri.is_empty() && !path.is_empty())
        .map(|(iri, path)| (iri.to_owned(), path.to_owned()))
        .collect()
}

fn add_shown(table: &mut BTreeMap<String, Vec<IntentShown>>, path: String, shown: &IntentShown) {
    let list = table.entry(path).or_default();
    match list.iter_mut().find(|have| have.iri == shown.iri) {
        Some(have) if have.evidence_line.is_empty() => {
            have.evidence_line.clone_from(&shown.evidence_line);
            have.commit.clone_from(&shown.commit);
            have.other_files.clone_from(&shown.other_files);
        }
        Some(_) => {}
        None => list.push(shown.clone()),
    }
}

fn list_promised_links<'a>(
    layer: &IntentLayer,
    traced: &'a [TraceLink],
) -> Vec<(String, String, &'a TraceLink)> {
    if traced.is_empty() {
        return Vec::new();
    }
    let promised: BTreeSet<(String, String)> = list_promised_places(layer)
        .into_iter()
        .map(|place| (place.iri, place.place))
        .collect();
    let mut links: Vec<(String, String, &TraceLink)> = traced
        .iter()
        .filter_map(|link| {
            let iri = link.item.format_iri();
            let path = normalize_place(&link.file)?;
            promised
                .contains(&(iri.clone(), link.place.clone()))
                .then_some((iri, path, link))
        })
        .collect();
    links.sort_by(|left, right| {
        (&left.2.place, &left.2.file, &left.2.evidence_line).cmp(&(
            &right.2.place,
            &right.2.file,
            &right.2.evidence_line,
        ))
    });
    links
}

impl IntentPlaces {
    #[must_use]
    pub fn build(layer: &IntentLayer, observed: &[(String, String)], traced: &[TraceLink]) -> Self {
        let replaced: BTreeSet<&str> = layer
            .items
            .iter()
            .flat_map(|item| item.supersedes.iter().map(String::as_str))
            .collect();
        let mut table: BTreeMap<String, Vec<IntentShown>> = BTreeMap::new();
        let mut known: BTreeMap<&str, IntentShown> = BTreeMap::new();
        for item in &layer.items {
            if replaced.contains(item.iri.as_str()) {
                continue;
            }
            let shown = IntentShown {
                iri: item.iri.clone(),
                spec: item.spec.clone(),
                block: item.block.clone(),
                kind: item.kind.clone(),
                title: item.title.clone(),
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
        let observed = observed.iter().map(|(iri, path)| (iri, path));
        for (iri, path) in worked.chain(observed) {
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
        let worked: BTreeSet<&str> = layer.work.iter().map(|work| work.spec.as_str()).collect();
        for item in &layer.items {
            if worked.contains(item.spec.as_str()) || !known.contains_key(item.iri.as_str()) {
                continue;
            }
            let invariants: Vec<&IntentShown> = known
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
        let promised = list_promised_links(layer, traced);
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
            let shown = IntentShown {
                evidence_line: link.evidence_line.clone(),
                commit: link.commit.clone(),
                other_files,
                ..shown.clone()
            };
            let path = path.clone();
            add_shown(&mut table, path, &shown);
        }
        for list in table.values_mut() {
            list.sort_by(|left, right| left.rank().cmp(&right.rank()));
        }
        Self { table }
    }

    #[must_use]
    pub fn find(&self, path: &str) -> &[IntentShown] {
        self.table.get(path).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

impl IntentPlaces {
    pub fn format(&self, fingerprint: &Fingerprint) -> Result<String, serde_json::Error> {
        let mut out = format!("vg-intent-places {INTENT_PLACES_FORMAT}\n");
        out.push_str(&serde_json::to_string(&fingerprint.text)?);
        out.push('\n');
        out.push_str(&serde_json::to_string(&self.table)?);
        out.push('\n');
        Ok(out)
    }

    #[must_use]
    pub fn parse_fresh(text: &str, fingerprint: &Fingerprint) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != format!("vg-intent-places {INTENT_PLACES_FORMAT}") {
            return None;
        }
        let measured: String = serde_json::from_str(lines.next()?).ok()?;
        if measured != fingerprint.text {
            return None;
        }
        let table = serde_json::from_str(lines.next()?).ok()?;
        Some(Self { table })
    }
}
