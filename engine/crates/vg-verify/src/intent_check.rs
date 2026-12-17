use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Component, Path};

use vg_store::{ConceptMap, IntentEntry, IntentLayer};

use crate::code_facts::{
    CodeReader, Definition, DefinitionScope, FileFacts, LanguageSupport, Link, LinkKind, ReExport,
};
use crate::import_resolve::{ImportResolver, Resolution};
use crate::invariant_check::check_invariants_with_options;
use crate::query::normalize_place;
use crate::relation_check::{
    DesignRelation, check_design_relations_with_scip, list_imported_symbols, match_reexport_symbol,
};
use crate::scip::ScipIndex;
use crate::structural_check::check_structural_invariants;
use crate::test_report::{TestReportError, read_junit_report};

const MAX_REEXPORT_HOPS: usize = 4;
const MAX_REEXPORT_VISITS: usize = 32;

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

#[derive(Default, Clone, Copy)]
pub(crate) struct TargetHashScope<'a> {
    pub(crate) project_files: Option<&'a [String]>,
    pub(crate) resolver: Option<&'a ImportResolver>,
    pub(crate) scip: Option<&'a ScipIndex>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TargetSignature {
    pub(crate) tier1_hash: String,
    pub(crate) full_hash: Option<String>,
    pub(crate) scip_targets: Vec<(String, String)>,
}

impl TargetSignature {
    pub(crate) fn format_hash(&self) -> String {
        match &self.full_hash {
            Some(full) if !full.is_empty() && full != &self.tier1_hash => {
                format!("{}+{full}", self.tier1_hash)
            }
            _ => self.tier1_hash.clone(),
        }
    }
}

fn format_hash_entry(file: &str, name: &str, body_hash: u64) -> String {
    format!("{file}#{name}:{body_hash:016x}")
}

fn hash_entries(entries: &BTreeSet<String>) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let joined: Vec<&str> = entries.iter().map(String::as_str).collect();
    format!(
        "{:016x}",
        crate::code_facts::hash_canonical_text(&joined.join("\n"))
    )
}

fn read_symbol_qualifier(symbol: &str) -> Option<&str> {
    let parts: Vec<&str> = symbol
        .split(['.', ':'])
        .filter(|segment| !segment.is_empty())
        .collect();
    (parts.len() >= 2).then(|| parts[parts.len() - 2])
}

fn is_excluded_callee_kind(kind: &str) -> bool {
    matches!(kind, "field" | "typeparameter" | "module")
}

fn is_type_or_trait_kind(kind: &str) -> bool {
    matches!(
        kind,
        "struct"
            | "enum"
            | "enum_declaration"
            | "interface"
            | "impl"
            | "type_alias"
            | "class"
            | "class_declaration"
            | "type_spec"
            | "mixin_declaration"
    )
}

fn is_test_definition(facts: &FileFacts, definition: &Definition) -> bool {
    facts
        .tests
        .iter()
        .any(|test| test.line == definition.line && test.name == definition.name)
}

fn has_code_name_on_line(facts: &FileFacts, line: usize, name: &str) -> bool {
    facts
        .code_names
        .iter()
        .any(|item| item.line == line && item.name == name)
}

fn has_local_type_definition(facts: &FileFacts, name: &str) -> bool {
    facts.definitions.iter().any(|definition| {
        definition.name == name
            && definition.kind != "impl"
            && is_type_or_trait_kind(&definition.kind)
    })
}

fn is_matching_callee(facts: &FileFacts, definition: &Definition) -> bool {
    definition.body_hash != 0
        && !is_excluded_callee_kind(&definition.kind)
        && !is_test_definition(facts, definition)
}

fn read_parent_dir(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..at])
}

fn is_module_name_for_file(symbol: &str, resolved_file: &str) -> bool {
    let path = Path::new(resolved_file);
    if path.file_stem().and_then(|stem| stem.to_str()) == Some(symbol) {
        return true;
    }
    const INDEX_FILES: [&str; 6] = [
        "/mod.rs",
        "/__init__.py",
        "/index.ts",
        "/index.tsx",
        "/index.js",
        "/index.jsx",
    ];
    INDEX_FILES.iter().any(|suffix| {
        resolved_file
            .strip_suffix(suffix)
            .and_then(|dir| dir.rsplit('/').next())
            == Some(symbol)
    })
}

