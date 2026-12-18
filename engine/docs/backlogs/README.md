# Backlog

What is decided or wanted and not built. One file per item.

`ARCHITECTURE.md` has the short list under [Not built yet](../../ARCHITECTURE.md#not-built-yet). This folder adds, for each line of that list, why it matters and when it counts as done. The user sets the order. This folder does not rank the items.

## Items

| File | Item | Area | Status |
| --- | --- | --- | --- |
| [0001](0001-parent-term-judgment.md) | Parent term judgment | Frame | Open |
| [0002](0002-measured-thresholds-for-grouping-and-kind-judgment.md) | Measured thresholds for grouping and kind judgment | Frame | Open |
| [0003](0003-grouping-on-a-small-set-of-terms.md) | Grouping on a small set of terms | Frame | Done |
| [0004](0004-term-merging-with-gliner-relex.md) | Term merging with GLiNER-Relex | Build | Open |
| [0005](0005-editing-a-kind-or-a-relation-definition-in-the-viewer.md) | Editing a kind or a relation definition in the viewer | Viewer | Done |
| [0006](0006-taking-back-a-correction-that-is-not-the-latest.md) | Taking back a correction that is not the latest | Viewer | Done |
| [0007](0007-a-command-that-marks-one-fact-as-replacing-another.md) | A command that marks one fact as replacing another | Facts | Done |
| [0008](0008-finding-a-vault-page-that-describes-a-term-without-naming-it.md) | Finding a Vault page that describes a term without naming it | Vault | Done |
| [0009](0009-answer-checking-in-the-stop-hook.md) | Answer checking in the Stop hook | Verify | Open |
| [0010](0010-checking-with-the-remaining-rules-when-a-rule-file-is-broken.md) | Checking with the remaining rules when a rule file is broken | Verify | Open |
| [0011](0011-understanding-the-shell.md) | Understanding the shell | Verify | Open |
| [0012](0012-repairing-a-rule-block-mixed-by-a-merge.md) | Repairing a rule block mixed by a merge | Verify | Open |
| [0013](0013-a-shared-record-of-allow-once.md) | A shared record of allow once | Team | Open |
| [0014](0014-disk-cache-of-the-query-copy.md) | Disk cache of the query copy | Performance | Open |
| [0015](0015-the-first-published-release.md) | The first published release | Release | Open |
| [0016](0016-builds-for-other-platforms-and-a-homebrew-package.md) | Builds for other platforms and a Homebrew package | Release | Open |
| [0017](0017-a-run-with-codex-cli.md) | A run with Codex CLI | Tools | Open |
| [0018](0018-connecting-cursor.md) | Connecting Cursor | Tools | Open |
| [0019](0019-hooks-in-a-session-that-starts-in-a-subfolder.md) | Hooks in a session that starts in a subfolder | Tools | Open |
| [0020](0020-deleting-the-python-code-the-engine-replaces.md) | Deleting the Python code the engine replaces | Cleanup | Done |
| [0021](0021-bake-specifier-calls-vg-trace-places.md) | bake specifier calls vg trace places | Intent layer | Open |
| [0022](0022-bake-exports-work-and-passes-the-test-report.md) | bake exports work from task files and passes the test report | Intent layer | Open |
| [0023](0023-what-intent-reach-left-open.md) | What decisions 0075 and 0076 left open | Intent layer | Open |
| [0024](0024-linear-time-ast-definition-summaries.md) | Linear-time AST definition summaries (P0) | Performance | Done |
| [0025](0025-transitive-target-hash-and-plan-impact.md) | Transitive target hash and `--plan` impact (P1) | Verify | Done |
| [0026](0026-cross-file-test-helpers-and-scoped-tier1-reachability.md) | Cross-file test helpers and scoped Tier 1 reachability (P2) | Verify | Done |
| [0027](0027-structural-verify-transitive-links-and-test-module-exclusion.md) | Transitive `forbid_link` and test-module exclusion in `ast_forbid` (P3) | Verify | Done |
| [0028](0028-junit-test-report-freshness-check.md) | JUnit `--test-report` freshness check (P4) | Verify | Done |
| [0029](0029-document-extraction-command.md) | Document extraction command in vg-build | Build | Done |

## Status

| Status | Meaning |
| --- | --- |
| Open | Nobody works on it |
| In progress | A goal or a session works on it. The file names it under Notes |
| Done | Built and checked. `Closed by` holds the commit |
| Dropped | Decided against. `Closed by` holds the decision record |

## Keeping it current

- A new item takes the next number. A number is never used again and a file is never deleted.
- A new item copies [TEMPLATE.md](TEMPLATE.md) and gets one row in the table above.
- When work starts, set the status to In progress in the file and in the table.
- When an item is built, set the status to Done, write the commit in `Closed by`, and remove its line from Not built yet in `ARCHITECTURE.md`.
- When a line is added to Not built yet, add an item here in the same commit.
- `Done when` is a result a person can see or a test can hold. If it cannot be checked, rewrite it before starting.
- An item that needs a choice of the user says so in `Done when`. Ask before building it.
