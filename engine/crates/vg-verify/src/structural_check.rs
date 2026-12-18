use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::str::FromStr;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node, Pattern};
use ast_grep_language::SupportLang;
use vg_store::{ConceptMap, IntentEntry, IntentLayer, ProofFloor, is_pattern_match};

use crate::code_facts::{CodeReader, LanguageSupport};
use crate::code_graph::{CodeGraph, EdgeOrigin};
use crate::import_resolve::ImportResolver;
use crate::intent_check::{
    FileText, IntentFinding, IntentVerdict, ProjectReading, ProofStrength, TargetHashScope,
    apply_proof_floor, describe_intent_file, is_outside_project, list_live_items, sort_findings,
    split_place,
};
use crate::invariant_check::describe_invariant_place;
use crate::query::normalize_place;
use crate::scip::ScipIndex;

const AST_FORBID_PREFIX: &str = "ast_forbid:";
const AST_REQUIRE_PREFIX: &str = "ast_require:";
const FORBID_LINK_PREFIX: &str = "forbid_link:";
const REQUIRE_LINK_PREFIX: &str = "require_link:";
const MAX_LINK_HOPS: usize = 16;
const MAX_LINK_VISITS: usize = 512;

enum ParsedRule<'a> {
    AstForbid(&'a str),
    AstRequire(&'a str),
    ForbidLink(&'a str, &'a str),
    RequireLink(&'a str, &'a str),
}

fn parse_link_endpoints(raw: &str) -> Option<(&str, &str)> {
    let (from, to) = raw.split_once("->")?;
    let from = from.trim();
    let to = to.trim();
    if from.is_empty() || to.is_empty() {
        return None;
    }
    Some((from, to))
}

fn parse_verify_rule(rule: &str) -> Option<ParsedRule<'_>> {
    let trimmed = rule.trim();
    if let Some(rest) = trimmed.strip_prefix(AST_FORBID_PREFIX) {
        let pattern = rest.trim();
        return (!pattern.is_empty()).then_some(ParsedRule::AstForbid(pattern));
    }
    if let Some(rest) = trimmed.strip_prefix(AST_REQUIRE_PREFIX) {
        let pattern = rest.trim();
        return (!pattern.is_empty()).then_some(ParsedRule::AstRequire(pattern));
    }
    if let Some(rest) = trimmed.strip_prefix(FORBID_LINK_PREFIX) {
        return parse_link_endpoints(rest).map(|(from, to)| ParsedRule::ForbidLink(from, to));
    }
    if let Some(rest) = trimmed.strip_prefix(REQUIRE_LINK_PREFIX) {
        return parse_link_endpoints(rest).map(|(from, to)| ParsedRule::RequireLink(from, to));
    }
    None
}

fn resolve_scope_files(places: &[String], project_files: Option<&[String]>) -> Vec<String> {
    if places.is_empty() {
        return project_files.map_or_else(Vec::new, |files| files.to_vec());
    }
    let mut scoped = Vec::new();
    for place in places {
        let (raw_path, _) = split_place(place);
        if is_outside_project(raw_path) {
            continue;
        }
        let Some(norm) = normalize_place(raw_path) else {
            continue;
        };
        let prefix = norm.trim_end_matches('/');
        if let Some(files) = project_files {
            for file in files {
                if (file == prefix || file.starts_with(&format!("{prefix}/")))
                    && !scoped.contains(file)
                {
                    scoped.push(file.clone());
                }
            }
        } else if !raw_path.trim().ends_with('/') && !scoped.contains(&norm) {
            scoped.push(norm);
        }
    }
    scoped
}

fn find_source_line(source: &str, line: usize) -> String {
    source.lines().nth(line).map_or("", str::trim).to_owned()
}

#[derive(Clone, Copy)]
enum ConfigurationGroup {
    Other,
    Not,
    Any,
}

