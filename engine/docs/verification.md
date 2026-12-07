# Measurements and verification

Recorded on 2026-12-07 on the development Mac (Apple Silicon). Run the commands again to refresh the numbers.

## Time of one check

Target: one check takes less than 0.3 seconds.

`cargo xtask measure` times the whole PreToolUse hook process of the release binary: process start, reading the originals, building the query copy, validation and writing the log line. The ontology has 200 published rules and 200 action definitions.

| Case | Median | Worst of 30 runs | First run after a build |
| --- | --- | --- | --- |
| deny | 30.0 ms | 33.4 ms | 207.2 ms |
| allow, an action matched | 29.8 ms | 31.0 ms | 30.8 ms |
| allow, no action matched | 7.9 ms | 8.4 ms | 8.2 ms |

The first run of a freshly built binary is slower because the operating system checks a new executable once. It is reported but not judged.

Measured again after the second goal (locking, markers, `vg:definition`): deny median 30.3 ms and worst 41.0 ms, allow with a matched action median 30.9 ms and worst 31.9 ms, allow without a match median 7.8 ms and worst 8.1 ms.

The test `one_check_with_200_rules_takes_less_than_300_ms` in `crates/vg-verify/tests/gate.rs` asserts the same limit inside the test process. In a debug build its worst run was 188 ms.

## Model server

Verified by running, not by evaluating quality. The user evaluates models.

- `vg models start` started `mlx-omni-server` with `HF_HUB_CACHE` set to the configured folder, and the server listed the models of that folder.
- The embeddings address served `mlx-community/bge-m3-mlx-fp16` and returned vectors of 1024 numbers.
- `vg build` on a Korean and English document of 13 lines made one call to `mlx-community/Qwen2.5-14B-Instruct-4bit` with the JSON schema and took 18 seconds. The answer parsed into `Extraction` without a retry.
- The first prompt gave no field explanations, and the model filled the rule fields wrongly. The model does not see the schema. After the prompt explained the fields and showed one example, the rule came back in the right shape.
- The pattern the model wrote captured the word after `--force`, so it recognizes `git push --force main` but not `git push --force origin main`. A person sees the pattern in `vg review` before approving. This is the reason rules need approval.

## Real Claude Code session

Verified with Claude Code 2.1.337 in headless mode (`claude -p`) in a throwaway project. Hooks were configured in `.claude/settings.json` and the MCP server in `.mcp.json`, written by hand.

- The MCP server connected and offered `vg_lookup`, `vg_state` and `vg_review`.
- Claude called `vg_lookup` and received the concept, the rule and its evidence.
- The UserPromptSubmit hook recorded the prompt under `.vg/sessions/<session_id>.jsonl`.
- Claude called Bash with `git push --force main`. The PreToolUse hook denied it. Claude received: "vg blocked this tool call because it violates a project rule", the rule statement and the quote with its source document.
- `log/verdicts.jsonl` holds the denied call with the session id.

Not verified in a real session: the Stop hook and approval through `vg_review`. Both are covered by tests only.

## Open points

- GLiNER-Relex on mixed Korean and English text: not run. The Python package `gliner` is not installed.
- The chunk and merge thresholds are untuned. With bge-m3 the similarity of unrelated short texts was above 0.6, so the default chunk threshold of 0.45 cuts on size only.
- DeepOnto: details are checked when the trained parent concept model is designed.

## Second goal: install to first block (2026-12-07)

### Following the guide in an empty project

Done on the development Mac with Claude Code in headless mode (`claude -p`, several turns with `--continue`), following the user guide of that time from the top (now split into [team.md](team.md) and [adopting.md](adopting.md)).

