# 0082. Approval fatigue reduction and PR-batch workflow

## Decision

1. **Risk-tiered proposal auto-publish (`[review]` in `config.toml`)**: Blocking or schema-mutating proposals (`Rule`, `RelationSchema`, `Kind`, `Merge`) always queue in `proposed/` for human approval. Two opt-in flags (`auto_publish_grounded_entities = false`, `auto_publish_fitting_facts = false`) allow quote-grounded `Entity` proposals (using already-published kinds) and `FrameVerdict::Fits` triple `Fact` proposals (between already-published entities) to publish immediately as `confirmed = false`, logging `auto_published` in `changes.jsonl` and recompiling `cache/graph.idx` for post-hoc opt-out review in `vg diff` / `vg review open`.
2. **Non-blocking Stop hook by default (`[hooks] stop_mode`)**: `stop_mode` supports `"digest"` (default), `"block"`, and `"off"`. In `"digest"` mode, the `stop` hook never emits `decision: "block"`; it emits a single non-blocking `systemMessage` count (for Claude Code; `{}` for Cursor) directing the user to `vg review open` or `vg diff` before PR. `"block"` preserves the interactive per-turn prompt; `"off"` suppresses `stop` output entirely.
3. **New-link noise reduction and viewer group bulk-settle (`[new_links]`, `POST /new-links/group`)**: `NewLinkPolicy` (`auto_detail_low_priority = true` by default, `auto_detail_inside_frame = false` opt-in) folds matching non-forbidden new links into `hidden` deterministically without writing fake `judgments.jsonl` lines. `forbidden = true` links are always evaluated first and still fail `vg verify` with exit code 1. The viewer `새 연결` tab adds a group-level `이 그룹 모두 구현 세부` action (`POST /new-links/group`) for non-forbidden groups.
4. **Opt-in `pre-push` git hook (`vg setup --git-hooks`)**: Installs an idempotent, marker-delimited `# >>> vg pre-push >>>` block into `git rev-parse --git-path hooks/pre-push` that runs `vg verify || exit 1` when `vg` is on `PATH`, preserving any existing team hook.

## Why

- Stopping every coding turn for non-blocking facts, entities, and `utility`/`shared` links causes approval fatigue and encourages developers to disable `vg` hooks.
- Keeping blocking items (`Rule`, `forbidden` relations, `Merge`) strictly human-approved preserves the core safety invariant while letting teams batch low-risk review at PR time.
- Running `vg verify` automatically on `git push` removes the need to remember manual verification before opening a PR.

## Consequences

- Default behavior shifts to non-blocking `"digest"` stop notices and automatic hiding of `utility`/`shared` new links; projects that prefer interactive per-turn prompts set `stop_mode = "block"` and `auto_detail_low_priority = false` in `.vg/config.toml`.
- `vg-verify` remains strictly read-only and deterministic; no model calls or external dependencies are added.
