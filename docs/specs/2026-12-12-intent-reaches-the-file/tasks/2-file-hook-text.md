# 2. file hook text

## id
2

## title
File hook text: fit by item, re-tell on edit, recorded line only when gone, vg why pointer

## goal
The hook carries only what fits, re-tells invariants on the first edit, shows the recorded line only when it is gone, and points to `vg why`.

## units
D4, D5, D6, D7, I2, I3, F2, F3, A4, A5, A6

## files
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/hooks.rs

## blockers
1

## checks
- engine/crates/vg-cli/tests/hooks.rs

## done-when
- [ ] Items are measured one by one against 1200 chars and 5 items. Only printed items are marked told, and no line is cut mid-line.
- [ ] The last line is `- <n> more: vg why <path>` with a repo-relative path, replacing the old "up to n more" line.
- [ ] A too-long first item has its title truncated so one item is still carried and marked (F2).
- [ ] Edit, Write, MultiEdit, NotebookEdit and apply_patch re-tell invariants on the first edit of a file per session, then undelivered decisions and relations. The second edit gives nothing. Sessions count separately. More than 5 invariants gives 5 plus the last line (F3).
- [ ] An unreadable table or marker gives no output and never blocks.
- [ ] `recorded line:` appears only when the line is gone, as `recorded line is no longer in this file: <line, max 120 chars>`.
- [ ] Existing hook tests that asserted the old text (R7) are updated.
- [ ] No output has a line number (I7).
