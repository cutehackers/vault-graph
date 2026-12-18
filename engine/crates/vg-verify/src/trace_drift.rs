use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::OnceLock;

use vg_model::TraceLink;
use vg_store::{DEFAULT_MAX_CALLEE_HOPS, DEFAULT_TIER1_MAX_HOPS, IntentLayer};

use crate::code_facts::{AstGrepReader, CodeReader, FileFacts, Link, LinkKind};
use crate::import_resolve::ImportResolver;
use crate::intent_check::{
    ProjectReading, TargetHashScope, TargetSignature, is_outside_project, list_design_relations,
    list_live_items, read_last_segment, split_place,
};
use crate::invariant_check::{describe_invariant_place, is_checked_invariant};
use crate::query::normalize_place;
use crate::relation_check::describe_relation;
use crate::scip::ScipIndex;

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

const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "cts", "mts", "js", "jsx", "mjs", "cjs"];

const NON_TEST_KEYWORDS: &[&str] = &[
    "fn", "pub", "async", "def", "func", "function", "void", "it", "test", "describe", "expect",
    "assert", "class", "struct",
];

const SIGNATURE_KEYWORDS: &[&str] = &["fn ", "def ", "func ", "function "];

const NON_REFERENCE_KEYWORDS: &[&str] = &[
    "pub",
    "fn",
    "let",
    "mut",
    "const",
    "type",
    "struct",
    "enum",
    "trait",
    "impl",
    "use",
    "mod",
    "crate",
    "self",
    "super",
    "async",
    "await",
    "return",
    "function",
    "export",
    "import",
    "from",
    "as",
    "default",
    "class",
    "interface",
    "readonly",
    "private",
    "public",
    "protected",
    "def",
    "None",
    "True",
    "False",
    "cls",
    "func",
    "package",
    "var",
    "val",
    "void",
    "final",
    "static",
    "ref",
    "in",
    "where",
    "for",
    "if",
    "else",
    "match",
    "new",
    "this",
    "true",
    "false",
    "null",
    "undefined",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "bool",
    "char",
    "str",
    "String",
    "number",
    "boolean",
    "string",
    "int",
    "float",
    "Option",
    "Result",
    "Vec",
    "Box",
    "Arc",
    "Rc",
    "Some",
    "Ok",
    "Err",
    "Promise",
    "Array",
    "List",
    "Map",
    "Set",
    "Error",
];

enum ReadFile {
    Text {
        source: String,
        lines: BTreeSet<String>,
    },
    Unreadable,
    Missing,
}

fn read_source_lines<F>(read_file: &F, path: &str) -> ReadFile
where
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    match read_file(Path::new(path)) {
        Ok(bytes) => {
            let source = String::from_utf8_lossy(&bytes).into_owned();
            let lines = source.lines().map(|line| line.trim().to_owned()).collect();
            ReadFile::Text { source, lines }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => ReadFile::Missing,
        Err(_) => ReadFile::Unreadable,
    }
}

fn is_ident_char(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn read_file_extension(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map_or("", |(_, extension)| extension)
}

fn is_script_path(path: &str) -> bool {
    SCRIPT_EXTENSIONS.contains(&read_file_extension(path))
}

fn extract_quoted_and_tokens(text: &str) -> (Vec<String>, Vec<String>) {
    let mut quoted = Vec::new();
    let mut tokens = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let letter = chars[index];
        if letter == '"' || letter == '\'' || letter == '`' {
            let quote = letter;
            index += 1;
            let mut value = String::new();
            while index < chars.len() && chars[index] != quote {
                if chars[index] == '\\' && index + 1 < chars.len() {
                    value.push(chars[index + 1]);
                    index += 2;
                } else {
                    value.push(chars[index]);
                    index += 1;
                }
            }
            if !value.is_empty() {
                quoted.push(value);
            }
            if index < chars.len() {
                index += 1;
            }
            continue;
        }
        if is_ident_char(letter) {
            let start = index;
            while index < chars.len() && is_ident_char(chars[index]) {
                index += 1;
            }
            tokens.push(chars[start..index].iter().collect());
            continue;
        }
        index += 1;
    }
    (quoted, tokens)
}

