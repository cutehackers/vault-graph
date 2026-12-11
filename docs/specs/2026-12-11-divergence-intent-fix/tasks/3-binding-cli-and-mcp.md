# 3. CLI and MCP surface for binding

## id
3

## title
Expose concept binding in vg review, the MCP tool and the Stop hook trigger

## goal
The user can say "3 is another spelling of payment" and the concept binds, so the frame check works (Intent, first point). Accepts A2. Confirm the guessed paths (graph.rs, main.rs) before writing.

## units
I1, F1, A2

## files
- engine/crates/vg-cli/src/graph.rs
- engine/crates/vg-cli/src/mcp.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/concept_binding.rs

## blockers
2

## checks
- engine/crates/vg-cli/tests/concept_binding.rs

## done-when
- [ ] `vg review approve --choose N=term:X` and the MCP `choose` pass through to vg-build.
- [ ] Words not in the recent prompts are rejected.
- [ ] `vg review unbind <concept>` removes the alias or created term and writes an undo line.
- [ ] After binding, the concept's new-link line leaves "Frame not checked", and the M-block check is not unchecked.
- [ ] A term with no kind gives the reason "has no kind".
- [ ] No model call in binding or listing.
- [ ] The Stop hook shows the list when only a concept line exists (D4 trigger; only this part of hooks.rs is touched).
