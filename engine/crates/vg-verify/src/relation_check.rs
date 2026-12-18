use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::Path;
use std::rc::Rc;

use vg_store::{ConceptLine, ConceptMap, is_pattern_match};

use crate::code_facts::{CodeReader, DefinitionScope, FileFacts, Link, LinkKind, ReExport};
use crate::code_graph::{CodeGraph, EdgeOrigin, FileArrows, find_evidence};
use crate::import_resolve::{ImportResolver, Resolution};
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, ProofStrength, describe_intent_file,
    describe_language, is_outside_project, read_last_segment, sort_findings, split_place,
};
use crate::query::normalize_place;
use crate::scip::ScipIndex;

pub const CONCEPT_MAP_FILE: &str = ".vg/ontology/concepts";

const NO_AT: &str = "at 없음";

const PATH_SEPARATOR: &str = "::";

const SHORTEST_REACHED_NAME: usize = 4;

const EXTENSION_KIND: &str = "impl";

const MAX_REEXPORT_HOPS: usize = 32;

const MAX_REEXPORT_VISITS: usize = 256;

const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "cts", "mts", "js", "jsx", "mjs", "cjs"];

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
                proof: ProofStrength::None,
                spec: String::new(),
                block: String::new(),
                place: line.concept.clone(),
                file: CONCEPT_MAP_FILE.to_owned(),
                evidence,
                line: String::new(),
                commit: commit.to_owned(),
                target_hash: String::new(),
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
    proof: ProofStrength,
    file: String,
    evidence: String,
    line: String,
}

impl RelationJudgment {
    fn new(verdict: IntentVerdict, file: String, evidence: String) -> Self {
        Self {
            verdict,
            proof: ProofStrength::None,
            file,
            evidence,
            line: String::new(),
        }
    }

    fn converge(file: &str, line: &str, evidence: String, proof: ProofStrength) -> Self {
        Self {
            verdict: IntentVerdict::Convergence,
            proof,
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

    fn has_definition(&self, name: &str) -> bool {
        self.facts.definitions.iter().any(|definition| {
            definition.scope == DefinitionScope::TopLevel
                && definition.kind != EXTENSION_KIND
                && definition.name == name
        })
    }

    fn can_supply_symbol(
        &self,
        symbol: &str,
        to: &ConceptPlaces,
        own_names: &BTreeSet<&str>,
    ) -> bool {
        if symbol == "*" || to.symbols.contains(symbol) {
            return true;
        }
        if symbol == "default"
            && self
                .lines
                .iter()
                .any(|line| line.contains("export default") || line.contains("as default"))
        {
            return true;
        }
        symbol.chars().count() >= SHORTEST_REACHED_NAME
            && !own_names.contains(symbol)
            && self.has_definition(symbol)
    }

    fn find_import_with_origin<'s>(
        &'s self,
        files: &BTreeSet<String>,
        origin: EdgeOrigin,
    ) -> Option<&'s str> {
        self.drawn
            .arrows
            .iter()
            .find(|arrow| arrow.origin == origin && files.contains(&arrow.to))
            .map(|arrow| arrow.evidence.as_str())
    }
}

struct RelationContext<'r, 'a, R, F> {
    reading: &'r mut ProjectReading<'a, R, F>,
    resolver: &'r ImportResolver,
    graph: &'r mut CodeGraph,
    scip: Option<&'r ScipIndex>,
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
        let drawn = self
            .graph
            .read_file_arrows(path, self.reading, self.resolver, self.scip)
            .unwrap_or_default();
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
                    ProofStrength::Heuristic,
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