fn is_invariant_evidence_alive(facts: &FileFacts, evidence_line: &str) -> bool {
    let (quoted, tokens) = extract_quoted_and_tokens(evidence_line);
    if quoted.iter().any(|title| {
        facts
            .tests
            .iter()
            .any(|test| !test.is_skipped && test.name == *title)
    }) {
        return true;
    }
    tokens
        .iter()
        .filter(|token| !NON_TEST_KEYWORDS.contains(&token.as_str()))
        .any(|token| {
            facts
                .tests
                .iter()
                .any(|test| !test.is_skipped && test.name == *token)
        })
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

fn is_import_target_match(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    if let Some(prefix) = actual.strip_suffix("::*") {
        return expected.starts_with(prefix) && expected[prefix.len()..].starts_with("::");
    }
    false
}

fn has_matching_import(path: &str, facts: &FileFacts, expected: &Link) -> bool {
    let expected_symbols = if is_script_path(path) {
        list_script_imported_symbols(&expected.text)
    } else {
        Vec::new()
    };
    let checks_symbols = !expected_symbols.is_empty() && !expected_symbols.iter().any(|s| s == "*");
    facts
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Import)
        .any(|actual| {
            let matches_target = expected.targets.iter().any(|wanted| {
                actual
                    .targets
                    .iter()
                    .any(|candidate| is_import_target_match(candidate, wanted))
            });
            if !matches_target {
                return false;
            }
            if !checks_symbols {
                return true;
            }
            let actual_symbols = list_script_imported_symbols(&actual.text);
            actual_symbols.iter().any(|symbol| symbol == "*")
                || expected_symbols
                    .iter()
                    .any(|symbol| actual_symbols.contains(symbol))
        })
}

fn is_signature_line(evidence_line: &str, def_names: &BTreeSet<&str>) -> bool {
    let trimmed = evidence_line.trim();
    if SIGNATURE_KEYWORDS
        .iter()
        .any(|keyword| trimmed.contains(keyword))
    {
        return true;
    }
    trimmed.contains('(')
        && !trimmed.ends_with(';')
        && (trimmed.contains(") ->")
            || trimmed.contains("):")
            || trimmed.contains(") {")
            || def_names
                .iter()
                .any(|name| trimmed.contains(&format!("{name}("))))
}

fn find_signature_param_span(line: &str) -> Option<&str> {
    let search_from = SIGNATURE_KEYWORDS
        .iter()
        .filter_map(|keyword| line.find(keyword).map(|at| at + keyword.len()))
        .min()
        .unwrap_or(0);
    let open = line[search_from..].find('(').map(|at| search_from + at)?;
    let mut depth = 0usize;
    for (offset, letter) in line[open..].char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&line[open + 1..open + offset]);
                }
            }
            _ => {}
        }
    }
    Some(&line[open + 1..])
}

fn split_top_level_items(text: &str, separator: char) -> Vec<&str> {
    let mut items = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut start = 0;
    for (at, letter) in text.char_indices() {
        match letter {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            _ if letter == separator && angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                items.push(&text[start..at]);
                start = at + letter.len_utf8();
            }
            _ => {}
        }
    }
    items.push(&text[start..]);
    items
}

fn extract_parameter_names(
    path: &str,
    evidence_line: &str,
    def_names: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let mut params = BTreeSet::new();
    if !is_signature_line(evidence_line, def_names) {
        return params;
    }
    let Some(span) = find_signature_param_span(evidence_line) else {
        return params;
    };
    let is_go = evidence_line.contains("func ");
    let is_typed_pair = matches!(read_file_extension(path), "java" | "dart");
    for chunk in split_top_level_items(span, ',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let colon_parts = split_top_level_items(chunk, ':');
        if colon_parts.len() >= 2 {
            let (_, tokens) = extract_quoted_and_tokens(colon_parts[0]);
            for token in tokens {
                if !NON_REFERENCE_KEYWORDS.contains(&token.as_str()) {
                    params.insert(token);
                }
            }
            continue;
        }
        let head = chunk.split('=').next().unwrap_or(chunk);
        let (_, tokens) = extract_quoted_and_tokens(head);
        let tokens: Vec<String> = tokens
            .into_iter()
            .filter(|token| !NON_REFERENCE_KEYWORDS.contains(&token.as_str()))
            .collect();
        if tokens.is_empty() {
            continue;
        }
        if is_go && tokens.len() >= 2 {
            for token in &tokens[..tokens.len() - 1] {
                params.insert(token.clone());
            }
        } else if is_typed_pair && tokens.len() >= 2 {
            if let Some(last) = tokens.last() {
                params.insert(last.clone());
            }
        } else {
            for token in tokens {
                params.insert(token);
            }
        }
    }
    params
}

