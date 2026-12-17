#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use vg_verify::code_facts::{
    AstGrepReader, CodeReadError, CodeReader, DefinitionScope, FileFacts, LanguageSupport, LinkKind,
};

const EXAMPLE_SUFFIX: &str = ".example";
const FACTS_SUFFIX: &str = ".facts";

fn load_reader() -> AstGrepReader {
    AstGrepReader::load().expect("the outline rules of every built language load")
}

fn render_facts(facts: &FileFacts) -> String {
    let mut lines = Vec::new();
    for definition in &facts.definitions {
        let scope = match definition.scope {
            DefinitionScope::TopLevel => "top",
            DefinitionScope::Member => "member",
        };
        lines.push(format!(
            "definition L{} {scope} {} {}",
            definition.line + 1,
            definition.kind,
            definition.name
        ));
    }
    for link in &facts.links {
        let kind = match link.kind {
            LinkKind::Import => "import",
            LinkKind::StringPath => "string_path",
        };
        let range = if link.end_line > link.line {
            format!("L{}-L{}", link.line + 1, link.end_line + 1)
        } else {
            format!("L{}", link.line + 1)
        };
        lines.push(format!("{kind} {range} {}", link.text));
        for target in &link.targets {
            lines.push(format!("target {range} {target}"));
        }
    }
    for name in &facts.code_names {
        lines.push(format!("name L{} {}", name.line + 1, name.name));
    }
    for test in facts.tests.iter().filter(|test| !test.is_skipped) {
        lines.push(format!("test L{} {}", test.line + 1, test.name));
    }
    lines.push(format!("syntax_error {}", facts.has_syntax_error));
    lines.join("\n") + "\n"
}

fn locate_golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/code_facts")
}

fn list_sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("the folder is readable")
        .map(|entry| entry.expect("the entry is readable").path())
        .collect();
    entries.sort();
    entries
}

fn list_examples() -> Vec<PathBuf> {
    list_sorted_entries(&locate_golden_root())
        .into_iter()
        .filter(|path| path.is_dir())
        .flat_map(|folder| list_sorted_entries(&folder))
        .filter(|path| path.to_string_lossy().ends_with(EXAMPLE_SUFFIX))
        .collect()
}

fn strip_example_suffix(example: &Path) -> PathBuf {
    let text = example.to_string_lossy();
    PathBuf::from(text.trim_end_matches(EXAMPLE_SUFFIX))
}

fn read_example_facts(reader: &AstGrepReader, example: &Path) -> FileFacts {
    let source = std::fs::read_to_string(example).expect("the example is readable");
    reader
        .read_facts(&strip_example_suffix(example), &source)
        .expect("the example is read")
}

