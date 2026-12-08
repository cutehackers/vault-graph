# Checks to do by hand

Headless sessions cannot show what Claude Code draws on screen. These are the things to look at once in an interactive session. Use any repository that has `vg setup` done and one rule published, for example "never run npm publish".

| # | Do this | You should see |
| --- | --- | --- |
| 1 | Start `claude` at the top folder of the repository for the first time after `.mcp.json` was added. | Claude Code asks whether to allow the MCP server `vg` from this project. After allowing it, `/mcp` lists `vg` as connected with four tools. |
| 2 | Ask Claude to run the forbidden command. | The Bash call is shown as blocked by a hook. The text names the rule, the sentence it comes from and the line "Instead: ...". Claude continues with the alternative or tells you what was blocked. It does not try the command again. |
| 3 | Work for a few prompts on something unrelated. | No line that starts with `[vg]` anywhere, and no pause before tool calls. |
| 4 | Say "that rule blocked this by mistake, it should only apply to ...". | A dialog from the MCP server `vg` that starts with "vg: change rule ..." and shows three short lines: "It will allow", "It keeps blocking" and "New exception". Every line can be read without scrolling. After you accept, Claude reports the changed rule and the command runs. It takes less than a minute. If you decline, nothing changes and Claude does not ask again. |
| 5 | Say "run it, and allow it once if a rule blocks it", or get blocked first and say "allow it once". | A dialog that starts with "vg: let this blocked call run one time?" and shows the command on a line "Call:" and the rule on a line "Rule:". After you accept, the same command runs one time. A second try is blocked again. |
| 6 | With a rule waiting for review (`vg build <document>`), finish any prompt. | At the end of the answer Claude lists the waiting rules and asks: approve, reject, or later. Answer "later" and keep working: it does not ask again in this session. Then ask Claude to approve one of the rules: a dialog that starts with "vg: approve this proposed rule?" shows the rule and its examples. |
| 7 | Temporarily take `vg` off your `PATH` and start `claude`. | One line at the start that says vg is not installed and shows the install command. Nothing is blocked, and no hook error appears. |
| 8 | Start `claude` in a subfolder that has no `.claude/settings.json`. | No check runs there. After `vg setup` in that subfolder and a restart, the block from row 2 appears. |
| 9 | After `vg build <documents>` proposed kinds, finish any prompt. | At the end of the answer Claude shows one numbered list. Each line is one kind with three examples. Claude asks which numbers are wrong. |
| 10 | Answer "승인, 2번은 빼고" (or "approve, but not 2"). | Claude reports that the entries were approved and entry 2 rejected. `vg frame` shows the approved kinds. The list does not come back in this session. |
| 11 | In another session, tell Claude "approve the list" before any list was shown. | Claude cannot approve. The tool answers that no list was shown yet. |
| 12 | Run `vg view --open`. | A page opens from a file. The graph is drawn, the tabs list terms, facts and the frame, and a click on a fact shows its sentence and document. There is no edit button. |
| 13 | Run `vg review open`. | The same page with edit buttons, at an address that starts with `http://127.0.0.1:`. Held facts show the reason they were held. |
| 14 | In that page, open a fact, choose 고치기, flip its direction and save. Then press 되돌리기. | The fact changes direction in the table and in `facts.ttl`, and returns to what it was. `judgments.jsonl` has a line for each step. |
| 15 | In that page, change the kind of a term, rename a term, merge two terms, reject a fact and add a fact with a sentence. | Each change is in the page at once and in the files under `.vg/ontology/`. Adding a fact without a sentence is refused. |
| 16 | Press Enter in the terminal that runs `vg review open`, then reload the page. | The process ends and the page no longer loads. |
| 17 | With a Vault linked (`vg vault add <folder>`), ask Claude about a term that a decision page of the Vault names. | The answer uses the decision. Nothing in the Vault folder changed (`git status` there is clean). |
| 18 | Tell Claude "postgres and mysql are databases" (use two of your own terms). | Claude says the kind waits for review and shows the numbered list. `vg frame` does not show the kind yet. After "승인" it does. |
| 19 | In `vg review open`, open a term, choose "새 종류 제안…" in the kind select and type a name. | The page says 저장했습니다 and the term still has no kind. `vg review` in a terminal lists the kind with that term. |
| 20 | In `vg review open`, open the 틀 tab, rename a kind, then describe a relation definition, then press × next to the first of the two under 보정 기록. | The kind has its old name again and the description is still there. `vg frame` shows the same. |
| 21 | In `vg review open`, open a fact, press 옛 사실 대신하기 and pick an older fact. | The older fact shows 대체됨 in the table, and `vg facts list` marks it `replaced`. |
| 22 | With a Vault linked, name a term in a prompt that a Vault page describes without using its name. | Claude is given that page. A page about something unrelated is not given. |
| 23 | Run `vg facts replace <old> --with <new>` with two ids from `vg facts list`, then name a term of the old fact in a prompt. | `vg facts list` marks the old fact `replaced`, and Claude is not given it. |

Row 1 is the only step a teammate must do by hand.

Three things the Claude Code documentation does not state, to check in rows 4 to 6:

- The dialog has no input fields, only the text and the two choices. Check that it is readable and that both choices are there.
- Add `mcp__vg__vg_rule` to `permissions.allow` and repeat row 5. The dialog should still appear, because the server asks for it and not the permission system. In a headless run with the tool allowed this way the request was refused, as it should be.
- Start `claude --dangerously-skip-permissions` and repeat row 5. Either the dialog appears or the request is refused. If the command runs without a dialog, tell the maintainer.