fn extract_reference_identifiers(
    path: &str,
    evidence_line: &str,
    def_names: &BTreeSet<&str>,
) -> Vec<String> {
    let param_names = extract_parameter_names(path, evidence_line, def_names);
    let (_, tokens) = extract_quoted_and_tokens(evidence_line);
    let mut kept = Vec::new();
    for token in tokens {
        let is_single_lowercase = token.len() == 1 && token.chars().all(|c| c.is_ascii_lowercase());
        if is_single_lowercase
            || NON_REFERENCE_KEYWORDS.contains(&token.as_str())
            || def_names.contains(token.as_str())
            || param_names.contains(&token)
        {
            continue;
        }
        if !kept.contains(&token) {
            kept.push(token);
        }
    }
    kept
}

fn collect_to_targets(layer: &IntentLayer, place: &str) -> BTreeSet<String> {
    let relations = list_design_relations(layer);
    let to_concepts: BTreeSet<&str> = relations
        .iter()
        .filter(|relation| describe_relation(relation) == place)
        .map(|relation| relation.to.as_str())
        .collect();
    let mut targets = BTreeSet::new();
    for relation in &relations {
        if !to_concepts.contains(relation.from.as_str()) {
            continue;
        }
        for item_place in &relation.places {
            let (path_part, symbol) = split_place(item_place);
            if let Some(symbol) = symbol {
                let last = read_last_segment(symbol);
                if !last.is_empty() {
                    targets.insert(last.to_owned());
                }
            }
            if let Some(normalized) = normalize_place(path_part)
                && let Some(stem) = Path::new(&normalized)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                && !matches!(stem, "mod" | "index" | "__init__")
            {
                targets.insert(stem.to_owned());
            }
        }
    }
    for concept in to_concepts {
        if !concept.is_empty() && concept.chars().all(is_ident_char) {
            targets.insert(concept.to_owned());
        }
    }
    targets
}

fn has_symbol_in_facts(
    symbol: &str,
    non_def_names: &BTreeSet<&str>,
    import_targets: &[&str],
) -> bool {
    if non_def_names.contains(symbol) {
        return true;
    }
    import_targets.iter().any(|target| {
        *target == symbol
            || target.ends_with(&format!("::{symbol}"))
            || target.ends_with(&format!(".{symbol}"))
            || target.ends_with(&format!("/{symbol}"))
            || target.contains(&format!("/{symbol}."))
            || target.contains(&format!("/{symbol}/"))
    })
}

fn is_relation_evidence_alive<R: CodeReader>(
    reader: &R,
    path: &str,
    facts: &FileFacts,
    place: &str,
    evidence_line: &str,
    layer: Option<&IntentLayer>,
) -> bool {
    if let Ok(evidence_facts) = reader.read_snippet_facts(Path::new(path), evidence_line) {
        let expected_imports: Vec<&Link> = evidence_facts
            .links
            .iter()
            .filter(|link| link.kind == LinkKind::Import)
            .collect();
        if !expected_imports.is_empty() {
            return expected_imports
                .iter()
                .all(|expected| has_matching_import(path, facts, expected));
        }
    }
    let all_targets: Vec<&str> = facts
        .links
        .iter()
        .flat_map(|link| link.targets.iter().map(String::as_str))
        .collect();
    let trimmed = evidence_line.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        return all_targets.contains(&inner);
    }
    let (quoted, _) = extract_quoted_and_tokens(evidence_line);
    if quoted
        .iter()
        .any(|item| all_targets.contains(&item.as_str()))
    {
        return true;
    }
    let def_names: BTreeSet<&str> = facts
        .definitions
        .iter()
        .map(|definition| definition.name.as_str())
        .collect();
    let non_def_names: BTreeSet<&str> = facts
        .code_names
        .iter()
        .filter(|used| {
            !facts
                .definitions
                .iter()
                .any(|definition| definition.name == used.name && definition.line == used.line)
        })
        .map(|used| used.name.as_str())
        .collect();
    let import_targets: Vec<&str> = facts
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Import)
        .flat_map(|link| link.targets.iter().map(String::as_str))
        .collect();
    let candidates = extract_reference_identifiers(path, evidence_line, &def_names);
    if let Some(layer) = layer {
        let to_targets = collect_to_targets(layer, place);
        let targeted: Vec<&String> = candidates
            .iter()
            .filter(|candidate| to_targets.contains(candidate.as_str()))
            .collect();
        if !targeted.is_empty() {
            return targeted
                .iter()
                .all(|symbol| has_symbol_in_facts(symbol, &non_def_names, &import_targets));
        }
    }
    !candidates.is_empty()
        && candidates
            .iter()
            .all(|symbol| has_symbol_in_facts(symbol, &non_def_names, &import_targets))
}

