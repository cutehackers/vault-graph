use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_model::TraceLink;
use vg_store::IntentLayer;

use crate::intent_check::{is_outside_project, list_design_relations, list_live_items};
use crate::invariant_check::{describe_invariant_place, is_checked_invariant};
use crate::relation_check::describe_relation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TraceState {
    Alive,
    Drift,
    Past,
    Unchecked,
}

impl TraceState {
    #[must_use]
    pub fn read_name(self) -> &'static str {
        match self {
            Self::Alive => "Alive",
            Self::Drift => "Drift",
            Self::Past => "Past",
            Self::Unchecked => "Unchecked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceJudgment {
    pub link: TraceLink,
    pub state: TraceState,
    pub is_file_missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PromisedPlace {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub place: String,
}

#[must_use]
pub fn list_promised_places(layer: &IntentLayer) -> Vec<PromisedPlace> {
    let mut promised = Vec::new();
    let live = list_live_items(layer);
    let mut promise = |iri: &str, spec: &str, block: &str, place: String| {
        promised.push(PromisedPlace {
            iri: iri.to_owned(),
            spec: spec.to_owned(),
            block: block.to_owned(),
            place,
        });
    };
    for item in &live {
        for place in &item.places {
            promise(&item.iri, &item.spec, &item.block, place.clone());
        }
        if is_checked_invariant(item) {
            promise(
                &item.iri,
                &item.spec,
                &item.block,
                describe_invariant_place(item),
            );
        }
    }
    let iris: BTreeMap<(&str, &str), &str> = live
        .iter()
        .map(|item| ((item.spec.as_str(), item.block.as_str()), item.iri.as_str()))
        .collect();
    for relation in list_design_relations(layer) {
        let iri = iris
            .get(&(relation.spec.as_str(), relation.block.as_str()))
            .copied()
            .unwrap_or_default();
        promise(
            iri,
            &relation.spec,
            &relation.block,
            describe_relation(&relation),
        );
    }
    promised.sort();
    promised.dedup();
    promised
}

#[must_use]
pub fn split_item_name(link: &TraceLink) -> (&str, &str) {
    link.item
        .read_text()
        .rsplit_once('-')
        .unwrap_or((link.item.read_text(), ""))
}

enum FileLines {
    Read(BTreeSet<String>),
    Unreadable,
    Missing,
}

fn read_lines<F>(read_file: &F, path: &str) -> FileLines
where
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    match read_file(Path::new(path)) {
        Ok(bytes) => FileLines::Read(
            String::from_utf8_lossy(&bytes)
                .lines()
                .map(|line| line.trim().to_owned())
                .collect(),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => FileLines::Missing,
        Err(_) => FileLines::Unreadable,
    }
}

pub fn judge_trace_links<F, A>(
    links: &[TraceLink],
    layer: &IntentLayer,
    unreadable_specs: &[String],
    read_file: F,
    is_ancestor: A,
) -> Vec<TraceJudgment>
where
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    A: Fn(&str) -> bool,
{
    let promised: BTreeSet<(String, String)> = list_promised_places(layer)
        .into_iter()
        .map(|place| (place.iri, place.place))
        .collect();
    let mut ancestors: BTreeMap<&str, bool> = BTreeMap::new();
    let mut files: BTreeMap<&str, FileLines> = BTreeMap::new();
    let mut judgments: Vec<TraceJudgment> = Vec::new();
    for link in links {
        let key = (link.item.format_iri(), link.place.clone());
        let (spec, _) = split_item_name(link);
        let mut is_file_missing = false;
        let state = if unreadable_specs.iter().any(|unreadable| unreadable == spec) {
            TraceState::Unchecked
        } else if !promised.contains(&key) {
            TraceState::Past
        } else if is_outside_project(&link.file)
            || !*ancestors
                .entry(link.commit.as_str())
                .or_insert_with(|| is_ancestor(&link.commit))
        {
            TraceState::Unchecked
        } else {
            let lines = files
                .entry(link.file.as_str())
                .or_insert_with(|| read_lines(&read_file, &link.file));
            match lines {
                FileLines::Read(lines) if lines.contains(&link.evidence_line) => TraceState::Alive,
                FileLines::Read(_) | FileLines::Unreadable => TraceState::Drift,
                FileLines::Missing => {
                    is_file_missing = true;
                    TraceState::Drift
                }
            }
        };
        judgments.push(TraceJudgment {
            link: link.clone(),
            state,
            is_file_missing,
        });
    }
    let alive: BTreeSet<(String, String)> = judgments
        .iter()
        .filter(|judgment| judgment.state == TraceState::Alive)
        .map(|judgment| (judgment.link.item.format_iri(), judgment.link.place.clone()))
        .collect();
    for judgment in &mut judgments {
        let key = (judgment.link.item.format_iri(), judgment.link.place.clone());
        if judgment.state == TraceState::Drift && alive.contains(&key) {
            judgment.state = TraceState::Past;
            judgment.is_file_missing = false;
        }
    }
    judgments
}
