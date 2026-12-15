# Checks to do by hand

Headless sessions cannot show what Claude Code draws on screen. Run through these once in an interactive session on a repository that has `vg setup` done and at least one published rule (for example "never run npm publish").

| # | Do this | You should see |
| --- | --- | --- |
| 1 | Start `claude` at the top folder of the repository after `.mcp.json` was added. | Claude Code asks whether to allow the MCP server `vg`. After allowing it, `/mcp` lists `vg` as connected with 6 tools (`vg_query`, `vg_propose`, `vg_state`, `vg_review`, `vg_rule`, `vg_intent_put`). |
| 2 | Ask Claude to run the forbidden command. | The Bash call is blocked by a hook. The message names the rule, its evidence quote, and "Instead: ...". Claude continues another way or reports the block in one line. |
| 3 | Ask Claude to run `echo "a; npm publish"`. | The command is allowed because `npm publish` is inside quotes. |
| 4 | Work for a few prompts on something unrelated. | No `[vg]` line appears and tool calls run without noticeable delay. |
| 5 | Say "that rule blocked this by mistake, it should only apply to ...". | An MCP dialog starts with "vg: change rule ..." showing "It will allow", "It keeps blocking", and "New exception". Accepting updates the rule and lets the command run; declining changes nothing. |
| 6 | Get blocked and say "allow it once". | A dialog starts with "vg: let this blocked call run one time?" showing "Call:" and "Rule:". Accepting lets that exact command run once; a second try is blocked again. |
| 7 | Ask Claude to analyze a project doc and propose rules/entities (`vg_propose`), then finish a prompt. | A non-blocking one-line digest (`Waiting for review before PR`) appears once at the end of the turn (or an interactive list when `[hooks] stop_mode = "block"` is set). Approving a rule opens a dialog starting with "vg: approve this proposed rule?". |
| 8 | Temporarily take `vg` off `PATH` and start `claude`. | One install notice appears at session start. Nothing is blocked and no hook error appears. |
| 9 | Start `claude` in a subfolder without `.claude/settings.json`. | No check runs there. After `vg setup` in that subfolder and a restart, row 2 blocks again. |
| 10 | With proposed kinds/relation schemas waiting, answer "승인, 2번은 빼고" (or "approve, but not 2"). | Claude calls `vg_review` `approve_batch`, approves the rest, rejects #2, and `vg frame` shows the approved kinds. |
| 11 | In a fresh session, tell Claude "approve the list" before any list was shown. | The tool refuses because no list was shown yet. |
| 12 | Run `vg view --open`. | A standalone HTML page opens showing the graph, entities (with aliases and code anchors), facts, frame (with parent kinds and forbidden relations), and new links. No edit buttons appear. |
| 13 | Run `vg review open`. | The same page opens with edit controls on `http://127.0.0.1:...`. Held facts display their hold reason. |
| 14 | In `vg review open`, edit a fact (flip its direction and save), then click 되돌리기. | The fact updates in the table and in `.vg/ontology/facts.jsonl`, then reverts cleanly. `judgments.jsonl` records both steps. |
| 15 | In `vg review open`, change an entity's kind, rename an entity, merge two entities, reject a fact, and add a fact with a quote. | Each change updates the page and `.vg/ontology/` immediately. Adding a fact without a quote is refused. |
| 16 | Press Enter in the terminal running `vg review open`, then reload the page. | The server stops and the page no longer loads. |
| 17 | With a Vault linked (`vg vault add <folder>`), ask Claude about an entity named in a Vault decision note. | The answer uses the Vault note. `git status` inside the Vault folder stays clean. |
| 18 | Tell Claude "postgres and mysql are databases". | Claude queues the kind via `vg_review` `propose_kind` and shows the numbered list. After you approve, `vg frame` lists `database`. |
| 19 | In `vg review open`, pick "새 타입 제안…" on an entity and enter a name. | The kind queues for review (`vg review` lists it) while the entity remains untyped until approved. |
| 20 | In `vg review open`, open the `스키마` tab, rename a kind, describe a relation schema, then click `×` next to the first correction under `수정 기록`. | The kind reverts to its old name while the description stays, and the nested schema view updates immediately. `vg frame` matches. |
| 21 | In `vg review open`, open a fact, click `이전 사실 대체`, and pick an older fact. | The older fact shows `대체됨` and `vg facts list` marks it `replaced`. |
| 22 | Run `vg facts replace <old> --with <new>`, then mention an entity from the old fact in a prompt. | `vg facts list` marks the old fact `replaced`, and Claude no longer receives it. |

Row 1 is the only step a teammate must do by hand.

Three interactive dialog invariants to verify in rows 5–7:

- The dialog has no free-text input fields, only the summary text and accept/decline choices.
- Even if `mcp__vg__vg_rule` is in `permissions.allow`, the dialog still appears because the MCP server initiates it (headless runs refuse it).
- Under `claude --dangerously-skip-permissions`, the dialog still appears or the request is refused. If it executes without a dialog, report a bug.
