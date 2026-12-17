use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path};

use vg_store::{ConceptMap, IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, FileFacts, LanguageSupport};
use crate::invariant_check::check_invariants_with_options;
use crate::query::normalize_place;
use crate::relation_check::{DesignRelation, check_design_relations_with_scip};
use crate::scip::ScipIndex;
use crate::structural_check::check_structural_invariants;
use crate::test_report::{TestReportError, read_junit_report};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntentVerdict {
    Absence,
    InvariantViolation,
    ForbiddenLink,
    Convergence,
    Unchecked,
}

impl IntentVerdict {
    #[must_use]
    pub fn read_name(self) -> &'static str {
        match self {
            Self::Absence => "Absence",
            Self::InvariantViolation => "Invariant violation",
            Self::ForbiddenLink => "Forbidden link",
            Self::Convergence => "Convergence",
            Self::Unchecked => "Unchecked",
        }
    }

    #[must_use]
    pub fn is_failure(self) -> bool {
        matches!(
            self,
            Self::Absence | Self::InvariantViolation | Self::ForbiddenLink
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentFinding {
    pub verdict: IntentVerdict,
    pub spec: String,
    pub block: String,
    pub place: String,
    pub file: String,
    pub evidence: String,
    pub line: String,
    pub commit: String,
    pub target_hash: String,
}

impl IntentFinding {
    fn rank(&self) -> (IntentVerdict, &str, (&str, u64), &str, &str, &str) {
        (
            self.verdict,
            &self.spec,
            split_block_number(&self.block),
            &self.block,
            &self.place,
            &self.evidence,
        )
    }
}

fn split_block_number(block: &str) -> (&str, u64) {
    let digits_at = block
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(block.len());
    let (letters, digits) = block.split_at(digits_at);
    (letters, digits.parse().unwrap_or(0))
}

pub(crate) enum FileText {
    Missing,
    Failed(String),
    Read(String),
}

pub(crate) struct ProjectReading<'a, R, F> {
    pub(crate) reader: &'a R,
    read_file: F,
    texts: BTreeMap<String, FileText>,
    facts: BTreeMap<String, Result<FileFacts, String>>,
}

impl<'a, R, F> ProjectReading<'a, R, F>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    pub(crate) fn new(reader: &'a R, read_file: F) -> Self {
        Self {
            reader,
            read_file,
            texts: BTreeMap::new(),
            facts: BTreeMap::new(),
        }
    }

    pub(crate) fn read_text(&mut self, path: &str) -> &FileText {
        let read_file = &self.read_file;
        self.texts
            .entry(path.to_owned())
            .or_insert_with(|| match read_file(Path::new(path)) {
                Ok(bytes) => FileText::Read(String::from_utf8_lossy(&bytes).into_owned()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => FileText::Missing,
                Err(error) => FileText::Failed(error.to_string()),
            })
    }

    pub(crate) fn read_facts(&mut self, path: &str, source: &str) -> &Result<FileFacts, String> {
        let reader = self.reader;
        self.facts.entry(path.to_owned()).or_insert_with(|| {
            reader
                .read_facts(Path::new(path), source)
                .map_err(|error| error.to_string())
        })
    }

    pub(crate) fn compute_target_hash(&mut self, places: &[String]) -> String {
        let mut entries = Vec::new();
        for place in places {
            let (path_part, Some(symbol)) = split_place(place) else {
                continue;
            };
            if is_outside_project(path_part) {
                continue;
            }
            let Some(file) = normalize_place(path_part) else {
                continue;
            };
            let source = match self.read_text(&file) {
                FileText::Read(text) => text.clone(),
                FileText::Missing | FileText::Failed(_) => continue,
            };
            let target_name = read_last_segment(symbol);
            if target_name.is_empty() {
                continue;
            }
            let Ok(facts) = self.read_facts(&file, &source) else {
                continue;
            };
            for definition in &facts.definitions {
                if definition.name == target_name && definition.body_hash != 0 {
                    entries.push(format!(
                        "{file}#{}:{:016x}",
                        definition.name, definition.body_hash
                    ));
                }
            }
        }
        if entries.is_empty() {
            return String::new();
        }
        entries.sort();
        entries.dedup();
        format!(
            "{:016x}",
            crate::code_facts::hash_canonical_text(&entries.join("\n"))
        )
    }
}

pub(crate) fn compute_target_hash<R, F>(places: &[String], reader: &R, read_file: &F) -> String
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let mut reading = ProjectReading::new(reader, |path: &Path| read_file(path));
    reading.compute_target_hash(places)
}