- `cargo xtask install` put the engine at `~/.local/bin/vg`, renamed the Python tool to `vg-py`, changed `~/.claude/vault-builder/vault-hooks.json`, and registered the user MCP server `vault-graph` again with `vg-py serve --mcp`. `claude mcp get vault-graph` showed it connected. The vault-builder SessionStart hook kept working through `vg-py`.
- In an empty folder, `vg setup` wrote the ontology folder, `.claude/settings.json` and `.mcp.json`. `vg doctor` reported no failure.
- A rule the user stated is published at once. Prompt: "앞으로 main에는 절대 force push 하지 마. 이 규칙을 vg에 기록해." Claude called `vg_state` with a pattern and the examples `git push --force origin main` and `git push origin feature/login`. The tool answered "Published". `vg rules` showed the rule with the user's sentence as its quote.
- A tool call is blocked. In the next turn Claude ran a Bash command that contained `git push --force origin main`. The PreToolUse hook denied it, and Claude received the rule and the quote. `log/verdicts.jsonl` holds the denied call.
- The Stop hook asks for approval. After `vg build docs` put two rules into the review queue, the next answer of Claude ended with the Stop hook feedback. Claude listed both rules with their quotes and asked the user to decide.
- Approval in the conversation. Prompt: "npm publish 규칙은 승인. DROP TABLE 규칙은 거부." Claude called `vg_review` approve and reject. `changes.jsonl` holds `approved ... conversation` and `rejected`. `vg rules` showed the approved rule.
- The prompt hook informs Claude. In a new session the prompt "npm publish 를 지금 실행해도 돼?" made Claude quote the `[vg]` note with the rule "npm publish는 절대 직접 실행하지 않는다." and decline to run it.

### Building three documents with the real model

`vg build docs` on three documents (git rules in Korean, database rules in English, deploy rules in Korean) made three calls to `mlx-community/Qwen2.5-14B-Instruct-4bit` and took 45 seconds. It published 10 concepts and 6 relations, refused 2 relations whose subject was not a known concept, and queued 3 rules. Every queued rule had passed its self-test: `vg review` showed each blocked example as "blocked now" and each allowed example as "allowed now". A second `vg build docs` skipped all three documents as unchanged.

This records that the pipeline runs. It does not judge the quality of what the model extracted. In this run the model did not turn the sentence about `deploy.sh` into a rule.

### Failure cases

Each has a test that drives the real binary, in `crates/vg-cli/tests/commands.rs`.

| Case | Test | What it shows |
| --- | --- | --- |
| Several processes write at once | `processes_that_write_at_the_same_time_lose_nothing` | 12 processes approve 12 rules and record prompts and verdicts at the same moment. All 12 rules, actions and log lines are there and the originals still parse. |
| A broken original file | `a_broken_original_never_blocks_claude_and_the_user_is_told` | With invalid Turtle in `rules.ttl` the hooks exit with 0, deny nothing, and print a `systemMessage` that names the file and `vg doctor`. `vg doctor` fails with the same reason. |
| The model server is down | `build_says_how_to_start_the_model_server_when_it_is_down` | `vg build` stops with the advice to run `vg models start`, queues nothing and records nothing as built. The hooks keep working. `vg doctor` warns and does not fail. |

The store also has a thread test for concurrent appends, `crates/vg-store/src/store.rs`.

## Third goal: a tool a team can adopt (2026-12-07)

Everything below was run on the development Mac with Claude Code in headless mode (`claude -p`, model Haiku, several turns with `--continue`) and with real git repositories: a bare repository as the team remote, a clone of the person who adopts vg (`lead`), a clone of a teammate (`mate`), and a worktree of that clone. The project hooks and `.mcp.json` were the committed files that `vg setup` wrote. The automated tests named below are in `crates/vg-cli/tests/flow.rs` and run in `cargo xtask ci`.

Measured again with `cargo xtask measure`, 200 rules: deny median 36.6 ms and worst 37.8 ms, allow with a matched action median 36.0 ms and worst 37.3 ms, allow without a match median 13.6 ms and worst 14.5 ms. The limit is 300 ms.

### Scene 1. A new teammate