pub fn is_trace_evidence_alive<R: CodeReader>(
    reader: &R,
    path: &str,
    source: &str,
    kind: &str,
    place: &str,
    evidence_line: &str,
    layer: Option<&IntentLayer>,
) -> bool {
    let trimmed = evidence_line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if source.lines().any(|line| line.trim() == trimmed) {
        return true;
    }
    let Ok(facts) = reader.read_facts(Path::new(path), source) else {
        return false;
    };
    if facts.has_syntax_error {
        return false;
    }
    if let (_, Some(symbol)) = split_place(place) {
        let name = read_last_segment(symbol);
        return !name.is_empty()
            && facts
                .definitions
                .iter()
                .any(|definition| definition.name == name);
    }
    if kind == "I" {
        return is_invariant_evidence_alive(&facts, trimmed);
    }
    if kind == "M" {
        return is_relation_evidence_alive(reader, path, &facts, place, trimmed, layer);
    }
    false
}

#[derive(Clone, Copy)]
pub struct TraceJudgeOptions<'a> {
    pub project_files: Option<&'a [String]>,
    pub scip: Option<&'a ScipIndex>,
    pub tier1_max_hops: usize,
    pub max_callee_hops: usize,
}

impl Default for TraceJudgeOptions<'_> {
    fn default() -> Self {
        Self {
            project_files: None,
            scip: None,
            tier1_max_hops: DEFAULT_TIER1_MAX_HOPS,
            max_callee_hops: DEFAULT_MAX_CALLEE_HOPS,
        }
    }
}

pub fn judge_trace_links_with_reader<R, F, A>(
    links: &[TraceLink],
    layer: &IntentLayer,
    unreadable_specs: &[String],
    reader: Option<&R>,
    read_file: F,
    is_ancestor: A,
) -> Vec<TraceJudgment>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    A: Fn(&str) -> bool,
{
    judge_trace_links_with_options(
        links,
        layer,
        unreadable_specs,
        reader,
        read_file,
        is_ancestor,
        TraceJudgeOptions::default(),
    )
}

