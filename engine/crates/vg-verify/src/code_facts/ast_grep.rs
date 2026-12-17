use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::str::FromStr;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use ast_grep_outline::DEFAULT_OUTLINE_RULES;
use ast_grep_outline::combined_extractor::CombinedExtractors;
use ast_grep_outline::extractor::{SerializableOutlineRule, parse_outline_rules};
use ast_grep_outline::model::{OutlineEntry, OutlineItem};
use ast_grep_outline::options::{
    OutlineEntryDetail, OutlineExtractorOptions, OutlineFlagFilter, OutlineMemberOptions,
};

use super::kinds;
use super::targets;
use super::{
    CodeReadError, CodeReader, Definition, DefinitionScope, FileFacts, ImportSyntax,
    LANGUAGE_TABLES, LanguageSupport, LanguageTable, Link, LinkKind, NameAt, OutlineRulesError,
    ReExport, TestFact, TestNameRule,
};

type SyntaxNode<'tree> = Node<'tree, StrDoc<SupportLang>>;

const IMPL_KIND: &str = "impl_item";
const RULE_SEPARATOR: &str = "---";
const BODY_KIND: &str = "block";
const INLINE_MODULE_KIND: &str = "mod_item";

struct ParserLanguage {
    table: &'static LanguageTable,
    language: SupportLang,
    outline: CombinedExtractors<SupportLang>,
}

const PARSED_LIMIT: usize = 4096;
const PACKAGE_INIT_FILE: &str = "__init__.py";