fn select_imported_names(
    path: &str,
    link: &Link,
    raw_target: &str,
    resolved: &str,
    candidates: &BTreeSet<String>,
) -> BTreeSet<String> {
    if candidates.is_empty() {
        return BTreeSet::new();
    }
    let imported = list_imported_symbols(path, link, raw_target, resolved);
    if imported.is_empty() {
        return candidates.clone();
    }
    let mut selected = BTreeSet::new();
    for symbol in imported {
        if symbol == "*" || symbol == "default" {
            selected.extend(candidates.iter().cloned());
        } else if candidates.contains(&symbol) {
            selected.insert(symbol.clone());
            if is_module_name_for_file(&symbol, resolved) {
                selected.extend(candidates.iter().cloned());
            }
        }
    }
    selected
}

fn collect_reexport_targets(
    reexport: &ReExport,
    wanted: &BTreeSet<String>,
    fallback_names: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut targets = BTreeSet::new();
    for symbol in wanted {
        if let Some(mapped) = match_reexport_symbol(reexport, symbol) {
            if mapped == "*" {
                targets.extend(fallback_names.iter().cloned());
            } else {
                targets.insert(mapped);
            }
        }
    }
    targets
}

struct TargetPlaceContext<'a> {
    file: &'a str,
    target_name: &'a str,
    is_type_or_trait_target: bool,
    called_names: &'a BTreeSet<String>,
    signature_names: &'a BTreeSet<String>,
    related_types: &'a mut BTreeSet<String>,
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

    fn read_source_if_present(&mut self, path: &str) -> Option<String> {
        match self.read_text(path) {
            FileText::Read(text) => Some(text.clone()),
            FileText::Missing | FileText::Failed(_) => None,
        }
    }

    fn read_parsed_facts(&mut self, path: &str) -> Option<FileFacts> {
        let source = self.read_source_if_present(path)?;
        self.read_facts(path, &source).as_ref().ok().cloned()
    }

    fn collect_imported_callees(
        &mut self,
        facts: &FileFacts,
        resolver: &ImportResolver,
        place_context: &mut TargetPlaceContext<'_>,
        tier1_entries: &mut BTreeSet<String>,
    ) {
        let mut queue: VecDeque<(String, BTreeSet<String>, BTreeSet<String>, usize)> =
            VecDeque::new();
        let mut visited: BTreeSet<(String, Vec<String>, Vec<String>)> = BTreeSet::new();
        for link in &facts.links {
            if link.kind != LinkKind::Import {
                continue;
            }
            for (raw_target, resolution) in resolver.resolve(place_context.file, link) {
                let Resolution::Files(resolved_files) = resolution else {
                    continue;
                };
                for resolved in resolved_files {
                    if resolved == place_context.file {
                        continue;
                    }
                    let wanted_callees = select_imported_names(
                        place_context.file,
                        link,
                        &raw_target,
                        &resolved,
                        place_context.called_names,
                    );
                    let wanted_types = select_imported_names(
                        place_context.file,
                        link,
                        &raw_target,
                        &resolved,
                        place_context.signature_names,
                    );
                    if wanted_callees.is_empty() && wanted_types.is_empty() {
                        continue;
                    }
                    let callee_key: Vec<String> = wanted_callees.iter().cloned().collect();
                    let type_key: Vec<String> = wanted_types.iter().cloned().collect();
                    if visited.len() < MAX_REEXPORT_VISITS
                        && visited.insert((resolved.clone(), callee_key, type_key))
                    {
                        queue.push_back((resolved, wanted_callees, wanted_types, 0));
                    }
                }
            }
        }
        while let Some((dependency_file, wanted_callees, wanted_types, depth)) = queue.pop_front() {
            let Some(dependency_facts) = self.read_parsed_facts(&dependency_file) else {
                continue;
            };
            for definition in &dependency_facts.definitions {
                if is_matching_callee(&dependency_facts, definition)
                    && wanted_callees.contains(&definition.name)
                {
                    tier1_entries.insert(format_hash_entry(
                        &dependency_file,
                        &definition.name,
                        definition.body_hash,
                    ));
                }
                if is_type_or_trait_kind(&definition.kind)
                    && (wanted_callees.contains(&definition.name)
                        || wanted_types.contains(&definition.name))
                {
                    place_context.related_types.insert(definition.name.clone());
                }
            }
            if depth >= MAX_REEXPORT_HOPS {
                continue;
            }
            for reexport in &dependency_facts.reexports {
                let next_callees =
                    collect_reexport_targets(reexport, &wanted_callees, place_context.called_names);
                let next_types = collect_reexport_targets(
                    reexport,
                    &wanted_types,
                    place_context.signature_names,
                );
                if next_callees.is_empty() && next_types.is_empty() {
                    continue;
                }
                let link = Link {
                    line: reexport.line,
                    end_line: reexport.end_line,
                    kind: LinkKind::Import,
                    text: String::new(),
                    targets: vec![reexport.target.clone()],
                };
                for (_, resolution) in resolver.resolve(&dependency_file, &link) {
                    let Resolution::Files(next_files) = resolution else {
                        continue;
                    };
                    for next_file in next_files {
                        if next_file == dependency_file || next_file == place_context.file {
                            continue;
                        }
                        let callee_key: Vec<String> = next_callees.iter().cloned().collect();
                        let type_key: Vec<String> = next_types.iter().cloned().collect();
                        if visited.len() < MAX_REEXPORT_VISITS
                            && visited.insert((next_file.clone(), callee_key, type_key))
                        {
                            queue.push_back((
                                next_file,
                                next_callees.clone(),
                                next_types.clone(),
                                depth + 1,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn collect_container_split_implementations(
        &mut self,
        project_files: &[String],
        place_context: &TargetPlaceContext<'_>,
        language_name: &'static str,
        keyword: &str,
        container_kind: &str,
        tier1_entries: &mut BTreeSet<String>,
    ) {
        if place_context.related_types.is_empty() {
            return;
        }
        for candidate in project_files {
            if candidate == place_context.file
                || self.reader.find_language(Path::new(candidate))
                    != LanguageSupport::Compiled(language_name)
            {
                continue;
            }
            let matches_prefilter = match self.read_text(candidate) {
                FileText::Read(text) => {
                    text.contains(keyword)
                        && place_context
                            .related_types
                            .iter()
                            .any(|name| text.contains(name.as_str()))
                }
                FileText::Missing | FileText::Failed(_) => false,
            };
            if !matches_prefilter {
                continue;
            }
            let Some(candidate_facts) = self.read_parsed_facts(candidate) else {
                continue;
            };
            for container in &candidate_facts.definitions {
                if container.kind != container_kind || container.body_hash == 0 {
                    continue;
                }
                let matches_related = (container_kind == "impl"
                    && place_context.related_types.contains(&container.name)
                    && !has_local_type_definition(&candidate_facts, &container.name))
                    || place_context.related_types.iter().any(|type_name| {
                        has_code_name_on_line(&candidate_facts, container.line, type_name)
                            && !has_local_type_definition(&candidate_facts, type_name)
                    });
                if !matches_related {
                    continue;
                }
                let targets_whole_container = place_context.is_type_or_trait_target
                    && ((container_kind == "impl" && container.name == place_context.target_name)
                        || has_code_name_on_line(
                            &candidate_facts,
                            container.line,
                            place_context.target_name,
                        ));
                if targets_whole_container {
                    tier1_entries.insert(format_hash_entry(
                        candidate,
                        &container.name,
                        container.body_hash,
                    ));
                    for callee in &candidate_facts.definitions {
                        if is_matching_callee(&candidate_facts, callee)
                            && container
                                .called_names
                                .iter()
                                .any(|name| name == &callee.name)
                        {
                            tier1_entries.insert(format_hash_entry(
                                candidate,
                                &callee.name,
                                callee.body_hash,
                            ));
                        }
                    }
                } else {
                    for member in &candidate_facts.definitions {
                        if member.scope == DefinitionScope::Member
                            && container.line <= member.line
                            && member.end_line <= container.end_line
                            && is_matching_callee(&candidate_facts, member)
                            && place_context.called_names.contains(&member.name)
                        {
                            tier1_entries.insert(format_hash_entry(
                                candidate,
                                &member.name,
                                member.body_hash,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn collect_go_split_implementations(
        &mut self,
        project_files: &[String],
        place_context: &TargetPlaceContext<'_>,
        tier1_entries: &mut BTreeSet<String>,
    ) {
        let target_dir = read_parent_dir(place_context.file);
        for candidate in project_files {
            if candidate == place_context.file
                || candidate.ends_with("_test.go")
                || read_parent_dir(candidate) != target_dir
                || self.reader.find_language(Path::new(candidate))
                    != LanguageSupport::Compiled("Go")
            {
                continue;
            }
            let Some(candidate_facts) = self.read_parsed_facts(candidate) else {
                continue;
            };
            for definition in &candidate_facts.definitions {
                let matches_called = is_matching_callee(&candidate_facts, definition)
                    && place_context.called_names.contains(&definition.name);
                let matches_receiver = place_context.is_type_or_trait_target
                    && definition.kind == "method"
                    && definition.body_hash != 0
                    && has_code_name_on_line(
                        &candidate_facts,
                        definition.line,
                        place_context.target_name,
                    );
                if matches_called || matches_receiver {
                    tier1_entries.insert(format_hash_entry(
                        candidate,
                        &definition.name,
                        definition.body_hash,
                    ));
                    if matches_receiver {
                        for callee in &candidate_facts.definitions {
                            if is_matching_callee(&candidate_facts, callee)
                                && definition
                                    .called_names
                                    .iter()
                                    .any(|name| name == &callee.name)
                            {
                                tier1_entries.insert(format_hash_entry(
                                    candidate,
                                    &callee.name,
                                    callee.body_hash,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    fn collect_split_implementations(
        &mut self,
        project_files: &[String],
        place_context: &TargetPlaceContext<'_>,
        tier1_entries: &mut BTreeSet<String>,
    ) {
        match self.reader.find_language(Path::new(place_context.file)) {
            LanguageSupport::Compiled("Rust") => {
                self.collect_container_split_implementations(
                    project_files,
                    place_context,
                    "Rust",
                    "impl",
                    "impl",
                    tier1_entries,
                );
            }
            LanguageSupport::Compiled("Dart") => {
                self.collect_container_split_implementations(
                    project_files,
                    place_context,
                    "Dart",
                    "extension",
                    "extension_declaration",
                    tier1_entries,
                );
            }
            LanguageSupport::Compiled("Go") => {
                self.collect_go_split_implementations(project_files, place_context, tier1_entries);
            }
            _ => {}
        }
    }

    pub(crate) fn compute_target_signature(
        &mut self,
        places: &[String],
        scope: TargetHashScope<'_>,
        extra_targets: &[(String, String)],
    ) -> TargetSignature {
        let mut tier1_entries = BTreeSet::new();
        let mut scip_entries = BTreeSet::new();
        let mut scip_targets: BTreeSet<(String, String)> = extra_targets.iter().cloned().collect();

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
            let target_name = read_last_segment(symbol);
            if target_name.is_empty() {
                continue;
            }
            let qualifier = read_symbol_qualifier(symbol).map(str::to_owned);
            let Some(facts) = self.read_parsed_facts(&file) else {
                continue;
            };
            let direct_definitions: Vec<&Definition> = facts
                .definitions
                .iter()
                .filter(|definition| definition.name == target_name && definition.body_hash != 0)
                .collect();
            if direct_definitions.is_empty() {
                continue;
            }

            let mut called_names = BTreeSet::new();
            let mut direct_ranges = Vec::new();
            let mut is_type_or_trait_target = false;
            for definition in &direct_definitions {
                tier1_entries.insert(format_hash_entry(
                    &file,
                    &definition.name,
                    definition.body_hash,
                ));
                direct_ranges.push((definition.line, definition.end_line));
                if is_type_or_trait_kind(&definition.kind) {
                    is_type_or_trait_target = true;
                }
                for name in &definition.called_names {
                    called_names.insert(name.clone());
                }
            }

            let mut signature_names = BTreeSet::new();
            for name_at in &facts.code_names {
                if direct_ranges
                    .iter()
                    .any(|(start, end)| name_at.line >= *start && name_at.line <= *end)
                {
                    signature_names.insert(name_at.name.clone());
                }
            }

            let mut related_types = BTreeSet::new();
            if is_type_or_trait_target {
                related_types.insert(target_name.to_owned());
            }
            if let Some(name) = qualifier {
                related_types.insert(name);
            }
            for direct in &direct_definitions {
                if direct.scope == DefinitionScope::Member {
                    for container in &facts.definitions {
                        if (container.kind == "impl" || is_type_or_trait_kind(&container.kind))
                            && container.line <= direct.line
                            && direct.end_line <= container.end_line
                            && container.name != direct.name
                        {
                            related_types.insert(container.name.clone());
                        }
                    }
                }
            }
            for definition in &facts.definitions {
                if is_type_or_trait_kind(&definition.kind)
                    && (called_names.contains(&definition.name)
                        || signature_names.contains(&definition.name))
                {
                    related_types.insert(definition.name.clone());
                }
            }

            for definition in &facts.definitions {
                if is_matching_callee(&facts, definition) && called_names.contains(&definition.name)
                {
                    tier1_entries.insert(format_hash_entry(
                        &file,
                        &definition.name,
                        definition.body_hash,
                    ));
                }
            }

            let mut place_context = TargetPlaceContext {
                file: &file,
                target_name,
                is_type_or_trait_target,
                called_names: &called_names,
                signature_names: &signature_names,
                related_types: &mut related_types,
            };
            if let Some(resolver) = scope.resolver {
                self.collect_imported_callees(
                    &facts,
                    resolver,
                    &mut place_context,
                    &mut tier1_entries,
                );
            }
            if let Some(project_files) = scope.project_files {
                self.collect_split_implementations(
                    project_files,
                    &place_context,
                    &mut tier1_entries,
                );
            }
            if let Some(scip) = scope.scip {
                for (start_line, end_line) in &direct_ranges {
                    for (reference_file, reference_symbol) in
                        scip.list_references_in_range(&file, *start_line, *end_line)
                    {
                        scip_targets.insert((reference_file.clone(), reference_symbol.clone()));
                        for (impl_file, impl_symbol) in
                            scip.list_implementations(&reference_file, &reference_symbol)
                        {
                            scip_targets.insert((impl_file, impl_symbol));
                        }
                    }
                }
                for (impl_file, impl_symbol) in scip.list_implementations(&file, target_name) {
                    scip_targets.insert((impl_file, impl_symbol));
                }
            }
        }

        for (target_file, target_symbol) in &scip_targets {
            if is_outside_project(target_file) {
                continue;
            }
            let Some(clean_file) = normalize_place(target_file) else {
                continue;
            };
            let Some(target_facts) = self.read_parsed_facts(&clean_file) else {
                continue;
            };
            for definition in &target_facts.definitions {
                if definition.name == *target_symbol
                    && is_matching_callee(&target_facts, definition)
                {
                    scip_entries.insert(format_hash_entry(
                        &clean_file,
                        &definition.name,
                        definition.body_hash,
                    ));
                }
            }
        }

        let tier1_hash = hash_entries(&tier1_entries);
        if tier1_hash.is_empty() && scip_entries.is_empty() {
            return TargetSignature::default();
        }
        let has_extra_scip = scip_entries
            .iter()
            .any(|entry| !tier1_entries.contains(entry));
        let full_hash = if has_extra_scip || (!extra_targets.is_empty() && !scip_entries.is_empty())
        {
            let mut combined = tier1_entries;
            combined.extend(scip_entries);
            Some(hash_entries(&combined))
        } else {
            None
        };

        TargetSignature {
            tier1_hash,
            full_hash,
            scip_targets: scip_targets.into_iter().collect(),
        }
    }

    pub(crate) fn compute_target_hash_with_scope(
        &mut self,
        places: &[String],
        scope: TargetHashScope<'_>,
    ) -> String {
        self.compute_target_signature(places, scope, &[])
            .format_hash()
    }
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
    check_intent_items_with_scope(layer, reader, read_file, commit, TargetHashScope::default())
}

pub(crate) fn check_intent_items_with_scope<R, F>(
    layer: &IntentLayer,
    reader: &R,
    read_file: F,
    commit: &str,
    scope: TargetHashScope<'_>,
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
                reading.compute_target_hash_with_scope(&item.places, scope)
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
    let needs_resolver = list_live_items(layer)
        .iter()
        .any(|item| item.kind == "I" && !item.places.is_empty());
    let resolver = needs_resolver
        .then(|| {
            project_files.map(|files| {
                ImportResolver::load(files, |path| {
                    read_file(Path::new(path))
                        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                        .map_err(|error| error.to_string())
                })
            })
        })
        .flatten();
    let mut findings = check_intent_items_with_scope(
        layer,
        reader,
        &read_file,
        commit,
        TargetHashScope {
            project_files,
            resolver: resolver.as_ref(),
            scip: options.scip,
        },
    );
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