#[test]
fn golden_facts_match_each_example() {
    let reader = load_reader();
    let examples = list_examples();
    assert!(
        examples
            .iter()
            .any(|example| example.to_string_lossy().contains("/rust/")),
        "a Rust example exists"
    );
    let should_write = std::env::var_os("VG_WRITE_FACTS").is_some();
    let mut mismatches = Vec::new();
    for example in &examples {
        let rendered = render_facts(&read_example_facts(&reader, example));
        let expected_path = PathBuf::from(format!(
            "{}{FACTS_SUFFIX}",
            strip_example_suffix(example).display()
        ));
        if should_write {
            std::fs::write(&expected_path, &rendered).expect("the facts file is writable");
            continue;
        }
        let expected = std::fs::read_to_string(&expected_path).unwrap_or_default();
        if expected != rendered {
            mismatches.push(format!(
                "{}\n--- expected\n{expected}--- read\n{rendered}",
                example.display()
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn rust_example_skips_comments_and_strings_and_keeps_nested_use() {
    let reader = load_reader();
    let facts = read_example_facts(
        &reader,
        &locate_golden_root().join("rust/refund.rs.example"),
    );
    let imports: Vec<&str> = facts
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Import)
        .map(|link| link.text.as_str())
        .collect();
    assert!(imports.contains(&"use crate::refund::{RefundRequest, request_refund};"));
    assert!(imports.contains(&"use super::*;"));
    assert!(!imports.iter().any(|import| import.contains("ledger")));
    assert!(
        facts
            .links
            .iter()
            .any(|link| link.kind == LinkKind::StringPath && link.text == "src/refund.rs")
    );
    let has_name = |wanted: &str| facts.code_names.iter().any(|name| name.name == wanted);
    assert!(has_name("request_refund"));
    assert!(!has_name("OldRefund"));
    assert!(!has_name("Ledger"));
    assert!(!has_name("validate"));
    let has_definition = |wanted: &str| facts.definitions.iter().any(|item| item.name == wanted);
    assert!(has_definition("Order"));
    assert!(has_definition("Wrapper"));
    assert!(has_definition("i3_refund_never_exceeds_payment"));
    assert!(!has_definition("validate"));
    let tests: Vec<&str> = facts
        .tests
        .iter()
        .filter(|test| !test.is_skipped)
        .map(|test| test.name.as_str())
        .collect();
    assert_eq!(
        tests,
        vec![
            "i3_refund_never_exceeds_payment",
            "refund_runs_async",
            "i4_refund_cases"
        ]
    );
}

#[test]
fn syntax_error_still_yields_facts_and_is_marked() {
    let reader = load_reader();
    let facts = reader
        .read_facts(
            Path::new("src/broken.rs"),
            "pub fn kept() {}\nfn broken( {\n",
        )
        .expect("a file with a syntax error is read");
    assert!(facts.has_syntax_error);
    assert!(facts.definitions.iter().any(|item| item.name == "kept"));
}

#[test]
fn clean_file_has_no_syntax_error() {
    let reader = load_reader();
    let facts = reader
        .read_facts(Path::new("src/clean.rs"), "pub fn kept() {}\n")
        .expect("a clean file is read");
    assert!(!facts.has_syntax_error);
}

#[test]
fn language_is_found_by_extension() {
    let reader = load_reader();
    assert_eq!(
        reader.find_language(Path::new("src/refund.rs")),
        LanguageSupport::Compiled("Rust")
    );
    assert_eq!(
        reader.find_language(Path::new("src/Main.kt")),
        LanguageSupport::NotCompiled("Kotlin")
    );
    assert_eq!(
        reader.find_language(Path::new("notes.unknown")),
        LanguageSupport::Unknown
    );
    assert_eq!(
        reader.find_language(Path::new("Makefile")),
        LanguageSupport::Unknown
    );
}

#[test]
fn file_outside_the_build_is_a_read_error() {
    let reader = load_reader();
    let not_built = reader.read_facts(Path::new("src/Main.kt"), "class Main");
    assert!(matches!(
        not_built,
        Err(CodeReadError::NotCompiled {
            language: "Kotlin",
            ..
        })
    ));
    let unknown = reader.read_facts(Path::new("notes.unknown"), "text");
    assert!(matches!(
        unknown,
        Err(CodeReadError::UnknownLanguage { .. })
    ));
}

struct ExampleExpectation {
    example: &'static str,
    imports: &'static [&'static str],
    unwanted_import_words: &'static [&'static str],
    string_paths: &'static [&'static str],
    names: &'static [&'static str],
    unwanted_names: &'static [&'static str],
    definitions: &'static [&'static str],
    unwanted_definitions: &'static [&'static str],
    tests: &'static [&'static str],
}

fn check_example(expectation: &ExampleExpectation) {
    let reader = load_reader();
    let facts = read_example_facts(&reader, &locate_golden_root().join(expectation.example));
    let shown = render_facts(&facts);
    let imports: Vec<&str> = facts
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Import)
        .map(|link| link.text.as_str())
        .collect();
    for wanted in expectation.imports {
        assert!(imports.contains(wanted), "import {wanted} in\n{shown}");
    }
    for word in expectation.unwanted_import_words {
        assert!(
            !imports.iter().any(|import| import.contains(word)),
            "no import with {word} in\n{shown}"
        );
    }
    for wanted in expectation.string_paths {
        assert!(
            facts
                .links
                .iter()
                .any(|link| link.kind == LinkKind::StringPath && link.text == *wanted),
            "string path {wanted} in\n{shown}"
        );
    }
    let has_name = |wanted: &str| facts.code_names.iter().any(|name| name.name == wanted);
    for wanted in expectation.names {
        assert!(has_name(wanted), "name {wanted} in\n{shown}");
    }
    for unwanted in expectation.unwanted_names {
        assert!(!has_name(unwanted), "no name {unwanted} in\n{shown}");
    }
    let has_definition = |wanted: &str| facts.definitions.iter().any(|item| item.name == wanted);
    for wanted in expectation.definitions {
        assert!(has_definition(wanted), "definition {wanted} in\n{shown}");
    }
    for unwanted in expectation.unwanted_definitions {
        assert!(
            !has_definition(unwanted),
            "no definition {unwanted} in\n{shown}"
        );
    }
    let tests: Vec<&str> = facts
        .tests
        .iter()
        .filter(|test| !test.is_skipped)
        .map(|test| test.name.as_str())
        .collect();
    assert_eq!(tests, expectation.tests.to_vec(), "tests in\n{shown}");
    assert!(!facts.has_syntax_error, "no syntax error in\n{shown}");
}

