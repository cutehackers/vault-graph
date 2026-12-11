use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, FileFacts};
use crate::intent_check::{
    IntentFinding, IntentVerdict, describe_intent_file, describe_language, is_outside_project,
    sort_findings,
};
use crate::intent_places::normalize_place;
use crate::test_report::{TestOutcome, TestReport};

const MANUAL: &str = "수동:";
const MAX_CANDIDATES: usize = 3;
const NO_NAME_FOLLOWS: &str = "ID 뒤에 이름이 이어지지 않음";
const LETTER_STUCK: &str = "ID 뒤에 글자가 바로 붙음";
const LOWER_I_TITLE: &str = "제목에서 소문자 i";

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

fn read_token(line: &str, start: usize) -> Option<Token> {
    let mut chars = line[start..].chars();
    let lower = match chars.next()? {
        'i' => true,
        'I' => false,
        _ => return None,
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

fn list_tokens(line: &str) -> impl Iterator<Item = Token> + '_ {
    line.char_indices()
        .filter(|(_, c)| matches!(c, 'i' | 'I'))
        .filter_map(|(at, _)| read_token(line, at))
}

pub(crate) fn fold_name(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn strip_report_suffix(name: &str) -> &str {
    let name = name.trim_end();
    for (open, close) in [('[', ']'), ('(', ')')] {
        if name.ends_with(close)
            && let Some(at) = name.rfind(open)
        {
            return &name[..at];
        }
    }
    if let Some(at) = name.rfind('#') {
        let tail = &name[at + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return &name[..at];
        }
    }
    name
}

fn is_same_test(case_name: &str, code_name: &str) -> bool {
    let code = fold_name(code_name);
    !code.is_empty() && fold_name(strip_report_suffix(case_name)).ends_with(&code)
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

struct Line {
    path: String,
    line: usize,
    text: String,
    names: Vec<String>,
}

struct Invariant<'a> {
    item: &'a IntentEntry,
    number: u64,
    slug: String,
    paths: Vec<String>,
    notes: Vec<String>,
    lines: Vec<Line>,
    overlaps: Vec<String>,
    unparsed: Vec<(String, String)>,
    candidates: Vec<String>,
    settled: Option<(IntentVerdict, String, String)>,
}

impl Invariant<'_> {
    fn read_place(&self) -> String {
        if self.item.title.is_empty() {
            self.item.block.clone()
        } else {
            format!("{} {}", self.item.block, self.item.title)
        }
    }

    fn read_first_path(&self) -> String {
        self.paths.first().cloned().unwrap_or_default()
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
    number: u64,
    name: String,
    prefix: String,
}

struct LooseHit {
    text: String,
    number: u64,
    reason: &'static str,
}

struct ScannedFile {
    hits: Vec<Hit>,
    loose: Vec<LooseHit>,
}

fn read_line_text(source: &str, line: usize) -> String {
    source.lines().nth(line).map_or("", str::trim).to_owned()
}

fn scan_tests(source: &str, facts: &FileFacts) -> ScannedFile {
    let mut scanned = ScannedFile {
        hits: Vec::new(),
        loose: Vec::new(),
    };
    for test in &facts.tests {
        let text = read_line_text(source, test.line);
        let name = strip_test_prefix(&test.name);
        let mut strict_numbers = BTreeSet::new();
        let mut loose = Vec::new();
        let mut previous: Option<(usize, String)> = None;
        for token in list_tokens(name) {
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
                strict_numbers.insert(token.number);
                scanned.hits.push(Hit {
                    line: test.line,
                    text: text.clone(),
                    number: token.number,
                    name: test.name.clone(),
                    prefix,
                });
            } else if is_loose(&token) {
                loose.push((token.number, describe_loose(&token)));
            }
        }
        for (number, reason) in loose {
            if !strict_numbers.contains(&number) {
                scanned.loose.push(LooseHit {
                    text: text.clone(),
                    number,
                    reason,
                });
            }
        }
    }
    scanned
}

fn build_invariants(layer: &IntentLayer) -> Vec<Invariant<'_>> {
    let replaced: BTreeSet<&str> = layer
        .items
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    let live: Vec<&IntentEntry> = layer
        .items
        .iter()
        .filter(|item| !replaced.contains(item.iri.as_str()))
        .collect();
    live.iter()
        .filter(|item| item.kind == "I")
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
                && invariant.number == hit.number
                && invariant.paths.iter().any(|own| own == path)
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

fn describe_overlap(invariants: &[Invariant<'_>], owners: &[usize], at: &str) -> String {
    let named: Vec<String> = owners
        .iter()
        .map(|index| {
            let invariant = &invariants[*index];
            format!("{} of {}", invariant.item.block, invariant.item.spec)
        })
        .collect();
    let example = owners
        .first()
        .map(|index| {
            let invariant = &invariants[*index];
            format!(
                "{}_{}_…",
                invariant.slug,
                invariant.item.block.to_lowercase()
            )
        })
        .unwrap_or_default();
    format!(
        "겹침: {at} matches {}; put the spec slug before the ID, like {example}",
        named.join(" and ")
    )
}

fn attach_lines(invariants: &mut [Invariant<'_>], texts: &BTreeMap<String, CheckText>) {
    let scanned: BTreeMap<&str, ScannedFile> = texts
        .iter()
        .filter_map(|(path, text)| match text {
            CheckText::Read(source, facts) => Some((path.as_str(), scan_tests(source, facts))),
            CheckText::Unread(_) | CheckText::Unparsed(_) => None,
        })
        .collect();
    for (path, file) in &scanned {
        let mut by_line: BTreeMap<usize, Vec<(usize, &Hit)>> = BTreeMap::new();
        for hit in &file.hits {
            let owners = find_owners(invariants, path, hit);
            if count_specs(invariants, &owners) > 1 {
                let note = describe_overlap(invariants, &owners, &format!("{path}  {}", hit.text));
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
                let invariant = &mut invariants[index];
                match invariant
                    .lines
                    .iter_mut()
                    .find(|line| line.path == *path && line.line == hit.line)
                {
                    Some(line) => {
                        if !line.names.contains(&hit.name) {
                            line.names.push(hit.name.clone());
                        }
                    }
                    None => invariant.lines.push(Line {
                        path: (*path).to_owned(),
                        line: hit.line,
                        text: hit.text.clone(),
                        names: vec![hit.name.clone()],
                    }),
                }
            }
        }
    }
    for invariant in invariants.iter_mut() {
        let order = &invariant.paths;
        invariant.lines.sort_by_key(|line| {
            order
                .iter()
                .position(|path| *path == line.path)
                .unwrap_or(usize::MAX)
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

fn mark_report_overlaps(invariants: &mut [Invariant<'_>], report: &TestReport) {
    let matched: Vec<Vec<usize>> = invariants
        .iter()
        .map(|invariant| {
            if invariant.settled.is_some() || !invariant.overlaps.is_empty() {
                Vec::new()
            } else {
                list_matched_cases(invariant, report)
            }
        })
        .collect();
    for (case_index, case) in report.cases.iter().enumerate() {
        let owners: Vec<usize> = matched
            .iter()
            .enumerate()
            .filter(|(_, cases)| cases.contains(&case_index))
            .map(|(index, _)| index)
            .collect();
        let numbers: BTreeSet<u64> = owners
            .iter()
            .map(|index| invariants[*index].number)
            .collect();
        for number in numbers {
            let same: Vec<usize> = owners
                .iter()
                .copied()
                .filter(|index| invariants[*index].number == number)
                .collect();
            if count_specs(invariants, &same) > 1 {
                let note = describe_overlap(invariants, &same, &format!("report {}", case.name));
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
    let block = &invariant.item.block;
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
            None => (IntentVerdict::Convergence, describe_first_line(invariant)),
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
            format!(
                "no test name in {} starts with {block}",
                invariant.paths.join(", ")
            ),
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
