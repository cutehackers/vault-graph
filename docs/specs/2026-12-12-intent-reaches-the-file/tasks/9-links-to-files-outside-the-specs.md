# 9. new links to files outside the specs

## id
9

## title
A spec concept's new arrow to a code file outside every spec is a new link named by the path

## goal
A project that has just started with one spec sees the structure its branch adds outside that spec, and reads files of a commit through one git process.

## units
D25, A22

## files
- engine/crates/vg-verify/src/new_links.rs
- engine/crates/vg-verify/src/new_link_review.rs
- engine/crates/vg-verify/tests/new_links.rs
- engine/crates/vg-verify/tests/new_link_review.rs
- engine/crates/vg-verify/tests/intent_check.rs
- engine/crates/vg-verify/tests/code_facts_memo.rs
- engine/crates/vg-verify/src/code_facts/ast_grep.rs
- engine/crates/vg-cli/src/code_reader.rs
- engine/crates/vg-cli/src/intent.rs
- engine/crates/vg-cli/src/trace.rs
- engine/crates/vg-cli/src/new_links.rs
- engine/crates/vg-cli/src/git_blobs.rs
- engine/crates/vg-cli/src/trace_git.rs
- engine/crates/vg-cli/src/main.rs

## blockers
8

## checks
- engine/crates/vg-verify/tests/new_links.rs (A22)
- engine/crates/vg-verify/tests/new_link_review.rs (A22)
- engine/crates/vg-verify/tests/intent_check.rs (A22)

## done-when
- [ ] `vg new-links` in a project with one spec lists `<concept> -> <path>` for a new import of a code file no spec names.
- [ ] A new test file that imports a spec file gives no line.
- [ ] `vg verify` on this repository exits 0 with no Absence.
