use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{ConceptLine, ConceptMap, is_pattern_match};

use crate::code_facts::{CodeReader, DefinitionScope, FileFacts, Link, LinkKind};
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

pub(crate) fn list_top_level_names(facts: &FileFacts) -> Vec<String> {
    facts
        .definitions
        .iter()
        .filter(|definition| definition.scope == DefinitionScope::TopLevel)
        .map(|definition| definition.name.clone())
        .collect()
}

pub(crate) struct TargetNames {
    names: BTreeSet<String>,
    paths: Vec<String>,
}

fn read_stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
}

fn strip_extension(path: &str) -> &str {
    let name_start = path.rfind('/').map_or(0, |at| at + 1);
    match path[name_start..].rfind('.') {
        Some(dot) if dot > 0 => &path[..name_start + dot],
        _ => path,
    }
}

fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .filter(|word| !word.is_empty())
}

fn join_relative(base: &str, text: &str) -> String {
    let mut parts: Vec<&str> = Path::new(base)
        .parent()
        .and_then(|parent| parent.to_str())
        .map(|parent| parent.split('/').filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn is_relative(text: &str) -> bool {
    matches!(text, "." | "..") || text.starts_with("./") || text.starts_with("../")
}

fn read_parent(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..at])
}

fn is_resolved_path(target: &str, resolved: &str, allows_folder: bool) -> bool {
    target == resolved
        || strip_extension(target) == strip_extension(resolved)
        || (allows_folder && read_parent(target) == resolved)
}

fn strip_import_prefix(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix("package:") {
        return rest.split_once('/').map_or(rest, |(_, path)| path);
    }
    ["@/", "~/"]
        .iter()
        .find_map(|alias| text.strip_prefix(alias))
        .unwrap_or(text)
}

fn is_folder_path(target: &str, written: &str) -> bool {
    let folder = read_parent(target);
    !folder.is_empty() && (written == folder || written.ends_with(&format!("/{folder}")))
}

fn split_import_tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ';' | '(' | ')'))
        .filter(|token| !token.is_empty())
}

fn is_same_path(target: &str, written: &str) -> bool {
    let written = written.strip_prefix("./").unwrap_or(written);
    if written.is_empty() {
        return false;
    }
    let is_suffix = |whole: &str, tail: &str| whole == tail || whole.ends_with(&format!("/{tail}"));
    is_suffix(target, written) || is_suffix(strip_extension(target), strip_extension(written))
}

impl TargetNames {
    pub(crate) fn build<D>(files: &[&str], mut read_definitions: D) -> Self
    where
        D: FnMut(&str) -> Vec<String>,
    {
        let mut names = BTreeSet::new();
        for path in files {
            let stem = read_stem(path);
            if !stem.is_empty() {
                names.insert(stem.to_owned());
            }
            names.extend(read_definitions(path));
        }
        Self {
            names,
            paths: files.iter().map(|path| (*path).to_owned()).collect(),
        }
    }

    pub(crate) fn find_named_links<'f>(
        &'f self,
        facts: &'f FileFacts,
        source_file: &'f str,
    ) -> impl Iterator<Item = &'f Link> {
        facts.links.iter().filter(move |link| match link.kind {
            LinkKind::Import => self.is_import_named(source_file, &link.text),
            LinkKind::StringPath => self.is_path_named(source_file, &link.text, false),
        })
    }

    pub(crate) fn find_named_lines(&self, facts: &FileFacts, source_file: &str) -> BTreeSet<usize> {
        self.find_named_links(facts, source_file)
            .map(|link| link.line)
            .collect()
    }

    fn is_path_named(&self, source_file: &str, text: &str, allows_folder: bool) -> bool {
        if is_relative(text) {
            let resolved = join_relative(source_file, text);
            return self
                .paths
                .iter()
                .any(|path| is_resolved_path(path, &resolved, allows_folder));
        }
        let written = strip_import_prefix(text);
        self.paths.iter().any(|path| {
            is_same_path(path, written)
                || (allows_folder && source_file.ends_with(".go") && is_folder_path(path, written))
        })
    }

    pub(crate) fn is_import_named(&self, source_file: &str, text: &str) -> bool {
        split_import_tokens(text).any(|token| {
            if token.contains('/') {
                self.is_path_named(source_file, token, true)
            } else {
                split_words(token).any(|word| self.names.contains(word))
            }
        })
    }
}

