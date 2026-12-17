use std::path::Path;
use std::process::Command;

use anyhow::{Context as _, ensure};

const WAIVER_PREFIX: &str = "test-change:";

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct TestChanges {
    pub(crate) removed_tests: usize,
    pub(crate) added_tests: usize,
    pub(crate) removed_assertions: usize,
    pub(crate) added_assertions: usize,
    pub(crate) ignored_in: Vec<String>,
}

fn is_test_marker(line: &str) -> bool {
    ["#[test]", "#[tokio::test", "#[test_case"]
        .iter()
        .any(|marker| line.starts_with(marker))
}

fn is_assertion(line: &str) -> bool {
    ["assert!(", "assert_eq!(", "assert_ne!("]
        .iter()
        .any(|marker| line.starts_with(marker))
}

fn read_new_path(header: &str) -> Option<&str> {
    header.rsplit_once(" b/").map(|(_, path)| path)
}

pub(crate) fn parse_changes(diff: &str) -> TestChanges {
    let mut changes = TestChanges::default();
    let mut is_rust = false;
    let mut in_hunk = false;
    let mut file = String::new();
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            in_hunk = false;
            file = read_new_path(line).unwrap_or_default().to_owned();
            is_rust = file.ends_with(".rs");
            continue;
        }
        if line.starts_with("@@") {
            in_hunk = true;
            continue;
        }
        if !in_hunk || !is_rust {
            continue;
        }
        if let Some(removed) = line.strip_prefix('-') {
            let removed = removed.trim();
            changes.removed_tests += usize::from(is_test_marker(removed));
            changes.removed_assertions += usize::from(is_assertion(removed));
        } else if let Some(added) = line.strip_prefix('+') {
            let added = added.trim();
            changes.added_tests += usize::from(is_test_marker(added));
            changes.added_assertions += usize::from(is_assertion(added));
            if added.starts_with("#[ignore") {
                changes.ignored_in.push(file.clone());
            }
        }
    }
    changes
}

pub(crate) fn find_findings(changes: &TestChanges) -> Vec<String> {
    let mut findings = Vec::new();
    if changes.removed_tests > changes.added_tests {
        findings.push(format!(
            "{} tests were removed and {} were added",
            changes.removed_tests, changes.added_tests
        ));
    }
    if changes.removed_assertions > changes.added_assertions {
        findings.push(format!(
            "{} assertions were removed and {} were added",
            changes.removed_assertions, changes.added_assertions
        ));
    }
    for file in &changes.ignored_in {
        findings.push(format!("a test is ignored in {file}"));
    }
    findings
}

pub(crate) fn find_waiver(body: &str) -> Option<String> {
    body.lines().find_map(|line| {
        let line = line.trim();
        let prefix = line.get(..WAIVER_PREFIX.len())?;
        let reason = line.get(WAIVER_PREFIX.len()..)?.trim();
        (prefix.eq_ignore_ascii_case(WAIVER_PREFIX) && !reason.is_empty())
            .then(|| reason.to_owned())
    })
}

fn read_git(root: &Path, args: &[&str]) -> anyhow::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .context("cannot run git")?;
    ensure!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn check(root: &Path, base: &str, body: &str) -> anyhow::Result<()> {
    if base.is_empty()
        || read_git(root, &["cat-file", "-e", &format!("{base}^{{commit}}")]).is_err()
    {
        println!("weakening: skipped, there is no base commit to compare with");
        return Ok(());
    }
    let from = read_git(root, &["merge-base", base, "HEAD"])?;
    let diff = read_git(
        root,
        &[
            "diff",
            "--no-color",
            "--no-renames",
            "-U0",
            from.trim(),
            "--",
            "engine",
        ],
    )?;
    let findings = find_findings(&parse_changes(&diff));
    if findings.is_empty() {
        println!("weakening: no test was removed, ignored or loosened");
        return Ok(());
    }
    if let Some(reason) = find_waiver(body) {
        println!("weakening: waived by the pull request ({reason})");
        for finding in &findings {
            println!("  {finding}");
        }
        return Ok(());
    }
    anyhow::bail!(
        "test weakening check failed:\n{}\nIf this is intended, add a line `Test-Change: <reason>` to the pull request body.",
        findings.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_diff(file: &str, removed: &[&str], added: &[&str]) -> String {
        let mut diff =
            format!("diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -1 +1 @@\n");
        for line in removed {
            diff.push_str(&format!("-{line}\n"));
        }
        for line in added {
            diff.push_str(&format!("+{line}\n"));
        }
        diff
    }

    fn list_findings(diff: &str) -> Vec<String> {
        find_findings(&parse_changes(diff))
    }

    #[test]
    fn adding_tests_and_assertions_is_clean() {
        let diff = make_diff(
            "engine/crates/a/tests/x.rs",
            &[],
            &["#[test]", "    assert_eq!(1, 1);"],
        );
        assert_eq!(list_findings(&diff), Vec::<String>::new());
    }

    #[test]
    fn removing_a_test_fails() {
        let diff = make_diff("engine/crates/a/tests/x.rs", &["#[test]"], &[]);
        assert_eq!(list_findings(&diff).len(), 1);
    }

    #[test]
    fn moving_a_test_to_another_file_is_clean() {
        let diff = format!(
            "{}{}",
            make_diff("engine/crates/a/tests/x.rs", &["#[test]"], &[]),
            make_diff("engine/crates/a/tests/y.rs", &[], &["#[test]"])
        );
        assert_eq!(list_findings(&diff), Vec::<String>::new());
    }

    #[test]
    fn removing_an_assertion_fails() {
        let diff = make_diff(
            "engine/crates/a/tests/x.rs",
            &["    assert_eq!(a, b);", "    assert!(c);"],
            &["    assert!(c);"],
        );
        assert_eq!(list_findings(&diff).len(), 1);
    }

    #[test]
    fn loosening_an_assertion_into_a_plain_call_fails() {
        let diff = make_diff(
            "engine/crates/a/tests/x.rs",
            &["    assert_eq!(a, b);"],
            &["    let _ = a == b;"],
        );
        assert_eq!(list_findings(&diff).len(), 1);
    }

    #[test]
    fn ignoring_a_test_fails() {
        let diff = make_diff("engine/crates/a/tests/x.rs", &[], &["#[ignore]"]);
        let found = list_findings(&diff);
        assert_eq!(
            found,
            vec!["a test is ignored in engine/crates/a/tests/x.rs"]
        );
    }

    #[test]
    fn a_change_to_a_file_that_is_not_rust_is_not_judged() {
        let diff = make_diff("engine/docs/x.md", &["#[test]", "assert!(a)"], &[]);
        assert_eq!(list_findings(&diff), Vec::<String>::new());
    }

    #[test]
    fn a_diff_header_is_not_read_as_a_removed_line() {
        let diff = "diff --git a/engine/x.rs b/engine/x.rs\n--- a/engine/x.rs\n+++ b/engine/x.rs\n@@ -1 +1 @@\n-fn a() {}\n+fn b() {}\n";
        assert_eq!(parse_changes(diff), TestChanges::default());
    }

    #[test]
    fn a_waiver_needs_a_reason() {
        assert_eq!(
            find_waiver("text\nTest-Change: the feature was removed\n"),
            Some("the feature was removed".to_owned())
        );
        assert_eq!(find_waiver("test-change:   \n"), None);
        assert_eq!(find_waiver("no waiver here"), None);
        assert_eq!(find_waiver("  TEST-CHANGE: ok"), Some("ok".to_owned()));
    }
}
