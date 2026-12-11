# A trace link whose line left the code is a Drift warning, never removed, and the trace answers why code is the way it is

Status: Asked for by the user on 2026-12-11 (step 8 of the plan "vg 스펙 연결 구현 계획"). The spec is `docs/specs/2026-12-11-trace-drift-long-memory/spec.html`. The user left the open choices to the implementer, to be reported afterwards, and decided one at the spec gate: a link whose evidence moved to another file is not reported. Built.

## Decision

- `vg verify` and `vg doctor` judge every trace link of [0071](0071-trace-layer-on-the-configured-branch.md) against the working folder. Nothing in this decision writes, changes or deletes a trace file.
- A link has one of four states: `Alive`, `Drift`, `Past`, `Unchecked`. One function in `vg-verify` (`judge_trace_links`) gives the state. It takes the links, the Intent layer, a function that reads a file and a function that says whether a commit is an ancestor of `HEAD`. It loads no code reader and calls no model.
- `Drift` means the file of the link is missing or unreadable, or no line of it, trimmed, equals the evidence line. A changed indent keeps the link alive. One changed character is Drift. Whether the line is inside a comment is not looked at.
- Only a link whose item and place the Intent layer still promises is judged. The promised places are the ones the checks of [0069](0069-spec-checks-read-code-with-ast-grep.md) and [0070](0070-relations-are-checked-on-a-graph-of-resolved-imports.md) report on: each `at` value, `<from> <rel> <to>` of a design relation, `<block id> <title>` of an invariant. One piece of code makes these texts for the checks and for the judge. A link of a replaced item, of an item that is gone, or of a place the spec no longer names is `Past`. A person ends a link by replacing the spec item.
- A link that lost its line while another link of the same item and place is alive in another file is `Past`: the evidence moved (the user's choice at the spec gate).
- A link whose commit is not an ancestor of `HEAD` is `Unchecked`, asked once per commit with `git merge-base --is-ancestor`. Without git every link is judged. A link whose file is absolute or has `..` is `Unchecked` and the file is not read. Links of a spec whose intent file is broken are `Unchecked`, not `Past`.
- `vg verify` prints a `## Trace layer` section after the Intent section when a trace file exists: one line per Drift, `Drift\t<spec-id>:<block-id>\t<file>\t<recorded line> (commit <7 chars>)`, with `; <file> does not exist` for a missing file and ` | now: <line>` when the same item, place and file converge on another line today. It ends with `Trace layer: <n> links, <d> drift, <p> past, <u> unchecked`. The `Intent layer:` line, the failure count and the exit code do not change. `vg doctor` prints one warning with the count and the first three.
- The path table of [0068](0068-spec-items-reach-the-file-that-implements-them.md) gets a third path: the file of a promised trace link, for any kind of item. The cell carries the evidence line, the format number is 2, and the fingerprint includes the trace files. The file hook adds `recorded line: <line>` (120 characters at most) under the item. Only when it hands over such a line does it read the opened file, once, and add `recorded line is no longer in this file` when the line is gone. It does not read a file above 1 MB, and says nothing about a file it could not read. The limits of 5 items, 1200 characters and once per session stay.
- `vg trace show <file | spec-id:block-id>` prints the links of a file, or of an item and of every item it replaced, each with its state, line and commit. `vg trace places [--json]` prints concept, place, item and recorded line for every alive link, with `unmapped` for a file no concept owns. Both only read.
- `cargo xtask measure` adds 5,000 trace links to the file-open cases and checks that the recorded line is told. The limits stay at 10 ms in the median and 300 ms at worst.

## Why

The trace keeps what accepted code once showed. When the line goes, the fact that it was once there is still true and still useful, so the link stays and a person is told, as [0043](0043-fact-lifetime.md) does for a lost quote. A warning that could fail a build would fail on every refactor. Judging only what the spec still promises keeps the warning list short enough to read: a person who changed the design has already answered. Comparing line text needs no model and no parser, so `vg doctor` and the hook can use the same judgment.

Rejected: failing `vg verify` on Drift, removing or rewriting a link on Drift, Drift for links of replaced items (warnings nobody can turn off), reporting moved evidence as Drift, judging links of commits the branch does not have yet (false Drift on every branch behind the record branch), reading the opened file on every hook call, and a command that edits the trace by hand.

## Limits

- This stands on the trace of 0071. A change to the link fields or the key changes the judge and both commands.
- The trace is not committed, so a fresh clone and CI have no trace and see no Drift until `vg trace record` has run there. "Every lost line is reported" holds only in a clone that recorded.
- Only line text is compared. A line that also stands elsewhere in the file, or code wrapped in a block comment, keeps a link alive after the implementation is gone. How often this happens was not measured. The Intent section still reports the Absence.
- While the background recorder runs, links are judged against an old trace, so a signature change that was just merged can show as Drift once.
- The 1 MB limit of the hook is a guess. The time to fingerprint hundreds of trace files was not measured; the measure has one trace file with 5,000 links.
- The list of promised places is made without reading code. If one of the checks changes how it writes a place and the shared code does not, alive links turn `Past`. A test compares the two lists.
- A place that names only a file has no trace link (0071), so it is never judged.
- bake does not call `vg trace places` yet ([backlog 0021](../backlogs/0021-bake-specifier-calls-vg-trace-places.md)).
