use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::rc::Rc;

use vg_store::{ConceptLine, ConceptMap, is_pattern_match};

use crate::code_facts::{CodeReader, FileFacts, LinkKind};
use crate::code_graph::{FileArrows, draw_arrows};
use crate::import_resolve::ImportResolver;
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, describe_intent_file,
    describe_language, is_outside_project, read_last_segment, sort_findings, split_place,
};
use crate::intent_places::normalize_place;

pub const CONCEPT_MAP_FILE: &str = ".vg/ontology/concepts";

const NO_AT: &str = "at 없음";

const NOT_LISTED: &str = "git cannot list the project files here, so the concept map and design relations are not checked";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesignRelation {
    pub spec: String,
    pub block: String,
    pub from: String,
    pub rel: String,
    pub to: String,
    pub places: Vec<String>,
}

fn has_concept(map: &ConceptMap, concept: &str) -> bool {
    map.lines.iter().any(|line| line.concept == concept)
}

fn format_concept_line(line: &ConceptLine) -> String {
    format!("{}: {}", line.concept, line.patterns.join(" "))
}

fn find_empty_lines(
    map: &ConceptMap,
    project_files: Option<&[String]>,
    commit: &str,
) -> Vec<IntentFinding> {
    map.lines
        .iter()
        .filter_map(|line| {
            let (verdict, evidence) = match project_files {
                None => (IntentVerdict::Unchecked, NOT_LISTED.to_owned()),
                Some(files)
                    if !files.iter().any(|path| {
                        line.patterns
                            .iter()
                            .any(|pattern| is_pattern_match(pattern, path))
                    }) =>
                {
                    (IntentVerdict::Absence, format_concept_line(line))
                }
                Some(_) => return None,
            };
            Some(IntentFinding {
                verdict,
                spec: String::new(),
                block: String::new(),
                place: line.concept.clone(),
                file: CONCEPT_MAP_FILE.to_owned(),
                evidence,
                line: String::new(),
                commit: commit.to_owned(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
struct ConceptPlaces {
    files: BTreeSet<String>,
    symbols: BTreeSet<String>,
}

fn list_concept_places<'r>(
    relations: &'r [DesignRelation],
    map: &'r ConceptMap,
    project_files: Option<&[String]>,
) -> BTreeMap<&'r str, ConceptPlaces> {
    let mut places: BTreeMap<&str, ConceptPlaces> = BTreeMap::new();
    for relation in relations {
        for place in &relation.places {
            let (path_part, symbol) = split_place(place);
            if is_outside_project(path_part) {
                continue;
            }
            let Some(path) = normalize_place(path_part) else {
                continue;
            };
            let concept = places.entry(relation.from.as_str()).or_default();
            concept.files.insert(path);
            if let Some(symbol) = symbol {
                concept.symbols.insert(read_last_segment(symbol).to_owned());
            }
        }
    }
    for path in project_files.unwrap_or_default() {
        if let Some(concept) = map.find_concept(path) {
            places
                .entry(concept)
                .or_default()
                .files
                .insert(path.clone());
        }
    }
    places
}

struct RelationJudgment {
    verdict: IntentVerdict,
    file: String,
    evidence: String,
    line: String,
}

impl RelationJudgment {
    fn new(verdict: IntentVerdict, file: String, evidence: String) -> Self {
        Self {
            verdict,
            file,
            evidence,
            line: String::new(),
        }
    }

    fn converge(file: &str, line: &str, evidence: String) -> Self {
        Self {
            verdict: IntentVerdict::Convergence,
            file: file.to_owned(),
            evidence,
            line: line.to_owned(),
        }
    }
}

struct FileView {
    lines: Vec<String>,
    facts: FileFacts,
    drawn: FileArrows,
}

impl FileView {
    fn is_import_line(&self, line: usize) -> bool {
        self.facts.links.iter().any(|link| {
            link.kind == LinkKind::Import
                && (link.line..=link.end_line.max(link.line)).contains(&line)
        })
    }

    fn list_name_uses<'s>(
        &'s self,
        symbols: &'s BTreeSet<String>,
    ) -> impl Iterator<Item = usize> + 's {
        self.facts
            .code_names
            .iter()
            .filter(|used| symbols.contains(&used.name))
            .filter(|used| {
                !self
                    .facts
                    .definitions
                    .iter()
                    .any(|definition| definition.name == used.name && definition.line == used.line)
            })
            .map(|used| used.line)
    }

    fn find_name_use(&self, symbols: &BTreeSet<String>) -> Option<&str> {
        self.list_name_uses(symbols)
            .min()
            .and_then(|line| self.lines.get(line))
            .map(String::as_str)
    }

    fn has_name_use_outside_imports(&self, symbols: &BTreeSet<String>) -> bool {
        self.list_name_uses(symbols)
            .any(|line| !self.is_import_line(line))
    }

    fn find_import<'s>(&'s self, files: &BTreeSet<String>) -> Option<&'s str> {
        self.drawn
            .arrows
            .iter()
            .find(|arrow| files.contains(&arrow.to))
            .map(|arrow| arrow.evidence.as_str())
    }
}