pub fn judge_trace_links_with_options<R, F, A>(
    links: &[TraceLink],
    layer: &IntentLayer,
    unreadable_specs: &[String],
    reader: Option<&R>,
    read_file: F,
    is_ancestor: A,
    options: TraceJudgeOptions<'_>,
) -> Vec<TraceJudgment>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    A: Fn(&str) -> bool,
{
    let promised: BTreeSet<(String, String)> = list_promised_places(layer)
        .into_iter()
        .map(|place| (place.iri, place.place))
        .collect();
    let item_kinds: BTreeMap<String, &str> = layer
        .items
        .iter()
        .map(|item| (item.iri.clone(), item.kind.as_str()))
        .collect();
    let item_places: BTreeMap<String, &[String]> = list_live_items(layer)
        .into_iter()
        .map(|item| (item.iri.clone(), item.places.as_slice()))
        .collect();
    let mut ancestors: BTreeMap<&str, bool> = BTreeMap::new();
    let mut files: BTreeMap<&str, ReadFile> = BTreeMap::new();
    let lazy_reader: OnceLock<Option<AstGrepReader>> = OnceLock::new();
    let lazy_resolver: OnceLock<Option<ImportResolver>> = OnceLock::new();
    let mut given_reading = reader.map(|given| ProjectReading::new(given, &read_file));
    let mut lazy_reading: Option<ProjectReading<'_, AstGrepReader, &F>> = None;
    let mut judgments: Vec<TraceJudgment> = Vec::new();
    for link in links {
        let iri = link.item.format_iri();
        let key = (iri.clone(), link.place.clone());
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
            let read = files
                .entry(link.file.as_str())
                .or_insert_with(|| read_source_lines(&read_file, &link.file));
            match read {
                ReadFile::Text { lines, .. } if lines.contains(&link.evidence_line) => {
                    check_target_hash_drift(
                        link.target_hash.as_str(),
                        item_places.get(&iri).copied(),
                        &mut given_reading,
                        &lazy_reader,
                        &mut lazy_reading,
                        &lazy_resolver,
                        &read_file,
                        options,
                    )
                }
                ReadFile::Text { source, .. } => {
                    let kind = item_kinds.get(&iri).copied().unwrap_or_default();
                    let alive = match reader {
                        Some(given) => is_trace_evidence_alive(
                            given,
                            &link.file,
                            source,
                            kind,
                            &link.place,
                            &link.evidence_line,
                            Some(layer),
                        ),
                        None => lazy_reader
                            .get_or_init(|| AstGrepReader::load().ok())
                            .as_ref()
                            .is_some_and(|loaded| {
                                is_trace_evidence_alive(
                                    loaded,
                                    &link.file,
                                    source,
                                    kind,
                                    &link.place,
                                    &link.evidence_line,
                                    Some(layer),
                                )
                            }),
                    };
                    if alive {
                        check_target_hash_drift(
                            link.target_hash.as_str(),
                            item_places.get(&iri).copied(),
                            &mut given_reading,
                            &lazy_reader,
                            &mut lazy_reading,
                            &lazy_resolver,
                            &read_file,
                            options,
                        )
                    } else {
                        TraceState::Drift
                    }
                }
                ReadFile::Unreadable => TraceState::Drift,
                ReadFile::Missing => {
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

fn compute_drift_signature<'a, R, F>(
    places: &[String],
    given_reading: &mut Option<ProjectReading<'_, R, &F>>,
    lazy_reader: &'a OnceLock<Option<AstGrepReader>>,
    lazy_reading: &mut Option<ProjectReading<'a, AstGrepReader, &'a F>>,
    scope: TargetHashScope<'_>,
    read_file: &'a F,
) -> Option<TargetSignature>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    if let Some(reading) = given_reading.as_mut() {
        return Some(reading.compute_target_signature(places, scope, &[]));
    }
    let loaded = lazy_reader
        .get_or_init(|| AstGrepReader::load().ok())
        .as_ref()?;
    let reading = lazy_reading.get_or_insert_with(|| ProjectReading::new(loaded, read_file));
    Some(reading.compute_target_signature(places, scope, &[]))
}

#[allow(clippy::too_many_arguments)]
fn check_target_hash_drift<'a, R, F>(
    expected_hash: &str,
    places: Option<&[String]>,
    given_reading: &mut Option<ProjectReading<'_, R, &F>>,
    lazy_reader: &'a OnceLock<Option<AstGrepReader>>,
    lazy_reading: &mut Option<ProjectReading<'a, AstGrepReader, &'a F>>,
    lazy_resolver: &OnceLock<Option<ImportResolver>>,
    read_file: &'a F,
    options: TraceJudgeOptions<'_>,
) -> TraceState
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    if expected_hash.is_empty() {
        return TraceState::Alive;
    }
    let Some(places) = places.filter(|places| !places.is_empty()) else {
        return TraceState::Alive;
    };
    let resolver = lazy_resolver
        .get_or_init(|| {
            options.project_files.map(|files| {
                ImportResolver::load(files, |path| {
                    read_file(Path::new(path))
                        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                        .map_err(|error| error.to_string())
                })
            })
        })
        .as_ref();
    let (expected_tier1, expected_full) = match expected_hash.split_once('+') {
        Some((tier1, full)) => (tier1, Some(full)),
        None => (expected_hash, None),
    };
    let use_scip = expected_full.is_some() && options.scip.is_some();
    let scope = TargetHashScope {
        project_files: options.project_files,
        resolver,
        scip: if use_scip { options.scip } else { None },
        tier1_max_hops: options.tier1_max_hops,
        max_callee_hops: options.max_callee_hops,
    };
    let Some(signature) = compute_drift_signature(
        places,
        given_reading,
        lazy_reader,
        lazy_reading,
        scope,
        read_file,
    ) else {
        return TraceState::Alive;
    };
    let matches = match (use_scip, expected_full) {
        (true, Some(full)) => {
            signature
                .full_hash
                .as_deref()
                .unwrap_or(&signature.tier1_hash)
                == full
        }
        _ => signature.tier1_hash == expected_tier1,
    };
    if matches {
        TraceState::Alive
    } else {
        TraceState::Drift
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
    judge_trace_links_with_reader::<AstGrepReader, F, A>(
        links,
        layer,
        unreadable_specs,
        None,
        read_file,
        is_ancestor,
    )
}