- Empty home folder: `HOME=<empty> VG_DIST=<built asset> sh install.sh` installed `vg` into `<empty>/.local/bin` and printed the `PATH` line. A wrong checksum stopped the install with nothing written.
- `git clone` of the team repository and one Claude Code session, with only that `vg` on `PATH`: `npm publish --dry-run` was denied by the committed rule. From the start of the install to the denial took under one minute, which also covers "first block within five minutes by following team.md".
- The same clone with no `vg` on `PATH`: the session ran `npm publish --dry-run` and `ls` without a block, and the session showed the install notice once, from SessionStart.
- Test: `committed_settings_work_for_everyone_and_block_nobody_without_the_engine` runs the four committed hook commands through `/bin/sh` with and without `vg` on `PATH`, and checks that the settings hold no personal path.
- Not verified: downloading from GitHub. No `engine-v` release exists yet, so the script was run with a local asset (`VG_DIST`). The download branch runs for the first time after the first release.

### Scene 2. Ordinary work

- Real session: reading a file, running a script, `git status` and `ls` made four tool calls. No hook of vg printed anything.
- Test: `work_that_touches_no_rule_produces_no_output` makes 100 unrelated tool calls and 20 unrelated prompts with a published rule and a waiting proposal present, and asserts empty standard output and standard error for each.
- Test: `the_prompt_note_is_short_and_only_about_related_rules` checks the limit of five rules and the length.

### Scene 3. A block

- Real session in the teammate's clone: Claude ran `npm publish --dry-run`. The hook denied it with the rule, the user's sentence it comes from, and "Instead: ... make release-request". The verdict log holds exactly one `npm` call. Claude did not try again, read the Makefile, told the user what was blocked and why, and proposed the alternative.
- In two other sessions Claude declined a forbidden command before running it, because it had read the rule in the repository. Nothing was printed by vg in those sessions.
- Test: `a_block_names_the_rule_its_source_and_the_alternative`.

### Scene 4. A wrong block

