use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::rc::Rc;

use vg_store::{ConceptLine, ConceptMap, is_pattern_match};

use crate::code_facts::{CodeReader, DefinitionScope, FileFacts, Link, LinkKind};
use crate::code_graph::{FileArrows, draw_arrows};
use crate::import_resolve::{ImportResolver, Resolution};
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, describe_intent_file,
    describe_language, is_outside_project, read_last_segment, sort_findings, split_place,
};
use crate::intent_places::normalize_place;

pub const CONCEPT_MAP_FILE: &str = ".vg/ontology/concepts";

const NO_AT: &str = "at 없음";

const PATH_SEPARATOR: &str = "::";

const SHORTEST_REACHED_NAME: usize = 4;

const EXTENSION_KIND: &str = "impl";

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

fn is_path_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == ':'
}

fn read_last_name(target: &str) -> &str {
    target
        .rsplit(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .next()
        .unwrap_or_default()
}

fn read_inline_path<'l>(line: &'l str, name: &str) -> Option<&'l str> {
    line.match_indices(name).find_map(|(at, _)| {
        let end = at + name.len();
        if line[end..].starts_with(is_path_letter) {
            return None;
        }
        let start = line[..at]
            .char_indices()
            .rev()
            .find(|(_, letter)| !is_path_letter(*letter))
            .map_or(0, |(before, letter)| before + letter.len_utf8());
        let path = line[start..end].trim_start_matches(':');
        path.strip_suffix(name)
            .is_some_and(|head| head.ends_with(PATH_SEPARATOR))
            .then_some(path)
    })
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

    fn list_imports_of<'s>(&'s self, name: &'s str) -> impl Iterator<Item = String> + 's {
        self.drawn
            .arrows
            .iter()
            .filter(move |arrow| read_last_name(&arrow.target) == name)
            .map(|arrow| arrow.to.clone())
    }

    fn has_arrow_naming(&self, files: &[String], name: &str) -> bool {
        self.drawn.arrows.iter().any(|arrow| {
            let last = arrow
                .target
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_' || c == '*'))
                .next()
                .unwrap_or_default();
            files.contains(&arrow.to) && (last == name || last == "*")
        })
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

    fn list_reached_names(
        &mut self,
        from: &ConceptPlaces,
        own_names: &BTreeSet<&str>,
        to: &ConceptPlaces,
    ) -> BTreeMap<String, Vec<String>> {
        let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in to.files.difference(&from.files) {
            let Ok(target) = self.read_view(file) else {
                continue;
            };
            let named = target.facts.definitions.iter().filter(|definition| {
                definition.scope == DefinitionScope::TopLevel && definition.kind != EXTENSION_KIND
            });
            for definition in named {
                let name = definition.name.as_str();
                if name.chars().count() >= SHORTEST_REACHED_NAME && !own_names.contains(name) {
                    owners
                        .entry(name.to_owned())
                        .or_default()
                        .push(file.clone());
                }
            }
        }
        owners
    }

    fn resolve_inline_path(&self, path: &str, line: &str, name: &str) -> Vec<String> {
        let Some(target) = read_inline_path(line, name) else {
            return Vec::new();
        };
        let link = Link {
            line: 0,
            end_line: 0,
            kind: LinkKind::Import,
            text: target.to_owned(),
            targets: vec![target.to_owned()],
        };
        self.resolver
            .resolve(path, &link)
            .into_iter()
            .filter_map(|(_, resolution)| match resolution {
                Resolution::Files(files) => Some(files),
                Resolution::Outside | Resolution::Unresolved(_) => None,
            })
            .flatten()
            .collect()
    }

    fn find_reached_name(
        &mut self,
        path: &str,
        view: &FileView,
        from: &ConceptPlaces,
        owners: &BTreeMap<String, Vec<String>>,
    ) -> Option<RelationJudgment> {
        let mut uses: Vec<(bool, usize, &str)> = view
            .facts
            .code_names
            .iter()
            .filter(|used| owners.contains_key(&used.name))
            .map(|used| {
                (
                    view.is_import_line(used.line),
                    used.line,
                    used.name.as_str(),
                )
            })
            .collect();
        uses.sort_unstable();
        for (_, at, name) in uses {
            let (Some(line), Some(targets)) = (view.lines.get(at), owners.get(name)) else {
                continue;
            };
            let mut reached = self.resolve_inline_path(path, line, name);
            reached.extend(view.list_imports_of(name));
            for file in reached {
                if targets.contains(&file) {
                    return Some(RelationJudgment::converge(path, line, line.clone()));
                }
                if from.files.contains(&file) {
                    continue;
                }
                let Ok(bridge) = self.read_view(&file) else {
                    continue;
                };
                if bridge.has_arrow_naming(targets, name) {
                    return Some(RelationJudgment::converge(
                        path,
                        line,
                        format!("{line} via {file}"),
                    ));
                }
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
        let own_names: BTreeSet<&str> = views
            .iter()
            .flat_map(|(_, view)| &view.facts.definitions)
            .map(|definition| definition.name.as_str())
            .collect();
        let owners = self.list_reached_names(from, &own_names, to);
        for (path, view) in &views {
            if let Some(judgment) = self.find_reached_name(path, view, from, &owners) {
                return judgment;
            }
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
