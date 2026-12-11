use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{ConceptLine, ConceptMap, is_pattern_match};

use crate::code_facts::{CodeReader, FileFacts};
use crate::code_graph::draw_arrows;
use crate::import_resolve::ImportResolver;
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, describe_language, sort_findings,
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

pub(crate) fn group_concept_files<'a>(
    map: &'a ConceptMap,
    project_files: &'a [String],
) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut owned: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in project_files {
        if let Some(concept) = map.find_concept(path) {
            owned.entry(concept).or_default().push(path.as_str());
        }
    }
    for files in owned.values_mut() {
        files.sort_unstable();
        files.dedup();
    }
    owned
}

fn has_concept(map: &ConceptMap, concept: &str) -> bool {
    map.lines.iter().any(|line| line.concept == concept)
}

fn list_concept_files<'a>(owned: &BTreeMap<&str, Vec<&'a str>>, concept: &str) -> Vec<&'a str> {
    owned.get(concept).cloned().unwrap_or_default()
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

fn list_candidates(concept: &str, relations: &[DesignRelation]) -> Vec<String> {
    let mut candidates = BTreeSet::new();
    for relation in relations.iter().filter(|relation| relation.from == concept) {
        for place in &relation.places {
            let path = place
                .split_once('#')
                .map_or(place.as_str(), |(path, _)| path);
            if let Some(path) = normalize_place(path) {
                candidates.insert(format!("{concept}: {path} ({})", relation.spec));
            }
        }
    }
    candidates.into_iter().collect()
}

fn describe_missing_concept(concept: &str, relations: &[DesignRelation]) -> String {
    let candidates = list_candidates(concept, relations);
    if candidates.is_empty() {
        format!("{concept} is not in {CONCEPT_MAP_FILE}; {NO_AT}")
    } else {
        format!(
            "{concept} is not in {CONCEPT_MAP_FILE}; add a line like {}",
            candidates.join(", ")
        )
    }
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
}

struct RelationContext<'r, 'a, R, F> {
    reading: &'r mut ProjectReading<'a, R, F>,
    resolver: &'r ImportResolver,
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

    fn read_file_facts(&mut self, path: &str) -> Result<(String, FileFacts), String> {
        if let Some(reason) =
            describe_language(path, self.reading.reader.find_language(Path::new(path)))
        {
            return Err(reason);
        }
        let source = self.read_source(path)?;
        let facts = self.reading.read_facts(path, &source).clone()?;
        Ok((source, facts))
    }

    fn judge(
        &mut self,
        relation: &DesignRelation,
        from_files: &[&str],
        to_files: &[&str],
    ) -> RelationJudgment {
        let mut problems = Vec::new();
        let mut read_files = Vec::new();
        let mut syntax_errors = Vec::new();
        let mut unresolved = Vec::new();
        for path in from_files {
            let (source, facts) = match self.read_file_facts(path) {
                Ok(read) => read,
                Err(reason) => {
                    problems.push(reason);
                    continue;
                }
            };
            read_files.push(*path);
            let drawn = draw_arrows(self.resolver, path, &source, &facts);
            if let Some(arrow) = drawn
                .arrows
                .iter()
                .find(|arrow| to_files.contains(&arrow.to.as_str()))
            {
                return RelationJudgment {
                    verdict: IntentVerdict::Convergence,
                    file: (*path).to_owned(),
                    evidence: arrow.evidence.clone(),
                    line: arrow.evidence.clone(),
                };
            }
            unresolved.extend(
                drawn
                    .unresolved
                    .into_iter()
                    .map(|link| format!("{path}: {link}")),
            );
            if facts.has_syntax_error {
                syntax_errors.push(format!("{path} has a syntax error"));
            }
        }
        let Some(first) = read_files.first().map(|path| (*path).to_owned()) else {
            return RelationJudgment::new(
                IntentVerdict::Unchecked,
                from_files.first().map_or("", |path| *path).to_owned(),
                problems.join("; "),
            );
        };
        let mut evidence = format!(
            "no line in {} links to {} ({})",
            read_files.join(", "),
            relation.to,
            to_files.join(", ")
        );
        for note in syntax_errors {
            evidence.push_str("; ");
            evidence.push_str(&note);
        }
        if !unresolved.is_empty() {
            evidence.push_str("; cannot resolve ");
            evidence.push_str(&unresolved.join(", "));
            return RelationJudgment::new(IntentVerdict::Unchecked, first, evidence);
        }
        RelationJudgment::new(IntentVerdict::Absence, first, evidence)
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
    let owned = project_files.map(|files| group_concept_files(map, files));
    let resolver = ImportResolver::load(project_files.unwrap_or_default(), |path: &str| {
        read_text_file(&read_file, path)
    });
    let mut reading = ProjectReading::new(reader, read_file);
    let mut context = RelationContext {
        reading: &mut reading,
        resolver: &resolver,
    };
    let mut findings = find_empty_lines(map, project_files, commit);
    for relation in relations {
        let missing: Vec<String> = [&relation.from, &relation.to]
            .into_iter()
            .filter(|concept| !has_concept(map, concept))
            .map(|concept| describe_missing_concept(concept, relations))
            .collect();
        let judgment = if !missing.is_empty() {
            RelationJudgment::new(
                IntentVerdict::Unchecked,
                CONCEPT_MAP_FILE.to_owned(),
                missing.join("; "),
            )
        } else if let Some(owned) = &owned {
            let from_files = list_concept_files(owned, &relation.from);
            let to_files = list_concept_files(owned, &relation.to);
            let empty: Vec<String> = [(&relation.from, &from_files), (&relation.to, &to_files)]
                .into_iter()
                .filter(|(_, files)| files.is_empty())
                .map(|(concept, _)| {
                    format!("{concept} has no file of its own in {CONCEPT_MAP_FILE}")
                })
                .collect();
            if empty.is_empty() {
                context.judge(relation, &from_files, &to_files)
            } else {
                RelationJudgment::new(
                    IntentVerdict::Unchecked,
                    CONCEPT_MAP_FILE.to_owned(),
                    empty.join("; "),
                )
            }
        } else {
            RelationJudgment::new(
                IntentVerdict::Unchecked,
                CONCEPT_MAP_FILE.to_owned(),
                NOT_LISTED.to_owned(),
            )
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