#[test]
fn typescript_example_reads_imports_definitions_and_test_titles() {
    check_example(&ExampleExpectation {
        example: "typescript/refund.ts.example",
        imports: &[
            "import { RefundRequest, requestRefund } from \"./refund\";",
            "import type { Money } from \"../money/money.ts\";",
            "import { Ledger } from \"./ledger\";",
        ],
        unwanted_import_words: &["archive", "Archive"],
        string_paths: &["src/refund.ts"],
        names: &["requestRefund", "Ledger"],
        unwanted_names: &["OldRefund", "Archive", "validate"],
        definitions: &[
            "Order",
            "Refundable",
            "Amount",
            "createOrder",
            "refund",
            "LIMIT",
        ],
        unwanted_definitions: &["validate", "OldRefund"],
        tests: &[
            "A3: refund never exceeds payment",
            "refund runs async",
            "I-4 refund %i",
            "refund only",
            "refund concurrent",
        ],
    });
}

#[test]
fn tsx_example_reads_imports_definitions_and_test_titles() {
    check_example(&ExampleExpectation {
        example: "tsx/refund_panel.tsx.example",
        imports: &[
            "import React from \"react\";",
            "import { RefundButton } from \"./RefundButton\";",
        ],
        unwanted_import_words: &["ArchiveView"],
        string_paths: &["./ledger", "docs/refund.md"],
        names: &["RefundButton", "Ledger"],
        unwanted_names: &["OldRefund", "ArchiveView", "validate"],
        definitions: &["RefundPanel", "RefundPage", "open", "render"],
        unwanted_definitions: &["validate", "OldRefund"],
        tests: &["A16: panel renders", "page opens"],
    });
}

#[test]
fn javascript_example_reads_imports_definitions_and_test_titles() {
    check_example(&ExampleExpectation {
        example: "javascript/refund.js.example",
        imports: &["import { requestRefund } from \"./refund.js\";"],
        unwanted_import_words: &["archive", "Archive"],
        string_paths: &["./ledger.js", "src/refund.js"],
        names: &["requestRefund", "Ledger"],
        unwanted_names: &["OldRefund", "Archive", "validate"],
        definitions: &["Order", "createOrder", "refund", "audit"],
        unwanted_definitions: &["validate", "OldRefund"],
        tests: &[
            "A3: refund never exceeds payment",
            "refund runs async",
            "I-4 refund %i",
            "refund only",
            "refund concurrent",
        ],
    });
}

#[test]
fn python_example_reads_nested_import_and_test_functions() {
    check_example(&ExampleExpectation {
        example: "python/test_refund.py.example",
        imports: &[
            "from refund import RefundRequest, request_refund",
            "import os.path",
            "from ledger import Ledger",
        ],
        unwanted_import_words: &["archive", "Archive"],
        string_paths: &["src/refund.py"],
        names: &["request_refund", "Ledger"],
        unwanted_names: &["OldRefund", "Archive", "validate"],
        definitions: &["Order", "request", "audit", "build_order", "TestOrder"],
        unwanted_definitions: &["validate", "OldRefund"],
        tests: &["test_i3_refund_never_exceeds_payment", "test_refund_runs"],
    });
}

#[test]
fn go_example_reads_grouped_import_and_test_functions() {
    check_example(&ExampleExpectation {
        example: "go/refund_test.go.example",
        imports: &["import ( \"fmt\" \"testing\" \"example.com/shop/ledger\" )"],
        unwanted_import_words: &["archive"],
        string_paths: &["internal/refund/refund.go"],
        names: &["ledger", "Record"],
        unwanted_names: &["OldRefund", "archive", "Validate", "RequestRefund"],
        definitions: &[
            "Order",
            "Refundable",
            "Refund",
            "NewOrder",
            "Limit",
            "RefundID",
            "RefundNote",
            "StartWorker",
        ],
        unwanted_definitions: &["Validate", "OldRefund"],
        tests: &[
            "TestI3RefundNeverExceedsPayment",
            "TestRefund",
            "I-3 refund never exceeds payment",
        ],
    });
}

#[test]
fn java_example_reads_imports_and_annotated_tests() {
    check_example(&ExampleExpectation {
        example: "java/Order.java.example",
        imports: &[
            "import java.util.List;",
            "import static org.junit.jupiter.api.Assertions.assertTrue;",
            "import org.junit.jupiter.api.Test;",
        ],
        unwanted_import_words: &["archive", "Archive"],
        string_paths: &["src/main/java/shop/refund/Refund.java"],
        names: &["RefundService", "requestRefund"],
        unwanted_names: &["OldRefund", "Archive", "Validate"],
        definitions: &["Order", "Refundable", "refund", "LIMIT"],
        unwanted_definitions: &["Validate", "OldRefund"],
        tests: &[
            "i3RefundNeverExceedsPayment",
            "refundRunsTwice",
            "i4RefundCases",
            "refundRepeats",
            "refundFactory",
        ],
    });
}

