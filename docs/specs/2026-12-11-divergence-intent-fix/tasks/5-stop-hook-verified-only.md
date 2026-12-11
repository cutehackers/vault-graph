# 5. Stop hook only at a verified commit

## id
5

## title
Show the new-link list from the Stop hook only when code equals the verified commit

## goal
The new-link list appears only when current code equals the verified commit (Intent, third point). Accepts A6.

## units
D7, F4, F5, A6

## files
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/new_links.rs

## blockers
3, 4

## checks
- engine/crates/vg-cli/tests/new_links.rs

## done-when
- [ ] `tell_the_new_links` compares HEAD and the dirty state, using task 4's helper, before computing or setting the session mark.
- [ ] No record, a failed verify, a moved HEAD or changed code gives no output and no session mark, so the next Stop after a pass shows the list.
- [ ] A broken or missing record file exits 0 with no output, and it is not a hook failure or a doctor hint.
- [ ] Only `.vg` changes still show the list.
- [ ] `vg new-links`, `vg diff` and the viewer still show the list any time.