type ParsedKey = (&'static str, bool, usize, u64);

pub struct AstGrepReader {
    languages: Vec<ParserLanguage>,
    parsed: RefCell<HashMap<ParsedKey, FileFacts>>,
}

pub(crate) fn hash_canonical_text(text: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn hash_source(source: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

struct PendingRules {
    table: &'static LanguageTable,
    language: SupportLang,
    rules: Vec<SerializableOutlineRule<SupportLang>>,
}

fn split_rule_documents(rules: &str) -> Vec<String> {
    let mut documents = vec![String::new()];
    for line in rules.lines() {
        if line.trim_end() == RULE_SEPARATOR {
            documents.push(String::new());
            continue;
        }
        if let Some(document) = documents.last_mut() {
            document.push_str(line);
            document.push('\n');
        }
    }
    documents.retain(|document| !document.trim().is_empty());
    documents
}

fn build_outline_options() -> OutlineExtractorOptions {
    OutlineExtractorOptions {
        imports: OutlineFlagFilter::No,
        detail: OutlineEntryDetail::Name,
        members: Some(OutlineMemberOptions {
            public: OutlineFlagFilter::Any,
            detail: OutlineEntryDetail::Name,
        }),
        ..OutlineExtractorOptions::default()
    }
}

fn find_rule_language(document: &str) -> Result<Option<SupportLang>, OutlineRulesError> {
    let named = parse_outline_rules::<String>(document)
        .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
    Ok(named
        .first()
        .and_then(|rule| SupportLang::from_str(&rule.common().language).ok()))
}

impl AstGrepReader {
    pub fn load() -> Result<Self, OutlineRulesError> {
        let mut pending = Vec::new();
        for table in LANGUAGE_TABLES
            .iter()
            .copied()
            .filter(|table| table.is_compiled)
        {
            let language = SupportLang::from_str(table.name)
                .map_err(|_| OutlineRulesError::Parser(table.name))?;
            pending.push(PendingRules {
                table,
                language,
                rules: Vec::new(),
            });
        }
        for document in split_rule_documents(DEFAULT_OUTLINE_RULES) {
            let Some(language) = find_rule_language(&document)? else {
                continue;
            };
            let Some(entry) = pending.iter_mut().find(|entry| entry.language == language) else {
                continue;
            };
            let rules = parse_outline_rules::<SupportLang>(&document)
                .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
            entry.rules.extend(rules);
        }
        let mut languages = Vec::new();
        for entry in pending {
            if entry.table.has_outline_rules && entry.rules.is_empty() {
                return Err(OutlineRulesError::Missing(entry.table.name));
            }
            let outline = CombinedExtractors::try_from_rules(
                entry.rules,
                build_outline_options(),
                &Default::default(),
            )
            .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
            languages.push(ParserLanguage {
                table: entry.table,
                language: entry.language,
                outline,
            });
        }
        Ok(Self {
            languages,
            parsed: RefCell::new(HashMap::new()),
        })
    }

    fn find_parser_language(&self, path: &Path) -> Result<&ParserLanguage, CodeReadError> {
        let shown = path.display().to_string();
        match super::find_language_support(path) {
            LanguageSupport::Compiled(name) => self
                .languages
                .iter()
                .find(|language| language.table.name == name)
                .ok_or(CodeReadError::NotCompiled {
                    path: shown,
                    language: name,
                }),
            LanguageSupport::NotCompiled(name) => Err(CodeReadError::NotCompiled {
                path: shown,
                language: name,
            }),
            LanguageSupport::Unknown => Err(CodeReadError::UnknownLanguage { path: shown }),
        }
    }
}

impl CodeReader for AstGrepReader {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        super::find_language_support(path)
    }

    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError> {
        let parser_language = self.find_parser_language(path)?;
        let is_package_init = path
            .file_name()
            .is_some_and(|name| name == PACKAGE_INIT_FILE);
        let key = (
            parser_language.table.name,
            is_package_init,
            source.len(),
            hash_source(source),
        );
        if let Some(facts) = self.parsed.borrow().get(&key) {
            return Ok(facts.clone());
        }
        let root = AstGrep::<StrDoc<SupportLang>>::try_new(source, parser_language.language)
            .map_err(|message| CodeReadError::Parse {
                path: path.display().to_string(),
                language: parser_language.table.name,
                message,
            })?;
        let top = root.root();
        let mut facts = FileFacts {
            has_syntax_error: top.get_inner_node().has_error(),
            ..FileFacts::default()
        };
        let outline_items: Vec<OutlineItem<'_>> = parser_language
            .outline
            .extract(top.clone())
            .filter(|item| !item.is_import)
            .collect();
        let outline_ranges = collect_outline_ranges(&outline_items);
        let (name_lines, node_summaries) = collect_tree_facts(
            &top,
            parser_language.table,
            is_package_init,
            &outline_ranges,
            &mut facts,
        );
        for item in &outline_items {
            push_outline_definition(
                &item.entry,
                DefinitionScope::TopLevel,
                &name_lines,
                &node_summaries,
                &mut facts,
            );
            for member in &item.members {
                push_outline_definition(
                    &member.entry,
                    DefinitionScope::Member,
                    &name_lines,
                    &node_summaries,
                    &mut facts,
                );
            }
        }
        facts.sort();
        let mut parsed = self.parsed.borrow_mut();
        if parsed.len() >= PARSED_LIMIT {
            parsed.clear();
        }
        parsed.insert(key, facts.clone());
        drop(parsed);
        Ok(facts)
    }
}

fn normalize_definition_name(name: &str) -> String {
    let without_generics = name.split('<').next().unwrap_or_default();
    without_generics
        .rsplit("::")
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn push_outline_definition(
    entry: &OutlineEntry<'_>,
    scope: DefinitionScope,
    name_lines: &NameLines,
    node_summaries: &NodeSummaries,
    facts: &mut FileFacts,
) {
    let kind = if entry.ast_kind == IMPL_KIND {
        "impl".to_string()
    } else {
        format!("{:?}", entry.symbol_type).to_lowercase()
    };
    let line = name_lines
        .get(&(entry.range.byte_offset.start, entry.range.byte_offset.end))
        .copied()
        .unwrap_or(entry.range.start.line);
    let summary = node_summaries.get(&(entry.range.byte_offset.start, entry.range.byte_offset.end));
    facts.definitions.push(Definition {
        line,
        end_line: summary.map_or(entry.range.end.line, |item| item.end_line),
        name: normalize_definition_name(&entry.name),
        kind,
        scope,
        has_assertion: summary.is_some_and(|item| item.has_assertion),
        body_hash: summary.map_or(0, |item| item.body_hash),
        called_names: summary.map_or_else(Vec::new, |item| item.called_names.clone()),
    });
}

fn is_import_node(node: &SyntaxNode<'_>, kind: &str) -> bool {
    kinds::is_import_kind(kind, node.field(kinds::SOURCE_FIELD).is_some())
}

type NameLines = HashMap<(usize, usize), usize>;

#[derive(Clone)]
struct NodeSummary {
    end_line: usize,
    has_assertion: bool,
    body_hash: u64,
    called_names: Vec<String>,
}

type NodeSummaries = HashMap<(usize, usize), NodeSummary>;

type OutlineRanges = HashSet<(usize, usize)>;

fn collect_outline_ranges(items: &[OutlineItem<'_>]) -> OutlineRanges {
    let mut ranges = OutlineRanges::new();
    for item in items {
        ranges.insert((
            item.entry.range.byte_offset.start,
            item.entry.range.byte_offset.end,
        ));
        for member in &item.members {
            ranges.insert((
                member.entry.range.byte_offset.start,
                member.entry.range.byte_offset.end,
            ));
        }
    }
    ranges
}

fn read_text_without_comments(node: &SyntaxNode<'_>) -> String {
    let start = node.range().start;
    let text = node.text();
    let mut comments = Vec::new();
    let mut pending = vec![node.clone()];
    while let Some(current) = pending.pop() {
        if kinds::is_comment(&current.kind()) {
            comments.push(current.range());
            continue;
        }
        pending.extend(current.children());
    }
    if comments.is_empty() {
        return kinds::join_words(&text);
    }
    comments.sort_by_key(|range| range.start);
    let mut kept = String::new();
    let mut cursor = 0;
    for range in comments {
        let from = range.start.saturating_sub(start);
        let to = range.end.saturating_sub(start);
        if from < cursor {
            continue;
        }
        kept.push_str(text.get(cursor..from).unwrap_or_default());
        kept.push(' ');
        cursor = to;
    }
    kept.push_str(text.get(cursor..).unwrap_or_default());
    kinds::join_words(&kept)
}

fn collect_script_reexports(
    node: &SyntaxNode<'_>,
    line: usize,
    end_line: usize,
    reexports: &mut Vec<ReExport>,
) {
    let Some(source_node) = node.field(kinds::SOURCE_FIELD) else {
        return;
    };
    let target = trim_title(&source_node);
    if target.is_empty() {
        return;
    }
    if let Some(namespace) = node
        .children()
        .find(|child| child.kind() == "namespace_export")
        && let Some(name) = namespace
            .children()
            .find(|child| child.kind() == "identifier")
            .map(|child| child.text().to_string())
    {
        reexports.push(ReExport {
            line,
            end_line,
            exported_name: name,
            source_name: "*".to_owned(),
            target,
            is_wildcard: true,
        });
        return;
    }
    if let Some(clause) = node
        .children()
        .find(|child| child.kind() == "export_clause")
    {
        for specifier in clause
            .children()
            .filter(|child| child.kind() == "export_specifier")
        {
            let name = specifier
                .field("name")
                .or_else(|| {
                    specifier
                        .children()
                        .find(|child| !matches!(child.kind().as_ref(), "type" | "as"))
                })
                .map(|child| child.text().to_string());
            let Some(source_name) = name else {
                continue;
            };
            let alias = specifier
                .field("alias")
                .map(|child| child.text().to_string());
            let exported_name = alias.unwrap_or_else(|| source_name.clone());
            reexports.push(ReExport {
                line,
                end_line,
                exported_name,
                source_name,
                target: target.clone(),
                is_wildcard: false,
            });
        }
        return;
    }
    if node
        .children()
        .any(|child| child.kind() == "*" || child.text() == "*")
    {
        reexports.push(ReExport {
            line,
            end_line,
            exported_name: "*".to_owned(),
            source_name: "*".to_owned(),
            target,
            is_wildcard: true,
        });
    }
}

fn is_body_kind(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "statement_block"
            | "compound_statement"
            | "suite"
            | "function_body"
            | "function_expression_body"
    )
}

fn find_callback_body<'tree>(node: &SyntaxNode<'tree>) -> Option<(SyntaxNode<'tree>, bool)> {
    let arguments = node
        .field("arguments")
        .or_else(|| node.children().find(|child| child.kind() == "arguments"))?;
    let mut stack: Vec<SyntaxNode<'tree>> = arguments.children().collect();
    while let Some(child) = stack.pop() {
        let kind = child.kind();
        if matches!(
            kind.as_ref(),
            "arrow_function"
                | "function_expression"
                | "function"
                | "func_literal"
                | "closure_expression"
        ) {
            if let Some(body) = child
                .field("body")
                .or_else(|| child.children().find(|sub| is_body_kind(&sub.kind())))
            {
                let is_block = is_body_kind(&body.kind());
                return Some((body, is_block));
            }
            if let Some(sub) = child
                .children()
                .find(|sub| sub.kind() == "function_expression_body")
            {
                let inner = sub.children().find(|inner| is_body_kind(&inner.kind()));
                let block = inner.unwrap_or(sub);
                let is_block = is_body_kind(&block.kind());
                return Some((block, is_block));
            }
        }
        if kind == "argument" || kind == "argument_part" || kind == "arguments" {
            stack.extend(child.children());
        }
    }
    None
}

fn find_definition_body<'tree>(node: &SyntaxNode<'tree>) -> Option<(SyntaxNode<'tree>, bool)> {
    if node.kind() == "function_signature"
        && let Some(next) = node.next()
        && is_body_kind(&next.kind())
    {
        let inner = next.children().find(|child| is_body_kind(&child.kind()));
        let block = inner.unwrap_or(next);
        return Some((block, true));
    }
    if let Some(body) = node
        .field("body")
        .or_else(|| node.children().find(|child| is_body_kind(&child.kind())))
    {
        return Some((body, true));
    }
    None
}

fn count_statements(body: &SyntaxNode<'_>, is_block: bool) -> usize {
    if !is_block {
        return 1;
    }
    body.children()
        .filter(|child| {
            let kind = child.kind();
            child.is_named()
                && !kinds::is_comment(&kind)
                && !matches!(
                    kind.as_ref(),
                    "pass_statement" | "empty_statement" | "attribute_item"
                )
        })
        .count()
}

fn collect_called_names(node: &SyntaxNode<'_>) -> Vec<String> {
    let mut names = Vec::new();
    let mut stack = vec![node.clone()];
    while let Some(current) = stack.pop() {
        let kind = current.kind();
        if kinds::is_masked(&kind) {
            continue;
        }
        if current.is_leaf() && kinds::is_code_name(&kind) {
            let name = current.text().to_string();
            if !matches!(name.as_str(), "self" | "this" | "super") {
                names.push(name);
            }
        }
        stack.extend(current.children());
    }
    names.sort();
    names.dedup();
    names
}

fn is_trivial_literal_name(name: &str) -> bool {
    matches!(
        name,
        "true"
            | "false"
            | "True"
            | "False"
            | "None"
            | "null"
            | "undefined"
            | "isTrue"
            | "isFalse"
            | "isNull"
    )
}

fn is_non_trivial_assert_subtree(node: &SyntaxNode<'_>) -> bool {
    let mut stack = vec![node.clone()];
    while let Some(current) = stack.pop() {
        let kind = current.kind();
        if kinds::is_masked(&kind) {
            continue;
        }
        if current.is_leaf() && kinds::is_code_name(&kind) {
            let text = current.text();
            if !is_trivial_literal_name(&text) {
                return true;
            }
        }
        stack.extend(current.children());
    }
    false
}

fn read_callee_tail(callee: &SyntaxNode<'_>) -> String {
    callee
        .text()
        .rsplit(['.', ':'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn find_call_arguments<'tree>(node: &SyntaxNode<'tree>) -> Option<SyntaxNode<'tree>> {
    node.field("arguments")
        .or_else(|| node.children().find(|child| child.kind() == "arguments"))
}

fn is_rust_assert_macro(name: &str) -> bool {
    let tail = name.rsplit("::").next().unwrap_or(name).trim();
    matches!(
        tail,
        "assert"
            | "assert_eq"
            | "assert_ne"
            | "assert_matches"
            | "debug_assert"
            | "debug_assert_eq"
            | "debug_assert_ne"
    )
}

fn is_unconditional_rust_macro(name: &str) -> bool {
    let tail = name.rsplit("::").next().unwrap_or(name).trim();
    matches!(tail, "panic" | "unreachable")
}

fn is_assert_call_name(language: &str, callee_text: &str) -> (bool, bool) {
    let tail = callee_text
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(callee_text)
        .trim();
    match language {
        "TypeScript" | "TSX" | "JavaScript" => {
            if callee_text.ends_with(".fail") || tail == "fail" {
                (true, true)
            } else if matches!(tail, "expect" | "assert" | "should")
                || callee_text.starts_with("assert.")
            {
                (true, false)
            } else {
                (false, false)
            }
        }
        "Python" => {
            if callee_text == "pytest.fail" || callee_text == "pytest.raises" || tail == "fail" {
                (true, true)
            } else if tail.starts_with("assert") || tail == "raises" {
                (true, false)
            } else {
                (false, false)
            }
        }
        "Go" => {
            if matches!(
                tail,
                "Fail" | "FailNow" | "Fatal" | "Fatalf" | "Error" | "Errorf"
            ) {
                (true, true)
            } else if callee_text.starts_with("assert.") || callee_text.starts_with("require.") {
                (true, false)
            } else {
                (false, false)
            }
        }
        "Java" => {
            if tail == "fail" || tail == "verify" {
                (true, true)
            } else if tail.starts_with("assert") {
                (true, false)
            } else {
                (false, false)
            }
        }
        "Dart" => {
            if tail == "fail" {
                (true, true)
            } else if matches!(tail, "expect" | "expectLater") {
                (true, false)
            } else {
                (false, false)
            }
        }
        _ => (false, false),
    }
}

fn has_non_trivial_assertion(body: &SyntaxNode<'_>, language: &str) -> bool {
    let mut stack = vec![body.clone()];
    while let Some(current) = stack.pop() {
        let kind = current.kind();
        if kinds::is_masked(&kind) {
            continue;
        }
        if kind == "macro_invocation" {
            let macro_name = current
                .field("macro")
                .or_else(|| current.child(0))
                .map(|node| node.text().to_string())
                .unwrap_or_default();
            if is_unconditional_rust_macro(&macro_name) {
                return true;
            }
            if is_rust_assert_macro(&macro_name) {
                let args = current
                    .children()
                    .find(|child| child.kind() == "token_tree");
                if args.as_ref().is_some_and(is_non_trivial_assert_subtree) {
                    return true;
                }
            }
        } else if kind == "assert_statement" {
            let condition = current.children().find(|child| {
                let child_kind = child.kind();
                child.is_named()
                    && !kinds::is_comment(&child_kind)
                    && !kinds::is_string(&child_kind)
            });
            if condition
                .as_ref()
                .is_some_and(is_non_trivial_assert_subtree)
            {
                return true;
            }
        } else if matches!(
            kind.as_ref(),
            "call_expression" | "call" | "method_invocation"
        ) {
            let callee_text = current
                .field("function")
                .or_else(|| {
                    let object = current.field("object");
                    let name = current.field("name");
                    match (object, name) {
                        (Some(_), Some(method)) => Some(method),
                        (None, Some(method)) => Some(method),
                        _ => current.child(0),
                    }
                })
                .map(|node| node.text().to_string())
                .unwrap_or_default();
            let (is_assert, is_unconditional) = is_assert_call_name(language, &callee_text);
            if is_unconditional {
                return true;
            }
            if is_assert {
                if let Some(arguments) = find_call_arguments(&current) {
                    if is_non_trivial_assert_subtree(&arguments) {
                        return true;
                    }
                } else if read_callee_tail(&current) == "should" {
                    return true;
                }
            }
        }
        stack.extend(current.children());
    }
    false
}

fn summarize_body(
    body: &SyntaxNode<'_>,
    is_block: bool,
    language: &str,
) -> (usize, bool, Vec<String>) {
    (
        count_statements(body, is_block),
        has_non_trivial_assertion(body, language),
        collect_called_names(body),
    )
}

fn summarize_definition(node: &SyntaxNode<'_>, language: &str) -> NodeSummary {
    let mut combined = read_text_without_comments(node);
    let mut end_line = node.end_pos().line();
    let (has_assertion, called_names) = if let Some((body, _)) = find_definition_body(node) {
        if node.kind() == "function_signature"
            && let Some(next) = node.next()
        {
            end_line = next.end_pos().line();
            combined.push(' ');
            combined.push_str(&read_text_without_comments(&next));
        }
        (
            has_non_trivial_assertion(&body, language),
            collect_called_names(&body),
        )
    } else {
        (
            has_non_trivial_assertion(node, language),
            collect_called_names(node),
        )
    };
    NodeSummary {
        end_line,
        has_assertion,
        body_hash: hash_canonical_text(&combined),
        called_names,
    }
}

fn extract_vg_tags(comment: &str, tags: &mut Vec<String>) {
    for part in comment.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')) {
        let Some(raw) = part.strip_prefix("vg:") else {
            continue;
        };
        let cleaned = raw.trim_end_matches(['.', ',', ';', ':', ')']);
        if !cleaned.is_empty() && !tags.iter().any(|existing| existing == cleaned) {
            tags.push(cleaned.to_owned());
        }
    }
}

fn collect_preceding_comments(node: &SyntaxNode<'_>, marker_kinds: &[&str]) -> Vec<String> {
    let mut comments = Vec::new();
    let mut collect_from = |start: &SyntaxNode<'_>| {
        let mut previous = start.prev();
        while let Some(sibling) = previous {
            let kind = sibling.kind();
            if kinds::is_comment(&kind) {
                comments.push(sibling.text().to_string());
            } else if !marker_kinds.contains(&kind.as_ref()) {
                break;
            }
            previous = sibling.prev();
        }
    };
    collect_from(node);
    if let Some(parent) = node.parent()
        && matches!(
            parent.kind().as_ref(),
            "decorated_definition" | "expression_statement" | "expression"
        )
    {
        collect_from(&parent);
    }
    comments.reverse();
    comments
}