fn is_test_configuration_attribute(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let body = compact
        .strip_prefix("#![")
        .or_else(|| compact.strip_prefix("#["))
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or("");
    let Some(inner) = body
        .strip_prefix("cfg(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let bytes = inner.as_bytes();
    let mut at = 0usize;
    let mut stack: Vec<ConfigurationGroup> = Vec::new();
    let mut negated = 0usize;
    let mut in_any = 0usize;
    while at < bytes.len() {
        let ch = bytes[at];
        if ch == b'"' {
            at += 1;
            while at < bytes.len() {
                if bytes[at] == b'\\' {
                    at += 2;
                    continue;
                }
                if bytes[at] == b'"' {
                    at += 1;
                    break;
                }
                at += 1;
            }
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == b'_' {
            let start = at;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let word = &inner[start..at];
            let next = bytes.get(at).copied();
            if word == "not" && next == Some(b'(') {
                stack.push(ConfigurationGroup::Not);
                negated += 1;
                at += 1;
                continue;
            }
            if word == "any" && next == Some(b'(') {
                stack.push(ConfigurationGroup::Any);
                in_any += 1;
                at += 1;
                continue;
            }
            if word == "test"
                && negated == 0
                && in_any == 0
                && next != Some(b'(')
                && start.checked_sub(1).and_then(|idx| bytes.get(idx).copied()) != Some(b'=')
            {
                return true;
            }
            continue;
        }
        if ch == b'(' {
            stack.push(ConfigurationGroup::Other);
        } else if ch == b')'
            && let Some(group) = stack.pop()
        {
            match group {
                ConfigurationGroup::Not => negated = negated.saturating_sub(1),
                ConfigurationGroup::Any => in_any = in_any.saturating_sub(1),
                ConfigurationGroup::Other => {}
            }
        }
        at += 1;
    }
    false
}

fn has_test_configuration_marker(node: &Node<'_, StrDoc<SupportLang>>) -> bool {
    let mut previous = node.prev();
    while let Some(sibling) = previous {
        let kind = sibling.kind();
        if kind == "attribute_item" {
            if is_test_configuration_attribute(&sibling.text()) {
                return true;
            }
        } else if !kind.contains("comment") {
            break;
        }
        previous = sibling.prev();
    }
    if node.kind() == "source_file" {
        for child in node.children() {
            if child.kind() == "inner_attribute_item"
                && is_test_configuration_attribute(&child.text())
            {
                return true;
            }
        }
    }
    if node.kind() == "mod_item"
        && let Some(body) = node
            .children()
            .find(|child| child.kind() == "declaration_list")
    {
        for child in body.children() {
            if child.kind() == "inner_attribute_item"
                && is_test_configuration_attribute(&child.text())
            {
                return true;
            }
        }
    }
    false
}

fn is_inside_rust_test_block(node: &Node<'_, StrDoc<SupportLang>>) -> bool {
    if has_test_configuration_marker(node) {
        return true;
    }
    node.ancestors()
        .any(|ancestor| has_test_configuration_marker(&ancestor))
}

fn check_ast_rule<R, F>(
    item: &IntentEntry,
    pattern: &str,
    is_forbid: bool,
    reading: &mut ProjectReading<'_, R, F>,
    project_files: Option<&[String]>,
    commit: &str,
) -> IntentFinding
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let place = describe_invariant_place(item);
    let intent_file = describe_intent_file(&item.spec);
    let scoped = resolve_scope_files(&item.places, project_files);
    if scoped.is_empty() {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: intent_file,
            evidence: format!("no scoped files for verify rule: {pattern}"),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    let mut checked_files = 0usize;
    let mut compiled_count = 0usize;
    let mut first_checked = String::new();
    let mut last_pattern_error = String::new();

    for path in &scoped {
        let LanguageSupport::Compiled(lang_name) = reading.reader.find_language(Path::new(path))
        else {
            continue;
        };
        if item.places.is_empty() && lang_name == "YAML" {
            continue;
        }
        let Ok(lang) = SupportLang::from_str(lang_name) else {
            continue;
        };
        let source = match reading.read_text(path) {
            FileText::Read(text) => text.clone(),
            FileText::Missing | FileText::Failed(_) => continue,
        };
        checked_files += 1;
        if first_checked.is_empty() {
            first_checked = path.clone();
        }
        let compiled = match Pattern::try_new(pattern, lang) {
            Ok(compiled) => {
                compiled_count += 1;
                compiled
            }
            Err(error) => {
                last_pattern_error = error.to_string();
                continue;
            }
        };
        let Ok(tree) = AstGrep::<StrDoc<SupportLang>>::try_new(&source, lang) else {
            continue;
        };
        if let Some(matched) = tree.root().find_all(&compiled).find(|matched| {
            !(is_forbid && lang == SupportLang::Rust && is_inside_rust_test_block(matched))
        }) {
            let line_text = find_source_line(&source, matched.start_pos().line());
            let (verdict, proof, evidence) = if is_forbid {
                (
                    IntentVerdict::InvariantViolation,
                    ProofStrength::None,
                    format!("forbidden AST pattern matched: {line_text}"),
                )
            } else {
                (
                    IntentVerdict::Convergence,
                    ProofStrength::Structural,
                    line_text.clone(),
                )
            };
            return IntentFinding {
                verdict,
                proof,
                spec: item.spec.clone(),
                block: item.block.clone(),
                place,
                file: path.clone(),
                evidence,
                line: line_text,
                commit: commit.to_owned(),
                target_hash: String::new(),
            };
        }
    }

    if checked_files == 0 {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: intent_file,
            evidence: format!("no readable code files for verify rule: {pattern}"),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    if compiled_count == 0 {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: first_checked,
            evidence: format!("invalid AST pattern {pattern:?}: {last_pattern_error}"),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    let (verdict, proof, evidence) = if is_forbid {
        (
            IntentVerdict::Convergence,
            ProofStrength::Structural,
            format!("ast_forbid verified ({checked_files} file(s)): {pattern}"),
        )
    } else {
        (
            IntentVerdict::InvariantViolation,
            ProofStrength::None,
            format!("required AST pattern not found: {pattern}"),
        )
    };
    IntentFinding {
        verdict,
        proof,
        spec: item.spec.clone(),
        block: item.block.clone(),
        place,
        file: first_checked,
        evidence,
        line: String::new(),
        commit: commit.to_owned(),
        target_hash: String::new(),
    }
}

fn resolve_endpoint_files(
    endpoint: &str,
    map: &ConceptMap,
    project_files: &[String],
) -> BTreeSet<String> {
    if let Some(concept) = map.lines.iter().find(|line| line.concept == endpoint) {
        let matched: BTreeSet<String> = project_files
            .iter()
            .filter(|path| {
                concept
                    .patterns
                    .iter()
                    .any(|pattern| is_pattern_match(pattern, path))
            })
            .cloned()
            .collect();
        if !matched.is_empty() {
            return matched;
        }
    }
    let normalized = endpoint
        .trim()
        .trim_end_matches('/')
        .trim_start_matches("./");
    if normalized.is_empty() {
        return BTreeSet::new();
    }
    project_files
        .iter()
        .filter(|path| {
            *path == normalized
                || path.starts_with(&format!("{normalized}/"))
                || path.contains(&format!("/{normalized}/"))
                || path.ends_with(&format!("/{normalized}"))
        })
        .cloned()
        .collect()
}

fn map_origin_to_proof(origin: EdgeOrigin) -> ProofStrength {
    match origin {
        EdgeOrigin::StringPath => ProofStrength::Heuristic,
        EdgeOrigin::AstImport | EdgeOrigin::AstReexport => ProofStrength::Structural,
        EdgeOrigin::ScipReference => ProofStrength::Semantic,
    }
}

#[allow(clippy::too_many_arguments)]
fn check_link_rule<R, F>(
    item: &IntentEntry,
    from_name: &str,
    to_name: &str,
    is_forbid: bool,
    map: &ConceptMap,
    reading: &mut ProjectReading<'_, R, F>,
    resolver: Option<&ImportResolver>,
    graph: &mut CodeGraph,
    project_files: Option<&[String]>,
    scip: Option<&ScipIndex>,
    commit: &str,
) -> IntentFinding
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let place = describe_invariant_place(item);
    let intent_file = describe_intent_file(&item.spec);
    let (Some(files), Some(resolver)) = (project_files, resolver) else {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: intent_file,
            evidence: format!(
                "project file list unavailable for link verify: {from_name} -> {to_name}"
            ),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    };
    let from_files = resolve_endpoint_files(from_name, map, files);
    let to_files = resolve_endpoint_files(to_name, map, files);
    if from_files.is_empty() || to_files.is_empty() {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: intent_file,
            evidence: format!("endpoint matches no project file: {from_name} -> {to_name}"),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    let mut checked = 0usize;
    let mut first_from = String::new();
    let mut readable_from_files = Vec::new();
    for from_file in &from_files {
        if graph
            .read_outgoing(from_file, reading, resolver, scip)
            .is_some()
        {
            checked += 1;
            if first_from.is_empty() {
                first_from = from_file.clone();
            }
            readable_from_files.push(from_file.clone());
        }
    }

    let mut best_forbid: Option<(usize, String, crate::code_graph::GraphPath)> = None;
    let mut best_require: Option<(usize, String, crate::code_graph::GraphPath)> = None;

    if is_forbid {
        for from_file in &readable_from_files {
            let Some(path) = graph.find_shortest_path(
                from_file,
                &from_files,
                &to_files,
                reading,
                resolver,
                scip,
                EdgeOrigin::StringPath,
                MAX_LINK_HOPS,
                MAX_LINK_VISITS,
            ) else {
                continue;
            };
            let hop_count = path.hops.len();
            let is_better = best_forbid
                .as_ref()
                .is_none_or(|(best_hops, _, best_path)| {
                    (
                        std::cmp::Reverse(hop_count),
                        path.weakest_origin,
                        path.strongest_origin,
                    ) > (
                        std::cmp::Reverse(*best_hops),
                        best_path.weakest_origin,
                        best_path.strongest_origin,
                    )
                });
            if is_better {
                best_forbid = Some((hop_count, from_file.clone(), path));
            }
        }
    } else {
        for min_origin in [
            EdgeOrigin::ScipReference,
            EdgeOrigin::AstImport,
            EdgeOrigin::StringPath,
        ] {
            for from_file in &readable_from_files {
                let Some(path) = graph.find_shortest_path(
                    from_file,
                    &from_files,
                    &to_files,
                    reading,
                    resolver,
                    scip,
                    min_origin,
                    MAX_LINK_HOPS,
                    MAX_LINK_VISITS,
                ) else {
                    continue;
                };
                let hop_count = path.hops.len();
                let is_better = best_require
                    .as_ref()
                    .is_none_or(|(best_hops, _, best_path)| {
                        (
                            path.weakest_origin,
                            std::cmp::Reverse(hop_count),
                            path.strongest_origin,
                        ) > (
                            best_path.weakest_origin,
                            std::cmp::Reverse(*best_hops),
                            best_path.strongest_origin,
                        )
                    });
                if is_better {
                    best_require = Some((hop_count, from_file.clone(), path));
                }
            }
            if best_require.is_some() {
                break;
            }
        }
    }

    if let Some((_, from_file, path)) = best_forbid {
        let origin_label = path.weakest_origin.read_name();
        let evidence = if path.hops.is_empty() {
            format!(
                "forbidden link {from_name} -> {to_name}: {} ({}) [{origin_label}]",
                path.first_evidence, path.to
            )
        } else {
            format!(
                "forbidden link {from_name} -> {to_name}: {} via {} ({}) [{origin_label}]",
                path.first_evidence,
                path.hops.join(" -> "),
                path.to
            )
        };
        return IntentFinding {
            verdict: IntentVerdict::InvariantViolation,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: from_file,
            evidence,
            line: path.first_evidence,
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    if let Some((_, from_file, path)) = best_require {
        let evidence = if path.hops.is_empty() {
            path.first_evidence.clone()
        } else {
            format!("{} via {}", path.first_evidence, path.hops.join(" -> "))
        };
        return IntentFinding {
            verdict: IntentVerdict::Convergence,
            proof: map_origin_to_proof(path.weakest_origin),
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: from_file,
            evidence,
            line: path.first_evidence,
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    if checked == 0 {
        return IntentFinding {
            verdict: IntentVerdict::Unchecked,
            proof: ProofStrength::None,
            spec: item.spec.clone(),
            block: item.block.clone(),
            place,
            file: intent_file,
            evidence: format!("no readable files in {from_name}"),
            line: String::new(),
            commit: commit.to_owned(),
            target_hash: String::new(),
        };
    }

    let (verdict, proof, evidence) = if is_forbid {
        let all_scip_covered = scip.is_some_and(|index| {
            graph.is_reachable_scip_covered(
                &from_files,
                &to_files,
                reading,
                resolver,
                index,
                MAX_LINK_HOPS,
                MAX_LINK_VISITS,
            )
        });
        let proof = if all_scip_covered {
            ProofStrength::Semantic
        } else {
            ProofStrength::Structural
        };
        (
            IntentVerdict::Convergence,
            proof,
            format!("forbid_link verified ({checked} file(s)): {from_name} -> {to_name}"),
        )
    } else {
        (
            IntentVerdict::InvariantViolation,
            ProofStrength::None,
            format!("required link not found: {from_name} -> {to_name}"),
        )
    };
    IntentFinding {
        verdict,
        proof,
        spec: item.spec.clone(),
        block: item.block.clone(),
        place,
        file: first_from,
        evidence,
        line: String::new(),
        commit: commit.to_owned(),
        target_hash: String::new(),
    }
}

pub fn check_structural_invariants<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reader: &R,
    read_file: &F,
    scip: Option<&ScipIndex>,
    commit: &str,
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
    let mut reading = ProjectReading::new(reader, |path: &Path| read_file(path));
    let mut graph = CodeGraph::default();
    let scope = TargetHashScope {
        project_files,
        resolver: resolver.as_ref(),
        scip,
        ..TargetHashScope::default()
    };
    check_structural_invariants_in_session(
        layer,
        map,
        project_files,
        &mut reading,
        resolver.as_ref(),
        &mut graph,
        scope,
        ProofFloor::Heuristic,
        commit,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_structural_invariants_in_session<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: Option<&[String]>,
    reading: &mut ProjectReading<'_, R, F>,
    resolver: Option<&ImportResolver>,
    graph: &mut CodeGraph,
    scope: TargetHashScope<'_>,
    min_proof: ProofFloor,
    commit: &str,
) -> Vec<IntentFinding>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let items: Vec<&IntentEntry> = list_live_items(layer)
        .into_iter()
        .filter(|item| item.kind == "I" && !item.verifies.is_empty())
        .collect();
    if items.is_empty() {
        return Vec::new();
    }
    let ast_floor = min_proof.min(ProofFloor::Structural);
    let link_floor = if min_proof == ProofFloor::Runtime {
        ProofFloor::Structural
    } else {
        min_proof
    };
    let mut findings = Vec::new();
    for item in items {
        for rule in &item.verifies {
            let parsed = parse_verify_rule(rule);
            let rule_floor = match parsed {
                Some(ParsedRule::AstForbid(_) | ParsedRule::AstRequire(_)) => ast_floor,
                Some(ParsedRule::ForbidLink(_, _) | ParsedRule::RequireLink(_, _)) | None => {
                    link_floor
                }
            };
            let mut finding = match parsed {
                Some(ParsedRule::AstForbid(pattern)) => {
                    check_ast_rule(item, pattern, true, reading, project_files, commit)
                }
                Some(ParsedRule::AstRequire(pattern)) => {
                    check_ast_rule(item, pattern, false, reading, project_files, commit)
                }
                Some(ParsedRule::ForbidLink(from, to)) => check_link_rule(
                    item,
                    from,
                    to,
                    true,
                    map,
                    reading,
                    resolver,
                    graph,
                    project_files,
                    scope.scip,
                    commit,
                ),
                Some(ParsedRule::RequireLink(from, to)) => check_link_rule(
                    item,
                    from,
                    to,
                    false,
                    map,
                    reading,
                    resolver,
                    graph,
                    project_files,
                    scope.scip,
                    commit,
                ),
                None => IntentFinding {
                    verdict: IntentVerdict::Unchecked,
                    proof: ProofStrength::None,
                    spec: item.spec.clone(),
                    block: item.block.clone(),
                    place: describe_invariant_place(item),
                    file: describe_intent_file(&item.spec),
                    evidence: format!("unknown verify rule: {rule}"),
                    line: String::new(),
                    commit: commit.to_owned(),
                    target_hash: String::new(),
                },
            };
            if finding.verdict == IntentVerdict::Convergence {
                finding.target_hash = reading.compute_target_hash_with_scope(&item.places, scope);
            }
            apply_proof_floor(std::slice::from_mut(&mut finding), rule_floor);
            findings.push(finding);
        }
    }
    sort_findings(&mut findings);
    findings
}