struct RelationContext<'r, 'a, R, F> {
    reading: &'r mut ProjectReading<'a, R, F>,
    resolver: &'r ImportResolver,
    views: BTreeMap<String, Result<Rc<FileView>, String>>,
}

impl<R, F> RelationContext<'_, '_, R, F>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    fn read_source(&mut self, path: &str) -> Result<String, String> {
        match self.reading.read_text(path) {
            FileText::Read(source) => Ok(source.clone()),
            FileText::Missing => Err(format!("{path} does not exist")),
            FileText::Failed(error) => Err(format!("cannot read {path}: {error}")),
        }
    }

    fn describe_unread_language(&self, path: &str) -> Option<String> {
        describe_language(path, self.reading.reader.find_language(Path::new(path)))
    }

    fn build_view(&mut self, path: &str) -> Result<Rc<FileView>, String> {
        if let Some(reason) = self.describe_unread_language(path) {
            return Err(reason);
        }
        let source = self.read_source(path)?;
        let facts = self.reading.read_facts(path, &source).clone()?;
        let drawn = draw_arrows(self.resolver, path, &source, &facts);
        Ok(Rc::new(FileView {
            lines: source.lines().map(|line| line.trim().to_owned()).collect(),
            facts,
            drawn,
        }))
    }

    fn read_view(&mut self, path: &str) -> Result<Rc<FileView>, String> {
        if let Some(view) = self.views.get(path) {
            return view.clone();
        }
        let view = self.build_view(path);
        self.views.insert(path.to_owned(), view.clone());
        view
    }

    fn find_bridge(
        &mut self,
        path: &str,
        view: &FileView,
        from: &ConceptPlaces,
        to: &ConceptPlaces,
    ) -> Option<RelationJudgment> {
        if to.symbols.is_empty() {
            return None;
        }
        for arrow in &view.drawn.arrows {
            if from.files.contains(&arrow.to) {
                continue;
            }
            let Ok(bridge) = self.read_view(&arrow.to) else {
                continue;
            };
            if bridge.has_name_use_outside_imports(&to.symbols) {
                return Some(RelationJudgment::converge(
                    path,
                    &arrow.evidence,
                    format!("{} via {}", arrow.evidence, arrow.to),
                ));
            }
        }
        None
    }

    fn has_no_code_file(&self, to: &ConceptPlaces) -> bool {
        to.files
            .iter()
            .all(|path| self.describe_unread_language(path).is_some())
    }

    fn has_no_file(&mut self, to: &ConceptPlaces) -> bool {
        to.files
            .iter()
            .all(|path| !matches!(self.reading.read_text(path), FileText::Read(_)))
    }

    fn judge(
        &mut self,
        relation: &DesignRelation,
        from: &ConceptPlaces,
        to: &ConceptPlaces,
        unmapped: &[&str],
    ) -> RelationJudgment {
        let mut problems = Vec::new();
        let mut views = Vec::new();
        for path in &from.files {
            match self.read_view(path) {
                Ok(view) => views.push((path.as_str(), view)),
                Err(reason) => problems.push(reason),
            }
        }
        for (path, view) in &views {
            if let Some(line) = view.find_name_use(&to.symbols) {
                return RelationJudgment::converge(path, line, line.to_owned());
            }
        }
        for (path, view) in &views {
            if let Some(line) = view.find_import(&to.files) {
                return RelationJudgment::converge(path, line, line.to_owned());
            }
        }
        let mut unresolved = BTreeSet::new();
        for (path, view) in &views {
            if let Some(judgment) = self.find_bridge(path, view, from, to) {
                return judgment;
            }
            unresolved.extend(
                view.drawn
                    .unresolved
                    .iter()
                    .map(|link| format!("{path}: {link}")),
            );
        }
        let Some(first) = views.first().map(|(path, _)| (*path).to_owned()) else {
            return RelationJudgment::new(
                IntentVerdict::Unchecked,
                from.files.first().cloned().unwrap_or_default(),
                problems.join("; "),
            );
        };
        let read_files: Vec<&str> = views.iter().map(|(path, _)| *path).collect();
        let to_files: Vec<&str> = to.files.iter().map(String::as_str).collect();
        let mut evidence = format!(
            "no line in {} uses or links to {} ({})",
            read_files.join(", "),
            relation.to,
            to_files.join(", ")
        );
        for (path, view) in &views {
            if view.facts.has_syntax_error {
                evidence.push_str(&format!("; {path} has a syntax error"));
            }
        }
        let mut doubts = Vec::new();
        if self.has_no_file(to) {
            doubts.push(format!("no place file of {} can be read", relation.to));
        } else if to.symbols.is_empty() {
            let shared: Vec<&str> = to
                .files
                .intersection(&from.files)
                .map(String::as_str)
                .collect();
            if !shared.is_empty() {
                doubts.push(format!(
                    "{} has no symbol and shares {} with {}",
                    relation.to,
                    shared.join(", "),
                    relation.from
                ));
            } else if self.has_no_code_file(to) {
                doubts.push(format!(
                    "{} has no symbol and no file in a language this build reads",
                    relation.to
                ));
            }
        }
        if !unresolved.is_empty() {
            doubts.push(format!(
                "cannot resolve {}",
                unresolved.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        doubts.extend(
            unmapped
                .iter()
                .map(|concept| format!("the places of {concept} come only from at")),
        );
        if doubts.is_empty() {
            return RelationJudgment::new(IntentVerdict::Absence, first, evidence);
        }
        evidence.push_str("; ");
        evidence.push_str(&doubts.join("; "));
        RelationJudgment::new(IntentVerdict::Unchecked, first, evidence)
    }
}

pub(crate) fn read_text_file<F>(read_file: &F, path: &str) -> Result<String, String>
where
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    read_file(Path::new(path))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|error| error.to_string())
}

