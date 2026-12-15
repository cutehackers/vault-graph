use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, FileFacts};
use crate::intent_check::{
    IntentFinding, IntentVerdict, describe_intent_file, describe_language, is_outside_project,
    list_live_items, sort_findings,
};
use crate::query::normalize_place;
use crate::test_report::{TestOutcome, TestReport};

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

struct CheckPaths {
    paths: Vec<String>,
    outside: Vec<String>,
    manual: Vec<String>,
    without_check: Vec<String>,
}

fn collect_check_paths(acceptance: &[&IntentEntry]) -> CheckPaths {
    let mut found = CheckPaths {
        paths: Vec::new(),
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
            if is_manual || check.chars().any(char::is_whitespace) {
                continue;
            }
            let Some(path) = normalize_place(check) else {
                continue;
            };
            has_path = true;
            if is_outside_project(check) {
                found.outside.push(path);
            } else if !found.paths.contains(&path) {
                found.paths.push(path);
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
    Named,
    Invariant(u64),
    Acceptance(u64),
}

struct Line {
    path: String,
    line: usize,
    text: String,
    names: Vec<String>,
    ways: Vec<Way>,
}

struct Covering {
    block: String,
    number: Option<u64>,
    paths: Vec<String>,
    evidence: String,
    by_prefix: bool,
}

fn build_covering(item: &IntentEntry) -> Covering {
    Covering {
        block: item.block.clone(),
        number: read_block_number(&item.block),
        paths: collect_check_paths(&[item]).paths,
        evidence: read_evidence(item),
        by_prefix: true,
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
            Way::Named => false,
            Way::Invariant(number) => {
                self.number == number && self.paths.iter().any(|own| own == path)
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
                && own.ways.contains(&Way::Named)
                && own.names.iter().any(|named| named == name)
        })
    }

    fn describe_absence(&self) -> String {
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
            "no test in {} starts with {}, is named in the evidence of {}, or starts with {}",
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
}

struct TestLine {
    line: usize,
    text: String,
    name: String,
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

fn scan_tests(source: &str, facts: &FileFacts) -> ScannedFile {
    let mut scanned = ScannedFile {
        hits: Vec::new(),
        loose: Vec::new(),
        tests: Vec::new(),
    };
    for test in &facts.tests {
        let text = read_line_text(source, test.line);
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

fn read_check_file<R, F>(reader: &R, read_file: &F, path: &str) -> CheckText
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let source = match read_file(Path::new(path)) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return CheckText::Unread(format!("{path} does not exist"));
        }
        Err(error) => return CheckText::Unread(format!("cannot read {path}: {error}")),
    };
    if let Some(reason) = describe_language(path, reader.find_language(Path::new(path))) {
        return CheckText::Unparsed(reason);
    }
    match reader.read_facts(Path::new(path), &source) {
        Ok(facts) => CheckText::Read(source, facts),
        Err(error) => CheckText::Unparsed(error.to_string()),
    }
}

fn read_check_texts<R, F>(
    invariants: &[Invariant<'_>],
    reader: &R,
    read_file: F,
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
            texts
                .entry(path.clone())
                .or_insert_with(|| read_check_file(reader, &read_file, path));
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
        Way::Invariant(_) | Way::Named => owners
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

fn add_line(lines: &mut Vec<Line>, path: &str, line: usize, text: &str, name: &str, way: Way) {
    match lines
        .iter_mut()
        .find(|own| own.path == path && own.line == line)
    {
        Some(own) => {
            if !own.names.iter().any(|named| named == name) {
                own.names.push(name.to_owned());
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
            ways: vec![way],
        }),
    }
}

fn attach_named_lines(invariants: &mut [Invariant<'_>], scanned: &BTreeMap<&str, ScannedFile>) {
    for invariant in invariants
        .iter_mut()
        .filter(|invariant| invariant.settled.is_none())
    {
        for covering in &mut invariant.covering {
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
                        Way::Named,
                    );
                }
            }
            covering.by_prefix = named == 0;
        }
    }
}

fn attach_lines(invariants: &mut [Invariant<'_>], texts: &BTreeMap<String, CheckText>) {
    let scanned: BTreeMap<&str, ScannedFile> = texts
        .iter()
        .filter_map(|(path, text)| match text {
            CheckText::Read(source, facts) => Some((path.as_str(), scan_tests(source, facts))),
            CheckText::Unread(_) | CheckText::Unparsed(_) => None,
        })
        .collect();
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
            .filter(|(index, way)| *index == case_index && *way != Way::Named)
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

fn judge(
    invariant: &Invariant<'_>,
    report: Option<&TestReport>,
) -> (IntentVerdict, String, String) {
    if let Some(settled) = &invariant.settled {
        return settled.clone();
    }
    let mut extra: Vec<String> = invariant.notes.clone();
    let (verdict, file, mut evidence) = if !invariant.overlaps.is_empty() {
        (
            IntentVerdict::Unchecked,
            invariant.read_first_path(),
            invariant.overlaps.join("; "),
        )
    } else if let Some(first) = invariant.lines.first() {
        let (verdict, evidence) = match report {
            Some(report) => judge_with_report(invariant, report),
            None => (
                IntentVerdict::Convergence,
                format!(
                    "{} (이름만 확인; --test-report 없음)",
                    describe_first_line(invariant)
                ),
            ),
        };
        (verdict, first.path.clone(), evidence)
    } else if let Some((path, _)) = invariant.unparsed.first() {
        let reasons: Vec<&str> = invariant
            .unparsed
            .iter()
            .map(|(_, reason)| reason.as_str())
            .collect();
        (IntentVerdict::Unchecked, path.clone(), reasons.join("; "))
    } else {
        extra.extend(invariant.candidates.iter().cloned());
        (
            IntentVerdict::Absence,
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
    (verdict, file, evidence)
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
    let mut invariants = build_invariants(layer);
    let texts = read_check_texts(&invariants, reader, read_file);
    attach_lines(&mut invariants, &texts);
    if let Some(report) = report {
        mark_report_overlaps(&mut invariants, report);
    }
    let mut findings: Vec<IntentFinding> = invariants
        .iter()
        .map(|invariant| {
            let (verdict, file, evidence) = judge(invariant, report);
            IntentFinding {
                verdict,
                spec: invariant.item.spec.clone(),
                block: invariant.item.block.clone(),
                place: invariant.read_place(),
                file,
                evidence,
                line: read_first_line(invariant),
                commit: commit.to_owned(),
            }
        })
        .collect();
    sort_findings(&mut findings);
    findings
}