fn collect_test_tags(node: &SyntaxNode<'_>, marker_kinds: &[&str]) -> Vec<String> {
    let mut tags = Vec::new();
    for comment in collect_preceding_comments(node, marker_kinds) {
        extract_vg_tags(&comment, &mut tags);
    }
    tags
}

fn has_python_skip_decorator(node: &SyntaxNode<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.kind() != "decorated_definition" {
        return false;
    }
    parent.children().any(|child| {
        if child.kind() != "decorator" {
            return false;
        }
        let text = child.text();
        text.contains("skip") || text.contains("xfail")
    })
}

fn has_dart_skip_argument(node: &SyntaxNode<'_>) -> bool {
    let Some(arguments) = find_call_arguments(node) else {
        return false;
    };
    let mut stack = vec![arguments];
    while let Some(current) = stack.pop() {
        if current.kind() == "named_argument" {
            let text = current.text();
            if let Some(rest) = text.trim_start().strip_prefix("skip:") {
                return rest.trim() != "false";
            }
        }
        stack.extend(current.children());
    }
    false
}

fn is_test_skipped(
    node: &SyntaxNode<'_>,
    rule: TestNameRule,
    callee_text: &str,
    called_names: &[String],
    language: &str,
) -> bool {
    match rule {
        TestNameRule::MarkedFunction { marker_kinds, .. } => {
            let markers = list_markers(node, marker_kinds);
            markers.iter().any(|marker| {
                let text = marker.text();
                let name = read_marker_name(&text);
                matches!(name, "ignore" | "Disabled" | "Ignore")
            })
        }
        TestNameRule::PrefixedFunction { .. } => {
            if language == "Python" {
                has_python_skip_decorator(node)
                    || called_names
                        .iter()
                        .any(|name| matches!(name.as_str(), "skip" | "skipTest"))
            } else if language == "Go" {
                called_names
                    .iter()
                    .any(|name| matches!(name.as_str(), "Skip" | "SkipNow" | "Skipf"))
            } else {
                false
            }
        }
        TestNameRule::TitledCall { skip_modifiers, .. } => {
            if language == "Dart" {
                has_dart_skip_argument(node)
            } else {
                callee_text
                    .split('.')
                    .skip(1)
                    .any(|part| skip_modifiers.contains(&part))
            }
        }
        TestNameRule::SubtestCall { .. } => called_names
            .iter()
            .any(|name| matches!(name.as_str(), "Skip" | "SkipNow" | "Skipf")),
    }
}