#[test]
fn yaml_example_reads_paths_in_values_only() {
    check_example(&ExampleExpectation {
        example: "yaml/refund.yaml.example",
        imports: &[],
        unwanted_import_words: &[],
        string_paths: &[
            "src/refund.rs",
            "docs/specs/refund.md",
            "./.github/actions/setup",
        ],
        names: &[],
        unwanted_names: &["OldRefund", "refund"],
        definitions: &[],
        unwanted_definitions: &["refund"],
        tests: &[],
    });
}

#[test]
fn dart_example_reads_imports_and_definitions() {
    check_example(&ExampleExpectation {
        example: "dart/order.dart.example",
        imports: &[
            "import 'package:shop/refund.dart';",
            "import 'money.dart' as money show Money;",
            "export 'src/ledger.dart' hide Ledger;",
            "part 'order_part.dart';",
        ],
        unwanted_import_words: &["archive"],
        string_paths: &["lib/refund.dart"],
        names: &["requestRefund", "RefundRequest"],
        unwanted_names: &["OldRefund", "validate"],
        definitions: &[
            "Order",
            "request",
            "total",
            "Auditable",
            "audit",
            "Status",
            "OrderLabel",
            "label",
            "buildOrder",
            "main",
            "maxRefund",
            "limit",
        ],
        unwanted_definitions: &["validate", "OldRefund", "local", "template"],
        tests: &["A18: refund never exceeds payment"],
    });
}

fn list_scopes(example: &str, name: &str) -> Vec<DefinitionScope> {
    let reader = load_reader();
    let facts = read_example_facts(&reader, &locate_golden_root().join(example));
    facts
        .definitions
        .iter()
        .filter(|definition| definition.name == name)
        .map(|definition| definition.scope)
        .collect()
}

#[test]
fn definition_scope_tells_top_level_items_from_members() {
    let go = "go/refund_test.go.example";
    for top_level in ["RefundID", "RefundNote", "Order"] {
        let scopes = list_scopes(go, top_level);
        assert!(
            !scopes.is_empty()
                && scopes
                    .iter()
                    .all(|scope| *scope == DefinitionScope::TopLevel),
            "{top_level} is top level: {scopes:?}"
        );
    }
    assert_eq!(
        list_scopes(go, "workerState"),
        vec![DefinitionScope::Member]
    );
    assert_eq!(list_scopes(go, "Amount"), vec![DefinitionScope::Member]);
    let dart = "dart/order.dart.example";
    assert_eq!(
        list_scopes(dart, "maxRefund"),
        vec![DefinitionScope::TopLevel]
    );
    assert_eq!(
        list_scopes(dart, "buildOrder"),
        vec![DefinitionScope::TopLevel]
    );
    assert_eq!(
        list_scopes(dart, "Auditable"),
        vec![DefinitionScope::TopLevel]
    );
    for member in ["limit", "total", "request", "audit", "label"] {
        assert!(
            list_scopes(dart, member)
                .iter()
                .all(|scope| *scope == DefinitionScope::Member),
            "{member} is a member"
        );
    }
    let rust = "rust/refund.rs.example";
    assert!(list_scopes(rust, "Order").contains(&DefinitionScope::TopLevel));
}

#[test]
fn go_run_call_outside_a_test_function_is_not_a_test_name() {
    let reader = load_reader();
    let facts = reader
        .read_facts(
            Path::new("worker.go"),
            "package worker\n\nfunc Start(w *Worker) {\n\tw.Run(\"I-3 worker\")\n}\n\nfunc TestStart(t *testing.T) {\n\tt.Run(\"I-3 starts\", func(t *testing.T) {})\n}\n",
        )
        .expect("the Go file is read");
    let tests: Vec<&str> = facts
        .tests
        .iter()
        .filter(|test| !test.is_skipped)
        .map(|test| test.name.as_str())
        .collect();
    assert_eq!(tests, vec!["TestStart", "I-3 starts"]);
}

#[test]
fn every_built_language_has_a_golden_example() {
    let reader = load_reader();
    let examples = list_examples();
    for language in [
        "Rust",
        "TypeScript",
        "TSX",
        "JavaScript",
        "Python",
        "Go",
        "Java",
        "YAML",
        "Dart",
    ] {
        assert!(
            examples.iter().any(
                |example| reader.find_language(&strip_example_suffix(example))
                    == LanguageSupport::Compiled(language)
            ),
            "{language} has a golden example"
        );
    }
}

#[test]
fn every_outline_language_example_has_an_outline_definition() {
    let reader = load_reader();
    for example in list_examples() {
        let text = example.to_string_lossy().to_string();
        if text.contains("/yaml/") || text.contains("/dart/") {
            continue;
        }
        let facts = read_example_facts(&reader, &example);
        assert!(!facts.definitions.is_empty(), "{text} has a definition");
    }
}