struct Judgment {
    verdict: IntentVerdict,
    file: String,
    evidence: String,
    line: String,
}

impl Judgment {
    fn new(verdict: IntentVerdict, file: &str, evidence: String) -> Self {
        Self {
            verdict,
            file: file.to_owned(),
            evidence,
            line: String::new(),
        }
    }

    fn converge_on_line(file: &str, line: String) -> Self {
        Self {
            verdict: IntentVerdict::Convergence,
            file: file.to_owned(),
            evidence: line.clone(),
            line,
        }
    }
}

pub(crate) fn split_place(place: &str) -> (&str, Option<&str>) {
    match place.split_once('#') {
        Some((path, symbol)) if !symbol.trim().is_empty() => (path, Some(symbol.trim())),
        Some((path, _)) => (path, None),
        None => (place, None),
    }
}

const INTENT_FOLDER: &str = ".vg/ontology/intent";

pub(crate) fn describe_intent_file(spec: &str) -> String {
    format!("{INTENT_FOLDER}/{spec}.json")
}

pub(crate) fn is_outside_project(place: &str) -> bool {
    let path = place.trim();
    let path = Path::new(path);
    path.is_absolute()
        || place.trim().starts_with('/')
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
}

pub(crate) fn read_last_segment(symbol: &str) -> &str {
    symbol
        .rsplit(['.', ':'])
        .find(|segment| !segment.is_empty())
        .unwrap_or(symbol)
}

pub(crate) fn describe_language(path: &str, support: LanguageSupport) -> Option<String> {
    match support {
        LanguageSupport::Compiled(_) => None,
        LanguageSupport::NotCompiled(language) => Some(format!(
            "{path} is {language}, which this build does not read"
        )),
        LanguageSupport::Unknown => Some(
            Path::new(path)
                .extension()
                .and_then(|extension| extension.to_str())
                .map_or_else(
                    || format!("{path} has no extension that a reader knows"),
                    |extension| {
                        format!("{path} has the extension .{extension}, which no reader knows")
                    },
                ),
        ),
    }
}

fn judge_place<R, F>(reading: &mut ProjectReading<'_, R, F>, place: &str) -> Judgment
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let (path_part, symbol) = split_place(place);
    let Some(path) = normalize_place(path_part) else {
        return Judgment::new(
            IntentVerdict::Unchecked,
            "",
            format!("{place} names no file"),
        );
    };
    if is_outside_project(path_part) {
        return Judgment::new(
            IntentVerdict::Unchecked,
            &path,
            format!("{path} is outside the project"),
        );
    }
    let source = match reading.read_text(&path) {
        FileText::Missing => {
            return Judgment::new(
                IntentVerdict::Absence,
                &path,
                format!("{path} does not exist"),
            );
        }
        FileText::Failed(error) => {
            return Judgment::new(
                IntentVerdict::Absence,
                &path,
                format!("cannot read {path}: {error}"),
            );
        }
        FileText::Read(source) => source.clone(),
    };
    let Some(symbol) = symbol else {
        return Judgment::new(IntentVerdict::Convergence, &path, path.clone());
    };
    if let Some(reason) = describe_language(&path, reading.reader.find_language(Path::new(&path))) {
        return Judgment::new(IntentVerdict::Unchecked, &path, reason);
    }
    let name = read_last_segment(symbol);
    let facts = match reading.read_facts(&path, &source) {
        Ok(facts) => facts,
        Err(error) => return Judgment::new(IntentVerdict::Unchecked, &path, error.clone()),
    };
    let found = facts
        .definitions
        .iter()
        .filter(|definition| definition.name == name)
        .min_by_key(|definition| {
            let names_it = source
                .lines()
                .nth(definition.line)
                .is_some_and(|line| line.contains(name));
            (!names_it, definition.line)
        });
    if let Some(definition) = found {
        let text = source
            .lines()
            .nth(definition.line)
            .map_or("", str::trim)
            .to_owned();
        return Judgment::converge_on_line(&path, text);
    }
    let mut evidence = format!("{path} defines no {name}");
    if facts.has_syntax_error {
        evidence.push_str(&format!("; {path} has a syntax error"));
    }
    Judgment::new(IntentVerdict::Absence, &path, evidence)
}