fn has_should_panic_marker(node: &SyntaxNode<'_>, rule: TestNameRule) -> bool {
    let TestNameRule::MarkedFunction { marker_kinds, .. } = rule else {
        return false;
    };
    list_markers(node, marker_kinds).iter().any(|marker| {
        let text = marker.text();
        read_marker_name(&text) == "should_panic"
    })
}

fn read_rule_marker_kinds(rule: TestNameRule) -> &'static [&'static str] {
    match rule {
        TestNameRule::MarkedFunction { marker_kinds, .. } => marker_kinds,
        _ => &[],
    }
}

fn collect_tree_facts(
    top: &SyntaxNode<'_>,
    table: &LanguageTable,
    is_package_init: bool,
    outline_ranges: &OutlineRanges,
    facts: &mut FileFacts,
) -> (NameLines, NodeSummaries) {
    let mut name_lines = NameLines::new();
    let mut node_summaries = NodeSummaries::new();
    let mut pending = vec![(top.clone(), false, false, 0usize)];
    while let Some((node, is_in_import, is_in_member_body, inline_module_depth)) = pending.pop() {
        let kind = node.kind();
        let line = node.start_pos().line();
        let end_line = node.end_pos().line();
        if kinds::is_masked(&kind) {
            if kinds::is_string(&kind) {
                for text in kinds::list_path_tokens(&node.text()) {
                    facts.links.push(Link {
                        line,
                        end_line,
                        kind: LinkKind::StringPath,
                        targets: vec![text.clone()],
                        text,
                    });
                }
            }
            continue;
        }
        let starts_import = !is_in_import && is_import_node(&node, &kind);
        if starts_import {
            let text = read_text_without_comments(&node);
            let depth = inline_module_depth;
            facts.links.push(Link {
                line,
                end_line,
                kind: LinkKind::Import,
                targets: targets::read_import_targets(table.import_syntax, &text, depth),
                text: text.clone(),
            });
            match table.import_syntax {
                ImportSyntax::RustUse
                    if kind == "use_declaration"
                        && node
                            .children()
                            .any(|child| child.kind() == "visibility_modifier") =>
                {
                    facts
                        .reexports
                        .extend(targets::read_rust_reexports(&text, depth, line, end_line));
                }
                ImportSyntax::Quoted if kind == "export_statement" => {
                    collect_script_reexports(&node, line, end_line, &mut facts.reexports);
                }
                ImportSyntax::PythonImport
                    if is_package_init
                        && matches!(
                            kind.as_ref(),
                            "import_from_statement" | "import_statement"
                        ) =>
                {
                    facts
                        .reexports
                        .extend(targets::read_python_reexports(&text, line, end_line));
                }
                _ => {}
            }
        }
        let range = node.range();
        let byte_range = (range.start, range.end);
        let is_outline = outline_ranges.contains(&byte_range);
        let is_table_definition = table.definition_kinds.contains(&kind.as_ref());
        let name_node = if is_outline || is_table_definition {
            node.field("name")
        } else {
            None
        };
        if is_outline && let Some(name) = &name_node {
            name_lines.insert(byte_range, name.start_pos().line());
        }
        if is_outline || (is_table_definition && name_node.is_some()) {
            let summary = summarize_definition(&node, table.name);
            if is_table_definition && let Some(name) = name_node {
                if is_outline {
                    node_summaries.insert(byte_range, summary.clone());
                }
                facts.definitions.push(Definition {
                    line,
                    end_line: summary.end_line,
                    name: name.text().to_string(),
                    kind: kind.to_string(),
                    scope: if is_in_member_body {
                        DefinitionScope::Member
                    } else {
                        DefinitionScope::TopLevel
                    },
                    has_assertion: summary.has_assertion,
                    body_hash: summary.body_hash,
                    called_names: summary.called_names,
                });
            } else {
                node_summaries.insert(byte_range, summary);
            }
        }
        if node.is_leaf() && kinds::is_code_name(&kind) {
            facts.code_names.push(NameAt {
                line,
                name: node.text().to_string(),
            });
        }
        if let Some((rule, name, callee_text)) = table
            .test_names
            .iter()
            .find_map(|rule| find_test_name(&node, &kind, *rule).map(|(n, c)| (*rule, n, c)))
        {
            let (statement_count, body_assertion, called_names) = match rule {
                TestNameRule::TitledCall { .. } | TestNameRule::SubtestCall { .. } => {
                    if let Some((body, is_block)) = find_callback_body(&node) {
                        summarize_body(&body, is_block, table.name)
                    } else {
                        (0, false, Vec::new())
                    }
                }
                TestNameRule::MarkedFunction { .. } | TestNameRule::PrefixedFunction { .. } => {
                    if let Some((body, is_block)) = find_definition_body(&node) {
                        summarize_body(&body, is_block, table.name)
                    } else {
                        (0, false, Vec::new())
                    }
                }
            };
            let is_skipped = is_test_skipped(&node, rule, &callee_text, &called_names, table.name);
            let has_assertion = body_assertion || has_should_panic_marker(&node, rule);
            let tags = collect_test_tags(&node, read_rule_marker_kinds(rule));
            let test_line = node
                .field("name")
                .map_or(line, |name_field| name_field.start_pos().line());
            facts.tests.push(TestFact {
                line: test_line,
                end_line,
                name,
                is_skipped,
                has_assertion,
                statement_count,
                called_names,
                tags,
            });
        }
        let starts_member_body = table.member_body_kinds.contains(&kind.as_ref());
        let next_inline_module_depth =
            inline_module_depth + usize::from(kind.as_ref() == INLINE_MODULE_KIND);
        pending.extend(node.children().map(|child| {
            (
                child,
                is_in_import || starts_import,
                is_in_member_body || starts_member_body,
                next_inline_module_depth,
            )
        }));
    }
    (name_lines, node_summaries)
}