    fn trace_reexports(
        &mut self,
        start_file: &str,
        start_symbol: &str,
        from: &ConceptPlaces,
        to: &ConceptPlaces,
        own_names: &BTreeSet<&str>,
    ) -> Option<Vec<String>> {
        let mut visited: BTreeSet<(String, String)> = BTreeSet::new();
        let mut queue: VecDeque<(String, String, Vec<String>)> = VecDeque::new();
        let start_key = (start_file.to_owned(), start_symbol.to_owned());
        if visited.insert(start_key) {
            queue.push_back((
                start_file.to_owned(),
                start_symbol.to_owned(),
                vec![start_file.to_owned()],
            ));
        }
        while let Some((file, symbol, hops)) = queue.pop_front() {
            if hops.len() > MAX_REEXPORT_HOPS {
                continue;
            }
            let Ok(barrel) = self.read_view(&file) else {
                continue;
            };
            for reexport in &barrel.facts.reexports {
                let Some(forwarded) = match_reexport_symbol(reexport, &symbol) else {
                    continue;
                };
                let link = Link {
                    line: reexport.line,
                    end_line: reexport.end_line,
                    kind: LinkKind::Import,
                    text: String::new(),
                    targets: vec![reexport.target.clone()],
                };
                for (_, resolution) in self.resolver.resolve(&file, &link) {
                    let Resolution::Files(next_files) = resolution else {
                        continue;
                    };
                    for next_file in next_files {
                        if next_file == file || from.files.contains(&next_file) {
                            continue;
                        }
                        let next_symbol =
                            if forwarded != "*" && is_module_alias(reexport, &next_file) {
                                "*".to_owned()
                            } else {
                                forwarded.clone()
                            };
                        if to.files.contains(&next_file) {
                            let Ok(target_view) = self.read_view(&next_file) else {
                                continue;
                            };
                            if target_view.can_supply_symbol(&next_symbol, to, own_names) {
                                return Some(hops);
                            }
                        }
                        if visited.len() < MAX_REEXPORT_VISITS
                            && visited.insert((next_file.clone(), next_symbol.clone()))
                        {
                            let mut next_hops = hops.clone();
                            next_hops.push(next_file.clone());
                            queue.push_back((next_file, next_symbol, next_hops));
                        }
                    }
                }
            }
        }
        None
    }