struct RelationJudgment {
    verdict: IntentVerdict,
    file: String,
    evidence: String,
}

fn read_line_text(source: &str, line: usize) -> String {
    source.lines().nth(line).map_or("", str::trim).to_owned()
}

struct RelationContext<'r, 'a, R, F> {
    reading: &'r mut ProjectReading<'a, R, F>,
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

    fn collect_target_names(&mut self, files: &[&str]) -> TargetNames {
        TargetNames::build(files, |path| {
            self.read_file_facts(path)
                .map(|(_, facts)| list_top_level_names(&facts))
                .unwrap_or_default()
        })
    }

    fn judge(
        &mut self,
        relation: &DesignRelation,
        from_files: &[&str],
        to_files: &[&str],
    ) -> RelationJudgment {
        let target = self.collect_target_names(to_files);
        let mut problems = Vec::new();
        let mut read_files = Vec::new();
        let mut syntax_errors = Vec::new();
        for path in from_files {
            let (source, facts) = match self.read_file_facts(path) {
                Ok(read) => read,
                Err(reason) => {
                    problems.push(reason);
                    continue;
                }
            };
            read_files.push(*path);
            if let Some(&line) = target.find_named_lines(&facts, path).first() {
                return RelationJudgment {
                    verdict: IntentVerdict::Convergence,
                    file: (*path).to_owned(),
                    evidence: read_line_text(&source, line),
                };
            }
            if facts.has_syntax_error {
                syntax_errors.push(format!("{path} has a syntax error"));
            }
        }
        let Some(first) = read_files.first().map(|path| (*path).to_owned()) else {
            return RelationJudgment {
                verdict: IntentVerdict::Unchecked,
                file: from_files.first().map_or("", |path| *path).to_owned(),
                evidence: problems.join("; "),
            };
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
        RelationJudgment {
            verdict: IntentVerdict::Absence,
            file: first,
            evidence,
        }
    }
}

fn describe_relation(relation: &DesignRelation) -> String {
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
    let mut reading = ProjectReading::new(reader, read_file);
    let mut context = RelationContext {
        reading: &mut reading,
    };
    let mut findings = find_empty_lines(map, project_files, commit);
    for relation in relations {
        let missing: Vec<String> = [&relation.from, &relation.to]
            .into_iter()
            .filter(|concept| !has_concept(map, concept))
            .map(|concept| describe_missing_concept(concept, relations))
            .collect();
        let judgment = if !missing.is_empty() {
            RelationJudgment {
                verdict: IntentVerdict::Unchecked,
                file: CONCEPT_MAP_FILE.to_owned(),
                evidence: missing.join("; "),
            }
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
                RelationJudgment {
                    verdict: IntentVerdict::Unchecked,
                    file: CONCEPT_MAP_FILE.to_owned(),
                    evidence: empty.join("; "),
                }
            }
        } else {
            RelationJudgment {
                verdict: IntentVerdict::Unchecked,
                file: CONCEPT_MAP_FILE.to_owned(),
                evidence: NOT_LISTED.to_owned(),
            }
        };
        findings.push(IntentFinding {
            verdict: judgment.verdict,
            spec: relation.spec.clone(),
            block: relation.block.clone(),
            place: describe_relation(relation),
            file: judgment.file,
            evidence: judgment.evidence,
            commit: commit.to_owned(),
        });
    }
    sort_findings(&mut findings);
    findings
}