fn collect_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for path in list_sorted_entries(folder) {
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn summarize_crates(reader: &AstGrepReader, files: &[PathBuf]) -> String {
    let mut summary = String::new();
    for file in files {
        let Ok(source) = std::fs::read_to_string(file) else {
            continue;
        };
        summary.push_str(&format!("== {}\n", file.display()));
        match reader.read_facts(file, &source) {
            Ok(facts) => summary.push_str(&render_facts(&facts)),
            Err(error) => summary.push_str(&format!("error {error}\n")),
        }
    }
    summary
}

#[test]
fn facts_of_engine_crates_are_the_same_twice() {
    let reader = load_reader();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("vg-verify sits in crates")
        .to_path_buf();
    let mut files = Vec::new();
    collect_files(&crates, &mut files);
    files.retain(|file| matches!(reader.find_language(file), LanguageSupport::Compiled(_)));
    assert!(files.len() > 50, "engine/crates has code files");
    let first = summarize_crates(&reader, &files);
    let second = summarize_crates(&reader, &files);
    assert!(first.contains("definition "));
    assert!(first == second, "the two summaries differ");
}

fn list_test_names(path: &str, source: &str) -> Vec<String> {
    let reader = load_reader();
    let facts = reader
        .read_facts(Path::new(path), source)
        .expect("the file is read");
    facts
        .tests
        .into_iter()
        .filter(|test| !test.is_skipped)
        .map(|test| test.name)
        .collect()
}

#[test]
fn java_parameterized_repeated_and_factory_methods_are_tests() {
    let tests = list_test_names(
        "src/test/java/OrderTest.java",
        "class OrderTest {\n    @ParameterizedTest\n    @ValueSource(ints = {1, 2})\n    void i3Cases(int amount) {}\n\n    @RepeatedTest(3)\n    void i4Repeated() {}\n\n    @TestFactory\n    Stream<DynamicTest> i5Factory() { return null; }\n\n    @TestTemplate\n    void i6Template() {}\n\n    @BeforeEach\n    void setUp() {}\n\n    @Testing\n    void notATest() {}\n\n    @BeforeTest\n    void i7Before() {}\n\n    @AfterTest\n    void i8After() {}\n}\n",
    );
    assert_eq!(
        tests,
        vec!["i3Cases", "i4Repeated", "i5Factory", "i6Template"]
    );
}

#[test]
fn rust_rstest_and_runtime_test_attributes_are_tests() {
    let tests = list_test_names(
        "src/refund.rs",
        "#[rstest]\nfn i3_cases() {}\n\n#[tokio::test]\nasync fn i4_async() {}\n\n#[rstest::rstest]\nfn i5_cases() {}\n\n#[test_log]\nfn not_a_test() {}\n",
    );
    assert_eq!(tests, vec!["i3_cases", "i4_async", "i5_cases"]);
}

#[test]
fn javascript_each_only_and_concurrent_calls_are_tests_and_skip_is_marked_skipped() {
    let source = "it.each([[1]])(\"I-3 each %i\", (amount) => {});\ntest.each`a${1}`(\"I-4 tagged\", () => {});\ntest.only(\"I-5 only\", () => {});\nit.only(\"I-6 only\", () => {});\ntest.concurrent(\"I-7 concurrent\", async () => {});\ntest.skip(\"I-8 skipped\", () => {});\nfoo.only(\"I-9 not a test\", () => {});\n";
    let reader = load_reader();
    for path in ["web/refund.test.js", "web/refund.test.ts"] {
        let tests = list_test_names(path, source);
        assert_eq!(
            tests,
            vec![
                "I-3 each %i",
                "I-4 tagged",
                "I-5 only",
                "I-6 only",
                "I-7 concurrent"
            ],
            "{path}"
        );
        let facts = reader.read_facts(Path::new(path), source).unwrap();
        assert!(
            facts
                .tests
                .iter()
                .any(|test| test.name == "I-8 skipped" && test.is_skipped),
            "{path}"
        );
    }
}

#[test]
fn multi_line_import_link_keeps_its_last_line() {
    let reader = load_reader();
    let facts = reader
        .read_facts(
            Path::new("src/order.rs"),
            "use crate::{\n    payment::Payment,\n    store::Store,\n};\nuse crate::refund::Refund;\n",
        )
        .expect("the file is read");
    let ranges: Vec<(usize, usize)> = facts
        .links
        .iter()
        .filter(|link| link.kind == LinkKind::Import)
        .map(|link| (link.line, link.end_line))
        .collect();
    assert_eq!(ranges, vec![(0, 3), (4, 4)]);
}

#[test]
fn rust_reexports_extract_visibility_aliases_wildcards_and_self() {
    let reader = load_reader();
    let facts = reader
        .read_facts(
            Path::new("src/lib.rs"),
            "use crate::private::Hidden;\npub use crate::refund::{RefundRequest, Item as Aliased, *};\npub(crate) use inner::{self};\npub(in crate::api) use outer as outer_alias;\n",
        )
        .expect("the Rust file is read");
    let shown: Vec<(&str, &str, &str, bool)> = facts
        .reexports
        .iter()
        .map(|entry| {
            (
                entry.exported_name.as_str(),
                entry.source_name.as_str(),
                entry.target.as_str(),
                entry.is_wildcard,
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            ("*", "*", "crate::refund::*", true),
            ("Aliased", "Item", "crate::refund::Item", false),
            (
                "RefundRequest",
                "RefundRequest",
                "crate::refund::RefundRequest",
                false
            ),
            ("inner", "self", "inner", false),
            ("outer_alias", "self", "outer", false),
        ]
    );
}

#[test]
fn script_reexports_extract_named_type_default_and_wildcard_exports() {
    let reader = load_reader();
    let source = "export { Foo, Bar as Baz, default as Qux } from \"./mod\";\nexport type { Money, type Rate as FxRate } from \"./types\";\nexport * from \"./all\";\nexport * as ns from \"./ns\";\nexport const local = 1;\n";
    for path in ["src/index.ts", "src/index.tsx", "src/index.js"] {
        let facts = reader
            .read_facts(Path::new(path), source)
            .expect("the script file is read");
        let shown: Vec<(&str, &str, &str, bool)> = facts
            .reexports
            .iter()
            .map(|entry| {
                (
                    entry.exported_name.as_str(),
                    entry.source_name.as_str(),
                    entry.target.as_str(),
                    entry.is_wildcard,
                )
            })
            .collect();
        if path.ends_with(".js") {
            assert!(
                shown.contains(&("Foo", "Foo", "./mod", false))
                    && shown.contains(&("Baz", "Bar", "./mod", false))
                    && shown.contains(&("Qux", "default", "./mod", false))
                    && shown.contains(&("*", "*", "./all", true))
                    && shown.contains(&("ns", "*", "./ns", true)),
                "{path}: {shown:?}"
            );
        } else {
            assert_eq!(
                shown,
                vec![
                    ("Baz", "Bar", "./mod", false),
                    ("Foo", "Foo", "./mod", false),
                    ("Qux", "default", "./mod", false),
                    ("FxRate", "Rate", "./types", false),
                    ("Money", "Money", "./types", false),
                    ("*", "*", "./all", true),
                    ("ns", "*", "./ns", true),
                ],
                "{path}"
            );
        }
    }
}

#[test]
fn python_package_init_emits_reexports_and_does_not_collide_in_cache() {
    let reader = load_reader();
    let source =
        "from .sub import Foo, Bar as Baz\nfrom .star import *\nimport pkg.mod as mod_alias\n";
    let plain = reader
        .read_facts(Path::new("pkg/other.py"), source)
        .expect("the Python file is read");
    assert!(plain.reexports.is_empty(), "{:?}", plain.reexports);
    let init = reader
        .read_facts(Path::new("pkg/__init__.py"), source)
        .expect("the package init file is read");
    let shown: Vec<(&str, &str, &str, bool)> = init
        .reexports
        .iter()
        .map(|entry| {
            (
                entry.exported_name.as_str(),
                entry.source_name.as_str(),
                entry.target.as_str(),
                entry.is_wildcard,
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            ("Baz", "Bar", ".sub.Bar", false),
            ("Foo", "Foo", ".sub.Foo", false),
            ("*", "*", ".star", true),
            ("mod_alias", "self", "pkg.mod", false),
        ]
    );
    let plain_again = reader
        .read_facts(Path::new("pkg/other.py"), source)
        .expect("the cached Python file is read");
    assert!(plain_again.reexports.is_empty());
}

#[test]
fn definition_summaries_stay_accurate_across_languages() {
    let reader = load_reader();

    let rust_base = "fn check_total(amount: i64) {\n    let doubled = compute_double(amount);\n    assert_eq!(doubled, 4);\n}\n";
    let rust_commented = "fn check_total(amount: i64) {\n    // comment line\n    let doubled = compute_double(amount);\n    /* inline */ assert_eq!(doubled, 4);\n}\n";
    let rust_changed = "fn check_total(amount: i64) {\n    let doubled = compute_double(amount);\n    assert_eq!(doubled, 8);\n}\n";
    let base_facts = reader
        .read_facts(Path::new("src/check.rs"), rust_base)
        .expect("rust base reads");
    let commented_facts = reader
        .read_facts(Path::new("src/check.rs"), rust_commented)
        .expect("rust commented reads");
    let changed_facts = reader
        .read_facts(Path::new("src/check.rs"), rust_changed)
        .expect("rust changed reads");
    let base_def = base_facts
        .definitions
        .iter()
        .find(|item| item.name == "check_total")
        .expect("rust def exists");
    let commented_def = commented_facts
        .definitions
        .iter()
        .find(|item| item.name == "check_total")
        .expect("rust commented def exists");
    let changed_def = changed_facts
        .definitions
        .iter()
        .find(|item| item.name == "check_total")
        .expect("rust changed def exists");
    assert!(base_def.has_assertion);
    assert_ne!(base_def.body_hash, 0);
    assert_eq!(base_def.body_hash, commented_def.body_hash);
    assert_ne!(base_def.body_hash, changed_def.body_hash);
    assert_eq!(base_def.end_line, 3);
    assert!(
        base_def
            .called_names
            .iter()
            .any(|name| name == "compute_double")
    );

    let ts_source = "export class Invoice {\n  verifyTotal(amount: number): void {\n    const total = calcTotal(amount);\n    expect(total).toBe(1);\n  }\n}\n";
    let ts_facts = reader
        .read_facts(Path::new("src/invoice.ts"), ts_source)
        .expect("ts reads");
    let ts_def = ts_facts
        .definitions
        .iter()
        .find(|item| item.name == "verifyTotal")
        .expect("ts method exists");
    assert!(ts_def.has_assertion);
    assert_ne!(ts_def.body_hash, 0);
    assert_eq!(ts_def.end_line, 4);
    assert!(ts_def.called_names.iter().any(|name| name == "calcTotal"));

    let tsx_source = "export function PriceTag(amount: number) {\n  const label = formatAmount(amount);\n  expect(label).toBe(\"ok\");\n  return <span>{label}</span>;\n}\n";
    let tsx_facts = reader
        .read_facts(Path::new("src/view.tsx"), tsx_source)
        .expect("tsx reads");
    let tsx_def = tsx_facts
        .definitions
        .iter()
        .find(|item| item.name == "PriceTag")
        .expect("tsx fn exists");
    assert!(tsx_def.has_assertion);
    assert_ne!(tsx_def.body_hash, 0);
    assert_eq!(tsx_def.end_line, 4);
    assert!(
        tsx_def
            .called_names
            .iter()
            .any(|name| name == "formatAmount")
    );

    let js_source = "class Invoice {\n  verifyTotal(amount) {\n    const total = calcTotal(amount);\n    expect(total).toBe(1);\n  }\n}\n";
    let js_facts = reader
        .read_facts(Path::new("src/invoice.js"), js_source)
        .expect("js reads");
    let js_def = js_facts
        .definitions
        .iter()
        .find(|item| item.name == "verifyTotal")
        .expect("js method exists");
    assert!(js_def.has_assertion);
    assert_ne!(js_def.body_hash, 0);
    assert_eq!(js_def.end_line, 4);
    assert!(js_def.called_names.iter().any(|name| name == "calcTotal"));

    let py_source =
        "def check_invoice(value):\n    total = calc_total(value)\n    assert total > 0\n";
    let py_facts = reader
        .read_facts(Path::new("src/invoice.py"), py_source)
        .expect("python reads");
    let py_def = py_facts
        .definitions
        .iter()
        .find(|item| item.name == "check_invoice")
        .expect("python def exists");
    assert!(py_def.has_assertion);
    assert_ne!(py_def.body_hash, 0);
    assert_eq!(py_def.end_line, 2);
    assert!(py_def.called_names.iter().any(|name| name == "calc_total"));

    let go_source = "package order\n\ntype Order struct {\n    Amount int\n}\n\ntype OrderAlias = Order\n\nfunc runNonTest(runner Runner) {\n    runner.Run(\"ignored\", func() { compute() })\n}\n\nfunc TestOrder(t *testing.T) {\n    t.Run(\"sub\", func(t *testing.T) {\n        got := compute()\n        if got == 0 {\n            t.Fatal(\"zero\")\n        }\n    })\n}\n";
    let go_facts = reader
        .read_facts(Path::new("order/order_test.go"), go_source)
        .expect("go reads");
    assert!(
        go_facts
            .definitions
            .iter()
            .any(|item| item.name == "Order" && item.kind == "struct" && item.body_hash != 0)
    );
    assert!(
        go_facts
            .definitions
            .iter()
            .any(|item| item.name == "Order" && item.kind == "type_spec" && item.body_hash != 0)
    );
    assert!(
        go_facts
            .definitions
            .iter()
            .any(|item| item.name == "OrderAlias"
                && item.kind == "type_alias"
                && item.body_hash != 0)
    );
    let go_test_def = go_facts
        .definitions
        .iter()
        .find(|item| item.name == "TestOrder")
        .expect("go test def exists");
    assert!(go_test_def.has_assertion);
    assert_ne!(go_test_def.body_hash, 0);
    assert!(
        go_test_def
            .called_names
            .iter()
            .any(|name| name == "compute")
    );
    let go_test_names: Vec<&str> = go_facts
        .tests
        .iter()
        .map(|test| test.name.as_str())
        .collect();
    assert!(go_test_names.contains(&"TestOrder"));
    assert!(go_test_names.contains(&"sub"));
    assert!(!go_test_names.contains(&"ignored"));

    let java_source = "class OrderCheck {\n    void verifyAmount(int actual) {\n        int expected = loadExpected();\n        assertEquals(expected, actual);\n    }\n}\n";
    let java_facts = reader
        .read_facts(Path::new("src/OrderCheck.java"), java_source)
        .expect("java reads");
    let java_def = java_facts
        .definitions
        .iter()
        .find(|item| item.name == "verifyAmount")
        .expect("java method exists");
    assert!(java_def.has_assertion);
    assert_ne!(java_def.body_hash, 0);
    assert!(
        java_def
            .called_names
            .iter()
            .any(|name| name == "loadExpected")
    );

    let dart_source = "void verifyOrder(int amount) {\n  final total = computeOrder(amount);\n  expect(total, 10);\n}\n";
    let dart_facts = reader
        .read_facts(Path::new("lib/order.dart"), dart_source)
        .expect("dart reads");
    let dart_def = dart_facts
        .definitions
        .iter()
        .find(|item| item.name == "verifyOrder")
        .expect("dart fn exists");
    assert!(dart_def.has_assertion);
    assert_ne!(dart_def.body_hash, 0);
    assert_eq!(dart_def.end_line, 3);
    assert!(
        dart_def
            .called_names
            .iter()
            .any(|name| name == "computeOrder")
    );

    let shared_range_source = "fn only_item() { assert_eq!(calc_one(), 1); }";
    let shared_facts = reader
        .read_facts(Path::new("src/only.rs"), shared_range_source)
        .expect("shared range rust reads");
    let only_def = shared_facts
        .definitions
        .iter()
        .find(|item| item.name == "only_item")
        .expect("only_item exists");
    assert!(only_def.has_assertion);
    assert_ne!(only_def.body_hash, 0);
    assert_eq!(only_def.end_line, 0);
    assert!(only_def.called_names.iter().any(|name| name == "calc_one"));

    let multiline_source = "#[inline]\npub fn\nmultiline_check(value: i64) {\n    assert_eq!(calc_two(value), 2);\n}\n";
    let multiline_facts = reader
        .read_facts(Path::new("src/multiline.rs"), multiline_source)
        .expect("multiline rust reads");
    let multiline_def = multiline_facts
        .definitions
        .iter()
        .find(|item| item.name == "multiline_check")
        .expect("multiline_check exists");
    assert_eq!(multiline_def.line, 2);
    assert_eq!(multiline_def.end_line, 4);
    assert!(multiline_def.has_assertion);
    assert_ne!(multiline_def.body_hash, 0);
    assert!(
        multiline_def
            .called_names
            .iter()
            .any(|name| name == "calc_two")
    );
}

#[test]
fn large_rust_file_extracts_definitions_and_summaries() {
    let reader = load_reader();
    let mut source =
        String::from("struct BigLedger {\n    entries: Vec<i64>,\n}\n\nimpl BigLedger {\n");
    for index in 0..200 {
        let method_name = format!("method_{index}");
        source.push_str(&format!(
            "    fn {method_name}(&mut self, value: i64) -> i64 {{\n"
        ));
        source.push_str("        let base = record_entry(value);\n");
        for step in 0..6 {
            source.push_str(&format!("        let v{step} = base + {step};\n"));
        }
        if index % 2 == 0 {
            source.push_str("        assert_eq!(v5, base + 5);\n");
        }
        source.push_str("        v5\n    }\n");
    }
    source.push_str(
        "}\n\nfn run_batch(input: i64) -> i64 {\n    let mut sum = record_entry(input);\n",
    );
    for step in 0..500 {
        source.push_str(&format!(
            "    if sum > {step} {{\n        sum += 1;\n    }}\n"
        ));
    }
    source.push_str("    sum\n}\n");
    assert!(source.lines().count() > 2500);

    let facts = reader
        .read_facts(Path::new("src/big_ledger.rs"), &source)
        .expect("large rust file reads");
    assert!(
        facts
            .definitions
            .iter()
            .any(|definition| definition.name == "BigLedger")
    );
    for index in 0..200 {
        let method_name = format!("method_{index}");
        let method = facts
            .definitions
            .iter()
            .find(|definition| definition.name == method_name)
            .expect("each method definition is extracted");
        assert_eq!(method.has_assertion, index % 2 == 0);
        assert_ne!(method.body_hash, 0);
        assert!(method.end_line > method.line);
        assert!(
            method
                .called_names
                .iter()
                .any(|name| name == "record_entry")
        );
    }
    let batch = facts
        .definitions
        .iter()
        .find(|definition| definition.name == "run_batch")
        .expect("run_batch definition is extracted");
    assert!(batch.end_line > batch.line + 400);
    assert_ne!(batch.body_hash, 0);
    assert!(!batch.has_assertion);
    assert!(batch.called_names.iter().any(|name| name == "record_entry"));
}
