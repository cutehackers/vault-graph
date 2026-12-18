use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::Path;

use vg_store::{DEFAULT_MAX_CALLEE_HOPS, DEFAULT_TIER1_MAX_HOPS, IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, DefinitionScope, FileFacts, Link, LinkKind, TestFact};
use crate::import_resolve::{ImportResolver, Resolution};
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, ProofStrength, TargetHashScope,
    describe_intent_file, describe_language, is_outside_project, list_live_items,
    read_last_segment, sort_findings, split_place,
};
use crate::query::normalize_place;
use crate::relation_check::{is_module_alias, list_imported_symbols, match_reexport_symbol};
use crate::scip::ScipIndex;
use crate::test_report::{TestOutcome, TestReport};

const MAX_REEXPORT_HOPS: usize = 8;
const MAX_REEXPORT_VISITS: usize = 64;
const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "cts", "mts", "js", "jsx", "mjs", "cjs"];

const MANUAL: &str = "수동:";
const MAX_CANDIDATES: usize = 3;
const NO_NAME_FOLLOWS: &str = "ID 뒤에 이름이 이어지지 않음";
const LETTER_STUCK: &str = "ID 뒤에 글자가 바로 붙음";
const LOWER_I_TITLE: &str = "제목에서 소문자 i";
const EVIDENCE_FIELD: &str = "evidence";
const INVARIANT_LETTER: char = 'i';
const ACCEPTANCE_LETTER: char = 'a';

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    start: usize,
    end: usize,
    number: u64,
    lower: bool,
    after: Option<char>,
    after_next: Option<char>,
    before: Option<char>,
}

fn read_token(line: &str, start: usize, letter: char) -> Option<Token> {
    let first = line[start..].chars().next()?;
    let lower = if first == letter {
        true
    } else if first == letter.to_ascii_uppercase() {
        false
    } else {
        return None;
    };
    let mut rest = &line[start + 1..];
    let mut separator = 0;
    if rest.starts_with(['-', '_', ' ']) {
        rest = &rest[1..];
        separator = 1;
    }
    let digits_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits_end == 0 {
        return None;
    }
    let number = rest[..digits_end].parse().ok()?;
    let mut after = rest[digits_end..].chars();
    Some(Token {
        start,
        end: start + 1 + separator + digits_end,
        number,
        lower,
        after: after.next(),
        after_next: after.next(),
        before: line[..start].chars().next_back(),
    })
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn has_separator_gap(line: &str, token: &Token) -> bool {
    line[token.start + 1..].starts_with(' ')
}

fn is_strict(line: &str, token: &Token) -> bool {
    if has_separator_gap(line, token) {
        return false;
    }
    let after = token.after;
    let next_is_letter = token.after_next.is_some_and(char::is_alphabetic);
    if token.lower {
        let boundary = token.before.is_none_or(|c| !is_word_char(c));
        let name_follows =
            (after == Some('_') && next_is_letter) || after.is_some_and(char::is_uppercase);
        boundary && name_follows
    } else {
        let boundary = token
            .before
            .is_none_or(|c| !is_word_char(c) || c.is_lowercase() || c.is_numeric());
        let name_follows = (matches!(after, Some('-' | '_' | ' ')) && next_is_letter)
            || after.is_some_and(char::is_uppercase);
        boundary && name_follows
    }
}

fn is_loose(token: &Token) -> bool {
    let boundary = token.before.is_none_or(|c| !is_word_char(c))
        || (!token.lower
            && token
                .before
                .is_some_and(|c| c.is_lowercase() || c.is_numeric()));
    boundary && !token.after.is_some_and(char::is_numeric)
}

fn describe_loose(token: &Token) -> &'static str {
    if token.after.is_some_and(char::is_alphabetic) {
        return LETTER_STUCK;
    }
    if token.lower
        && matches!(token.after, Some(' ' | '-'))
        && token.after_next.is_some_and(char::is_alphabetic)
    {
        return LOWER_I_TITLE;
    }
    NO_NAME_FOLLOWS
}

fn list_tokens(line: &str, letter: char) -> impl Iterator<Item = Token> + '_ {
    line.char_indices()
        .filter(move |(_, c)| c.eq_ignore_ascii_case(&letter))
        .filter_map(move |(at, _)| read_token(line, at, letter))
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_named(evidence: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    evidence.match_indices(name).any(|(at, found)| {
        let before = evidence[..at].chars().next_back();
        let after = evidence[at + found.len()..].chars().next();
        !before.is_some_and(is_name_char) && !after.is_some_and(is_name_char)
    })
}

