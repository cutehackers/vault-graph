# 5. vg why

## id
5

## title
`vg why <file>[:<line>]`

## goal
Anyone can ask why a file or line has the promises it has and see who decided, the source and the superseded predecessors, without anything being written.

## units
D14, D15, D16, I1, I6, I7, F7, A13, A14

## files
- engine/crates/vg-verify/src/why.rs
- engine/crates/vg-verify/src/lib.rs (one-line `pub mod`/export only)
- engine/crates/vg-verify/tests/why.rs
- engine/crates/vg-cli/src/why.rs
- engine/crates/vg-cli/src/main.rs (one command)
- engine/crates/vg-cli/tests/why.rs

## blockers
1

## checks
- engine/crates/vg-verify/tests/why.rs
- engine/crates/vg-cli/tests/why.rs

## done-when
- [ ] `vg why <file>` prints Invariants, Decisions and Design relations in table order with no count limit. Each item shows block id, spec id, title, `by`, spec source path, plus `replaces` lines followed to the end of the chain.
- [ ] A file with nothing prints `No approved spec item is tied to <path>` and exits 0.
- [ ] `<file>:<line>` prints the enclosing definition name and blame commit short hash and subject. Relations whose `at` is that definition, and items of the spec with a Trace link on that commit, come first; the rest under "Other promises of this file".
- [ ] F7 cases (no git, uncommitted line, line outside any definition, line past end of file, unreadable file) each drop only their part and exit 0.
- [ ] The `.vg` file listing and contents are identical before and after a run (I6). It works with no model config (I1).
- [ ] No line numbers in output except the one the person gave (I7).