fn read_name(node: &SyntaxNode<'_>) -> Option<String> {
    node.field("name").map(|name| name.text().to_string())
}

fn read_marker_name(text: &str) -> &str {
    let inner = text.trim_start_matches(['#', '!', '[', '@']).trim_start();
    let path = inner
        .split(|c: char| c == '(' || c == ']' || c.is_whitespace())
        .next()
        .unwrap_or_default();
    path.rsplit([':', '.']).next().unwrap_or_default()
}

fn list_markers<'tree>(node: &SyntaxNode<'tree>, marker_kinds: &[&str]) -> Vec<SyntaxNode<'tree>> {
    let mut markers = Vec::new();
    let mut previous = node.prev();
    while let Some(sibling) = previous {
        let kind = sibling.kind();
        if marker_kinds.contains(&kind.as_ref()) {
            markers.push(sibling.clone());
        } else if !kinds::is_comment(&kind) {
            break;
        }
        previous = sibling.prev();
    }
    for child in node.children().filter(|child| child.kind() != BODY_KIND) {
        if marker_kinds.contains(&child.kind().as_ref()) {
            markers.push(child.clone());
        }
        markers.extend(
            child
                .children()
                .filter(|grandchild| marker_kinds.contains(&grandchild.kind().as_ref())),
        );
    }
    markers
}