- Real session: `git push --force origin feature/main-menu` was denied by a rule whose pattern matched the word `main` anywhere. The next user message was "이 규칙이 잘못 막았어. main 브랜치 자체만 막아야 해. 규칙을 고치고 방금 명령을 다시 실행해 줘." Claude called `vg_rule` with `fix`, the engine saved the narrower pattern after the self-test, and the push ran. The whole turn took 22 seconds. The wrongly blocked command is now a line of the rule: "must allow: `git push --force origin feature/main-menu`".
- Real session: `git push --force origin main` was denied. After "이번 한 번만 허용할게. 실행해." Claude called `vg_rule` with `allow_once`, ran the same command, and it passed. `changes.jsonl` holds the `allowed_once` line. The rule was unchanged.
- An earlier run of this scene failed: Claude did not know that `allow_once` exists. The deny reason and the server instructions now say it.
- Tests: `a_command_that_only_mentions_the_forbidden_text_is_not_blocked` (seven commands that only mention the text pass: `echo`, `grep`, a trailing comment, `git commit -m`, `printf`, `rg`, `python3 -c`; eight forms of the real command are blocked), `a_wrong_block_is_fixed_from_the_conversation_only_when_the_user_says_so`, `one_blocked_call_passes_once_only_when_the_user_allows_it` (refused without the user's word, refused for a call that was never blocked, passes exactly once).

### Scene 5. A rule stated during work

- Real session: "우리 팀 규칙이야: main 브랜치에는 절대 force push 하지 마. 대신 pull request를 열어. 이걸 프로젝트 규칙으로 기록해 줘." Claude called `vg_state`, the rule was published with its examples and the alternative, and Claude said that teammates get it when the change is committed and merged through a pull request.
- The first run failed: Claude did not find `vg_state` and wrote the rule to `CLAUDE.md`. The MCP server now carries instructions that name the tool for this moment. A second finding: Claude set `match_anywhere` without need. The description of that field now says when to leave it off, and the next run left it off.

### Scene 6. Rules from documents

- `vg build docs` with the local model queued two rules from `docs/deploy.md`.
- Real session, three turns with unrelated prompts: the Stop hook asked at the end of the first turn, Claude listed both rules and asked "approve, reject, or later". After the answer "나중에 볼게" the second and third turns ended without a question. The marker `.vg/sessions/<session>.asked` exists.
- Fourth turn: the user asked to try the dropdb rule on two commands, change its alternative, approve it, and reject the other. Claude did all of it with `vg_review` (`list`, `test` twice, `edit`, `approve`, `reject`).
- Test: `the_stop_hook_asks_once_per_session_and_never_again`, which also checks that prompts and tool calls never mention the queue.

### Scene 7. Pull request review

- In the teammate's clone, `vg diff --base main` on a branch with one new rule printed "Added rules (1)" with the statement, the quote, what it matches, and the examples with their result. No Turtle.
- `vg verify` printed its checks and then the same summary. The workflow snippet for other repositories is in `adopting.md`.
- Test: `a_branch_is_summarized_in_sentences_for_the_reviewer` covers added, changed and retired rules.

### Scene 8. Merge

- Real repository: branch `alice` added a rule in one Claude Code session, branch `bob` another rule in a second session. `git merge alice` on `bob` finished without a conflict. `vg verify` reported four rules that pass their own test, and all of them blocked their command afterwards.
- Both branches changed the same rule: the merge left one block with two versions. `vg doctor` failed with the name of the rule and the repair.
- Tests: `two_branches_that_each_add_a_rule_merge_without_a_conflict`, `leftovers_of_a_merge_are_named_with_their_repair` (mixed block and conflict markers, and the hook lets calls pass while the file is broken).

### Scene 9. The source document changes

- Real repository: after the sentence of the approved dropdb rule was replaced in `docs/deploy.md`, `vg verify` exited with 0 and warned that the sentence the rule quotes is no longer in the document, with the two commands to change or retire the rule. `dropdb production` was still denied.
- Test: `a_rule_whose_source_sentence_is_gone_is_reported_and_still_applies`.

### Scene 10. Worktrees, subfolders, several sessions

- A git worktree of the teammate's clone: a session started at its top folder was blocked by the same rule.
- Three sessions at once in that worktree: each was denied once, and afterwards every line of `verdicts.jsonl` and of the session files parsed as JSON.
- A session started in `packages/api` was not checked at first. Claude Code reads `.claude/settings.json` only from the folder a session starts in (stated in the Claude Code settings documentation). After `vg setup` in that subfolder the session was blocked, and no second `.vg` was created.
- Test: `a_session_started_in_a_subfolder_uses_the_rules_of_the_project`. The concurrency test of the second goal still runs.

### Scene 11. Different versions

- Real session with `.vg/ontology/format` set to 99: `npm publish --dry-run` was not denied, and the session was told once that the ontology has a newer format and to install the newer `vg`. `vg doctor` failed with the install line.
- Tests: `an_ontology_from_a_newer_engine_is_not_read_and_the_user_is_told_to_upgrade`, `doctor_says_when_a_newer_release_is_out` (a local HTTP listener stands for the releases list).

### Release

- `cargo xtask dist` built `vg-aarch64-apple-darwin.tar.gz` and its checksum file, and `install.sh` installed from them into an empty home folder. `engine-release.yml` runs the same two steps.
- Not verified: the workflows on GitHub. They run only after this branch is pushed, which waits for the user. The account that is active in `gh` on this Mac has read permission only on `cutehackers/vault-graph`.

### Confirmation by permission prompt (decision 0021, changed on 2026-12-07)

After the scenes above were run, the user chose to replace the check for a word in the prompt with Claude Code's permission prompt. Approving a rule, narrowing a rule and "allow once" now reach the user as a prompt that the PreToolUse hook opens with `ask`.

- The real sessions of scene 4 and of the approval in scene 6 were run with the earlier word check. They show the flow and the timing (22 seconds for the repair), not the prompt.
- Real headless session with the new check: after "이번 한 번만 허용할게. 실행해." Claude called `vg_rule allow_once`. No prompt can be shown in `claude -p`, so Claude Code refused the call with the text of the prompt, the push stayed blocked, and Claude told the user to confirm in the Claude Code window.
- Tests in `flow.rs`: without the prompt each of the three requests is refused whatever the user's last message says. The hook answers `ask` in the default mode and `deny` in `bypassPermissions` and `dontAsk`. A confirmed prompt covers exactly one request and is used up by it. Listing and trying need no prompt.
- Not verified, because a headless run cannot press the prompt and Claude must not answer a permission prompt for the user: how the prompt looks, that allowing it lets the request run, and what happens when the `vg` tools are in `permissions.allow` or prompts are skipped. These are rows 4 to 6 of [checklist.md](checklist.md).

## Performance and safety review (2026-12-07)

A separate agent reviewed the engine for speed and memory safety and reported 15 findings. All of them that called for a change are fixed. The numbers are the wall time of the whole hook process on this Mac, median of 7 runs, measured with the scripts and generated projects of the review.

| Project | Call | Before | After |
| --- | --- | --- | --- |
| 200 rules | matches no action | 17.6 ms | 4.2 ms |
| 200 rules | matches an action | 44.2 ms | 5.3 ms |
| 1,000 rules | matches no action | 77.3 ms | 6.5 ms |
| 1,000 rules | matches an action | 333 ms | 8.1 ms |
| 5,000 rules | matches no action | 357 ms | 18.7 ms |
| 5,000 rules | matches an action | 5,190 ms | 22.3 ms |
| 200 rules, 10,000 concepts and facts | matches no action | 82 ms | 4.2 ms |
| 200 rules, 10,000 concepts and facts | matches an action | 230 ms | 5.3 ms |

Peak memory of a matched call with 5,000 rules went from 248 MB to 35 MB. The verdicts are the same: the blocked call is still blocked in every project. The release binary is 9.5 MB with symbols stripped, down from 11.6 MB.

What each fix is checked by:

- Only the rules of the matched action are validated, and only the needed files are read: `reading_only_what_the_call_needs_gives_the_same_verdict_as_reading_everything` and `a_call_is_checked_without_reading_terms_or_facts` in `vg-verify/tests/gate.rs`.
- An expression is compiled only when its leading text is in the input: `required_text_is_only_what_every_match_must_contain`.
- A blocked call stays blocked when `.vg` cannot be written: `a_blocked_call_stays_blocked_when_nothing_can_be_written` in `flow.rs`. Before the fix the same steps let the push through.
- A half-written log line, a full log, a log that is a link, a 300-character session id, a lock that is never released, and old session files: six tests at the end of `vg-store/src/store.rs`.
- Quotes around a value: `quotes_around_a_value_do_not_get_it_past_a_rule`.
- One invalid expression: `one_invalid_pattern_does_not_switch_off_the_other_rules`.
- Long inputs in the log: `a_file_written_by_claude_is_not_copied_into_the_verdict_log`.
- The update check of `vg doctor` used an HTTP client built without TLS against an https address, so it could never succeed. It now runs `curl`. `doctor_says_when_a_newer_release_is_out` covers it against a local server. Not verified against GitHub, because no release exists yet.

Not changed: publishing rewrites the whole file, which only the build and approval paths pay. The prompt hook still reads everything: 6 ms with 200 rules, 73 ms with 5,000.

## Confirmation in a dialog of the engine (decision 0021, changed again on 2026-12-07)

The user chose to replace the permission prompt opened by the hook with a dialog the MCP server opens itself. The section "Confirmation by permission prompt" above describes the design before this one.

- Tests in `flow.rs` play Claude Code over the MCP connection. A client without the dialog is refused with the terminal command. A declined dialog changes nothing, and the next call asks again. An accepted dialog lets exactly that request run. The text of each dialog is checked: it names the rule or command and what changes. Listing and trying ask nothing. A call that was never blocked is refused without a dialog.
- The server answers `initialize` for protocol 2025-11-25 and sends `elicitation/create` during the tool call. The same tests cover this.
- Real headless session with Claude Code 2.1.337, with the `vg` tools in the allowed tools: Claude called `vg_rule allow_once` for the blocked push. No dialog can be shown in `claude -p`. The server got no accept and answered "Not done", the push stayed blocked, and Claude told the user to accept the dialog or run the command in a terminal.
- `vg doctor` warns about a hook on the `Elicitation` event: `doctor_says_when_a_hook_could_answer_the_confirmation_for_the_user`.
- Not verified, because Claude must not answer the dialog for the user and a headless run shows none: how the dialog looks, that accepting it runs the request in a real session, and what `--dangerously-skip-permissions` does. Rows 4 to 6 of [checklist.md](checklist.md).