fn read_evidence(item: &IntentEntry) -> String {
    item.fields
        .iter()
        .filter(|(name, _)| name == EVIDENCE_FIELD)
        .map(|(_, value)| value.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn fold_name(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn strip_report_suffix(mut name: &str) -> &str {
    loop {
        name = name.trim_end();
        let mut stripped = false;
        for (open, close) in [('[', ']'), ('(', ')')] {
            if name.ends_with(close)
                && let Some(at) = name.rfind(open)
            {
                name = &name[..at];
                stripped = true;
                break;
            }
        }
        if stripped {
            continue;
        }
        if let Some(at) = name.rfind('#') {
            let tail = &name[at + 1..];
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                name = &name[..at];
                continue;
            }
        }
        return name;
    }
}

fn is_same_test(case_name: &str, code_name: &str) -> bool {
    let case = fold_name(strip_report_suffix(case_name));
    let code = fold_name(code_name);
    let stripped = fold_name(strip_report_suffix(code_name));
    (!code.is_empty() && case.ends_with(&code))
        || (!stripped.is_empty() && case.ends_with(&stripped))
}

fn strip_test_prefix(name: &str) -> &str {
    for prefix in ["test", "Test"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            if let Some(after) = rest.strip_prefix('_') {
                return after;
            }
            if rest.starts_with(|c: char| c.is_uppercase()) {
                return rest;
            }
        }
    }
    name
}

fn is_separator_only(text: &str) -> bool {
    text.chars().all(|c| matches!(c, '-' | '_' | ' '))
}

fn read_block_number(block: &str) -> Option<u64> {
    let digits = block.trim_start_matches(|c: char| !c.is_ascii_digit());
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn read_slug(spec: &str) -> String {
    let parts: Vec<&str> = spec.splitn(4, '-').collect();
    let is_date = parts.len() == 4
        && parts[..3]
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    fold_name(if is_date { parts[3] } else { spec })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExplicitBinding {
    path: String,
    test_name: String,
}

struct CheckPaths {
    paths: Vec<String>,
    explicit: Vec<ExplicitBinding>,
    outside: Vec<String>,
    manual: Vec<String>,
    without_check: Vec<String>,
}

fn collect_check_paths(acceptance: &[&IntentEntry]) -> CheckPaths {
    let mut found = CheckPaths {
        paths: Vec::new(),
        explicit: Vec::new(),
        outside: Vec::new(),
        manual: Vec::new(),
        without_check: Vec::new(),
    };
    for item in acceptance {
        let mut is_manual = false;
        let mut has_path = false;
        for check in &item.checks {
            if check.starts_with(MANUAL) {
                is_manual = true;
            }
            let (raw_path, symbol) = split_place(check);
            let path_part = raw_path.trim();
            if is_manual || path_part.chars().any(char::is_whitespace) {
                continue;
            }
            let Some(path) = normalize_place(path_part) else {
                continue;
            };
            has_path = true;
            if is_outside_project(path_part) {
                found.outside.push(path);
            } else {
                if !found.paths.contains(&path) {
                    found.paths.push(path.clone());
                }
                if let Some(test_name) = symbol {
                    let binding = ExplicitBinding {
                        path,
                        test_name: test_name.to_owned(),
                    };
                    if !found.explicit.contains(&binding) {
                        found.explicit.push(binding);
                    }
                }
            }
        }
        if !has_path {
            if is_manual {
                found.manual.push(item.block.clone());
            } else {
                found.without_check.push(item.block.clone());
            }
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    ExplicitCheck,
    Tag,
    Named,
    Invariant(u64),
    Acceptance(u64),
}

#[derive(Debug, Clone)]
struct BoundTest {
    name: String,
    line: usize,
    end_line: usize,
    is_skipped: bool,
    has_assertion: bool,
    statement_count: usize,
    called_names: Vec<String>,
}

impl BoundTest {
    fn from_fact(fact: &TestFact, has_effective_assertion: bool) -> Self {
        Self {
            name: fact.name.clone(),
            line: fact.line,
            end_line: fact.end_line,
            is_skipped: fact.is_skipped,
            has_assertion: has_effective_assertion,
            statement_count: fact.statement_count,
            called_names: fact.called_names.clone(),
        }
    }
}

struct Line {
    path: String,
    line: usize,
    text: String,
    names: Vec<String>,
    tests: Vec<BoundTest>,
    ways: Vec<Way>,
}

struct Covering {
    block: String,
    number: Option<u64>,
    paths: Vec<String>,
    explicit: Vec<ExplicitBinding>,
    evidence: String,
    by_prefix: bool,
}

fn build_covering(item: &IntentEntry) -> Covering {
    let checks = collect_check_paths(&[item]);
    let has_explicit = !checks.explicit.is_empty();
    Covering {
        block: item.block.clone(),
        number: read_block_number(&item.block),
        paths: checks.paths,
        explicit: checks.explicit,
        evidence: read_evidence(item),
        by_prefix: !has_explicit,
    }
}

pub(crate) fn describe_invariant_place(item: &IntentEntry) -> String {
    if item.title.is_empty() {
        item.block.clone()
    } else {
        format!("{} {}", item.block, item.title)
    }
}

pub(crate) fn is_checked_invariant(item: &IntentEntry) -> bool {
    item.kind == "I" && read_block_number(&item.block).is_some()
}

struct Invariant<'a> {
    item: &'a IntentEntry,
    number: u64,
    slug: String,
    paths: Vec<String>,
    covering: Vec<Covering>,
    notes: Vec<String>,
    lines: Vec<Line>,
    overlaps: Vec<String>,
    unparsed: Vec<(String, String)>,
    candidates: Vec<String>,
    settled: Option<(IntentVerdict, String, String)>,
}

impl Invariant<'_> {
    fn read_place(&self) -> String {
        describe_invariant_place(self.item)
    }

    fn read_first_path(&self) -> String {
        self.paths.first().cloned().unwrap_or_default()
    }

    fn has_claim(&self, path: &str, way: Way) -> bool {
        match way {
            Way::ExplicitCheck | Way::Tag | Way::Named => false,
            Way::Invariant(number) => {
                self.number == number
                    && self.covering.iter().any(|covering| {
                        covering.explicit.is_empty() && covering.paths.iter().any(|own| own == path)
                    })
            }
            Way::Acceptance(number) => self.covering.iter().any(|covering| {
                covering.by_prefix
                    && covering.number == Some(number)
                    && covering.paths.iter().any(|own| own == path)
            }),
        }
    }

    fn has_named(&self, path: &str, line: usize, name: &str) -> bool {
        self.lines.iter().any(|own| {
            own.path == path
                && own.line == line
                && own
                    .ways
                    .iter()
                    .any(|way| matches!(way, Way::ExplicitCheck | Way::Tag | Way::Named))
                && own.names.iter().any(|named| named == name)
        })
    }

    fn describe_absence(&self) -> String {
        let missing_explicit: Vec<String> = self
            .covering
            .iter()
            .flat_map(|covering| {
                covering
                    .explicit
                    .iter()
                    .map(|binding| format!("{}#{}", binding.path, binding.test_name))
            })
            .collect();
        if !missing_explicit.is_empty() {
            return format!(
                "test {} referenced by A.check was not found",
                missing_explicit.join(", ")
            );
        }
        let checked: Vec<&Covering> = self
            .covering
            .iter()
            .filter(|covering| !covering.paths.is_empty())
            .collect();
        let blocks: Vec<&str> = checked
            .iter()
            .map(|covering| covering.block.as_str())
            .collect();
        let prefixes: Vec<String> = checked
            .iter()
            .map(|covering| format!("{}_", covering.block.to_lowercase()))
            .collect();
        format!(
            "no test in {} matches path#test_name, has a vg:{} tag, is named in the evidence of {}, or starts with {}",
            self.paths.join(", "),
            self.item.block,
            blocks.join(", "),
            prefixes.join(", ")
        )
    }
}

enum CheckText {
    Read(String, FileFacts),
    Unread(String),
    Unparsed(String),
}

struct Hit {
    line: usize,
    text: String,
    way: Way,
    name: String,
    prefix: String,
    bound: BoundTest,
}

struct TestLine {
    line: usize,
    text: String,
    name: String,
    bound: BoundTest,
    tags: Vec<String>,
}

struct LooseHit {
    text: String,
    number: u64,
    reason: &'static str,
}

struct ScannedFile {
    hits: Vec<Hit>,
    loose: Vec<LooseHit>,
    tests: Vec<TestLine>,
}

struct IdTokens {
    strict: Vec<(u64, String)>,
    loose: Vec<(u64, &'static str)>,
}

fn read_id_tokens(name: &str, letter: char) -> IdTokens {
    let mut found = IdTokens {
        strict: Vec::new(),
        loose: Vec::new(),
    };
    let mut previous: Option<(usize, String)> = None;
    for token in list_tokens(name, letter) {
        if is_strict(name, &token) {
            let prefix = match &previous {
                Some((end, prefix))
                    if *end <= token.start && is_separator_only(&name[*end..token.start]) =>
                {
                    prefix.clone()
                }
                _ => fold_name(&name[..token.start]),
            };
            previous = Some((token.end, prefix.clone()));
            found.strict.push((token.number, prefix));
        } else if is_loose(&token) {
            found.loose.push((token.number, describe_loose(&token)));
        }
    }
    found
}

fn read_line_text(source: &str, line: usize) -> String {
    source.lines().nth(line).map_or("", str::trim).to_owned()
}

fn scan_tests(source: &str, facts: &FileFacts, extra_assertions: &[String]) -> ScannedFile {
    let mut scanned = ScannedFile {
        hits: Vec::new(),
        loose: Vec::new(),
        tests: Vec::new(),
    };
    let asserting_defs: BTreeSet<&str> = facts
        .definitions
        .iter()
        .filter(|definition| {
            definition.has_assertion
                || definition
                    .called_names
                    .iter()
                    .any(|called| extra_assertions.iter().any(|extra| extra == called))
        })
        .map(|definition| definition.name.as_str())
        .collect();
    for test in &facts.tests {
        let text = read_line_text(source, test.line);
        let direct_assertion = test.has_assertion
            || test
                .called_names
                .iter()
                .any(|called| extra_assertions.iter().any(|extra| extra == called));
        let callee_assertion = test
            .called_names
            .iter()
            .any(|called| asserting_defs.contains(called.as_str()));
        let bound = BoundTest::from_fact(test, direct_assertion || callee_assertion);
        let name = strip_test_prefix(&test.name);
        let invariant = read_id_tokens(name, INVARIANT_LETTER);
        let acceptance = read_id_tokens(name, ACCEPTANCE_LETTER);
        let strict_numbers: BTreeSet<u64> =
            invariant.strict.iter().map(|(number, _)| *number).collect();
        let invariant_hits = invariant
            .strict
            .into_iter()
            .map(|(number, prefix)| (Way::Invariant(number), prefix));
        let acceptance_hits = acceptance
            .strict
            .into_iter()
            .map(|(number, prefix)| (Way::Acceptance(number), prefix));
        for (way, prefix) in invariant_hits.chain(acceptance_hits) {
            scanned.hits.push(Hit {
                line: test.line,
                text: text.clone(),
                way,
                name: test.name.clone(),
                prefix,
                bound: bound.clone(),
            });
        }
        for (number, reason) in invariant.loose {
            if !strict_numbers.contains(&number) {
                scanned.loose.push(LooseHit {
                    text: text.clone(),
                    number,
                    reason,
                });
            }
        }
        scanned.tests.push(TestLine {
            line: test.line,
            text,
            name: test.name.clone(),
            bound,
            tags: test.tags.clone(),
        });
    }
    scanned
}

fn build_invariants(layer: &IntentLayer) -> Vec<Invariant<'_>> {
    let live = list_live_items(layer);
    live.iter()
        .filter(|item| is_checked_invariant(item))
        .filter_map(|item| {
            let number = read_block_number(&item.block)?;
            let covering: Vec<&IntentEntry> = live
                .iter()
                .filter(|other| other.kind == "A" && other.covers.contains(&item.iri))
                .copied()
                .collect();
            if !item.verifies.is_empty() && covering.is_empty() {
                return None;
            }
            let checks = collect_check_paths(&covering);
            let settled = settle_without_paths(item, &covering, &checks);
            let mut notes = Vec::new();
            if !checks.outside.is_empty() {
                notes.push(format!(
                    "{} is outside the project",
                    checks.outside.join(", ")
                ));
            }
            Some(Invariant {
                item,
                number,
                slug: read_slug(&item.spec),
                paths: checks.paths,
                covering: covering.iter().map(|item| build_covering(item)).collect(),
                notes,
                lines: Vec::new(),
                overlaps: Vec::new(),
                unparsed: Vec::new(),
                candidates: Vec::new(),
                settled,
            })
        })
        .collect()
}

fn settle_without_paths(
    item: &IntentEntry,
    covering: &[&IntentEntry],
    checks: &CheckPaths,
) -> Option<(IntentVerdict, String, String)> {
    let block = &item.block;
    let intent_file = describe_intent_file(&item.spec);
    if covering.is_empty() {
        return Some((
            IntentVerdict::Absence,
            intent_file,
            format!("no acceptance criterion covers {block}"),
        ));
    }
    if !checks.paths.is_empty() {
        return None;
    }
    if !checks.outside.is_empty() {
        return Some((
            IntentVerdict::Unchecked,
            checks.outside[0].clone(),
            format!("{} is outside the project", checks.outside.join(", ")),
        ));
    }
    if !checks.manual.is_empty() {
        return Some((
            IntentVerdict::Unchecked,
            intent_file,
            format!(
                "{block}: the check of {} is {MANUAL} only",
                checks.manual.join(", ")
            ),
        ));
    }
    Some((
        IntentVerdict::Absence,
        intent_file,
        format!(
            "{block}: {} names no check file",
            checks.without_check.join(", ")
        ),
    ))
}

fn read_check_file_in_session<R, F>(reading: &mut ProjectReading<'_, R, F>, path: &str) -> CheckText
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let source = match reading.read_text(path) {
        FileText::Read(text) => text.clone(),
        FileText::Missing => return CheckText::Unread(format!("{path} does not exist")),
        FileText::Failed(error) => {
            return CheckText::Unread(format!("cannot read {path}: {error}"));
        }
    };
    if let Some(reason) = describe_language(path, reading.reader.find_language(Path::new(path))) {
        return CheckText::Unparsed(reason);
    }
    match reading.read_facts(path, &source) {
        Ok(facts) => CheckText::Read(source, facts.clone()),
        Err(error) => CheckText::Unparsed(error.clone()),
    }
}

fn read_check_texts_in_session<R, F>(
    invariants: &[Invariant<'_>],
    reading: &mut ProjectReading<'_, R, F>,
) -> BTreeMap<String, CheckText>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let mut texts = BTreeMap::new();
    for invariant in invariants
        .iter()
        .filter(|invariant| invariant.settled.is_none())
    {
        for path in &invariant.paths {
            if !texts.contains_key(path) {
                let text = read_check_file_in_session(reading, path);
                texts.insert(path.clone(), text);
            }
        }
    }
    texts
}

fn find_owners(invariants: &[Invariant<'_>], path: &str, hit: &Hit) -> Vec<usize> {
    let owners: Vec<usize> = invariants
        .iter()
        .enumerate()
        .filter(|(_, invariant)| {
            invariant.settled.is_none()
                && invariant.has_claim(path, hit.way)
                && !invariant.has_named(path, hit.line, &hit.name)
        })
        .map(|(index, _)| index)
        .collect();
    if hit.prefix.is_empty() {
        return owners;
    }
    owners
        .into_iter()
        .filter(|index| {
            let slug = &invariants[*index].slug;
            !slug.is_empty() && hit.prefix == *slug
        })
        .collect()
}

fn count_specs(invariants: &[Invariant<'_>], owners: &[usize]) -> usize {
    owners
        .iter()
        .map(|index| invariants[*index].item.spec.as_str())
        .collect::<BTreeSet<_>>()
        .len()
}

fn describe_way_id(invariants: &[Invariant<'_>], owners: &[usize], way: Way) -> String {
    match way {
        Way::Acceptance(number) => format!("{ACCEPTANCE_LETTER}{number}"),
        Way::ExplicitCheck | Way::Tag | Way::Invariant(_) | Way::Named => owners
            .first()
            .map(|index| invariants[*index].item.block.to_lowercase())
            .unwrap_or_default(),
    }
}

fn describe_overlap(invariants: &[Invariant<'_>], owners: &[usize], at: &str, id: &str) -> String {
    let named: Vec<String> = owners
        .iter()
        .map(|index| {
            let invariant = &invariants[*index];
            format!("{} of {}", invariant.item.block, invariant.item.spec)
        })
        .collect();
    let example = owners
        .first()
        .map(|index| format!("{}_{id}_…", invariants[*index].slug))
        .unwrap_or_default();
    format!(
        "겹침: {at} matches {}; put the spec slug before the ID, like {example}",
        named.join(" and ")
    )
}

fn add_line(
    lines: &mut Vec<Line>,
    path: &str,
    line: usize,
    text: &str,
    name: &str,
    bound: BoundTest,
    way: Way,
) {
    match lines
        .iter_mut()
        .find(|own| own.path == path && own.line == line)
    {
        Some(own) => {
            if !own.names.iter().any(|named| named == name) {
                own.names.push(name.to_owned());
                own.tests.push(bound);
            }
            if !own.ways.contains(&way) {
                own.ways.push(way);
            }
        }
        None => lines.push(Line {
            path: path.to_owned(),
            line,
            text: text.to_owned(),
            names: vec![name.to_owned()],
            tests: vec![bound],
            ways: vec![way],
        }),
    }
}

fn attach_explicit_lines(invariants: &mut [Invariant<'_>], scanned: &BTreeMap<&str, ScannedFile>) {
    for invariant in invariants
        .iter_mut()
        .filter(|invariant| invariant.settled.is_none())
    {
        for covering in &invariant.covering {
            for binding in &covering.explicit {
                let Some(file) = scanned.get(binding.path.as_str()) else {
                    continue;
                };
                for test in file
                    .tests
                    .iter()
                    .filter(|test| test.name == binding.test_name)
                {
                    add_line(
                        &mut invariant.lines,
                        &binding.path,
                        test.line,
                        &test.text,
                        &test.name,
                        test.bound.clone(),
                        Way::ExplicitCheck,
                    );
                }
            }
        }
    }
}

fn matches_tag(tag: &str, spec: &str, block: &str) -> Option<bool> {
    match tag.split_once(':') {
        Some((tag_spec, tag_block)) => {
            (tag_spec == spec && tag_block.eq_ignore_ascii_case(block)).then_some(true)
        }
        None => tag.eq_ignore_ascii_case(block).then_some(false),
    }
}

fn attach_tagged_lines(invariants: &mut [Invariant<'_>], scanned: &BTreeMap<&str, ScannedFile>) {
    for (path, file) in scanned {
        for test in &file.tests {
            for tag in &test.tags {
                let mut qualified_owners = Vec::new();
                let mut bare_owners = Vec::new();
                for (index, invariant) in invariants.iter().enumerate() {
                    if invariant.settled.is_some()
                        || !invariant.covering.iter().any(|covering| {
                            covering.explicit.is_empty()
                                && covering.paths.iter().any(|own| own == path)
                        })
                    {
                        continue;
                    }
                    match matches_tag(tag, &invariant.item.spec, &invariant.item.block) {
                        Some(true) => qualified_owners.push(index),
                        Some(false) => bare_owners.push(index),
                        None => {}
                    }
                }
                let owners = if !qualified_owners.is_empty() {
                    qualified_owners
                } else {
                    if count_specs(invariants, &bare_owners) > 1 {
                        let id = describe_way_id(invariants, &bare_owners, Way::Tag);
                        let note = describe_overlap(
                            invariants,
                            &bare_owners,
                            &format!("{path}  {}", test.text),
                            &id,
                        );
                        for index in &bare_owners {
                            invariants[*index].overlaps.push(note.clone());
                        }
                        continue;
                    }
                    bare_owners
                };
                for index in owners {
                    let invariant = &mut invariants[index];
                    if !invariant.has_named(path, test.line, &test.name) {
                        add_line(
                            &mut invariant.lines,
                            path,
                            test.line,
                            &test.text,
                            &test.name,
                            test.bound.clone(),
                            Way::Tag,
                        );
                    }
                    for covering in &mut invariant.covering {
                        if covering.paths.iter().any(|own| own == path) {
                            covering.by_prefix = false;
                        }
                    }
                }
            }
        }
    }
}

fn attach_named_lines(invariants: &mut [Invariant<'_>], scanned: &BTreeMap<&str, ScannedFile>) {
    for invariant in invariants
        .iter_mut()
        .filter(|invariant| invariant.settled.is_none())
    {
        for covering in &mut invariant.covering {
            if !covering.explicit.is_empty() {
                covering.by_prefix = false;
                continue;
            }
            let mut named = 0;
            for path in &covering.paths {
                let Some(file) = scanned.get(path.as_str()) else {
                    continue;
                };
                for test in file
                    .tests
                    .iter()
                    .filter(|test| is_named(&covering.evidence, &test.name))
                {
                    named += 1;
                    add_line(
                        &mut invariant.lines,
                        path,
                        test.line,
                        &test.text,
                        &test.name,
                        test.bound.clone(),
                        Way::Named,
                    );
                }
            }
            if named > 0 {
                covering.by_prefix = false;
            }
        }
    }
}

fn attach_lines(
    invariants: &mut [Invariant<'_>],
    texts: &BTreeMap<String, CheckText>,
    extra_assertions: &[String],
) {
    let scanned: BTreeMap<&str, ScannedFile> = texts
        .iter()
        .filter_map(|(path, text)| match text {
            CheckText::Read(source, facts) => {
                Some((path.as_str(), scan_tests(source, facts, extra_assertions)))
            }
            CheckText::Unread(_) | CheckText::Unparsed(_) => None,
        })
        .collect();
    attach_explicit_lines(invariants, &scanned);
    attach_tagged_lines(invariants, &scanned);
    attach_named_lines(invariants, &scanned);
    for (path, file) in &scanned {
        let mut by_line: BTreeMap<usize, Vec<(usize, &Hit)>> = BTreeMap::new();
        for hit in &file.hits {
            let owners = find_owners(invariants, path, hit);
            if count_specs(invariants, &owners) > 1 {
                let id = describe_way_id(invariants, &owners, hit.way);
                let note =
                    describe_overlap(invariants, &owners, &format!("{path}  {}", hit.text), &id);
                for index in &owners {
                    invariants[*index].overlaps.push(note.clone());
                }
                continue;
            }
            for index in owners {
                by_line.entry(hit.line).or_default().push((index, hit));
            }
        }
        for hits in by_line.into_values() {
            for (index, hit) in hits {
                add_line(
                    &mut invariants[index].lines,
                    path,
                    hit.line,
                    &hit.text,
                    &hit.name,
                    hit.bound.clone(),
                    hit.way,
                );
            }
        }
    }
    for invariant in invariants.iter_mut() {
        let order = &invariant.paths;
        invariant.lines.sort_by_key(|line| {
            let position = order
                .iter()
                .position(|path| *path == line.path)
                .unwrap_or(usize::MAX);
            (position, line.line)
        });
        for path in &invariant.paths {
            match texts.get(path) {
                Some(CheckText::Unread(note)) => invariant.notes.push(note.clone()),
                Some(CheckText::Unparsed(reason)) => {
                    invariant.unparsed.push((path.clone(), reason.clone()));
                }
                _ => {}
            }
        }
        if invariant.lines.is_empty() && invariant.overlaps.is_empty() {
            invariant.candidates = invariant
                .paths
                .iter()
                .filter_map(|path| scanned.get(path.as_str()).map(|file| (path, file)))
                .flat_map(|(path, file)| {
                    file.loose
                        .iter()
                        .filter(|loose| loose.number == invariant.number)
                        .map(move |loose| {
                            format!(
                                "규격 밖 이름 후보 {path}  {}  ({})",
                                loose.text, loose.reason
                            )
                        })
                })
                .take(MAX_CANDIDATES)
                .collect();
        }
    }
}

fn list_matched_cases(invariant: &Invariant<'_>, report: &TestReport) -> Vec<usize> {
    report
        .cases
        .iter()
        .enumerate()
        .filter(|(_, case)| {
            invariant
                .lines
                .iter()
                .flat_map(|line| &line.names)
                .any(|name| is_same_test(&case.name, name))
        })
        .map(|(index, _)| index)
        .collect()
}

fn list_case_ways(invariant: &Invariant<'_>, report: &TestReport) -> Vec<(usize, Way)> {
    let mut found = Vec::new();
    for (index, case) in report.cases.iter().enumerate() {
        for line in &invariant.lines {
            if line.names.iter().any(|name| is_same_test(&case.name, name)) {
                found.extend(line.ways.iter().map(|way| (index, *way)));
            }
        }
    }
    found
}

fn mark_report_overlaps(invariants: &mut [Invariant<'_>], report: &TestReport) {
    let matched: Vec<Vec<(usize, Way)>> = invariants
        .iter()
        .map(|invariant| {
            if invariant.settled.is_some() || !invariant.overlaps.is_empty() {
                Vec::new()
            } else {
                list_case_ways(invariant, report)
            }
        })
        .collect();
    for (case_index, case) in report.cases.iter().enumerate() {
        let ways: BTreeSet<Way> = matched
            .iter()
            .flatten()
            .filter(|(index, way)| {
                *index == case_index && !matches!(way, Way::ExplicitCheck | Way::Tag | Way::Named)
            })
            .map(|(_, way)| *way)
            .collect();
        for way in ways {
            let same: Vec<usize> = matched
                .iter()
                .enumerate()
                .filter(|(_, cases)| cases.contains(&(case_index, way)))
                .map(|(index, _)| index)
                .collect();
            if count_specs(invariants, &same) > 1 {
                let id = describe_way_id(invariants, &same, way);
                let note =
                    describe_overlap(invariants, &same, &format!("report {}", case.name), &id);
                for index in &same {
                    invariants[*index].overlaps.push(note.clone());
                }
            }
        }
    }
}

fn describe_first_line(invariant: &Invariant<'_>) -> String {
    let Some(first) = invariant.lines.first() else {
        return String::new();
    };
    if invariant.lines.len() > 1 {
        format!("{} 외 {}개", first.text, invariant.lines.len() - 1)
    } else {
        first.text.clone()
    }
}

fn judge_with_report(invariant: &Invariant<'_>, report: &TestReport) -> (IntentVerdict, String) {
    let first = describe_first_line(invariant);
    let cases = list_matched_cases(invariant, report);
    let failed: Vec<&str> = cases
        .iter()
        .map(|index| &report.cases[*index])
        .filter(|case| case.outcome == TestOutcome::Failed)
        .map(|case| case.name.as_str())
        .collect();
    if !failed.is_empty() {
        return (
            IntentVerdict::InvariantViolation,
            format!("{first}; 보고서 실패: {}", failed.join(", ")),
        );
    }
    if cases.is_empty() {
        return (IntentVerdict::Absence, format!("{first}; 보고서에 없음"));
    }
    if cases
        .iter()
        .all(|index| report.cases[*index].outcome == TestOutcome::Skipped)
    {
        return (
            IntentVerdict::Absence,
            format!("{first}; 보고서에서 건너뜀"),
        );
    }
    let missing: Vec<&str> = invariant
        .lines
        .iter()
        .flat_map(|line| &line.names)
        .filter(|name| {
            !report
                .cases
                .iter()
                .any(|case| is_same_test(&case.name, name))
        })
        .map(String::as_str)
        .collect();
    let mut evidence = format!("{first} (보고서 통과)");
    if !missing.is_empty() {
        evidence.push_str(&format!("; 보고서에 없음: {}", missing.join(", ")));
    }
    (IntentVerdict::Convergence, evidence)
}

fn read_first_line(invariant: &Invariant<'_>) -> String {
    if invariant.settled.is_some() || !invariant.overlaps.is_empty() {
        return String::new();
    }
    invariant
        .lines
        .first()
        .map_or_else(String::new, |first| first.text.clone())
}

fn check_static_bound_tests(invariant: &Invariant<'_>) -> Option<(IntentVerdict, String, String)> {
    let mut active = Vec::new();
    let mut skipped = Vec::new();
    for line in &invariant.lines {
        for test in &line.tests {
            if test.is_skipped {
                skipped.push(test.name.as_str());
            } else {
                active.push((line.path.as_str(), test));
            }
        }
    }
    let first_line = describe_first_line(invariant);
    let first_path = invariant
        .lines
        .first()
        .map_or_else(String::new, |line| line.path.clone());
    if active.is_empty() && !skipped.is_empty() {
        return Some((
            IntentVerdict::Absence,
            first_path,
            format!("{first_line}; skipped test: {}", skipped.join(", ")),
        ));
    }
    let empty: Vec<(&str, &str)> = active
        .iter()
        .filter(|(_, test)| test.statement_count == 0)
        .map(|(path, test)| (*path, test.name.as_str()))
        .collect();
    if let Some((path, _)) = empty.first() {
        let names: Vec<&str> = empty.iter().map(|(_, name)| *name).collect();
        return Some((
            IntentVerdict::InvariantViolation,
            (*path).to_owned(),
            format!("{first_line}; empty test body: {}", names.join(", ")),
        ));
    }
    let unasserted: Vec<(&str, &str)> = active
        .iter()
        .filter(|(_, test)| !test.has_assertion)
        .map(|(path, test)| (*path, test.name.as_str()))
        .collect();
    if let Some((path, _)) = unasserted.first() {
        let names: Vec<&str> = unasserted.iter().map(|(_, name)| *name).collect();
        return Some((
            IntentVerdict::InvariantViolation,
            (*path).to_owned(),
            format!("{first_line}; test has no assertion: {}", names.join(", ")),
        ));
    }
    None
}

struct TargetPlace {
    raw: String,
    file: String,
    symbol: Option<String>,
}

fn collect_target_places(item: &IntentEntry) -> Vec<TargetPlace> {
    let mut places = Vec::new();
    for place in &item.places {
        let (raw_path, symbol) = split_place(place);
        if is_outside_project(raw_path) {
            continue;
        }
        let Some(file) = normalize_place(raw_path) else {
            continue;
        };
        let cleaned_symbol = symbol
            .map(read_last_segment)
            .filter(|segment| !segment.is_empty())
            .map(str::to_owned);
        places.push(TargetPlace {
            raw: place.clone(),
            file,
            symbol: cleaned_symbol,
        });
    }
    places
}

fn collect_combined_calls<'a>(
    facts: Option<&'a FileFacts>,
    bound: &'a BoundTest,
) -> (BTreeSet<&'a str>, Vec<(usize, usize)>) {
    let mut called: BTreeSet<&str> = bound.called_names.iter().map(String::as_str).collect();
    let mut ranges = vec![(bound.line, bound.end_line)];
    if let Some(facts) = facts {
        for definition in &facts.definitions {
            if bound
                .called_names
                .iter()
                .any(|name| name == &definition.name)
            {
                ranges.push((definition.line, definition.end_line));
                for inner in &definition.called_names {
                    called.insert(inner.as_str());
                }
            }
        }
    }
    (called, ranges)
}

fn can_reach_via_reexports<R, F>(
    start_file: &str,
    start_symbol: &str,
    target: &TargetPlace,
    resolver: &ImportResolver,
    reading: &mut ProjectReading<'_, R, F>,
) -> bool
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let target_file = target.file.as_str();
    let target_symbol = target.symbol.as_deref();
    let mut visited: BTreeSet<(String, String)> = BTreeSet::new();
    let mut queue: VecDeque<(String, String, usize)> = VecDeque::new();
    let key = (start_file.to_owned(), start_symbol.to_owned());
    if visited.insert(key) {
        queue.push_back((start_file.to_owned(), start_symbol.to_owned(), 0));
    }
    while let Some((file, symbol, depth)) = queue.pop_front() {
        if depth >= MAX_REEXPORT_HOPS {
            continue;
        }
        let reexports = reading
            .read_parsed_facts(&file)
            .map(|facts| facts.reexports)
            .unwrap_or_default();
        for reexport in reexports {
            let Some(forwarded) = match_reexport_symbol(&reexport, &symbol) else {
                continue;
            };
            let link = crate::code_facts::Link {
                line: reexport.line,
                end_line: reexport.end_line,
                kind: crate::code_facts::LinkKind::Import,
                text: String::new(),
                targets: vec![reexport.target.clone()],
            };
            for (_, resolution) in resolver.resolve(&file, &link) {
                let Resolution::Files(next_files) = resolution else {
                    continue;
                };
                for next_file in next_files {
                    if next_file == file {
                        continue;
                    }
                    let next_symbol = if forwarded != "*" && is_module_alias(&reexport, &next_file)
                    {
                        String::from("*")
                    } else {
                        forwarded.clone()
                    };
                    if next_file == target_file {
                        let symbol_ok = target_symbol
                            .is_none_or(|wanted| next_symbol == "*" || next_symbol == wanted);
                        if symbol_ok {
                            return true;
                        }
                    }
                    if visited.len() < MAX_REEXPORT_VISITS
                        && visited.insert((next_file.clone(), next_symbol.clone()))
                    {
                        queue.push_back((next_file, next_symbol, depth + 1));
                    }
                }
            }
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImportedBinding {
    Wildcard,
    Named { local: String, source: String },
}

fn read_file_extension(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map_or("", |(_, extension)| extension)
}

fn is_module_stem(name: &str, resolved_file: &str) -> bool {
    if name.is_empty() || name == "*" || name == "default" {
        return false;
    }
    [
        format!("{name}.rs"),
        format!("{name}/mod.rs"),
        format!("{name}.py"),
        format!("{name}/__init__.py"),
    ]
    .iter()
    .any(|suffix| resolved_file == suffix || resolved_file.ends_with(&format!("/{suffix}")))
}

fn find_rust_alias(text: &str, raw_target: &str, last: &str, is_module: bool) -> Option<String> {
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | ',' | ';' | '(' | ')'))
        .filter(|part| !part.is_empty())
        .collect();
    let has_group = text.contains('{');
    for (index, token) in tokens.iter().enumerate() {
        let matches = *token == raw_target
            || token.ends_with(&format!("::{last}"))
            || (has_group && (*token == last || (is_module && *token == "self")));
        if matches
            && tokens.get(index + 1) == Some(&"as")
            && let Some(alias) = tokens.get(index + 2)
            && *alias != "_"
        {
            return Some((*alias).to_owned());
        }
    }
    None
}

fn list_rust_bindings(text: &str, raw_target: &str, resolved_file: &str) -> Vec<ImportedBinding> {
    let last = raw_target.rsplit("::").next().unwrap_or_default();
    if last == "*" {
        return vec![ImportedBinding::Wildcard];
    }
    if last.is_empty() {
        return Vec::new();
    }
    let is_module = last == "self" || is_module_stem(last, resolved_file);
    let local =
        find_rust_alias(text, raw_target, last, is_module).unwrap_or_else(|| last.to_owned());
    let source = if is_module {
        String::from("*")
    } else {
        last.to_owned()
    };
    vec![ImportedBinding::Named { local, source }]
}

fn list_script_bindings(text: &str) -> Vec<ImportedBinding> {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = compact.trim_end_matches(';').trim();
    let Some((before_from, _)) = trimmed.rsplit_once(" from ") else {
        if trimmed.contains("require(") || trimmed.contains("import(") {
            return vec![ImportedBinding::Wildcard];
        }
        return Vec::new();
    };
    let before_from = before_from.trim();
    if before_from.starts_with("export *") {
        return vec![ImportedBinding::Wildcard];
    }
    let mut bindings = Vec::new();
    if let Some(at) = before_from.find("* as ") {
        let rest = &before_from[at + 5..];
        let alias = rest
            .split(|c: char| !is_name_char(c))
            .next()
            .unwrap_or_default();
        if !alias.is_empty() {
            bindings.push(ImportedBinding::Named {
                local: alias.to_owned(),
                source: String::from("*"),
            });
        }
    }
    if let (Some(open), Some(close)) = (before_from.find('{'), before_from.rfind('}'))
        && open < close
    {
        for part in before_from[open + 1..close].split(',') {
            let part = part.trim();
            let part = part.strip_prefix("type ").unwrap_or(part).trim();
            let (source, local) = match part.split_once(" as ") {
                Some((orig, alias)) => (orig.trim(), alias.trim()),
                None => (part, part),
            };
            if !source.is_empty() && !local.is_empty() {
                bindings.push(ImportedBinding::Named {
                    local: local.to_owned(),
                    source: source.to_owned(),
                });
            }
        }
        let before_brace = before_from[..open].trim();
        if let Some(rest) = before_brace.strip_prefix("import ") {
            let rest = rest.trim();
            let rest = rest.strip_prefix("type ").unwrap_or(rest).trim();
            let rest = rest.trim_end_matches(',').trim();
            if !rest.is_empty() && !rest.starts_with('*') {
                bindings.push(ImportedBinding::Named {
                    local: rest.to_owned(),
                    source: String::from("default"),
                });
            }
        }
        return bindings;
    }
    if let Some(rest) = before_from.strip_prefix("import ") {
        let rest = rest.trim();
        let rest = rest.strip_prefix("type ").unwrap_or(rest).trim();
        let first = rest.split(',').next().unwrap_or("").trim();
        if !first.is_empty() && !first.starts_with('*') {
            bindings.push(ImportedBinding::Named {
                local: first.to_owned(),
                source: String::from("default"),
            });
        }
    }
    bindings
}

fn list_python_bindings(text: &str, raw_target: &str, resolved_file: &str) -> Vec<ImportedBinding> {
    let flat = text.replace(['(', ')', '\\'], " ");
    let flat = flat.trim();
    if let Some(rest) = flat.strip_prefix("from ") {
        let Some((_, names)) = rest.split_once(" import ") else {
            return Vec::new();
        };
        let last = raw_target.rsplit('.').next().unwrap_or_default();
        let mut bindings = Vec::new();
        for part in names.split(',') {
            let part = part.trim();
            if part == "*" {
                bindings.push(ImportedBinding::Wildcard);
                continue;
            }
            let (source, local) = match part.split_once(" as ") {
                Some((orig, alias)) => (
                    orig.split_whitespace().next().unwrap_or_default(),
                    alias.split_whitespace().next().unwrap_or_default(),
                ),
                None => {
                    let word = part.split_whitespace().next().unwrap_or_default();
                    (word, word)
                }
            };
            if source.is_empty() || local.is_empty() || (!last.is_empty() && source != last) {
                continue;
            }
            let mapped = if is_module_stem(source, resolved_file) {
                String::from("*")
            } else {
                source.to_owned()
            };
            bindings.push(ImportedBinding::Named {
                local: local.to_owned(),
                source: mapped,
            });
        }
        return bindings;
    }
    if let Some(rest) = flat.strip_prefix("import ") {
        let mut bindings = Vec::new();
        for part in rest.split(',') {
            let part = part.trim();
            let (module_path, local) = match part.split_once(" as ") {
                Some((orig, alias)) => (
                    orig.split_whitespace().next().unwrap_or_default(),
                    alias.split_whitespace().next().unwrap_or_default(),
                ),
                None => {
                    let orig = part.split_whitespace().next().unwrap_or_default();
                    let head = orig.split('.').next().unwrap_or_default();
                    (orig, head)
                }
            };
            if module_path == raw_target && !local.is_empty() {
                bindings.push(ImportedBinding::Named {
                    local: local.to_owned(),
                    source: String::from("*"),
                });
            }
        }
        if !bindings.is_empty() {
            return bindings;
        }
    }
    Vec::new()
}

fn is_go_major_version(segment: &str) -> bool {
    let Some(digits) = segment.strip_prefix('v') else {
        return false;
    };
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

fn list_go_bindings(text: &str, raw_target: &str) -> Vec<ImportedBinding> {
    let quoted = format!("\"{raw_target}\"");
    let alias = text.find(&quoted).and_then(|at| {
        let before = text[..at].trim_end();
        let token = before
            .split(|c: char| c.is_whitespace() || matches!(c, '(' | ';'))
            .rfind(|part| !part.is_empty())?;
        if token == "." || token == "_" {
            return Some(token);
        }
        (token != "import" && token.chars().all(is_name_char)).then_some(token)
    });
    match alias {
        Some(".") => return vec![ImportedBinding::Wildcard],
        Some("_") => return Vec::new(),
        Some(local) => {
            return vec![ImportedBinding::Named {
                local: local.to_owned(),
                source: String::from("*"),
            }];
        }
        None => {}
    }
    let segments: Vec<&str> = raw_target
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let package_name = match segments.as_slice() {
        [] => "",
        [only] => only,
        [.., prev, last] if is_go_major_version(last) => prev,
        [.., last] => last,
    };
    if !package_name.is_empty() && package_name.chars().all(is_name_char) {
        vec![ImportedBinding::Named {
            local: package_name.to_owned(),
            source: String::from("*"),
        }]
    } else {
        vec![ImportedBinding::Wildcard]
    }
}

pub(crate) fn list_imported_bindings(
    path: &str,
    link: &Link,
    raw_target: &str,
    resolved_file: &str,
) -> Vec<ImportedBinding> {
    match read_file_extension(path) {
        "rs" if link.kind == LinkKind::Import => {
            list_rust_bindings(&link.text, raw_target, resolved_file)
        }
        extension if link.kind == LinkKind::Import && SCRIPT_EXTENSIONS.contains(&extension) => {
            list_script_bindings(&link.text)
        }
        "py" | "pyi" if link.kind == LinkKind::Import => {
            list_python_bindings(&link.text, raw_target, resolved_file)
        }
        "go" if link.kind == LinkKind::Import => list_go_bindings(&link.text, raw_target),
        _ => {
            let symbols = list_imported_symbols(path, link, raw_target, resolved_file);
            if symbols.is_empty() {
                vec![ImportedBinding::Wildcard]
            } else {
                symbols
                    .into_iter()
                    .map(|symbol| {
                        if symbol == "*" {
                            ImportedBinding::Wildcard
                        } else {
                            ImportedBinding::Named {
                                local: symbol.clone(),
                                source: symbol,
                            }
                        }
                    })
                    .collect()
            }
        }
    }
}

fn collect_rust_out_of_line_modules(source: &str) -> Vec<String> {
    let mut modules = Vec::new();
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed
            .strip_prefix("pub ")
            .map(str::trim_start)
            .or_else(|| {
                trimmed
                    .strip_prefix("pub(")
                    .and_then(|rest| rest.split_once(')').map(|(_, after)| after.trim_start()))
            })
            .unwrap_or(trimmed);
        let Some(rest) = body.strip_prefix("mod ") else {
            continue;
        };
        let Some((name_part, after_semi)) = rest.split_once(';') else {
            continue;
        };
        let trailing = after_semi.trim();
        if !trailing.is_empty() && !trailing.starts_with("//") && !trailing.starts_with("/*") {
            continue;
        }
        let name = name_part.trim();
        if !name.is_empty() && name.chars().all(is_name_char) && !modules.iter().any(|m| m == name)
        {
            modules.push(name.to_owned());
        }
    }
    modules
}

fn collect_resolved_imports(
    file: &str,
    source: Option<&str>,
    facts: &FileFacts,
    resolver: &ImportResolver,
) -> Vec<(String, Vec<ImportedBinding>)> {
    let mut resolved = Vec::new();
    for link in &facts.links {
        for (raw_target, resolution) in resolver.resolve(file, link) {
            let Resolution::Files(files) = resolution else {
                continue;
            };
            for next_file in files {
                if next_file == file {
                    continue;
                }
                let bindings = list_imported_bindings(file, link, &raw_target, &next_file);
                if !bindings.is_empty() {
                    resolved.push((next_file, bindings));
                }
            }
        }
    }
    if read_file_extension(file) == "rs"
        && let Some(text) = source
    {
        for module_name in collect_rust_out_of_line_modules(text) {
            let synthetic = Link {
                line: 0,
                end_line: 0,
                kind: LinkKind::Import,
                text: format!("mod {module_name};"),
                targets: vec![format!("self::{module_name}")],
            };
            for (_, resolution) in resolver.resolve(file, &synthetic) {
                let Resolution::Files(files) = resolution else {
                    continue;
                };
                for next_file in files {
                    if next_file == file {
                        continue;
                    }
                    resolved.push((
                        next_file,
                        vec![ImportedBinding::Named {
                            local: module_name.clone(),
                            source: String::from("*"),
                        }],
                    ));
                }
            }
        }
    }
    resolved
}

fn is_definition_accessible(
    bindings: &[ImportedBinding],
    definition_name: &str,
    called: &BTreeSet<&str>,
) -> bool {
    bindings.iter().any(|binding| match binding {
        ImportedBinding::Wildcard => called.contains(definition_name),
        ImportedBinding::Named { local, source } => {
            called.contains(local.as_str())
                && if source == "*" {
                    called.contains(definition_name)
                } else {
                    source == definition_name || source == "default"
                }
        }
    })
}

fn has_callee_assertion(
    definition: &crate::code_facts::Definition,
    extra_assertions: &[String],
) -> bool {
    definition.has_assertion
        || definition
            .called_names
            .iter()
            .any(|called| extra_assertions.iter().any(|extra| extra == called))
}

fn propagate_cross_file_assertions<R, F>(
    invariants: &mut [Invariant<'_>],
    texts: &BTreeMap<String, CheckText>,
    resolver: Option<&ImportResolver>,
    reading: &mut ProjectReading<'_, R, F>,
    extra_assertions: &[String],
) where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let Some(resolver) = resolver else {
        return;
    };
    for invariant in invariants
        .iter_mut()
        .filter(|invariant| invariant.settled.is_none())
    {
        for line in &mut invariant.lines {
            let Some(CheckText::Read(test_source, test_facts)) = texts.get(&line.path) else {
                continue;
            };
            let imports =
                collect_resolved_imports(&line.path, Some(test_source), test_facts, resolver);
            if imports.is_empty() {
                continue;
            }
            for bound in &mut line.tests {
                if bound.is_skipped || bound.has_assertion {
                    continue;
                }
                let (called, _) = collect_combined_calls(Some(test_facts), bound);
                let found = imports.iter().any(|(callee_file, bindings)| {
                    reading
                        .read_parsed_facts(callee_file)
                        .is_some_and(|callee_facts| {
                            callee_facts.definitions.iter().any(|definition| {
                                has_callee_assertion(definition, extra_assertions)
                                    && is_definition_accessible(bindings, &definition.name, &called)
                            })
                        })
                });
                if found {
                    bound.has_assertion = true;
                }
            }
        }
    }
}

fn is_top_level_free_function(facts: Option<&FileFacts>, symbol: &str) -> bool {
    let Some(facts) = facts else {
        return false;
    };
    let has_member = facts
        .definitions
        .iter()
        .any(|definition| definition.name == symbol && definition.scope == DefinitionScope::Member);
    let has_top_function = facts.definitions.iter().any(|definition| {
        definition.name == symbol
            && definition.scope == DefinitionScope::TopLevel
            && definition.kind == "function"
    });
    has_top_function && !has_member
}

fn is_direct_file_target_matched(
    binding: &ImportedBinding,
    target: &TargetPlace,
    target_facts: Option<&FileFacts>,
    called: &BTreeSet<&str>,
) -> bool {
    let target_symbol = target.symbol.as_deref();
    match (target_symbol, binding) {
        (Some(wanted), ImportedBinding::Wildcard) => called.contains(wanted),
        (Some(wanted), ImportedBinding::Named { local, source }) => {
            if !called.contains(local.as_str()) {
                return false;
            }
            if source == wanted || source == "default" {
                return true;
            }
            if source == "*" {
                return called.contains(wanted);
            }
            called.contains(wanted) && !is_top_level_free_function(target_facts, wanted)
        }
        (None, ImportedBinding::Wildcard) => {
            let has_named_def = target_facts.is_some_and(|facts| {
                facts
                    .definitions
                    .iter()
                    .any(|definition| called.contains(definition.name.as_str()))
            });
            if has_named_def {
                return true;
            }
            target_facts.is_none_or(|facts| facts.definitions.is_empty())
                && Path::new(&target.file)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| called.contains(stem))
        }
        (None, ImportedBinding::Named { local, .. }) => called.contains(local.as_str()),
    }
}

#[allow(clippy::too_many_arguments)]
fn reaches_target_scoped<R, F>(
    caller_file: &str,
    caller_source: Option<&str>,
    caller_facts: &FileFacts,
    called: &BTreeSet<&str>,
    target: &TargetPlace,
    resolver: &ImportResolver,
    reading: &mut ProjectReading<'_, R, F>,
) -> bool
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let target_symbol = target.symbol.as_deref();
    for (resolved, bindings) in
        collect_resolved_imports(caller_file, caller_source, caller_facts, resolver)
    {
        if resolved == target.file {
            let target_facts = reading.read_parsed_facts(&target.file);
            if bindings.iter().any(|binding| {
                is_direct_file_target_matched(binding, target, target_facts.as_ref(), called)
            }) {
                return true;
            }
            continue;
        }
        for binding in bindings {
            let start_symbol = match &binding {
                ImportedBinding::Wildcard => {
                    if let Some(wanted) = target_symbol
                        && !called.contains(wanted)
                    {
                        continue;
                    }
                    String::from("*")
                }
                ImportedBinding::Named { local, source } => {
                    if !called.contains(local.as_str()) {
                        continue;
                    }
                    if source == "*"
                        && let Some(wanted) = target_symbol
                        && !called.contains(wanted)
                    {
                        continue;
                    }
                    if source != "*"
                        && source != "default"
                        && let Some(wanted) = target_symbol
                        && source != wanted
                        && !called.contains(wanted)
                    {
                        continue;
                    }
                    source.clone()
                }
            };
            if can_reach_via_reexports(&resolved, &start_symbol, target, resolver, reading) {
                return true;
            }
            if let Some(wanted) = target_symbol
                && start_symbol != "*"
                && start_symbol != "default"
                && start_symbol != wanted
            {
                let owner_target = TargetPlace {
                    raw: target.raw.clone(),
                    file: target.file.clone(),
                    symbol: Some(start_symbol.clone()),
                };
                if can_reach_via_reexports(
                    &resolved,
                    &start_symbol,
                    &owner_target,
                    resolver,
                    reading,
                ) {
                    let target_facts = reading.read_parsed_facts(&target.file);
                    if !is_top_level_free_function(target_facts.as_ref(), wanted) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn measure_target_reachability<R, F>(
    test_file: &str,
    bound: &BoundTest,
    target: &TargetPlace,
    texts: &BTreeMap<String, CheckText>,
    resolver: Option<&ImportResolver>,
    scip: Option<&ScipIndex>,
    reading: &mut ProjectReading<'_, R, F>,
) -> Option<ProofStrength>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let (test_source, test_facts) = match texts.get(test_file) {
        Some(CheckText::Read(source, facts)) => (Some(source.as_str()), Some(facts)),
        _ => (None, None),
    };
    let (called, ranges) = collect_combined_calls(test_facts, bound);
    let target_symbol = target.symbol.as_deref();

    if test_file == target.file {
        return target_symbol
            .is_none_or(|symbol| called.contains(symbol))
            .then_some(ProofStrength::Structural);
    }

    let is_scip_covering_pair =
        scip.is_some_and(|index| index.has_document(test_file) && index.has_document(&target.file));
    if let Some(index) = scip
        && is_scip_covering_pair
        && ranges.iter().any(|(start_line, end_line)| {
            index.has_reference_in_range(
                test_file,
                *start_line,
                *end_line,
                &target.file,
                target_symbol,
            )
        })
    {
        return Some(ProofStrength::Semantic);
    }

    let facts = test_facts?;

    if let Some(resolver) = resolver {
        if !is_scip_covering_pair
            && reaches_target_scoped(
                test_file,
                test_source,
                facts,
                &called,
                target,
                resolver,
                reading,
            )
        {
            return Some(ProofStrength::Structural);
        }
        let imports = collect_resolved_imports(test_file, test_source, facts, resolver);
        let mut best: Option<ProofStrength> = None;
        for (callee_file, bindings) in imports {
            let Some(callee_facts) = reading.read_parsed_facts(&callee_file) else {
                continue;
            };
            let callee_source = reading.read_source_if_present(&callee_file);
            for definition in &callee_facts.definitions {
                if !is_definition_accessible(&bindings, &definition.name, &called) {
                    continue;
                }
                if let Some(index) = scip
                    && index.has_document(&callee_file)
                    && index.has_document(&target.file)
                    && index.has_reference_in_range(
                        &callee_file,
                        definition.line,
                        definition.end_line,
                        &target.file,
                        target_symbol,
                    )
                {
                    return Some(ProofStrength::Semantic);
                }
                if callee_file == target.file
                    && target_symbol.is_none_or(|wanted| {
                        definition.name == wanted
                            || definition.called_names.iter().any(|name| name == wanted)
                    })
                {
                    best = Some(best.map_or(ProofStrength::Structural, |prev| {
                        prev.max(ProofStrength::Structural)
                    }));
                    continue;
                }
                let callee_called: BTreeSet<&str> =
                    definition.called_names.iter().map(String::as_str).collect();
                if reaches_target_scoped(
                    &callee_file,
                    callee_source.as_deref(),
                    &callee_facts,
                    &callee_called,
                    target,
                    resolver,
                    reading,
                ) {
                    best = Some(best.map_or(ProofStrength::Structural, |prev| {
                        prev.max(ProofStrength::Structural)
                    }));
                }
            }
        }
        return best;
    }

    if is_scip_covering_pair {
        return None;
    }

    if let Some(symbol) = target_symbol
        && !called.contains(symbol)
    {
        return None;
    }

    let stem = Path::new(&target.file)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let matched = facts.links.iter().any(|link| {
        link.targets.iter().any(|candidate| {
            candidate == &target.file
                || (!stem.is_empty()
                    && (candidate == stem
                        || candidate.ends_with(&format!("::{stem}"))
                        || candidate.ends_with(&format!(".{stem}"))
                        || candidate.ends_with(&format!("/{stem}"))))
                || target_symbol.is_some_and(|symbol| {
                    candidate == symbol
                        || candidate.ends_with(&format!("::{symbol}"))
                        || candidate.ends_with(&format!(".{symbol}"))
                })
        })
    });
    matched.then_some(ProofStrength::Heuristic)
}

fn check_target_reachability<R, F>(
    invariant: &Invariant<'_>,
    texts: &BTreeMap<String, CheckText>,
    resolver: Option<&ImportResolver>,
    scip: Option<&ScipIndex>,
    reading: &mut ProjectReading<'_, R, F>,
) -> Result<ProofStrength, (IntentVerdict, String, String)>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let targets = collect_target_places(invariant.item);
    if targets.is_empty() {
        return Ok(ProofStrength::Structural);
    }
    let mut best: Option<ProofStrength> = None;
    for line in &invariant.lines {
        for bound in line.tests.iter().filter(|test| !test.is_skipped) {
            for target in &targets {
                if let Some(strength) = measure_target_reachability(
                    &line.path, bound, target, texts, resolver, scip, reading,
                ) {
                    best = Some(best.map_or(strength, |prev| prev.max(strength)));
                }
            }
        }
    }
    if let Some(strength) = best {
        return Ok(strength);
    }
    let first_line = describe_first_line(invariant);
    let first_path = invariant
        .lines
        .first()
        .map_or_else(String::new, |line| line.path.clone());
    let shown: Vec<&str> = targets.iter().map(|target| target.raw.as_str()).collect();
    Err((
        IntentVerdict::Unchecked,
        first_path,
        format!(
            "{first_line}; test does not statically reach {}",
            shown.join(", ")
        ),
    ))
}

fn judge<R, F>(
    invariant: &Invariant<'_>,
    report: Option<&TestReport>,
    texts: &BTreeMap<String, CheckText>,
    resolver: Option<&ImportResolver>,
    scip: Option<&ScipIndex>,
    reading: &mut ProjectReading<'_, R, F>,
) -> (IntentVerdict, ProofStrength, String, String)
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    if let Some((verdict, file, evidence)) = &invariant.settled {
        return (
            *verdict,
            ProofStrength::None,
            file.clone(),
            evidence.clone(),
        );
    }
    let mut extra: Vec<String> = invariant.notes.clone();
    let (verdict, proof, file, mut evidence) = if !invariant.overlaps.is_empty() {
        (
            IntentVerdict::Unchecked,
            ProofStrength::None,
            invariant.read_first_path(),
            invariant.overlaps.join("; "),
        )
    } else if let Some(first) = invariant.lines.first() {
        if let Some((static_verdict, static_file, static_evidence)) =
            check_static_bound_tests(invariant)
        {
            (
                static_verdict,
                ProofStrength::None,
                static_file,
                static_evidence,
            )
        } else {
            match check_target_reachability(invariant, texts, resolver, scip, reading) {
                Err((reach_verdict, reach_file, reach_evidence)) => (
                    reach_verdict,
                    ProofStrength::None,
                    reach_file,
                    reach_evidence,
                ),
                Ok(reach_proof) => {
                    let (verdict, proof, evidence) = match report {
                        Some(report) => {
                            let (verdict, evidence) = judge_with_report(invariant, report);
                            let proof = if verdict == IntentVerdict::Convergence {
                                ProofStrength::Runtime
                            } else {
                                ProofStrength::None
                            };
                            (verdict, proof, evidence)
                        }
                        None => (
                            IntentVerdict::Convergence,
                            reach_proof,
                            format!(
                                "{} (정적 검증: 단언문·대상도달 확인; --test-report 없음)",
                                describe_first_line(invariant)
                            ),
                        ),
                    };
                    (verdict, proof, first.path.clone(), evidence)
                }
            }
        }
    } else if let Some((path, _)) = invariant.unparsed.first() {
        let reasons: Vec<&str> = invariant
            .unparsed
            .iter()
            .map(|(_, reason)| reason.as_str())
            .collect();
        (
            IntentVerdict::Unchecked,
            ProofStrength::None,
            path.clone(),
            reasons.join("; "),
        )
    } else {
        extra.extend(invariant.candidates.iter().cloned());
        (
            IntentVerdict::Absence,
            ProofStrength::None,
            invariant.read_first_path(),
            invariant.describe_absence(),
        )
    };
    let (inline, below): (Vec<String>, Vec<String>) = extra
        .into_iter()
        .partition(|note| !note.starts_with("규격 밖"));
    for note in inline {
        evidence.push_str("; ");
        evidence.push_str(&note);
    }
    for note in below {
        evidence.push('\n');
        evidence.push_str(&note);
    }
    (verdict, proof, file, evidence)
}

pub fn check_invariants<R, F>(
    layer: &IntentLayer,
    reader: &R,
    read_file: F,
    report: Option<&TestReport>,
    commit: &str,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    check_invariants_with_assertions(layer, reader, read_file, report, commit, &[])
}

pub fn check_invariants_with_assertions<R, F>(
    layer: &IntentLayer,
    reader: &R,
    read_file: F,
    report: Option<&TestReport>,
    commit: &str,
    extra_assertions: &[String],
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    check_invariants_with_options(
        layer,
        None,
        reader,
        read_file,
        report,
        commit,
        None,
        extra_assertions,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn check_invariants_with_options<R, F>(
    layer: &IntentLayer,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: F,
    report: Option<&TestReport>,
    commit: &str,
    scip: Option<&ScipIndex>,
    extra_assertions: &[String],
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let resolver = project_files.map(|files| {
        ImportResolver::load(files, |path| {
            read_file(Path::new(path))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .map_err(|error| error.to_string())
        })
    });
    let mut reading = ProjectReading::new(reader, &read_file);
    let scope = TargetHashScope {
        project_files,
        resolver: resolver.as_ref(),
        scip,
        ..TargetHashScope::default()
    };
    check_invariants_in_session(
        layer,
        &mut reading,
        resolver.as_ref(),
        report,
        commit,
        scope,
        extra_assertions,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_invariants_in_session<R, F>(
    layer: &IntentLayer,
    reading: &mut ProjectReading<'_, R, F>,
    resolver: Option<&ImportResolver>,
    report: Option<&TestReport>,
    commit: &str,
    target_scope: TargetHashScope<'_>,
    extra_assertions: &[String],
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let mut invariants = build_invariants(layer);
    let texts = read_check_texts_in_session(&invariants, reading);
    attach_lines(&mut invariants, &texts, extra_assertions);
    if let Some(report) = report {
        mark_report_overlaps(&mut invariants, report);
    }
    propagate_cross_file_assertions(&mut invariants, &texts, resolver, reading, extra_assertions);
    let mut findings: Vec<IntentFinding> = invariants
        .iter()
        .map(|invariant| {
            let (verdict, proof, file, evidence) = judge(
                invariant,
                report,
                &texts,
                resolver,
                target_scope.scip,
                reading,
            );
            let target_hash = if verdict == IntentVerdict::Convergence {
                reading.compute_target_hash_with_scope(&invariant.item.places, target_scope)
            } else {
                String::new()
            };
            IntentFinding {
                verdict,
                proof,
                spec: invariant.item.spec.clone(),
                block: invariant.item.block.clone(),
                place: invariant.read_place(),
                file,
                evidence,
                line: read_first_line(invariant),
                commit: commit.to_owned(),
                target_hash,
            }
        })
        .collect();
    sort_findings(&mut findings);
    findings
}

#[derive(Clone, Copy)]
pub struct PlanOptions<'a> {
    pub head_files: Option<&'a [String]>,
    pub base_files: Option<&'a [String]>,
    pub scip: Option<&'a ScipIndex>,
    pub tier1_max_hops: usize,
    pub max_callee_hops: usize,
}

impl Default for PlanOptions<'_> {
    fn default() -> Self {
        Self {
            head_files: None,
            base_files: None,
            scip: None,
            tier1_max_hops: DEFAULT_TIER1_MAX_HOPS,
            max_callee_hops: DEFAULT_MAX_CALLEE_HOPS,
        }
    }
}

fn is_place_changed<R, F, B>(
    place: &str,
    head_reading: &mut ProjectReading<'_, R, &F>,
    base_reading: &mut ProjectReading<'_, R, &B>,
    head_scope: TargetHashScope<'_>,
    base_scope: TargetHashScope<'_>,
    read_head: &F,
    read_base: &B,
) -> bool
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    B: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let (raw_path, symbol) = split_place(place);
    if is_outside_project(raw_path) {
        return false;
    }
    let Some(file) = normalize_place(raw_path) else {
        return false;
    };
    if symbol.is_some() {
        let one = [place.to_owned()];
        let head_signature = head_reading.compute_target_signature(&one, head_scope, &[]);
        let base_signature = base_reading.compute_target_signature(
            &one,
            TargetHashScope {
                scip: None,
                ..base_scope
            },
            &head_signature.scip_targets,
        );
        let head_effective = head_signature
            .full_hash
            .as_deref()
            .unwrap_or(&head_signature.tier1_hash);
        let base_effective = base_signature
            .full_hash
            .as_deref()
            .unwrap_or(&base_signature.tier1_hash);
        return head_effective != base_effective;
    }
    match (read_head(Path::new(&file)), read_base(Path::new(&file))) {
        (Ok(head_bytes), Ok(base_bytes)) => {
            let head_text = String::from_utf8_lossy(&head_bytes);
            let base_text = String::from_utf8_lossy(&base_bytes);
            crate::code_facts::hash_canonical_text(&head_text)
                != crate::code_facts::hash_canonical_text(&base_text)
        }
        (Ok(_), Err(_)) | (Err(_), Ok(_)) => true,
        (Err(_), Err(_)) => false,
    }
}

pub fn list_impacted_tests<R, F, B>(
    layer: &IntentLayer,
    reader: &R,
    read_head: F,
    read_base: B,
) -> Vec<String>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    B: Fn(&Path) -> io::Result<Vec<u8>>,
{
    list_impacted_tests_with_options(layer, reader, read_head, read_base, PlanOptions::default())
}

pub fn list_impacted_tests_with_options<R, F, B>(
    layer: &IntentLayer,
    reader: &R,
    read_head: F,
    read_base: B,
    options: PlanOptions<'_>,
) -> Vec<String>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    B: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let mut invariants = build_invariants(layer);
    let mut head_reading = ProjectReading::new(reader, &read_head);
    let texts = read_check_texts_in_session(&invariants, &mut head_reading);
    attach_lines(&mut invariants, &texts, &[]);
    let has_candidates = invariants
        .iter()
        .any(|invariant| !invariant.item.places.is_empty() && !invariant.lines.is_empty());
    if !has_candidates {
        return Vec::new();
    }
    let head_resolver = options.head_files.map(|files| {
        ImportResolver::load(files, |path| {
            read_head(Path::new(path))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .map_err(|error| error.to_string())
        })
    });
    let base_resolver = options.base_files.map(|files| {
        ImportResolver::load(files, |path| {
            read_base(Path::new(path))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .map_err(|error| error.to_string())
        })
    });
    let head_scope = TargetHashScope {
        project_files: options.head_files,
        resolver: head_resolver.as_ref(),
        scip: options.scip,
        tier1_max_hops: options.tier1_max_hops,
        max_callee_hops: options.max_callee_hops,
    };
    let base_scope = TargetHashScope {
        project_files: options.base_files,
        resolver: base_resolver.as_ref(),
        scip: None,
        tier1_max_hops: options.tier1_max_hops,
        max_callee_hops: options.max_callee_hops,
    };
    let mut base_reading = ProjectReading::new(reader, &read_base);
    let mut planned = BTreeSet::new();
    for invariant in &invariants {
        if invariant.item.places.is_empty() || invariant.lines.is_empty() {
            continue;
        }
        let changed = invariant.item.places.iter().any(|place| {
            is_place_changed(
                place,
                &mut head_reading,
                &mut base_reading,
                head_scope,
                base_scope,
                &read_head,
                &read_base,
            )
        });
        if !changed {
            continue;
        }
        for line in &invariant.lines {
            for test in &line.tests {
                if !test.is_skipped {
                    planned.insert(format!("{}#{}", line.path, test.name));
                }
            }
        }
    }
    planned.into_iter().collect()
}

pub fn list_report_watched_files(layer: &IntentLayer) -> Vec<String> {
    let mut watched = BTreeSet::new();
    for invariant in build_invariants(layer)
        .into_iter()
        .filter(|invariant| invariant.settled.is_none())
    {
        for target in collect_target_places(invariant.item) {
            watched.insert(target.file);
        }
        for path in invariant.paths {
            watched.insert(path);
        }
    }
    watched.into_iter().collect()
}