pub(crate) fn list_live_items(layer: &IntentLayer) -> Vec<&IntentEntry> {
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

pub fn check_intent_items<R, F>(
    layer: &IntentLayer,
    reader: &R,
    read_file: F,
    commit: &str,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let mut reading = ProjectReading::new(reader, read_file);
    let mut findings = Vec::new();
    for item in list_live_items(layer) {
        for place in &item.places {
            if !item.verifies.is_empty()
                && split_place(place).1.is_none()
                && place.trim().ends_with('/')
            {
                continue;
            }
            let judgment = judge_place(&mut reading, place);
            let file = if judgment.file.is_empty() {
                describe_intent_file(&item.spec)
            } else {
                judgment.file
            };
            let target_hash = if item.kind == "I" && judgment.verdict == IntentVerdict::Convergence
            {
                reading.compute_target_hash(&item.places)
            } else {
                String::new()
            };
            findings.push(IntentFinding {
                verdict: judgment.verdict,
                spec: item.spec.clone(),
                block: item.block.clone(),
                place: place.clone(),
                file,
                evidence: judgment.evidence,
                line: judgment.line,
                commit: commit.to_owned(),
                target_hash,
            });
        }
    }
    sort_findings(&mut findings);
    findings
}

pub(crate) fn sort_findings(findings: &mut Vec<IntentFinding>) {
    findings.sort_by(|left, right| left.rank().cmp(&right.rank()));
    findings.dedup();
}

fn read_field<'a>(item: &'a IntentEntry, name: &str) -> &'a str {
    item.fields
        .iter()
        .find(|(field, _)| field == name)
        .map_or("", |(_, value)| value.trim())
}

pub(crate) fn list_design_relations(layer: &IntentLayer) -> Vec<DesignRelation> {
    list_live_items(layer)
        .into_iter()
        .filter(|item| item.kind == "M")
        .filter(|item| !read_field(item, "from").is_empty() && !read_field(item, "to").is_empty())
        .map(|item| DesignRelation {
            spec: item.spec.clone(),
            block: item.block.clone(),
            from: read_field(item, "from").to_owned(),
            rel: read_field(item, "rel").to_owned(),
            to: read_field(item, "to").to_owned(),
            places: item.places.clone(),
        })
        .collect()
}

pub fn check_intent<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    report_text: Option<&str>,
    commit: &str,
) -> Result<Vec<IntentFinding>, TestReportError>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    check_intent_with_scip(
        layer,
        map,
        project_files,
        reader,
        read_file,
        report_text,
        commit,
        None,
    )
}

#[derive(Default, Clone, Copy)]
pub struct VerifyOptions<'a> {
    pub scip: Option<&'a ScipIndex>,
    pub extra_assertions: &'a [String],
}

#[allow(clippy::too_many_arguments)]
pub fn check_intent_with_scip<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    report_text: Option<&str>,
    commit: &str,
    scip: Option<&ScipIndex>,
) -> Result<Vec<IntentFinding>, TestReportError>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    check_intent_with_options(
        layer,
        map,
        project_files,
        reader,
        read_file,
        report_text,
        commit,
        VerifyOptions {
            scip,
            extra_assertions: &[],
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub fn check_intent_with_options<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    report_text: Option<&str>,
    commit: &str,
    options: VerifyOptions<'_>,
) -> Result<Vec<IntentFinding>, TestReportError>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let report = report_text.map(read_junit_report).transpose()?;
    let mut findings = check_intent_items(layer, reader, &read_file, commit);
    findings.extend(check_design_relations_with_scip(
        &list_design_relations(layer),
        map,
        project_files,
        reader,
        &read_file,
        commit,
        options.scip,
    ));
    findings.extend(check_structural_invariants(
        layer,
        map,
        project_files,
        reader,
        &read_file,
        options.scip,
        commit,
    ));
    findings.extend(check_invariants_with_options(
        layer,
        project_files,
        reader,
        &read_file,
        report.as_ref(),
        commit,
        options.scip,
        options.extra_assertions,
    ));
    sort_findings(&mut findings);
    Ok(findings)
}