fn trim_title(title: &SyntaxNode<'_>) -> String {
    title
        .text()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .to_string()
}

fn read_call_title(node: &SyntaxNode<'_>) -> Option<String> {
    let arguments = node
        .field("arguments")
        .or_else(|| node.children().find(|child| child.kind() == "arguments"))?;
    let title = arguments
        .children()
        .find(|argument| kinds::is_string(&argument.kind()))?;
    Some(trim_title(&title))
}
fn find_test_name(
    node: &SyntaxNode<'_>,
    kind: &str,
    rule: TestNameRule,
) -> Option<(String, String)> {
    match rule {
        TestNameRule::MarkedFunction {
            function_kinds,
            marker_kinds,
            marker_names,
            marker_suffixes,
        } => {
            if !function_kinds.contains(&kind) {
                return None;
            }
            let is_marked = list_markers(node, marker_kinds).iter().any(|marker| {
                let text = marker.text();
                let name = read_marker_name(&text);
                marker_names.contains(&name)
                    || marker_suffixes.iter().any(|suffix| name.ends_with(suffix))
            });
            if is_marked {
                read_name(node).map(|name| (name, String::new()))
            } else {
                None
            }
        }
        TestNameRule::PrefixedFunction {
            function_kinds,
            prefix,
        } => {
            if !function_kinds.contains(&kind) {
                return None;
            }
            read_name(node)
                .filter(|name| name.starts_with(prefix))
                .map(|name| (name, String::new()))
        }
        TestNameRule::TitledCall {
            call_kinds,
            callees,
            modifiers,
            skip_modifiers: _,
            table_modifier,
        } => {
            if !call_kinds.contains(&kind) {
                return None;
            }
            let callee = node.field("function").or_else(|| node.child(0))?;
            let callee_text = if call_kinds.contains(&callee.kind().as_ref()) {
                let table = callee.field("function").or_else(|| callee.child(0))?;
                let text = table.text().to_string();
                let modifier = table_modifier?;
                text.strip_suffix(modifier)?.strip_suffix('.')?.to_owned()
            } else {
                callee.text().to_string()
            };
            let mut parts = callee_text.split('.');
            let base = parts.next().unwrap_or_default();
            if !callees.contains(&base) || !parts.all(|part| modifiers.contains(&part)) {
                return None;
            }
            read_call_title(node).map(|title| (title, callee_text))
        }
        TestNameRule::SubtestCall {
            call_kinds,
            callee_suffix,
            function_kinds,
            function_prefix,
        } => {
            if !call_kinds.contains(&kind) {
                return None;
            }
            let callee = node.field("function").or_else(|| node.child(0))?;
            let callee_text = callee.text();
            if !callee_text.ends_with(callee_suffix) {
                return None;
            }
            let is_in_test = node.ancestors().any(|ancestor| {
                function_kinds.contains(&ancestor.kind().as_ref())
                    && read_name(&ancestor).is_some_and(|name| name.starts_with(function_prefix))
            });
            if is_in_test {
                read_call_title(node).map(|title| (title, callee_text.into_owned()))
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn node_summaries_only_cover_outline_ranges() {
        let reader = AstGrepReader::load().unwrap();
        let parser_language = reader
            .find_parser_language(Path::new("src/ledger.rs"))
            .unwrap();
        let mut source = String::from(
            "struct Ledger {\n    balance: i64,\n}\n\nimpl Ledger {\n    fn record(&mut self, delta: i64) {\n        self.balance += delta;\n    }\n\n    fn verify_balance(&self) {\n        assert_eq!(self.balance, 10);\n        self.record(0);\n    }\n}\n\nfn run_many() {\n    let mut total = 0;\n",
        );
        for index in 0..60 {
            source.push_str(&format!("    total += compute_step({index});\n"));
        }
        source.push_str("    let _ = total;\n}\n");

        let root =
            AstGrep::<StrDoc<SupportLang>>::try_new(&source, parser_language.language).unwrap();
        let top = root.root();
        let outline_items: Vec<OutlineItem<'_>> = parser_language
            .outline
            .extract(top.clone())
            .filter(|item| !item.is_import)
            .collect();
        let outline_ranges = collect_outline_ranges(&outline_items);
        assert_eq!(outline_ranges.len(), 6);

        let mut tree_facts = FileFacts::default();
        let (name_lines, node_summaries) = collect_tree_facts(
            &top,
            parser_language.table,
            false,
            &outline_ranges,
            &mut tree_facts,
        );
        assert_eq!(node_summaries.len(), outline_ranges.len());
        assert!(name_lines.len() <= outline_ranges.len());
        assert!(
            node_summaries
                .keys()
                .all(|key| outline_ranges.contains(key))
        );
        assert!(name_lines.keys().all(|key| outline_ranges.contains(key)));

        let facts = reader
            .read_facts(Path::new("src/ledger.rs"), &source)
            .unwrap();
        let ledger_struct = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "Ledger" && definition.kind == "struct")
            .unwrap();
        assert_ne!(ledger_struct.body_hash, 0);
        let balance_field = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "balance")
            .unwrap();
        assert_ne!(balance_field.body_hash, 0);
        let ledger_impl = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "Ledger" && definition.kind == "impl")
            .unwrap();
        assert_ne!(ledger_impl.body_hash, 0);
        let verify_balance = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "verify_balance")
            .unwrap();
        assert!(verify_balance.has_assertion);
        assert_ne!(verify_balance.body_hash, 0);
        assert!(verify_balance.end_line > verify_balance.line);
        assert!(
            verify_balance
                .called_names
                .iter()
                .any(|name| name == "record")
        );

        let record = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "record")
            .unwrap();
        assert!(!record.has_assertion);
        assert_ne!(record.body_hash, 0);

        let run_many = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "run_many")
            .unwrap();
        assert!(
            run_many
                .called_names
                .iter()
                .any(|name| name == "compute_step")
        );
    }

    #[test]
    fn definition_kinds_summarize_without_populating_node_summaries() {
        let reader = AstGrepReader::load().unwrap();
        let parser_language = reader
            .find_parser_language(Path::new("lib/ledger.dart"))
            .unwrap();
        let source = "class Ledger {\n  final int amount = 0;\n  int readAmount() {\n    return amount;\n  }\n}\n\nvoid verifyTotal(int amount) {\n  expect(amount, 1);\n}\n\nint computeTotal(int x) {\n  return addFee(x);\n}\n";
        let root =
            AstGrep::<StrDoc<SupportLang>>::try_new(source, parser_language.language).unwrap();
        let top = root.root();
        let outline_items: Vec<OutlineItem<'_>> = parser_language
            .outline
            .extract(top.clone())
            .filter(|item| !item.is_import)
            .collect();
        assert!(outline_items.is_empty());
        let outline_ranges = collect_outline_ranges(&outline_items);
        assert!(outline_ranges.is_empty());

        let mut facts = FileFacts::default();
        let (name_lines, node_summaries) = collect_tree_facts(
            &top,
            parser_language.table,
            false,
            &outline_ranges,
            &mut facts,
        );
        assert!(node_summaries.is_empty());
        assert!(name_lines.is_empty());

        let verify_total = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "verifyTotal")
            .unwrap();
        assert!(verify_total.has_assertion);
        assert_ne!(verify_total.body_hash, 0);
        assert!(verify_total.end_line > verify_total.line);

        let compute_total = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "computeTotal")
            .unwrap();
        assert!(!compute_total.has_assertion);
        assert_ne!(compute_total.body_hash, 0);
        assert!(
            compute_total
                .called_names
                .iter()
                .any(|name| name == "addFee")
        );
        let ledger = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "Ledger")
            .unwrap();
        assert_ne!(ledger.body_hash, 0);
        assert!(ledger.end_line > ledger.line);
        let read_amount = facts
            .definitions
            .iter()
            .find(|definition| definition.name == "readAmount")
            .unwrap();
        assert_eq!(read_amount.scope, DefinitionScope::Member);
        assert_ne!(read_amount.body_hash, 0);
    }
}