pub(crate) fn describe_relation(relation: &DesignRelation) -> String {
    format!("{} {} {}", relation.from, relation.rel, relation.to)
}

fn describe_no_place(concepts: &[&str]) -> String {
    let named: Vec<String> = concepts
        .iter()
        .map(|concept| format!("{concept} has no place in an at or in {CONCEPT_MAP_FILE}"))
        .collect();
    format!("{}; {NO_AT}", named.join("; "))
}

pub fn check_design_relations<R, F>(
    relations: &[DesignRelation],
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    commit: &str,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let places = list_concept_places(relations, map, project_files);
    let find_places = |concept: &str| places.get(concept).cloned().unwrap_or_default();
    let resolver = ImportResolver::load(project_files.unwrap_or_default(), |path: &str| {
        read_text_file(&read_file, path)
    });
    let mut reading = ProjectReading::new(reader, read_file);
    let mut context = RelationContext {
        reading: &mut reading,
        resolver: &resolver,
        views: BTreeMap::new(),
    };
    let mut findings = find_empty_lines(map, project_files, commit);
    for relation in relations {
        if relation.from == relation.to {
            continue;
        }
        let from = find_places(&relation.from);
        let to = find_places(&relation.to);
        let has_place = |concept: &str, places: &ConceptPlaces| {
            !places.files.is_empty() || (project_files.is_none() && has_concept(map, concept))
        };
        let placeless: Vec<&str> = [(&relation.from, &from), (&relation.to, &to)]
            .into_iter()
            .filter(|(concept, places)| !has_place(concept, places))
            .map(|(concept, _)| concept.as_str())
            .collect();
        let judgment = if !placeless.is_empty() {
            if !relation.places.is_empty() {
                continue;
            }
            RelationJudgment::new(
                IntentVerdict::Unchecked,
                describe_intent_file(&relation.spec),
                describe_no_place(&placeless),
            )
        } else if project_files.is_none() {
            RelationJudgment::new(
                IntentVerdict::Unchecked,
                CONCEPT_MAP_FILE.to_owned(),
                NOT_LISTED.to_owned(),
            )
        } else {
            let unmapped: Vec<&str> = [&relation.from, &relation.to]
                .into_iter()
                .filter(|concept| !has_concept(map, concept))
                .map(String::as_str)
                .collect();
            context.judge(relation, &from, &to, &unmapped)
        };
        findings.push(IntentFinding {
            verdict: judgment.verdict,
            spec: relation.spec.clone(),
            block: relation.block.clone(),
            place: describe_relation(relation),
            file: judgment.file,
            evidence: judgment.evidence,
            line: judgment.line,
            commit: commit.to_owned(),
        });
    }
    sort_findings(&mut findings);
    findings
}
