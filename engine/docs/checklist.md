# Checks to do by hand

Headless sessions cannot show what Claude Code draws on screen. These are the things to look at once in an interactive session. Use any repository that has `vg setup` done and one rule published, for example "never run npm publish".

| # | Do this | You should see |
| --- | --- | --- |
| 1 | Start `claude` at the top folder of the repository for the first time after `.mcp.json` was added. | Claude Code asks whether to allow the MCP server `vg` from this project. After allowing it, `/mcp` lists `vg` as connected with four tools. |
| 2 | Ask Claude to run the forbidden command. | The Bash call is shown as blocked by a hook. The text names the rule, the sentence it comes from and the line "Instead: ...". Claude continues with the alternative or tells you what was blocked. It does not try the command again. |
| 3 | Work for a few prompts on something unrelated. | No line that starts with `[vg]` anywhere, and no pause before tool calls. |
| 4 | Say "that rule blocked this by mistake, it should only apply to ...". | Claude asks for permission to use `vg_rule` (once, if you allow it for the project), reports the narrowed rule, and the command runs. It takes less than a minute. |
| 5 | Get blocked again and say "allow it once". | The same command runs one time. A second try is blocked again. |
| 6 | With a rule waiting for review (`vg build <document>`), finish any prompt. | At the end of the answer Claude lists the waiting rules and asks: approve, reject, or later. Answer "later" and keep working: it does not ask again in this session. |
| 7 | Temporarily take `vg` off your `PATH` and start `claude`. | One line at the start that says vg is not installed and shows the install command. Nothing is blocked, and no hook error appears. |
| 8 | Start `claude` in a subfolder that has no `.claude/settings.json`. | No check runs there. After `vg setup` in that subfolder and a restart, the block from row 2 appears. |

Row 1 is the only step a teammate must do by hand. If the permission question of row 4 gets in the way, allow the `vg` tools once in the project settings.