    fn find_reached_name(
        &mut self,
        path: &str,
        view: &FileView,
        from: &ConceptPlaces,
        to: &ConceptPlaces,
        own_names: &BTreeSet<&str>,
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
                    return Some(RelationJudgment::converge(
                        path,
                        line,
                        line.clone(),
                        ProofStrength::Structural,
                    ));
                }
                if from.files.contains(&file) {
                    continue;
                }
                if let Some(hops) = self.trace_reexports(&file, name, from, to, own_names) {
                    return Some(RelationJudgment::converge(
                        path,
                        line,
                        format!("{line} via {}", hops.join(" -> ")),
                        ProofStrength::Structural,
                    ));
                }
            }
        }
        None
    }

    fn find_reexport_chain(
        &mut self,
        path: &str,
        view: &FileView,
        from: &ConceptPlaces,
        to: &ConceptPlaces,
        own_names: &BTreeSet<&str>,
    ) -> Option<RelationJudgment> {
        let line_refs: Vec<&str> = view.lines.iter().map(String::as_str).collect();
        for link in &view.facts.links {
            if link.kind != LinkKind::Import {
                continue;
            }
            for (target, resolution) in self.resolver.resolve(path, link) {
                let Resolution::Files(files) = resolution else {
                    continue;
                };
                for file in files {
                    if file == path || from.files.contains(&file) || to.files.contains(&file) {
                        continue;
                    }
                    for symbol in list_imported_symbols(path, link, &target, &file) {
                        if let Some(hops) =
                            self.trace_reexports(&file, &symbol, from, to, own_names)
                        {
                            let evidence = find_evidence(&line_refs, link, &target);
                            return Some(RelationJudgment::converge(
                                path,
                                &evidence,
                                format!("{evidence} via {}", hops.join(" -> ")),
                                ProofStrength::Structural,
                            ));
                        }
                    }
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
            if let Some(line) = view.find_import_with_origin(&to.files, EdgeOrigin::ScipReference) {
                return RelationJudgment::converge(
                    path,
                    line,
                    line.to_owned(),
                    ProofStrength::Semantic,
                );
            }
        }
        for (path, view) in &views {
            if let Some(import_line) =
                view.find_import_with_origin(&to.files, EdgeOrigin::AstImport)
            {
                let line = view.find_name_use(&to.symbols).unwrap_or(import_line);
                return RelationJudgment::converge(
                    path,
                    line,
                    line.to_owned(),
                    ProofStrength::Structural,
                );
            }
        }
        let own_names: BTreeSet<&str> = views
            .iter()
            .flat_map(|(_, view)| &view.facts.definitions)
            .map(|definition| definition.name.as_str())
            .collect();
        let owners = self.list_reached_names(from, &own_names, to);
        for (path, view) in &views {
            if let Some(judgment) =
                self.find_reached_name(path, view, from, to, &own_names, &owners)
            {
                return judgment;
            }
        }
        for (path, view) in &views {
            if let Some(judgment) = self.find_reexport_chain(path, view, from, to, &own_names) {
                return judgment;
            }
        }
        for (path, view) in &views {
            if let Some(line) = view.find_name_use(&to.symbols) {
                return RelationJudgment::converge(
                    path,
                    line,
                    line.to_owned(),
                    ProofStrength::Heuristic,
                );
            }
        }
        for (path, view) in &views {
            if let Some(line) = view.find_import_with_origin(&to.files, EdgeOrigin::StringPath) {
                return RelationJudgment::converge(
                    path,
                    line,
                    line.to_owned(),
                    ProofStrength::Heuristic,
                );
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
    check_design_relations_with_scip(
        relations,
        map,
        project_files,
        reader,
        read_file,
        commit,
        None,
    )
}

pub fn check_design_relations_with_scip<R, F>(
    relations: &[DesignRelation],
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    commit: &str,
    scip: Option<&ScipIndex>,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let resolver = project_files
        .map(|files| ImportResolver::load(files, |path: &str| read_text_file(&read_file, path)));
    let mut reading = ProjectReading::new(reader, read_file);
    let mut graph = CodeGraph::default();
    check_design_relations_in_session(
        relations,
        map,
        project_files,
        &mut reading,
        resolver.as_ref(),
        &mut graph,
        commit,
        scip,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_design_relations_in_session<R, F>(
    relations: &[DesignRelation],
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reading: &mut ProjectReading<'_, R, F>,
    resolver: Option<&ImportResolver>,
    graph: &mut CodeGraph,
    commit: &str,
    scip: Option<&ScipIndex>,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let places = list_concept_places(relations, map, project_files);
    let find_places = |concept: &str| places.get(concept).cloned().unwrap_or_default();
    let empty_resolver = ImportResolver::load(&[], |_| Err(String::new()));
    let active_resolver = resolver.unwrap_or(&empty_resolver);
    let mut context = RelationContext {
        reading,
        resolver: active_resolver,
        graph,
        scip,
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
            proof: judgment.proof,
            spec: relation.spec.clone(),
            block: relation.block.clone(),
            place: describe_relation(relation),
            file: judgment.file,
            evidence: judgment.evidence,
            line: judgment.line,
            commit: commit.to_owned(),
            target_hash: String::new(),
        });
    }
    sort_findings(&mut findings);
    findings
}

pub(crate) fn match_reexport_symbol(reexport: &ReExport, symbol: &str) -> Option<String> {
    if symbol == "*" {
        return Some(if reexport.is_wildcard || reexport.source_name == "self" {
            "*".to_owned()
        } else {
            reexport.source_name.clone()
        });
    }
    if reexport.is_wildcard && reexport.exported_name == "*" {
        return Some(symbol.to_owned());
    }
    if reexport.exported_name == symbol {
        return Some(if reexport.is_wildcard || reexport.source_name == "self" {
            "*".to_owned()
        } else {
            reexport.source_name.clone()
        });
    }
    None
}

pub(crate) fn is_module_alias(reexport: &ReExport, next_file: &str) -> bool {
    if reexport.source_name == "self" {
        return true;
    }
    if reexport.exported_name == reexport.source_name {
        return false;
    }
    let module = reexport.source_name.as_str();
    [
        format!("{module}.rs"),
        format!("{module}/mod.rs"),
        format!("{module}.py"),
        format!("{module}/__init__.py"),
    ]
    .iter()
    .any(|suffix| next_file == suffix || next_file.ends_with(&format!("/{suffix}")))
}

fn read_file_extension(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map_or("", |(_, extension)| extension)
}

fn list_script_imported_symbols(text: &str) -> Vec<String> {
    let trimmed = text.trim().trim_end_matches(';').trim();
    let Some((before_from, _)) = trimmed.rsplit_once(" from ") else {
        return if trimmed.contains("require(") || trimmed.contains("import(") {
            vec!["*".to_owned()]
        } else {
            Vec::new()
        };
    };
    let before_from = before_from.trim();
    if before_from.starts_with("export *") || before_from.contains("* as ") {
        return vec!["*".to_owned()];
    }
    let mut symbols = Vec::new();
    if let (Some(open), Some(close)) = (before_from.find('{'), before_from.rfind('}'))
        && open < close
    {
        for part in before_from[open + 1..close].split(',') {
            let part = part.trim();
            let part = part.strip_prefix("type ").unwrap_or(part).trim();
            let name = part
                .split_once(" as ")
                .map_or(part, |(original, _)| original.trim());
            if !name.is_empty() {
                symbols.push(name.to_owned());
            }
        }
        let before_brace = before_from[..open].trim();
        if let Some(rest) = before_brace.strip_prefix("import ") {
            let rest = rest.trim();
            let rest = rest.strip_prefix("type ").unwrap_or(rest).trim();
            let rest = rest.trim_end_matches(',').trim();
            if !rest.is_empty() && !rest.starts_with('*') {
                symbols.push("default".to_owned());
            }
        }
        return symbols;
    }
    if let Some(rest) = before_from.strip_prefix("import ") {
        let rest = rest.trim();
        let rest = rest.strip_prefix("type ").unwrap_or(rest).trim();
        if !rest.is_empty() {
            symbols.push("default".to_owned());
        }
    }
    symbols
}

pub(crate) fn list_imported_symbols(
    path: &str,
    link: &Link,
    target: &str,
    resolved_file: &str,
) -> Vec<String> {
    match read_file_extension(path) {
        "rs" => {
            let last = target.rsplit("::").next().unwrap_or_default();
            if last.is_empty() {
                Vec::new()
            } else {
                vec![last.to_owned()]
            }
        }
        extension if SCRIPT_EXTENSIONS.contains(&extension) => {
            list_script_imported_symbols(&link.text)
        }
        "py" | "pyi" => {
            let flat = link.text.replace(['(', ')', '\\'], " ");
            let flat = flat.trim();
            if let Some(rest) = flat.strip_prefix("from ") {
                if rest
                    .split_once(" import ")
                    .is_some_and(|(_, names)| names.split(',').any(|part| part.trim() == "*"))
                {
                    return vec!["*".to_owned()];
                }
                let last = target.rsplit('.').next().unwrap_or_default();
                if last.is_empty() {
                    return Vec::new();
                }
                let is_package = resolved_file
                    .strip_suffix("/__init__.py")
                    .and_then(|dir| dir.rsplit('/').next())
                    == Some(last);
                if is_package {
                    return vec![last.to_owned(), "*".to_owned()];
                }
                return vec![last.to_owned()];
            }
            if flat.starts_with("import ") && resolved_file.ends_with("/__init__.py") {
                return vec!["*".to_owned()];
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}
