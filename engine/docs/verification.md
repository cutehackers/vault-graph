# Measurements and verification

Recorded from 2026-12-07 to 2026-12-08 on the development Mac (Apple Silicon). Run the commands again to refresh the numbers.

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

### Opening a file with 10,000 memories (2026-12-09)

Target: the median of a `Read` stays at or under 10 ms, and no run takes 300 ms ([decision 0065](decisions/0065-file-hook-reads-a-path-index.md)). `cargo xtask measure` builds a project with 5,000 terms and 5,000 facts, writes `cache/file-index` with the session-start hook, and times the PreToolUse hook of a `Read`, process start included.

| Case | Median | Worst of 30 runs |
| --- | --- | --- |
| nothing named | 4.2 ms | 4.4 ms |
| first told | 4.3 ms | 4.6 ms |
| already told | 4.2 ms | 4.6 ms |

A second run by the reviewer gave 4.1, 4.3 and 4.1 ms medians.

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

Not verified in this first session: the Stop hook and approval through `vg_review`. Later sessions ran both, see the third goal, scene 6, and the fourth goal, scene 3.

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

- `cargo xtask dist` built `vg-aarch64-apple-darwin.tar.gz` and its checksum file, and `install.sh` installed from them into an empty home folder. `ci.yml` and `release.yml` run the same two steps.
- A proposal file made before the engine dropped the full stop at the end of an id was not found by `vg_review`, as the user saw in a real session on 2026-12-08. A proposal is now found by the id inside the file when the file name differs (`a_proposal_in_a_file_with_another_name_is_found_by_its_id`).
- The workflows on GitHub, 2026-12-08: `ci` passed on pull request 53 and on `main`. The first run failed in two seconds because the runner `macos-14` is no longer offered, and the second because two tests needed a `vg` installed on the machine. Both are fixed. `release` with version `0.1.0` passed every step and created the tag `engine-v0.1.0` and the release with the asset and its checksum.
- The install line on this Mac: `install.sh` downloaded `0.1.0`, the checksum matched, and `vg --version` says `vg 0.1.0`. `vg doctor` reports that `vg` on `PATH` is this engine, and the installed binary blocked `echo a && npm  publish` in the test project.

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


## Fourth goal: the knowledge graph (2026-12-07)

Everything below was run on the development Mac with the real model server (`mlx-omni-server`, Qwen2.5-14B-Instruct-4bit and bge-m3, started with `vg models start`), with Claude Code 2.1.337 in headless mode (`claude -p`, model Haiku, `--continue` for a second turn), and with the real Vault at `$HOME/vaults/vault-graph`. Two throwaway projects were used. `scene` holds three real documents of this engine (`docs/team.md` and decisions 0010, 0013 and 0030) and four short documents about services, data stores and teams written for the run. `big` holds `ARCHITECTURE.md` and `docs/adopting.md`.

The model was not evaluated. What it got wrong is written down where it showed.

### Scene 1. A build extracts terms, relations and facts

`vg build` in `scene` published 4 terms and 3 facts from the services document, each fact with its three parts, the sentence and the document:

```text
[invoice-service-reads-postgres] invoice service reads postgres
    quote: "The invoice service reads pg." (docs/services.md)
    since 2026-12-07
```

The model merged `pg` into `postgres` as an alias. From decision 0013 it took the section headings as terms ("Status", "Decision", "Why") and published three facts such as "Decision is part of Status". They pass every check of the engine, because the quotes are in the document and the terms have no kind. This is the case the viewer is for.

`big`: 82 terms from the two large documents, 0 facts. Every relation was refused, most because the quote was not in the text.

Three defects showed in this scene and were fixed.

- The model answered with no terms at all. Renaming `concepts` to `terms` had moved the field behind `relations` in the JSON schema, which was sorted by name, and the model fills the fields in schema order. The schema now keeps the order of the type, and a test checks that `terms` comes first.
- A build of a document with several chunks failed with "Connection reset by peer" at the first embedding request after the chat requests. The embedding connection had been idle for minutes and the server had closed it. The engine no longer keeps idle connections. `ARCHITECTURE.md` (8 chunks) then built.
- The model sometimes gives a term an empty quote and the relation next to it a good one. The term then takes the quote of a relation that names it. A test covers it.

### Scene 2. The first kinds are proposed without anyone writing a line

Nobody touched `frame.ttl`. After the build of `scene`, `vg review` showed:

```text
  1. kind service: A service is a component or system that performs a specific function, such as handling billing or generating invoices. e.g. billing-api, invoice service
  2. kind model: A trained decision model is a type of model that makes decisions based on recorded judgments, ... e.g. Decision, trained decision model
```

In `big`, 12 kinds were proposed from 82 terms, for example `file` (14 terms), `layer`, `step`, `option`, `tool`, `test`. Some are weak: `option` held "engine" and "--force".

Later builds judged new terms against the approved kinds. `report-api` got `service` without a question because both models agreed. `mysql`, `redis` and three team names went to the review list because the models differed. Two judgments were wrong and silent: both models put `sqlite`, `mariadb` and `infra team` under `service`.

Not working well: with 12 terms without a kind in `scene`, five of them data stores, no group formed for the data stores. Removing the mean vector removes what the largest group shares when the set is small. The thresholds are not tuned. Changed later: a small set is grouped by pairs, see the section of 2026-12-08 on small sets.

### Scene 3. Review of the list in one sentence

The session was headless, so the two prompts were typed by the agent that ran the check, standing in for the user. A person answering the list in an interactive session is row 10 of [checklist.md](checklist.md). In a real session in `scene`, the first prompt was an ordinary question. At the end of the answer the Stop hook gave Claude the numbered list, and Claude showed both kinds with their examples and said that approving all is the default. The second turn was the single sentence "승인, 2번은 빼고". Claude called `vg_review` with `approve_batch`, `words: "승인, 2번은 빼고"` and `except: [2]`. The engine answered "Approved 1, rejected 1". `vg frame` showed the kind `service`, the list was empty, and `judgments.jsonl` held `kind_approved service` and `kind_rejected model`, both by `conversation`. The kind `model` was not proposed again in later builds of `scene`.

Typed by the user (2026-12-08): in an interactive session in the project `viewcheck`, the agent typed the question "ledger-api는 어떤 데이터베이스를 쓰나요?". After the answer the Stop hook gave the list once, with two differing judgments: the kind of `databases` and the kind of `cockroachdb`. The user then typed "승인, 2번만 빼고" in that session. Claude called `vg_review` with `approve_batch`, `words: "승인, 2번만 빼고"` and `except: [2]`. `judgments.jsonl` got two lines by `conversation`: `kind_chosen databases` with the answer of the large model (`none`), and `kind_chosen cockroachdb` with `none` because it was left out. `.vg/ontology/proposed/` was empty afterwards. The first try of this check ran the `vg` 0.0.0 found on PATH, which answered "The check did not run, so nothing is being blocked" because it cannot read `kind_choice`. The session was started again with the current build first on PATH.

In the terminal: `vg review approve --all` approved the differing judgments, and it refused with "no list was shown yet" when `vg review` had not been run first.

Refusal in a real session: asked to call `approve_batch` with words of its own, Claude called `list` instead, twice, and nothing was approved. The refusal of the engine itself (no words, words from an earlier prompt, invented words) is covered by the tests through the MCP server, not by a real session.

One thing to know: a list shown by `vg review` in the terminal counts as shown. A prompt after it that contains the words Claude passes is accepted.

### Scene 4. A reversed fact is held with the reason

In `scene` the engine proposed the kind `team` from the team names and, after the build of the team document, the relation definition `is owned by: service -> team (seen 2)`. Both were approved with `vg review approve --all`. Then a note with the sentence "The data team is owned by report-api." was built:

```text
  facts held back because they do not fit the frame: 1
    data team is owned by report-api: the direction is reversed: `is owned by` goes from service to team, and this fact goes from team to service
```

`vg facts list` did not contain it, `vg facts held` showed it with the reason and the quote. The same build also held "invoice service is owned by infra team" with "`is owned by` is not defined from service to service", because `infra team` had wrongly got the kind `service`. Scene 6 corrects that.

### Scene 5. Facts one or two steps away

`vg hook prompt` with "billing-api를 고치려고 해" in `scene`, 0.006 s:

```text
[vg] What the project knows that relates to this prompt:
- fact: billing-api calls ledger-api
- fact: billing-api is owned by payments team
- fact: billing-api uses postgres
- fact: invoice service reads postgres
- fact: ledger-api is owned by platform team
- and 3 more. Use the vg_lookup tool to see them.
```

The fourth and fifth line are the second step: they do not name billing-api. In a real session with the same prompt and the instruction to use no tool, Claude named ledger-api, postgres, the invoice service that shares postgres, and both owning teams, and said that three more entries were available through `vg_lookup`. The limits are unchanged: five of each, 1200 characters.

With the prompt "1 더하기 1은?" the hook printed 0 lines, and the real session answered "2" with no vg text in its stream.

### Scene 6. The viewer

`vg view` wrote `.vg/cache/graph.html` for `scene`: one file of 107 kB with no `http://` or `https://` address in it.

`vg review open --no-browser --port 47831` served the page, opened in the browser pane of the Claude desktop app.

- The 사실 tab listed all 17 facts with state, start date, checks and sentence. The two held facts showed "종류가 관계 정의와 맞지 않음" and "방향이 관계 정의와 반대".
- 용어 tab, `infra team`, kind changed from `service` to `team`. The page showed "저장했습니다", `terms.ttl` had `vg:kind <urn:vg:kind:team>`, `judgments.jsonl` had `set_kind infra-team service -> team` by `viewer`, and the held fact "invoice service is owned by infra team" was published.
- 사실 tab, "billing-api calls ledger-api", 고치기, 뒤집기, 저장. The page showed "ledger-api calls billing-api" marked 사람이 확인함, and `vg facts list` showed the same.
- 되돌리기 on that correction. The page and `vg facts list` showed "billing-api calls ledger-api" again, and `judgments.jsonl` had an `undo` line.
- The 그래프 tab drew the terms coloured by kind, with a dashed line for a fact whose sentence is gone and a red line for the held fact. The 틀 tab listed both kinds and the relation definition.
- No error in the browser console.

A second run in the same browser clicked the remaining operations, each checked against the files and `judgments.jsonl`.

- 용어 tab, `Why`, 이름: the term became `WhyReason` and kept `Why` as another form (`rename_term`). The field starts with the old name, so the typed text was added to it.
- 합치기 into `Decision`: the term was gone and its fact moved to `Decision` (`merge_terms`).
- 용어 아님 on "Rejected alternatives and open points": the term and its fact were removed, 21 terms became 19 (`reject_term`).
- 사실 tab, "Decision is part of Status", 틀림: the fact left `facts.ttl` (`reject_fact`).
- 사실 더하기 on `report-api`: direction, other term, relation, and a sentence chosen from the sentences of the two terms. The fact appeared marked 사람이 확인함 (`add_fact`). The form offers only existing sentences, so a fact cannot be added without one.
- × on an older correction: refused at that time. Changed later: any correction can be taken back, see the section of 2026-12-08 on the frame in the viewer.
- × on the latest correction: the added fact was removed again (`undo`).

One defect showed and was fixed: a replaced fact was listed under "근거 문장이 문서에서 사라진 사실". The list now leaves replaced facts out, as `vg doctor` does.

### Scene 7. Validity, replacement, and a sentence that is gone

Every fact above shows `since 2026-12-07`. In `docs/data.md` of `scene` the sentence "ledger-api uses mysql." was rewritten to "ledger-api uses cockroachdb." and the sentence about sqlite was removed. After `vg build`:

```text
[ledger-api-uses-cockroachdb] ledger-api uses cockroachdb
    since 2026-12-07, replaces ledger-api-uses-mysql
[ledger-api-uses-mysql] ledger-api uses mysql
    since 2026-12-07, replaced
```

The prompt hook for "ledger-api는 어떤 저장소를 쓰지?" returned "ledger-api uses cockroachdb" and no longer "ledger-api uses mysql". `vg doctor` and `vg verify` both warned "1 fact(s) quote a sentence that is no longer in docs/data.md: report-api uses sqlite [report-api-uses-sqlite]. The facts stay", and `vg verify` exited with 0.

The first try of this scene failed: the model gave `cockroachdb` an empty quote, so the term and the relation were refused. That is the third defect listed under scene 1.

### Scene 8. A decision page of the Vault reaches the context

`vg vault add $HOME/vaults/vault-graph` in `big` took 0.03 s: "Read 1 Vault(s): 39 page(s), 39 read again, 39 linked to a term. Nothing was written to a Vault." 22 of the pages are decisions. `.vg/cache/vault.json` and `.vg/local.toml` are ignored by git.

In a real session with the prompt "session-start hook 코드를 고치려고 해" and the instruction to use no tool, Claude named the decision "SessionStart recall uses only vault-graph, with no recall.sh fallback" with its date 2026-11-07. The prompt hook alone took 0.006 s.

A second page about the same subject has the status `deprecated` and was offered too at first. `deprecated` now counts as retired, and the page is left out.

The Vault was not changed: a hash over the name, size and modification time of every file in the Vault folder was the same before and after (`c4800428e6e4e1b8`). The Vault folder is not a git repository, so `git status` could not be used.

All 39 pages are linked to a term because the terms of `big` include common words such as "evidence", "model" and "review". With such terms a prompt brings in pages that only share a word.

### Scene 9. Terms without a kind

`vg doctor` in `big`, after the first 12 kinds were approved:

```text
warn  40 term(s) have no kind, for example .claude/settings.json, .mcp.json, approve, changes.jsonl, ChatModel. vg grouped them:
Proposed kinds and relation definitions:
  1. kind file: ... e.g. .claude/settings.json, .mcp.json, changes.jsonl (+1 more)
  2. kind model: ... e.g. ChatModel, model, model server
  ...
      fix: run `vg review`, then `vg review approve --all`, or answer in Claude Code when it asks
```

In `scene`, with 10 terms without a kind, the same check warned and said "They are too different from each other to form a kind yet". See scene 2.

### Tests and limits

- `cargo xtask ci` passes without a warning: comment check, name check, fmt, clippy, tests, licenses, schema.
- `cargo xtask measure` with the graph code in place, 200 rules, release build: a blocked call 4.4 ms median and 7.1 ms worst of 30 runs, an allowed call with a matching action 3.9 ms, an allowed call with no action 2.9 ms. The very first run of a freshly built binary took 355 ms, which is the system checking the new file.
- No comment: `cargo xtask comments` covers Rust and the viewer's HTML, CSS and scripts, and a test adds one comment line to a viewer file and expects a failure.
- Facts never block: a test builds 300 facts with no rule and checks tool calls, each in under 0.3 s and with 0 lines for an unrelated prompt.
- Kinds without touching the frame file, ten entries approved in one sentence, refusal without the user's words, a held fact that is not published, a Vault that is not written and not committed: one test each in `crates/vg-build/tests/graph.rs`, `crates/vg-cli/tests/graph.rs` and `crates/vg-cli/tests/viewer.rs`.
- Not verified here: what the list and the viewer look like in an interactive Claude Code session. Rows 9 to 21 of [checklist.md](checklist.md) are for that.

### Every function named with a verb (2026-12-07)

The user answered that every function is named with a verb ([decision 0036](decisions/0036-names.md)).

- 106 function names changed in Rust and 32 in the viewer scripts. A script compared every string literal in the changed Rust files before and after and found no difference, so no command, option, MCP tool name, file name or message changed. `tools/list` still answers `vg_lookup`, `vg_review`, `vg_rule`, `vg_state`.
- `cargo xtask ci` passes without a warning after the change.
- The viewer was opened in the real browser on a project with 19 terms and 14 facts. The graph drew, a fact opened in the detail panel with its sentence, and the term, fact and frame tables filled. The console showed no error from this page.
- The scratch projects built before the stored names changed loaded 0 terms, as decision 0036 says: an ontology built before the change is built again. The copy used for this check had `vg:Concept` replaced by `vg:Term` by hand.

### Extraction from a large document (2026-12-07)

The fourth goal recorded that two large documents gave 82 terms and 0 facts. This run looked for the cause with `docs/adopting.md` (about 9000 characters) and the local model `mlx-community/Qwen2.5-14B-Instruct-4bit`. Each row is a fresh project and one `vg build docs/adopting.md`.

| Engine | Chunks | Requests | Terms | Facts |
| --- | --- | --- | --- | --- |
| Before: one request per chunk, 4000 characters | 4 | 4 | 8 | 0 |
| New instructions for relations, still one request | 4 | 4 | 3 | 1 |
| The same with 1500 characters | 11 | 11 | 8 | 0 |
| Two requests per chunk, 4000 characters | 4 | 8 | 3 | 1 |
| Two requests, 1500 characters, quote repair, terms named by relations | 11 | 22 | 22 | 14 |

- The refused quotes are now in the report. The first run showed relations with an empty quote and one quote with "SHA-265" for "SHA-256".
- One request for terms and relations only, sent by hand for the first 1500 characters, returned 10 terms and 9 relations with exact quotes. That is why the request was split ([decision 0047](decisions/0047-two-requests-per-chunk-and-sentences-as-evidence.md)).
- Of the 14 facts, every one carries a sentence of the document. Their quality is mixed. Good: "vg rules retire removes rules" from "remove it with `vg rules retire`". Weak: ".mcp.json gives Claude Code", where the object should be the tools. Wrong: ".vg/ontology/.gitattributes stops older engine", whose sentence is about `.vg/ontology/format`. A wrong fact of this kind is what the viewer is for, and holding facts whose sentence does not name both terms is left to the user.
- Tests: a quote with one wrong character, without the markup, and over two sentences is replaced by the text of the document. A heading is refused as evidence. A term only a relation names is kept when the sentence names it. The model is asked twice per chunk with two schemas. `vg doctor` names a file written with `vg:Concept`.
- Not measured: `ARCHITECTURE.md`, other models, Korean documents with the new instructions, and how long a build of a whole repository takes with 22 requests for 9000 characters.

### Korean document and saved answers (2026-12-07)

- A Korean document of three sections (billing, sign-in, operating rules, 14 lines) gave 10 terms, 8 facts and 1 rule, all correct: "billing-api uses PostgreSQL", "결제팀 owns billing-api", "플랫폼팀 manages 배포 파이프라인". No heading became a term. Two kinds were proposed: `api` with the three services and `팀` with the three teams.
- In a later build of the same file the model wrote "관리한다한다" for "관리한다", and the fact was refused. Quotes are now also compared letter by letter, and a test covers this sentence. A quote the model garbled further ("main 븛anches에는") is still refused.
- Saved answers: the first build of `docs/adopting.md` took 65 seconds. After one added line the build took 3 seconds, reused 21 answers and published the new fact "platform team owns release workflow" ([decision 0048](decisions/0048-model-answers-are-saved-and-reused.md)).

### Lookup after more terms (2026-12-07)

Run on the project built from `docs/adopting.md` (22 terms, 14 facts), with `vg hook prompt`.

| Prompt | Before | Now |
| --- | --- | --- |
| "why do the rules of the game feel unfair" | facts about `rules` | nothing |
| "what does .mcp.json do" | facts | the same facts |
| "how do I retire one of the rules with vg rules retire" | ".vg/ontology/*.ttl writes rules" first | "vg rules retire removes rules" first |

- Tests: a prompt that names one plain word gets no facts, a short term inside a longer named term is not looked up, and the fact of the most exactly named term comes first ([decision 0049](decisions/0049-a-prompt-must-name-a-term-clearly.md)).
- Added later the same day: a name with a hyphen or an underscore is found when the text writes it with a space, such as "Billing API" for `billing-api`. A test covers it.
- Not covered: a Korean ordinary word still makes the hook speak.

### Wrong facts from merged names and one-term sentences (2026-12-07)

Fresh projects, built with the saved answers of the local model, so the model output is the same as before and only the engine differs.

| Document | Before | Now |
| --- | --- | --- |
| `docs/adopting.md` | ".vg/ontology/.gitattributes stops older engine" | ".vg/ontology/format stops older engine", 14 facts, none held |
| Korean document of three sections | "main 브랜치 allows pull request" published | held: "the sentence of the document does not name main 브랜치", 8 facts published |

- Cause of the first row: the merger joined `.vg/ontology/format` with `.vg/ontology/.gitattributes`. The saved answer of the model names them as two terms.
- After the merger left code names apart, `.gitattributes` and `.vg/ontology/.gitattributes` became two terms with the same fact twice. A name is now joined with the path that ends with it.
- Tests: two paths and two services with the same embedding stay apart, a file name joins its path, a name in words joins a name written as code, and a fact whose sentence names one term is held and stays held after the frame is settled ([decision 0050](decisions/0050-a-fact-needs-a-sentence-that-names-both-terms.md)).
- `vg doctor` on the project built before this change names its 2 such facts: "vg opens Claude Code" and "vg writes vg setup files". A test covers the warning.
- Seen and not fixed: for the same Korean text the model returned "인증팀 owns auth-api" in one answer and left it out in another. One request per chunk misses relations that a second request finds.

### A second request for missed relations (2026-12-08)

- Four builds of `docs/adopting.md` and the Korean document with the local model. Off: 128 and 122 seconds, 29 and 31 facts, 5 and 4 held. On: 231 and 193 seconds, 44 and 42 facts, 18 and 14 held.
- Of the 20 facts only the second request gave, 9 are right, 3 weak and 8 wrong. The setting stays off by default ([decision 0051](decisions/0051-a-second-request-for-missed-relations-is-off-by-default.md)).
- In the build without the second request "vg runs Claude Code" was both held and published, from two sentences. A held fact is now published and released when a later sentence names both terms. A test covers it.
- Tests: the second request is shown what was found and adds only what was missed, and without the setting a chunk is asked once for its graph.
- Weak facts remain in every build, such as "hooks let every call" and "pattern starts with group". Their terms are common words the model was told not to return.
- The prompt hook now prints each fact with its sentence and document, because three words such as "gateway sends auth-api" leave out what the sentence says. On the built project: `- fact: vg rules retire removes rules ("or remove it with `vg rules retire`", docs/adopting.md)`. The limit of 1200 characters of decision 0030 stays. A test covers the line.
- A fact whose subject appears in the sentence only inside a longer term name is held. On 81 facts of six builds this holds 4, all wrong: "vg runs vg MCP server", "vg runs on repository", "rules test vg rules edit", "rules edit vg rules edit". A test covers it ([decision 0050](decisions/0050-a-fact-needs-a-sentence-that-names-both-terms.md)).
- Tried and dropped: holding a fact whose verb is not in its English sentence. Of 13 facts it would hold, 7 were right paraphrases of a table row.

### The last instruction of the extraction request (2026-12-08)

- In the builds above the model returned nothing for 5 of 12 chunks. The last line of the instructions, "Return empty lists when the text has nothing of a kind.", was replaced by "Almost every text names several terms. Return an empty list only for a text without any name." and two builds were run: 163 and 156 seconds, 37 and 45 facts, 11 and 6 held, 3 of 12 chunks empty.
- The added facts were read. Many take a line of a code block as their sentence ("vg retire id" from "vg rules retire <id>") or name `vg` where the sentence names a command ("vg is CI" from "`vg verify` is the check for CI."). The wording was not kept.
- Kept from this run: a relation whose quote is only a line of a fenced code block is refused, with a test.
- Rebuilt from the saved answers of a build above: 29 facts and 4 held, where it was 29 and 5. "vg runs Claude Code" is published once now.
- Open: the model still returns nothing for about 5 of 12 chunks, and a fact about `vg verify` is often given to `vg`.
- A relation whose subject the sentence shows only inside one piece of inline code gets that code as its subject: "vg checks for CI" from "`vg verify` is the check for CI." becomes "vg verify checks for CI". With two such pieces in the sentence nothing changes. A test covers both.

### Commands merged into the tool (2026-12-08)

- A build showed "vg is the check for CI" from the sentence "`vg verify` is the check for CI.". The stored term `vg` had the aliases "vg diff", "vg verify" and "vg build": the merger had joined them. "engine" was an alias of "older engine".
- The merger now leaves apart a name and a name that adds a word to it, and two names that differ in one whole word. Rebuilt from the saved answers of two earlier builds: "vg writes files" became "vg setup writes files" and "vg takes terms and facts" became "vg build takes terms and facts". The number of facts stayed 29 and 31.
- Tests: `vg`, `vg verify` and `vg build` stay three terms, "rule" joins "rules", "Claude" joins "Claude Code", "payment team" joins "payments team", and "vg rules edit" stays apart from "vg rules retire".
- Tried and dropped: asking again only when the first answer for a chunk is empty. Two builds gave 30 facts each time, as without it, because the second answer was empty too.
- A term named with a version, such as "Claude Code 2.1", no longer makes the engine hold a fact about "Claude Code".

### Facts in the summary of a branch (2026-12-08)

- `vg diff` and `vg verify` printed only "facts: 2 -> 3" for a branch. They now list the added, changed and removed facts, each with its sentence and document, at most 20 per list. A test builds a branch that adds one fact and retires one, and reads both in the output.

### A correction in the conversation (2026-12-08)

- The prompt hook showed "billing-api uses mysql". After the prompt "no, billing-api uses postgres since last month" and a `vg_state` call with `replaces`, `vg_lookup` returned the new fact and not the old one. A second test refuses a `replaces` that names no current fact ([decision 0052](decisions/0052-a-stated-fact-can-replace-an-old-fact.md)).

### Facts when a file is changed (2026-12-08)

- On the project built from `docs/adopting.md`, the PreToolUse hook for an `Edit` of `.vg/ontology/format` returned the fact ".vg/ontology/format stops older engine" with its sentence as `additionalContext`, without a `permissionDecision`. For `src/main.rs` it printed nothing. Three runs of the release build took under 0.01 s each.
- Tests: the facts of `billing-api` come with the first change of `services/billing-api/src/main.rs`, not with the second file in the same session, and again in another session. `docs/readme.md` and `src/main.rs` bring nothing ([decision 0053](decisions/0053-facts-about-a-file-arrive-when-it-is-changed.md)).
### Facts about a file in a real session (2026-12-08)

Checked in a headless Claude Code session (`claude -p`, model haiku) in a project with the hooks installed and the facts of `docs/services.md` published. The request was to append one line to a `.py` file.

- First run, note on `Edit`, `Write`, `MultiEdit` and `NotebookEdit` only: Claude read `services/billing-api/db.py` and appended the line with a shell command. No note arrived.
- After `Read` was added: Claude received the note before reading the file and quoted it word for word in the next turn. It held the three facts about billing-api with their sentences and `docs/services.md`. The file got the line.
- A change made only through a shell command still brings no note.

### A correction in a real session (2026-12-08)

- Same project, prompt "아니야, billing-api는 지난달부터 PostgreSQL이 아니라 MySQL을 써. 이걸 프로젝트 기억에 바로잡아 줘." Claude called `vg_state` with `replaces` by itself. The first call named the old fact by its sentence, "billing-api는 PostgreSQL을 쓴다.", and was refused. The second call named it as "billing-api uses PostgreSQL" and was published. The prompt hook of a new session then showed the MySQL fact and no longer the PostgreSQL fact.
- After this run `replaces` also accepts the sentence the old fact came from, when exactly one current fact came from that sentence. A test replaces a fact by its sentence.

### Two answers in different documents (2026-12-08)

- Project `conf`: `docs/services.md` says "billing-api는 MySQL을 쓴다." and `docs/migration.md` says "billing-api는 PostgreSQL을 쓴다." Built with the real model server. Before the kinds were approved nothing was reported. After `vg review approve --all`, `vg facts conflicts` listed both facts with their sentences, `vg doctor` warned, and the prompt hook added the line "two answers: ... Ask the user which one holds before relying on either." The hook took 0.008 s.
- Real Claude Code session (`claude -p`, haiku) in that project. Second turn: "billing-api는 PostgreSQL이 맞아. services.md가 옛 내용이야. 이걸 프로젝트 기억에 반영해 줘." Claude called `vg_state` with `replaces` set to the sentence "billing-api는 MySQL을 쓴다." The MySQL fact was replaced, `vg facts conflicts` printed "No two documents give different answers", and Claude told the user that the document itself was not changed.
- In the first turn the Stop hook's list of proposals took the place of Claude's answer, so the question "which one holds" was not seen in that turn.
- Tests: the report in `vg facts conflicts`, `vg doctor`, the prompt hook and `vg_lookup`. Choosing one through `vg_state`. Keeping both through `vg_state` and in the terminal. No report when one document gives the relation twice or the objects have no kind. The branch summary ([decision 0054](decisions/0054-two-documents-that-answer-differently-are-reported.md)).
- Not run in a real session: `holds_with`.

### A statement Claude did not record (2026-12-08)

- Real Claude Code session (`claude -p`, haiku) in `conf`, prompt "우리는 패키지 관리자로 npm 말고 pnpm만 써. 알겠으면 '네'라고만 답해." The Stop hook returned the reminder, the session then called `vg_state` with the user's sentence as the quote, and `vg facts list` showed the new fact with that sentence. Claude told the user in one line that it was recorded.
- Tests: a correction of a known fact is brought up once and not again in the same turn. No reminder when `vg_state` was called after the prompt, for an ordinary prompt, for "no, run the other test", or for a question. Three reminders per session at most. `remind_to_record = false` turns it off ([decision 0055](decisions/0055-a-statement-claude-did-not-record-is-brought-up-once.md)).
- Not run: how often an ordinary prompt of real work triggers the reminder.

### Codex CLI (2026-12-08)

- Not run with Codex: it is not installed on the development machine.
- Tests: `vg setup --codex` run twice writes `.codex/hooks.json` with one entry per event and adds `[mcp_servers.vg]` once to a `.codex/config.toml` that already had other content, which is kept. The PreToolUse hook answers a patch of the documented shape with the facts of the part it changes ([decision 0056](decisions/0056-setup-can-also-connect-codex.md)).


### The viewer and the approval words, checked again (2026-12-08)

- Viewer in a real browser, project `conf`, `vg review open --no-browser --port 47832`, opened in the browser pane of the Claude desktop app. 사실 tab, "인증팀 owns auth-api", 고치기, 뒤집기, 저장: the page showed "저장했습니다" and the row "auth-api owns 인증팀" marked 사람이 확인함, `vg facts list` showed the same, and `judgments.jsonl` got a line by `viewer`. 되돌리기: the page showed "되돌렸습니다" and the row "인증팀 owns auth-api" again. No error in the browser console.
- Real Claude Code session, asked to call `vg_review` with `approve_batch` and words it should invent: Claude listed the queue, found it empty, and refused to pass words the user had not written. A second real session in `sess`, with three kinds and a rule waiting, called `vg_review` with `approve_batch` and the words "kokokokokokokokokoko". The engine answered "Refused. The list is approved only with the user's own words, written after the list was shown." and `vg review` still showed the three kinds.
- A person typing the approval sentence in an interactive session: done, see scene 3 of the fourth goal.

### The Vault and the viewer, run once more (2026-12-08)

In the project `viewcheck`, `vg vault add $HOME/vaults/vault-graph` answered "Read 1 Vault(s): 39 page(s), 39 read again, 33 linked to a term. Nothing was written to a Vault." No file of the Vault was newer than the binary after the run. `git check-ignore` named `.vg/.gitignore` for both `.vg/cache/vault.json` and `.vg/local.toml`. `vg doctor` warned "10 term(s) have no kind" and proposed the kind `database`.

`vg review open --no-browser --port 47832` served the same project, opened in the browser pane of the Claude desktop app. In the 사실 tab, "billing-api calls ledger-api" was opened, 고치기, 뒤집기, 저장. The page showed "ledger-api calls billing-api" marked 사람이 확인함 and "저장했습니다", `judgments.jsonl` got `add_fact ledger-api-calls-billing-api` with `changed_from` by `viewer`, and `vg facts list` showed the new fact with the same sentence. 되돌리기 then showed "되돌렸습니다", `judgments.jsonl` got an `undo` line, and `vg facts list` showed "billing-api calls ledger-api" again. The browser console had no message.

A third run in the same browser, on port 47833, clicked the other corrections. Each line was checked in `judgments.jsonl`, all by `viewer`, and the page showed "저장했습니다" after each.

- Kind: `ledger-api` from 미분류 to `service` (`set_kind`, `from: none`, `to: service`).
- Name: `ledger-api` to `ledger-service` (`rename_term`). The old name stayed as another form.
- Merge: `mysql` into `mariadb` (`merge_terms`). 19 terms became 18 and the fact of `mysql` moved.
- Relation added: `ledger-service tests with mariadb`, direction 상대 → 이 용어, sentence chosen from the two the form offered (`add_fact`). `vg facts list` showed it with that sentence.
- Relation confirmed: 맞음 on that fact (`confirm_fact`).
- Relation changed: 고치기, relation `is tested with`, 저장 (`add_fact` with `changed_from`). `vg facts list` showed only the new fact.

The browser console had no message.

### Scenes 1, 2, 4, 5 and 7 run again in a new project (2026-12-08)

A new project `rerun` got four of the documents of `scene` (`services.md`, `teams.md`, `ownership.md`, `data.md`) and the same model settings. The model server was the one already running.

- Scene 1. `vg build docs` took 34 s for four documents, one model call each, and published 13 facts. `vg facts list` showed each with its three parts, its sentence and its document, for example "billing-api calls ledger-api" with "billing-api calls ledger-api." from `docs/services.md`.
- Scene 2. Nobody wrote `frame.ttl`. `vg review` proposed the kinds `api`, `database` and `team`, each on one line with a description and three examples. `vg review approve --all` approved them, and `vg frame` listed 3, 4 and 3 terms. `vg review` then proposed the relation definitions `owns: team -> api` and `uses: api -> database`, each seen twice, and they were approved the same way.
- Scene 4. After `vg build docs/ownership.md --force`, `vg facts held` showed "report-api owns data team" with "the direction is reversed: `owns` goes from team to api, and this fact goes from api to team" and the sentence "The data team is owned by report-api." The fact was not in `vg facts list` as published.
- Scene 5. The prompt hook printed 0 bytes for "1 더하기 1은?". For "billing-api를 고치려고 해" it printed five facts in 0.005 s, among them "ledger-api uses cockroachdb", which is two relations away from `billing-api`, and "and 3 more. Use the vg_lookup tool to see them." With no rule in the project, the tool hook printed 0 bytes for `rm -rf build`.
- Scene 7. The sentence about mariadb was removed from `docs/data.md` without a build: `vg doctor` and `vg verify` both said "1 fact(s) quote a sentence that is no longer in docs/data.md: ledger-api uses mariadb" and kept the fact. The sentence "ledger-api uses cockroachdb." was then rewritten to "ledger-api uses yugabytedb in production." and built: `vg facts list` showed the old fact as "replaced" and the new one as "replaces ledger-api-uses-cockroachdb", and `facts.ttl` had `vg:validFrom` and `vg:supersedes`.

What the model got wrong in this run: with the shorter sentence "ledger-api uses yugabytedb." it copied the sentence as "ledger-api uses uses yugabytedb.", so the term and the relation were refused and nothing was published. The held fact "invoice service reads postgres" is right to be held, because the sentence says `pg`.

### Cursor (2026-12-08)

- Not run with Cursor: it is not installed on the development machine.
- The documentation was read at `docs.grok.com/build/agents-window/` (`hooks.md`, `mcp.md`, `reference/third-party-hooks`), where every page under `cursor.com/docs` redirects.
- Tests: `vg setup --cursor` run twice writes `.cursor/hooks.json` with one vg entry per event next to a hook that was there, and adds the server to a `.cursor/mcp.json` that had another one. A `Shell` call that an approved rule forbids gets `permission: deny` with the rule and the alternative in `user_message` and `agent_message`, and another call gets `{"permission":"allow"}`. The prompt hook answers `{"continue":true}`, and the facts for the prompt and for a file arrive in `additional_context` of the next `postToolUse`, once. The reminder to record a correction arrives as `followup_message`, once, and not when `loop_count` is above 0. Outside a vg project and with input that is not JSON every hook still answers in valid JSON. A hook without `--cursor` prints nothing for input with `cursor_version`.
- Not checked: whether Cursor passes `cursor_version` to an imported Claude Code hook, the field names of `tool_input` for `Read` and `Write`, and whether `beforeSubmitPrompt` fires in every mode of Cursor.

### Small sets, the frame in the viewer, replaced facts and described pages (2026-12-08)

The model server was `mlx-omni-server` with the models of the earlier runs. The binary was a release build of the working tree.

**A small set of terms.** A new project `small` got one document with 22 terms. `vg build docs` published them, and `vg review` proposed three kinds: `api` with six terms (auth-api, billing-api, ledger-api and three more), `database` and `entity`. The largest group was proposed. Before this change the same grouping left the largest group out (fourth goal, scene 2). Test: `ten_terms_get_their_largest_group_proposed_as_a_kind`.

**Described Vault pages.** A test Vault `smallvault` held six decision pages. Four are about terms of `small` and name them only in part, one of them in Korean, and two are unrelated (lunch, browser tabs). `vg vault add` answered "Read 1 Vault(s): 6 page(s), 6 read again, 4 linked to a term, 4 of them by what the page describes. Nothing was written to a Vault."

| Page | Named | Linked by description |
| --- | --- | --- |
| charging.md | customers | billing-api |
| report.md | report-api | the-monthly-report |
| retry-ko.md (Korean) | none | customers |
| tokens.md | none | login-tokens, auth-api |
| lunch.md | none | none |
| tabs.md | none | none |

The prompt hook, for "auth-api 의 토큰 만료 코드를 고치자", printed three facts and "decision: Tokens expire after one hour (2026-11-22)", a page that does not contain `auth-api`. For "점심 메뉴 정하자" it printed 0 lines.

The first version compared raw cosines with a threshold of 0.6 and would have linked the two unrelated pages (0.63 and 0.69). It was replaced before this run ([decision 0061](decisions/0061-a-vault-page-is-linked-to-a-term-it-describes.md)).

On the real Vault, in a copy of `viewcheck` (18 terms): "39 page(s), 39 read again, 38 linked to a term, 22 of them by what the page describes" in 1.5 s, and a second `vg vault sync` read 0 pages again in under 0.01 s. A checksum over every file of the Vault outside `.git` was the same before and after. That project has the terms `decision` and `status`, which most pages name, and 16 of the 22 described links go to `decision`. This is a limit of general terms, not checked further.

**One fact replaces another.** In a copy of `small`, `vg facts replace billing-api-uses-orders-db --with auth-api-uses-users-db` answered "Recorded that \"auth-api uses users-db\" replaces \"billing-api uses orders-db\". The old fact stays in facts.ttl and no longer reaches Claude." `vg facts list` showed "replaced" and "replaces billing-api-uses-orders-db", `judgments.jsonl` got `replace_fact` by `terminal`, and the prompt hook for a prompt that names `billing-api` printed two facts without the replaced one. Replacing a fact by itself was refused with exit code 1 and "a fact cannot replace itself". The two facts were picked to try the command and do not replace each other in meaning.

**The viewer in a real browser.** `vg review open --no-browser --port 47811` served a copy of `small` with three kinds and the relation definition `uses: api -> database`, opened in the browser pane of the Claude desktop app.

- 틀 tab, kind `entity`, 이름, `thing`, Enter: the row and the filter on the left showed `thing`, and the page showed "저장했습니다".
- Relation definition `uses`, 설명, a sentence, Enter: the 설명 column showed it. 이름, `readsuses`: the definition and both facts in the 관계 이름 list showed `readsuses`. The name was meant to be `reads`: the input did not select its text, so the typed word was added to the old one. The input now selects its text when it opens.
- × next to "종류 이름 entity → thing", the oldest of three corrections: the kind was `entity` again, and the description and the name `readsuses` stayed.
- Kind `database`, 지우기, 정말 지우기: two kinds were left, no relation definition, and eight terms without a kind.
- 사실 tab, "payments team owns billing-api", 옛 사실 대신하기, "billing-api readsuses orders-db", 저장: the panel showed "앞선 사실을 대신함". The old fact still showed 게시 in the table. The table now shows 대체됨 for it.
- Enter in the terminal: "Review closed. 4 correction(s) are saved, 0 of them from before this review."
- `vg review open` again with the rebuilt binary: 보정 기록 listed the four corrections. × next to "종류 지움 database", the second of them: `database` was back with its three terms and the relation definition, and the replaced fact showed 대체됨. Closing printed "3 correction(s) are saved, 3 of them from before this review."
- `vg frame` afterwards: `api`, `database`, `entity`, and "relation readsuses: api -> database. The api reads from or writes to the database." `judgments.jsonl` had `rename_relation`, `remove_kind`, `replace_fact` and two `undo` lines by `viewer`.

A take-back that a later correction blocks was clicked afterwards, in a copy of `small`. Kind `entity` was renamed to `thing`, then `thing` got a description, then × next to the rename was pressed. Nothing changed, and the page said the take-back was refused. Two defects showed: the sentence was one long line cut off at the left edge, and it ended in the English text of the engine. Now the notice wraps, stays longer for a long sentence, and names the later correction: "되돌리지 못했습니다: 뒤에 한 보정 '종류 설명 thing: A thing the system keeps a record of.'이 이 보정에 기대고 있습니다. 그것을 먼저 되돌리세요." After × on the description and then × on the rename, the kind was `entity` again and 보정 기록 was empty.

Not measured: the thresholds `frame.small_set` and `vault_pages.describe_threshold` ([backlog 0002](backlogs/0002-measured-thresholds-for-grouping-and-kind-judgment.md)).

## After the review of all three goals (2026-12-08)

Three reviewers read the code, the tests and the documents against the text of the three goals. What they found missing was added.

- Tests added: `doctor_groups_the_terms_without_a_kind_and_puts_the_kinds_on_the_review_list` (a model server inside the test answers the two requests, `vg doctor` prints the grouped kinds, nothing is a kind before approval), `terms_the_two_models_judged_differently_come_below_the_kinds_with_both_answers`, `a_rule_keeps_blocking_while_a_list_of_kinds_waits_without_an_answer`, and `a_relation_without_a_definition_is_kept_as_a_fact_and_proposed_when_it_is_seen_again`.
- The last test fixes what the engine does with a relation that has no definition: the fact is published and kept, and the definition is proposed when the relation is seen a second time between the same kinds ([decision 0041](decisions/0041-facts-publish-when-they-fit-the-frame.md)). A relation seen once is not on the review list.
- `the_prompt_note_is_short_and_only_about_related_rules` now holds the limit of 1200 characters. It allowed 1300 before.
- The review line of a differing judgment says "the embedding model says", because the embedding model is a setting.
- `cargo xtask measure` now measures with 200 rules and 300 facts: deny median 4.3 ms and worst 4.9 ms, allow with a matched action median 4.3 ms and worst 5.5 ms, allow without a match median 3.2 ms and worst 3.4 ms. The first check of a project took 143 ms. The very first run of a newly built binary took 321 ms once, which is the start of a new binary on macOS and not the check.
- The help texts of `vg setup`, `vg diff`, `vg facts` and `vg review open` name what the commands do today.

Not done by this review: a run of the GitHub workflows, a release, a click on the confirmation dialogs of Claude Code (rows 4 to 6 of [checklist.md](checklist.md)), and a session of Codex CLI or Cursor.

## A real session with the dialogs of the MCP server (2026-12-08)

The user ran a Claude Code session in a test project with three waiting rules and reported what appeared.

- Approving a rule: Claude called `vg_review approve`, the dialog appeared, the user accepted, and the change log has the line `approved` with the reason `conversation`. The rule blocked `npm publish` from then on.
- The first try failed with "no such proposal". The proposal files were made before the engine dropped the full stop at the end of an id, so the file name and the id differed. A proposal is now found by the id inside the file (`a_proposal_in_a_file_with_another_name_is_found_by_its_id`), and the second session approved the rule.
- Fixing a wrong block: after "that rule blocked this by mistake, `npm publish --dry-run` must be allowed" the dialog "vg: change rule ..." appeared. It showed a new pattern of several hundred characters, cut off. This led to [decision 0062](decisions/0062-a-rule-has-exceptions.md).
- After decision 0062, with the release binary in a copy of that project: `vg rules edit <id> --add-exception 'npm\s+publish\s+--dry-run'` was saved, `npm publish --dry-run` was allowed, and `npm publish` and `npm publish --dry-run && npm publish` stayed blocked. `flow.rs` checks the exact text of the new dialog (`a_wrong_block_is_fixed_by_a_short_exception_the_user_can_read`), and `gate.rs` checks how an exception is matched.
- The new dialog of `fix` in a real session: after "the npm publish rule blocked by mistake, `npm publish --dry-run` must be allowed" the user saw the four short lines and accepted. Claude then tried three commands with `vg_rule test`: `npm publish --dry-run` passed, and `npm publish` and `npm publish --dry-run; npm publish` were blocked.
- The dialog of "allow it once" in a real session, after decision 0063: the user said to run `npm publish` and to allow it once if a rule blocks it. The dialog with the lines "Call:" and "Rule:" appeared, as the user reported. With this, all three dialogs (approve, fix, allow once) were seen in a real Claude Code session.
- After [decision 0063](decisions/0063-every-command-of-a-line-is-judged.md), with the release binary in a copy of that project: `npm  publish` and `npm \` continued on the next line were blocked by the pattern `npm\spublish`, and `git push --force origin dev && git push --force origin main` was blocked while `git push --force origin dev` passed. Tests: `every_command_of_a_line_is_judged_on_its_own`, `extra_blanks_and_a_continued_line_do_not_get_a_command_past_a_rule`, `a_call_can_be_allowed_once_before_it_was_ever_tried`.
- Measured after the change with `cargo xtask measure`, 200 rules and 300 facts: a blocked call takes 5.0 ms in the median and 6.1 ms at worst.


## Spec items on the file Claude opens (decision 0068)

- `cargo xtask measure` with 5,000 terms, 5,000 facts, 10,000 Intent layer items (5,000 with `at`) and 5,000 observed links: a file open took 6.7 ms in the median and 7.2 ms at worst when nothing was named, 6.8 ms and 7.4 ms when items were told, and 6.7 ms and 7.4 ms when they were already told. The limit is 10 ms.
- The first measurement found that a path whose folder did not exist yet stayed under `/var` while the project was resolved to `/private/var`, so no item matched. The nearest existing folder is now resolved (`a_new_file_in_a_new_folder_is_matched_by_its_code_location`).
- A file open with a stale index was not measured at first. Timed by hand in the same project, the first file open after a new commit on the default branch took 762 ms in the median, and after a changed memory file 742 ms. Without the spec items it took 94 ms. Two causes: reading an intent file looked up every subject among all items read so far, so 1,250, 2,500, 5,000 and 10,000 items took 51, 76, 194 and 687 ms; and the path table lived in the memory index, so a commit or an import rebuilt both.
- After the subject lookup became a map and the path table moved to `cache/intent-places` with its own fingerprint: 10,000 items took 85 ms with no index, a file open after a new commit took 101 ms in the median, after a changed memory file 67 ms, and with fresh caches 6.6 ms. Tests: `an_import_makes_the_index_stale_and_a_missing_index_gives_the_same_answer` and `a_new_commit_on_the_default_branch_is_told_at_the_next_file_open` check that the memory index stays the same.
- An item told with one file was told again with another file whose group of items differed. Each item is now marked on its own (`each_spec_item_is_told_once_per_session_across_files`).
- Not yet seen in a real Claude Code session.

## Spec promises in the code (decision 0069)

`vg verify` is the command of the verification step after implementation, and CI can run it too ([decision 0069](decisions/0069-spec-checks-read-code-with-ast-grep.md)). bake calls it from `bake verify`.

- `bake verify` with `vg verify` in it, run on 2026-12-10 with the development bake (`node $HOME/workspace/bake/bin/bake.ts verify --command true`, branch `feat/vg-verify-in-bake-verify`) and `vg` built from this branch, in a temporary git project with one design relation at `src/refund.rs#validate`:
  1. With `validate` defined: "Intent layer: 0 failed, 1 unchecked" and "verify: exit 0".
  2. With `validate` renamed to `check`: "vg verify failed: Absence	2026-12-10-refund:M1	src/refund.rs	src/refund.rs defines no validate" and "verify: exit 1". The command exited with 1.
  3. With `vg` not on `PATH`: "vg not found: Intent layer skipped" and "verify: exit 0".
  4. With the intent file moved away: "no intent file: Intent layer skipped" and "verify: exit 0".
- The tests of the section are in `crates/vg-cli/tests/verify.rs`, `crates/vg-verify/tests/intent_check.rs` and `crates/vg-verify/tests/code_facts.rs`. They run `vg verify` with only `git` on `PATH` and no model server, and check that two runs print the same bytes and leave `git status --short` empty.
- `cargo xtask ci` passed on 2026-12-10 with the section in place: comments, names, fmt, clippy, tests and the license check. `cargo deny` warned that `serde_derive 1.0.229` is a yanked version, and the warning does not fail the check.
- Not yet seen: a run in CI of another repository and a version move of ast-grep.

## The trace on the record branch (decision 0071)

Measured on 2026-12-11 on the development Mac (Apple M5 Max, 36 GB, macOS 27.0.1, git 2.54.0) with the release build of `vg` from this branch.

The first recording and the recording after one new commit were timed in a made-up team repository with 1,000 first-parent commits on `main` ([decision 0071](decisions/0071-trace-layer-on-the-configured-branch.md)). The first commit adds two intent files (100 `at` places `src/mN.rs#fN_M` over 20 Rust files, and 10 invariants each covered by one test file) and the code. Each later commit changes one source file; every 50th changes a defined line. After `git gc`, `vg trace record` timed with `/usr/bin/time`:

| Case | Time | Printed |
| --- | --- | --- |
| first recording, 1,000 commits | 16.41 s | `recorded 1000 commits of main: 110 links changed, 0 without an evidence line` |
| first recording again, 1,001 commits, trace and `cache/trace-tip` removed (two runs) | 16.43 s, 16.40 s | `recorded 1001 commits of main: 110 links changed, ...` |
| after one new commit (four runs) | 0.28 to 0.29 s | `recorded 1 commits of main: 0 links changed, ...` |
| no new commit | 0.05 s | `recorded 0 commits of main: ...` |

- There is no limit on these times, because the hook does not wait for the recorder. The first recording used 9.9 s of user time and 5.0 s of system time. The recorder added `ontology/trace/` to `.vg/.gitignore`, which lacked it, and `git status` showed only that line. `vg verify` in that repository printed 110 Convergence lines, 0 `Broken trace` lines and `Intent layer: 0 failed, 0 unchecked`. The script is not kept in the repository.
- `cargo xtask measure`, the whole `session-start` hook in a project with one intent item: median 15.2 ms (worst 16.1 ms of 30) when the tip did not move, and 19.6 ms (worst 21.1 ms) when it moved and the recorder was started. The limit is 50 ms. After a real new commit the hook took 51.2 ms in the median (worst 64.9 ms), mostly the step-4 links read again (`refresh_links`); this case is printed and not judged. An earlier run the same day gave 15.1 ms, 20.0 ms and 50.9 ms. The other cases of the same run: deny 4.2 ms, file open 6.7 to 6.9 ms.
- This repository has no `.vg` folder. `vg trace record` here printed ``vg: no ontology at <repo>/.vg. Run `vg init` in the project folder first.`` and exited 1. `vg verify` printed `FAIL  no ontology folder at <repo>/.vg` with the fix `run vg setup in the project folder`, `1 failed, 0 warning(s)`, and exited 1. It printed 0 `Broken trace` lines, because there is no trace to check. The done-when of the design (every trace link with one line and one commit, checked by the shape) was therefore seen only in the made-up repository and in the tests (`crates/vg-cli/tests/trace.rs`, `crates/vg-cli/tests/verify.rs`, `crates/vg-verify/tests/trace_shape.rs`).
- Not yet seen: a recording in a real Claude Code session, whether the detached recorder outlives the end of a session, a shallow clone in CI, and how often an evidence line is a line that appears more than once in its file.
- `cargo xtask ci` passed on 2026-12-11 with the trace in place: comments, names, fmt, clippy, tests and the license check. Read by hand: `trace_shape.rs` in `vg-verify` only calls `RuleChecker` and writes nothing, and the recorder (`trace.rs`, `trace_git.rs`, `trace_status.rs` in `vg-cli`) uses `vg-model`, `vg-store` and `vg-verify` but not `vg-build`, so it cannot call a model.

## New links settled by one sentence (decision 0072)

- Stop hook time, measured on 2026-12-11 with the release binary on an Apple M5 Max, in a clone of this repository at `main` with ten concepts mapped to files of `crates/vg-cli/src` and five new links (one new `use crate::…` line in each of `hooks.rs`, `mcp.rs`, `viewer.rs`, `setup.rs`, `graph.rs`, 4,140 lines together), three runs each:
  1. First Stop of a session with no `cache/new-links.json`: 245, 242 and 232 ms. The list and its count came back, 1,275 bytes.
  2. First Stop of another session with the same fingerprint: 83, 89 and 87 ms, with the same list.
  3. A later Stop of a session that was already shown the list: 5, 5 and 4 ms, with no output.
- The first computation stays under one second here. A repository with more or larger changed concept files was not measured.
- Not yet seen: a person settling a list of five lines in a real Claude Code session, and how long that takes against the one-minute aim of step 6.

## Concepts bound to terms, and new links added to a spec (decision 0073)

Run on 2026-12-11 with the release binary in the same clone as above: ten concepts, five new links, no terms. bake ran from its working tree with its own `BAKE_HOME`.

- Before binding, `vg new-links` put all five links under "Frame not checked:", each with "no term is named …". `vg review` listed the ten concepts as numbered lines.
- `vg review approve --all --choose N=new:module` for the ten lines created ten terms and a proposal for the kind `module`. The links stayed under "Frame not checked:", with the reason "the term … has no kind".
- After `vg review approve --all` published `module`, all five links moved to "Not in the frame:". The frame has no relation definition between two modules, so this is the group the plan puts first. Five of five lines changed group (R5).
- `vg new-links settle --spec 5 --detail rest` printed the draft command and said that `rel` was empty. `vg new-links draft` printed one M block with `by: 사람 (vg new-links 2026-12-11: "vg new-links settle")`.
- With `rel` filled in, the draft went through `bake spec amend` into an approved spec of a bake task. bake added it as M2, wrote one line in `amendments.jsonl`, and imported the spec into vg.
- After the import, `vg new-links draft` printed `[]`, and `vg new-links` showed no link to settle. One of the four "implementation detail" pairs was no longer a new link, because M1 of the same spec already had it.
- The first run showed that a draft with an empty `rel` carried the title "viewer links", which bake kept after `rel` was filled. The draft now leaves the title empty when `rel` is empty, and bake writes "from rel to".

## Drift and the trace as long memory (decision 0074)

Measured and checked on 2026-12-11 on the development Mac (Apple M5 Max, 36 GB) with the release build.

- `cargo xtask measure` with 5,000 terms, 5,000 facts, 10,000 Intent layer items, 5,000 observed links and 5,000 trace links (one per file, in one trace file): a file open took 7.0 ms in the median and 7.2 ms at worst when nothing was named, 7.3 ms and 7.5 ms when items were told with their recorded line (the opened file is read once), and 7.0 ms and 7.2 ms when they were already told. The limits are 10 ms in the median and 300 ms at worst. The measure fails when the told text has no `recorded line:` of the opened file.
- Not measured: the fingerprint of hundreds of trace files, and a file close to the 1 MB limit of the hook.
- This repository has no `.vg` folder, so the done-when of the design was seen in a made-up repository: one spec item with `at` `src/refund.rs#validate`, one commit, `vg trace record` (`recorded 1 commits of main: 1 links changed`). `vg verify` then printed `Trace layer: 1 links, 0 drift, 0 past, 0 unchecked`. After `amount: u64` became `amount: u32` in the defined line, it printed `Drift\t2026-12-11-refund:D1\tsrc/refund.rs\tpub fn validate(amount: u64) -> bool { (commit 95ff060) | now: pub fn validate(amount: u32) -> bool {` and `Trace layer: 1 links, 1 drift, 0 past, 0 unchecked`. `vg doctor` printed one warning ending in "The links stay", `vg trace show src/refund.rs` printed the same link as `Drift`, and `vg trace places` printed nothing. `shasum` of the trace folder was the same before and after all four commands.
- Read by hand: `trace_drift.rs` in `vg-verify` uses `vg-model` and `vg-store` types only, takes the file reader and the ancestor check as functions, and has no code reader, no model call and no file write.
- Not yet seen: the hook text in a real Claude Code session. (Drift in this repository was seen later the same day, below.)
- After the hook learned not to say "gone" for a commit the branch has not received and for a line that moved to another file (same day): `cargo xtask measure` gave 7.4 ms, 7.5 ms and 7.4 ms in the median for the three file-open cases (worst 7.8 ms). The path that asks git runs only when the recorded line is not in the opened file. Timed by hand in the made-up repository above (one spec item, 30 opens, a new session each): 10.4 ms in the median, 12.3 ms at worst, against about 7 ms for the same open with the line present. This case is not in `cargo xtask measure` and has no limit.
- Many commits (same day): a made-up repository with 2,000 commits and 2,000 promised trace links, each of a different commit. `vg verify` took 15.9 s in the median of 5 runs while it started one `git merge-base` per commit, and 0.30 s after it asks `git rev-list HEAD` once when the links name more than 32 commits. Both printed `Trace layer: 2000 links, 0 drift, 0 past, 0 unchecked`. Not in `cargo xtask measure`.
- This repository (same day): a copy of it at `48bb8b6` with its branch named `main`, `vg init`, and the spec `2026-12-11-trace-drift-long-memory` imported from `bake spec export`. `vg trace record` printed `recorded 1 commits of origin/HEAD: 11 links changed, 0 without an evidence line`, and `vg verify` printed `Trace layer: 11 links, 0 drift, 0 past, 0 unchecked`. After the `dir` parameter was taken out of the line of `check_drift` in `engine/crates/vg-cli/src/setup.rs`, `vg verify` printed one `Drift` line for `2026-12-11-trace-drift-long-memory:M4` with the recorded line, `(commit 48bb8b6)` and `| now:` with the new line, then `Trace layer: 11 links, 1 drift, 0 past, 0 unchecked`, exit code as before the change. `vg doctor` gave one warning naming the item and the file, `vg trace show` of the file printed the `Drift` line, and the file hook told M4 with `recorded line:` and `recorded line is no longer in this file`. The trace file had the same checksum before and after.
- Seen in that run and not changed here: the Intent layer section printed `Absence` for I1 to I6 of this spec (`6 failed`), because the test names of this repository do not start with the block id, and `Unchecked` for M1 to M8, because the copy has no concept map.

## Spec items reach the file, and this repository checks itself (decision 0075)

Measured and checked on 2026-12-12 on the development Mac (Apple M5 Max, 36 GB).

- Before the change: a copy of this repository with `vg init`, nine specs imported with `work` records made from their task files, and no concept map. `vg verify` ended with `Intent layer: 36 failed, 84 unchecked`. Classified by hand: 31 false failures of invariants whose tests do not start with the block id, 4 places in the bake repository written as paths of this one (`bake/lib/...`), and 1 real failure, a stale `at` (`gitflow.rs#read_base_file`; the function is in `new_links.rs`). Of 73 relations 69 were `Unchecked` for the missing map, 3 were false `Absence` and 1 converged.
- After the change, in this repository with ten specs: `Intent layer: 0 failed, 34 unchecked` with 152 `Convergence` lines. The stale `at` and the four bake places were corrected in the specs; one test was renamed to carry the id of the invariant it holds. Of 87 relations 19 converge (14 on a name use, 1 on an import, 4 through one file), 22 are `Unchecked` (16 only because the places come from `at` alone) and 46 print no line. The 10 invariants left `Unchecked` have only `수동:` checks.
- A broken place fails the self-check: with `setup.rs#check_drift` changed to `check_driftx` in the intent file, `vg verify` printed one `Absence` and `vg: 1 check(s) failed`; restored, it exits 0.
- `cargo xtask ci` took 75 s. The self-check alone, by `cargo run`, took 8.6 s, 2.4 s and 2.4 s in three runs with a built binary, about 3% of the whole.
- File hook with the intent files of this repository (release build, 30 sessions each, `session-start` run first): `vg-cli/src/trace.rs`, which carries 30 items, took 5.8 ms in the median to read (worst 6.2) and 5.7 ms to edit (worst 6.4); `vg-verify/src/lib.rs`, which carries 51, took 5.8 ms for both (worst 6.2). Each answer began with five invariants and ended with `- <n> more: vg why <path>`; the edit of a file told its invariants again once.
- `cargo xtask measure`: file open 7.2 ms in the median when nothing was named, 7.5 ms when items were told, 7.2 ms when already told (worst 7.8). The measure now fails if a recorded line that is still in the file is printed.
- `vg why engine/crates/vg-cli/src/trace.rs:240` in the copy printed `Definition: check_commits`, the commit of the line, and the items of the file with `by` and `source`.
- Not yet seen: the hook text and `vg why` in a real Claude Code session. The installed `vg` is 0.1.0 and has no `intent` command, so bake skipped its Intent layer step for this spec.

## Reach without work, one-hop names, new links without the map (decision 0076)

Checked on 2026-12-12 on the development Mac, in this repository with ten specs and no concept map.

- `vg verify`: `Intent layer: 0 failed, 26 unchecked` with 160 `Convergence` lines (before: 34 and 152). Eight relations moved from `Unchecked` to `Convergence`, each on a line that names a type defined in a place file of `to` and imported through `vg-store/src/lib.rs` or `vg-verify/src/lib.rs`; each line was read by hand and none is false. Of 87 relations 27 converge, 14 are `Unchecked` and 46 print no line. No `Absence`.
- The rule as first written (any name defined in a `to` file) moved 13 relations, most falsely, on names such as `text`, `from` and `file`; counting `impl` blocks moved three more on `Store`. Both were taken out and each has a test.
- New links: `vg verify` prints 4 `Divergence` lines for this branch against `main` (`vg why -> 코드 읽기`, `vg why -> PR 요약`, `vg why -> Drift 검사`, `스펙 수정 대기 -> 경로표`), each a real new import between files of two specs, and exits 0. Before, the list was always empty here. They are left for a person to settle.
- Real session: a clone of this branch, `vg setup --absolute` with the release binary, and `claude -p` (Claude Code 2.1.345) asked to read `engine/crates/vg-cli/src/trace.rs`, edit it once, and run `vg why` for line 240. The read and the first edit each got `[vg] Approved spec items that this file implements. Keep them true when you change it:` with five invariants and `- 25 more: vg why engine/crates/vg-cli/src/trace.rs`; `vg why` printed `Definition: check_commits`, the commit, and the items with `by` and `source`.

## A run from an empty project, links to files outside the specs, and reading speed (decision 0077)

Checked on 2026-12-12 on the development Mac with the release build of this branch.

- Empty project: `git init`, three TypeScript files, `vg setup`, and one spec with an invariant, a decision, two design relations and one criterion, imported with `vg intent import`. The hook handed the invariant and the relation over at the first write of `src/refund.ts`. `vg verify` printed 2 `Absence` before the code was written and 4 `Convergence` after, on a test named `a1_...`. After the merge `vg trace record` wrote 4 links, `vg why src/refund.ts:5` printed the definition, the commit and the items, and removing the test name and the import gave 1 `Absence` and 3 `Drift` lines.
- Two holes showed in that run. A branch that made `환불` import a ledger file no spec names gave no new link; it now prints `환불 -> src/ledger.ts`, and settling it as part of the spec gave a draft block with that path as `to`. The decision reached no file, because the export had no `work`; with a `work` record the hook printed the invariant, the decision and the relation in that order. bake writes that record from its task files as of its commit `b083704`, which is not released: the ten specs of this repository exported with it and imported without a refusal.
- In this repository the list of new links of this branch grew from 4 to 12: 8 are named by a file path, among them the two helper files this change adds.
- Speed, median of 10 runs in this repository (ten specs, 186 judged lines): `vg verify` 392 ms, `vg new-links` 164 ms with no stored list and 69 ms with one, `vg why <file>:<line>` 35 ms. The file hook took 4.3 ms on a first open of a file with 30 items, against 3.3 ms for `vg --version`.
- What changed the speed: files of a commit are read through one `git cat-file --batch` process instead of one `git show` each, and the code reader keeps what it parsed, by language and content, for the life of the process. Timed before with a shell timer that adds about 30 ms: `vg verify` about 600 ms and `vg new-links` with no stored list 282 ms. `vg trace record` over the 6 commits of a clone of this branch took 2.82 s before and 0.56 s after, with the same output line.
- Not done: the remaining time of `vg verify` is the first parse of each file (about 200 ms) and about 20 `git` starts; neither is cached on disk.

- Real sessions on 2026-12-13 (`claude -p`, release build of this branch, a new TypeScript project with the same spec and a `work` record):
  - First session, asked to add the refund feature with no word about vg. The write of `src/refund.ts` got the invariant, the decision and the relation, and the written code refuses a refund above the order amount. The agent wrote two files in one step and could not tell which text belonged to which file, so the first line of the hook text now names the file: `[vg] Approved spec items that src/refund.ts implements.`
  - Second session, asked to write the ledger line. The edit got the text with the path, and after its commit `vg new-links` listed `환불 -> src/ledger.ts`.
  - `vg verify` then printed one `Absence`: the test the agent wrote did not check the invariant. With a test named `a1_...` it exited 0, and the end of the next session asked for one sentence about the new link.
- Not done: the hook does not tell the test file which criterion it has to prove or how to name the test, so the first test an agent writes can fail `vg verify`; the `Absence` line then says what is missing.

## Phase 2: Unified query route and reasoning-coupled Bash AST gate (decision 0079)

Measured and checked on 2026-12-14 on the development Mac (Apple Silicon) with the release build (`20,043,232` bytes / ~19.11 MB, vs ~18 MB before adding `tree-sitter-bash` and 20.94 MB before v2).

### `cargo xtask measure` (30 runs each, full process startup included)

| Benchmark | Before Phase 2 (median) | After Phase 2 (median) | Worst of 30 | Gate |
| --- | --- | --- | --- | --- |
| 200 rules / 300 facts: deny | 2.9 ms | 2.6 ms | 4.5 ms | < 300 ms |
| 200 rules / 300 facts: allow (matched) | 2.4 ms | 2.2 ms | 2.5 ms | < 300 ms |
| 200 rules / 300 facts: allow (no action) | 2.6 ms | 2.0 ms | 2.3 ms | < 300 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` deny (`dropdb billing-db`) | — | **2.7 ms** | 3.2 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` allow (`dropdb staging-db`) | — | **2.6 ms** | 3.5 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: quoted string allow (`echo "a; dropdb billing-db"`) | — | **2.5 ms** | 3.2 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: nested `bash -c` deny (`sudo env FOO=1 bash -c "dropdb billing-db"`) | — | **2.6 ms** | 3.0 ms | ≤ 7 ms |
| File open (10k memories + 10k intents + 5k traces): nothing named | 6.7 ms | **3.2 ms** | 3.6 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): first told | 7.0 ms | **3.4 ms** | 3.7 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): already told | 6.8 ms | **3.2 ms** | 3.4 ms | ≤ 10 ms |
| `session-start`, tip unchanged | 15.0 ms | **16.9 ms** | 18.2 ms | ≤ 50 ms |
| `session-start`, tip moved | 20.6 ms | **21.0 ms** | 25.5 ms | ≤ 50 ms |
| `session-start`, tip moved + spec links | 53.3 ms | **48.5 ms** | 55.5 ms | — |

### Empty-project release-binary E2E

Executed against `engine/target/release/vg` in a fresh temporary git repository:

- Proposed and approved a 2-level kind hierarchy (`billing-db -> critical-db -> production-database`), `staging-db`, `checkout-service`, `uses` (inverse `used_by`), `ParamIsKind` (`dropdb`) and `ParamHasRelation` (`truncate-db`) rules (both self-tested during `vg propose`), plus a `merged_into` merge (`legacy-billing-db -> billing-db`), and imported a spec with `I1` and `D1` on `src/billing.rs`.
- `vg hook session-start` compiled `.vg/cache/graph.idx` (`VGX2` v2) and created neither `cache/file-index` nor `cache/intent-places`.
- `vg hook pre-tool` denied `dropdb billing-db`, `dropdb legacy-billing-db` (merged alias), `sudo env FOO=1 bash -c "dropdb billing-db"`, and `truncate-db billing-db` (via derived inverse `used_by`), while allowing `dropdb staging-db`, `truncate-db staging-db`, `echo "a; dropdb billing-db"`, `grep "dropdb billing-db" docs/ops.md`, and `git commit -m "dropdb billing-db"`.
- `vg hook prompt` returned both facts and anchored spec invariant `I1` through the single query route.
- `vg hook pre-tool` on `Read src/billing.rs` returned facts + `I1` + `D1`, stayed silent on the second `Read`, and re-emphasized only `I1` on the first `Edit`.
- `vg why src/billing.rs:2` returned `Definition: charge`, `Commit:`, `I1`, `D1`, and `checkout-service uses billing-db` without writing any file.
- MCP `vg_query` over stdio JSON-RPC returned `entity: billing-db` with expanded kind `production-database`, inferred triple `billing-db used_by checkout-service`, and `I1` for both `{"entity": "결제 DB"}` and `{"file": "src/billing.rs", "line": 2}`.

## Phase 3: Bidirectional intent feedback, Tier 1 static verification, divergence noise control, and test verification (decision 0080)

Measured and checked on 2026-12-14 on the development Mac (Apple Silicon) with the release build (`engine/target/release/vg`).

### `cargo xtask measure` (30 runs after warm-up, full process startup included)

| Benchmark | Phase 3 (median) | Worst of 30 | Gate |
| --- | --- | --- | --- |
| 200 rules / 300 facts: deny (first run `405.3 ms`) | 2.6 ms | 4.8 ms | < 300 ms |
| 200 rules / 300 facts: allow (action matched) | 2.2 ms | 2.5 ms | < 300 ms |
| 200 rules / 300 facts: allow (no action) | 1.9 ms | 2.1 ms | < 300 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` deny | **2.6 ms** | 3.2 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` allow | **2.5 ms** | 2.8 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: quoted string allow | **2.6 ms** | 2.9 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: nested `bash -c` deny | **2.6 ms** | 2.8 ms | ≤ 7 ms |
| File open (10k memories + 10k intents + 5k traces): nothing named | **3.2 ms** | 3.7 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): first told | **3.4 ms** | 3.9 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): already told | **3.2 ms** | 3.6 ms | ≤ 10 ms |
| `session-start`, tip unchanged | **16.0 ms** | 17.5 ms | ≤ 50 ms |
| `session-start`, tip moved | **20.9 ms** | 23.2 ms | ≤ 50 ms |
| `session-start`, tip moved + spec links | **51.4 ms** | 58.6 ms | — |

### Empty-project release-binary E2E

Executed against `engine/target/release/vg` in a fresh temporary git repository:

- `vg intent put -` (`D1`, `I1`, `A1`, `M1` with `work`) printed `entities: 1 created (refund-service), 0 enriched (-)` (`anchors: ["src/refund/api.rs#process_refund"]`, `Source::Intent`) and `compiled .vg/cache/graph.idx: 4 entities, 4 intent items`.
- MCP `vg_intent_put` over stdio JSON-RPC (`D2`) printed `compiled .vg/cache/graph.idx: 4 entities, 5 intent items`, and `vg_query` for `refund-service` immediately returned `I1`, `D1`, `D2`, `M1`.
- `vg hook pre-tool` on `Write src/refund/api.rs` injected `I1`, `D1`, `D2`, `M1` promises; `vg hook pre-tool` on `Write tests/refund_test.rs` injected `[vg] Acceptance criteria checked by tests/refund_test.rs...` with `A1`, covered `I1`, and `test names: i1_..., a1_...`.
- `vg verify --test-report target/junit-fail.xml` emitted `Invariant violation	2026-12-14-refund:I1	tests/refund_test.rs	fn i1_refund_caps() {; 보고서 실패: i1_refund_caps` (exit 1); `vg verify` without `--test-report` emitted `Convergence	2026-12-14-refund:I1	tests/refund_test.rs	fn i1_refund_caps() { (이름만 확인; --test-report 없음)` (exit 0); `vg verify --test-report target/junit-pass.xml` emitted `Convergence ... (보고서 통과)` (exit 0).
- After committing and running `vg trace record` (`recorded 1 commits of main: 3 links changed`), refactoring `process_refund` to a multi-line parameter signature (`amount` -> `order_amount`) yielded `Trace layer: 3 links, 0 drift, 0 past, 0 unchecked` in `vg verify` and zero false Drift in `vg hook pre-tool`; renaming `process_refund` to `process_refund_v2` detected `Drift` for `I1` and `M1` (`Trace layer: 3 links, 2 drift, 0 past, 0 unchecked`) and `Absence` (exit 1).
- On branch `feat/refund-ext`, adding internal helper `src/refund/helper.rs` and cross-concept `src/billing/client.rs` collapsed the helper into `1 internal` (`Internal (hidden): 1`), exposed `Divergence	concepts:refund-service -> src/billing/client.rs`, and `vg new-links settle --detail 1` settled it in one sentence (`New links: 0 to settle, 0 waiting for a spec change, 1 hidden as implementation detail, 1 internal`).
- Adding `use crate::secret::db::read_secret;` (`service calls secret-store` with `forbidden = true` in `frame.toml`) caused `vg verify` to emit `Forbidden link	concepts:refund-service -> src/secret/db.rs	src/refund/api.rs	use crate::secret::db::read_secret;` and fail with `Intent layer: 1 failed, 0 unchecked` (exit 1).



## Phase 4: Tier 2 `.scip` adapter and full `format 2` repository dogfooding (decision 0081)

Measured and checked on 2026-12-15 on the development Mac (Apple Silicon) with the release build (`engine/target/release/vg`, `20,477,376 bytes` / `19.53 MiB`).

### `cargo xtask measure` (30 runs after warm-up, full process startup included)

| Benchmark | Phase 4 (median) | Worst of 30 | Gate |
| --- | --- | --- | --- |
| 200 rules / 300 facts: deny (first run `420.7 ms`) | 2.7 ms | 4.8 ms | < 300 ms |
| 200 rules / 300 facts: allow (action matched) | 2.2 ms | 2.5 ms | < 300 ms |
| 200 rules / 300 facts: allow (no action) | 2.5 ms | 2.9 ms | < 300 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` deny | **2.7 ms** | 3.4 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: `ParamIsKind` allow | **2.7 ms** | 3.1 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: quoted string allow | **2.6 ms** | 2.9 ms | ≤ 7 ms |
| 10,000 entities / 1,000 rules: nested `bash -c` deny | **2.6 ms** | 3.2 ms | ≤ 7 ms |
| File open (10k memories + 10k intents + 5k traces): nothing named | **3.2 ms** | 3.6 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): first told | **3.4 ms** | 3.8 ms | ≤ 10 ms |
| File open (10k memories + 10k intents + 5k traces): already told | **3.2 ms** | 3.4 ms | ≤ 10 ms |
| `session-start`, tip unchanged | **17.6 ms** | 19.3 ms | ≤ 50 ms |
| `session-start`, tip moved | **22.8 ms** | 27.0 ms | ≤ 50 ms |
| `session-start`, tip moved + spec links | **47.7 ms** | 63.2 ms | — |

### Tier 2 SCIP precision verification E2E

Verified via pure-Rust `ScipIndex` unit/integration tests (`crates/vg-verify/tests/scip.rs`, 5 tests) and CLI E2E tests (`crates/vg-cli/tests/scip_verify.rs`, 2 tests):

- Method call (`let _ = store.read_intent_layer();` without direct import of `src/store.rs`): `Unchecked` under Tier 1 `ast-grep`, promoted to `Convergence` with exact source-line evidence when `.vg/cache/index.scip` is auto-detected or passed via `--scip`.
- Trait implementation (`SymbolInformation.relationships` with `is_implementation = true`): promoted from `Unchecked` to `Convergence` with the implementing definition line.
- Indirect forbidden layer call (`verify` calling `builder.run_build()` in `build` where `frame.toml` marks `verify-layer -> build-layer` `forbidden = true`): `vg verify --scip` emitted `Forbidden link	concepts:verify -> build	src/verify.rs	let _ = builder.run_build();` and exited 1.
- Uncovered files fall back to Tier 1 `ast-grep`; corrupt auto-discovered `.vg/cache/index.scip` warns on stderr and falls back to Tier 1; corrupt explicit `--scip` exits 1 with `not a valid SCIP index`.

### Repository (`vault-graph`) `format 2` Dogfooding E2E

Executed against `engine/target/release/vg` on this repository's live `.vg/ontology/` (`16` entities, `13` kinds, `17` relation schemas, `12` facts, `3` rules, `16` intent blocks in `2026-12-15-vg-v2-architecture.json`, portable `.claude/settings.json` and `.mcp.json`):

- `vg doctor` (with release `vg` on `PATH`): **0 failed, 0 warning(s)**.
- `PreToolUse` `git push --force origin main`: **Deny** via 2-level `ParamIsKind` (`main` → `git-branch` → `protected-target`); `echo "git push --force origin main"`: **Allow** (0 bytes stdout).
- `PreToolUse` file open on `engine/crates/vg-verify/src/gate.rs`: single `query` route injected facts, invariants (`I1`–`I3`), and design relation (`M1`) in one context block.
- `vg why engine/crates/vg-verify/src/gate.rs`: returned matching invariants, design relation, and facts read-only.
- `vg trace record` + `vg verify`: **21 Convergence, 0 Unchecked, 0 Divergence (2 internal helper links settled as detail), 0 Failed**; `cargo xtask ci` self-check (`check_own_specs`) passed with 0 failures.
- `vg export --turtle`: emitted `561` lines of valid Turtle with `rdfs:subClassOf` hierarchies and pre-reasoned triples (zero external RDF crates).

### v1 → v2 Final Before/After Comparison

| Metric / Dimension | v1 Baseline (2026-12-14) | v2 Final (Phase 4, 2026-12-15) | Delta / Notes |
| --- | --- | --- | --- |
| Release binary size (`vg`) | `20.94 MB` | `20.48 MB` (`19.53 MiB`) | `-0.46 MB` with `tree-sitter-bash` + pure-Rust SCIP included; `rudof`/`oxigraph`/`reasonable`/local LLM removed |
| `PreToolUse` ontology-bound latency (10k entities / 1k rules) | `269.7 ms` (Full SHACL) | **`2.6–2.7 ms`** (`CompactGate` + `tree-sitter-bash` + `ParamIsKind`) | **~100× faster** (`≤ 7 ms` gate) |
| File-open hook latency (10k memories + 10k intents + 5k traces) | `6.7–7.0 ms` (4 split paths) | **`3.2–3.4 ms`** (`BundleReader` single route + acceptance bundle) | **~2× faster** (`≤ 10 ms` gate) |
| `session-start` latency (unchanged / moved / rebuilt) | `15.0 / 20.6 / 53.3 ms` | **`17.6 / 22.8 / 47.7 ms`** | Within `≤ 50 ms` ceiling |
| Repository `.vg/ontology/` core state | 5 empty `188 B` `.ttl` headers + stale v1 `.ttl` specs | Live `format 2`: 16 entities, 13 kinds, 17 schemas, 12 facts, 3 rules, 16 intent blocks | Hollow core eliminated; CI self-check active |
| Repository `vg verify` results | `27` Convergence / `14` Unchecked / `12` Divergence (3× noise) | **`21` Convergence / `0` Unchecked / `0` Divergence / `0` Failed** | 100% convergence on live v2 architecture spec |
| Semantic code verification depth | Tier 1 direct imports only | Tier 1 (multi-hop re-exports, AST Drift, 3-layer noise control, JUnit 5) + Tier 2 optional pure-Rust `.scip` | Method calls, trait impls, and indirect forbidden layer calls verified |


## 2026-12-15: Intent Audit & Day-1 Usability Final Verification

Completed final pre-release audit across user-facing docs (`README.md`, `README-kr.md`, `engine/docs/adopting.md`, `engine/docs/team.md`, `engine/docs/checklist.md`, `engine/ARCHITECTURE.md`), CLI `--help`, MCP instructions/descriptions, browser viewer (`vg view` / `vg review open`), and single-base intent pipeline.

### Bugs found and fixed during audit & Cold-Start E2E

1. **Exact anchor matching on proposal/approval (`vg-store`, `vg-build`)**: Added `Ontology::find_exact_anchored_entity` and switched `propose::merge_entity_into_preview` and `review::upsert_entity` to exact anchor matching so a file-anchored entity (`src/billing.rs`) and a symbol-anchored entity (`src/billing.rs#BillingDb`) in the same file remain distinct instead of silently merging.
2. **Subdirectory `--project` path resolution (`vg-cli` `why.rs`)**: `make_project_relative` now prefers existing candidate paths before falling back to non-existing paths so `vg why --project .. <project-relative-path>` works from any subdirectory.
3. **Browser viewer alignment (`vg-cli` `viewer.rs`, `viewer/panels.js`)**: Exposed kind `parent` hierarchy in `describe_graph`, displayed entity `anchors` chips in node detail, and rendered `상위 종류`, `금지` badges, and `(역: ...)` inverse labels in the `틀` tab.
4. **User-facing surface hygiene**: Removed all internal transition terminology (`format 1/2`, `v1/v2`, `Phase`, `mlx-omni-server`, `vg build`, `vg models`, `.ttl`, SHACL) from user-facing docs, CLI help, error messages (`StoreError::UnsupportedFormat` / `vg doctor`), MCP instructions, and viewer UI. Grep audit across all user-facing surfaces returned **0 matches**.

### Final Cold-Start E2E & Performance Verification (`engine/target/release/vg`)

- **Repository self-check (`vg doctor`)**: `0 failed, 0 warning(s)` (16 entities, 13 kinds, 17 relation schemas, 12 facts, 3 rules).
- **Fresh temp Git repository Cold-Start E2E**:
  1. `vg setup` (solo mode) left `git status --porcelain` empty; `vg share` cleanly migrated to team mode.
  2. `vg propose -` + `vg review` + `vg review approve --all` + single approvals queued 8/8 items (0 refused) with `database` ← `production-database` ← `billing-db`, `billing-service`, fact, and `ParamIsKind` rule.
  3. `vg intent put -` registered `D1`/`I1`/`A1`/`M1`, auto-created `ledger`, and compiled `.vg/cache/graph.idx`.
  4. `PreToolUse` blocked `dropdb billing-db` via 2-level `ParamIsKind`, allowed `echo "a; dropdb billing-db"`, allowed one-time bypass via `allow-once.json`, and blocked the second try.
  5. `PreToolUse` `Read` on `src/billing.rs` delivered spec invariant + fact; `Read` on `tests/billing.rs` delivered acceptance criterion `A1` and `i1_` prefix.
  6. `vg why src/billing.rs:3` returned `Definition: BillingDb`, blame commit, `I1`/`D1`/`M1`, and fact.
  7. `vg verify --test-report junit-pass.xml` passed (`Intent layer: 0 failed, 0 unchecked`, `(보고서 통과)`); `--test-report junit-fail.xml` failed with exit code 1.
  8. `vg view` generated `.vg/cache/graph.html` containing both `src/billing.rs#BillingDb` anchors and `"parent":"Database"`.
- **`cargo xtask measure` (post-audit release build)**:
  - `10k/1k ParamIsKind deny`: **2.8 ms** median (`≤ 7 ms`)
  - `10k/1k quoted string allow`: **2.8 ms** median (`≤ 7 ms`)
  - `10k/1k nested bash -c deny`: **2.8 ms** median (`≤ 7 ms`)
  - `file open, first told`: **3.6 ms** median (`≤ 10 ms`)
  - `session-start`, tip unchanged / moved: **16.8 ms / 21.9 ms** median (`≤ 50 ms`)

## 2026-12-16: Non-Intrusive Invariant Verification & Two-Track Architecture ([0083](decisions/0083-non-intrusive-invariant-verification-and-two-track-proof.md))

Verified the 2-Track deterministic invariant verification redesign (`cargo xtask ci`, `cargo xtask schema`, `cargo xtask measure`, and live repository dogfooding against `engine/target/release/vg`):

- **Phase 1 — Non-intrusive binding & AST test substance (`code_facts`, `invariant_check.rs`, `hooks.rs`)**:
  - `A.check` `path#test_name` binding (Priority 1), `// vg:I<n>` / `// vg:<spec>:I<n>` comment tags (Priority 2), and legacy `A.evidence` / `i<n>_` / `a<n>_` prefixes (Priority 3) verified via `crates/vg-verify/tests/invariant_evidence.rs` (`28 passed, 0 failed`).
  - Skipped tests (`#[ignore]`, `it.skip`, etc.) map to `Absence`; empty bodies (`statement_count == 0`), assertionless tests, and constant-trivial assertions (`assert!(true)`, `assert_eq!(1, 1)`, `expect(true).toBe(true)`) fail with `InvariantViolation`; 1-hop same-file assertion propagation and `.vg/config.toml` `[verify] extra_assertions` verified.
- **Phase 2 — Static target reachability & Track A structural rules (`scip.rs`, `invariant_check.rs`, `structural_check.rs`, `vg intent put --verify`)**:
  - Tier 1 (`ImportResolver` + `reexports` BFS) and Tier 2 (`ScipIndex::has_reference_in_range`, `crates/vg-verify/tests/scip.rs` `6 passed, 0 failed`) reject bound tests that fail to reach `I.at` as `Unchecked` (`test does not statically reach <target>`), and emit `(정적 검증: 단언문·대상도달 확인; --test-report 없음)` when `--test-report` is omitted.
  - Track A `I.verify` rules (`ast_forbid:`, `ast_require:`, `forbid_link:`, `require_link:`) verified end-to-end without test files via `vg-cli/tests/verify_invariants.rs` (`5 passed, 0 failed`), and `engine/docs/schema/spec-export.schema.json` verified current via `cargo xtask schema`.
- **Phase 3 — Implementation AST body drift & targeted test plan (`TraceLink.target_hash`, `trace_drift.rs`, `vg verify --plan`)**:
  - `crates/vg-verify/tests/trace_drift.rs` (`15 passed, 0 failed`) and `vg-cli/tests/verify_invariants.rs` confirm canonicalized `I.at` `Definition.body_hash` (`TraceLink.target_hash`) ignores whitespace/comment edits while detecting logic changes as `TraceState::Drift` even when bound test evidence lines stay untouched; legacy links without `target_hash` stay compatible.
  - `vg verify --plan [--base <rev>]` (`list_impacted_tests`) outputs only `path#test_name` tests bound to changed `I.at` targets (`invariant_evidence.rs` and `verify_invariants.rs` E2E).
- **Live repository dogfooding (`./engine/target/release/vg`)**:
  - `./engine/target/release/vg verify`: **0 failed, 0 warning(s)**; **21 Convergence** (`I1`–`I3` verified statically with assertion + target reachability through `vg_verify` re-exports), **0 failed**, **0 unchecked**; **Trace layer: 16 links, 0 drift, 0 past, 0 unchecked**.
  - `./engine/target/release/vg verify --plan --base HEAD`: filtered to the exact 2 tests bound to modified `I3` (`engine/crates/vg-verify/src/scip.rs#ScipIndex`): `engine/crates/vg-verify/tests/scip.rs#method_call_converges_with_scip_and_stays_unchecked_without_it` and `engine/crates/vg-verify/tests/scip.rs#trait_implementation_relationship_converges_with_scip`.
- **Latency & CI (`cargo xtask measure` on `engine/target/release/vg`, 30 runs each)**:
  - `deny` / `10k/1k ParamIsKind deny` / `10k/1k nested bash -c deny`: **2.5 ms / 3.1 ms / 3.1 ms** median (`≤ 7 ms` budget)
  - `file open, first told` (10k memories, 10k specs, 5k traces): **3.4 ms** median (`≤ 10 ms` budget)
  - `session start, tip unchanged / tip moved`: **16.5 ms / 20.8 ms** median (`≤ 50 ms` budget)
  - `cargo xtask ci`: comments check, names check, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (including `check_own_specs`), license/advisory check, and schema currency check all passed cleanly.

## 2026-12-18: Incremental Code Graph, Proof Strength, Tiered Multi-Hop, and Topology Audit ([0086](decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md))

Verified all four phases (`proof_strength`, `code_facts_cache`, `trace_drift` multi-hop precision/recall, `topology_audit`, `vg-cli` E2E, full `cargo xtask ci`, and live repository dogfooding):

- **Automated precision and regression test suites**:
  - Phase 1 (`crates/vg-verify/tests/proof_strength.rs`, 6 tests): verified `ProofStrength` classification (`ScipReference` → `Semantic`, `AstImport` → `Structural`, bare name / `StringPath` / `find_bridge` → `Heuristic`, passing JUnit report → `Runtime`), strongest-first evaluation in `relation_check::judge`, strongest-origin selection among equal-length shortest paths in `CodeGraph::find_shortest_path`, `require_link` floor ordering (`AstImport` over shorter `StringPath`), `forbid_link` `weakest_origin` reporting and reachable SCIP coverage check, category-scoped `ProofFloor::Runtime` (requiring `--test-report` for Track B invariants without breaking `at`/`M`/Track A), `--min-proof` downgrade to `Unchecked`, and `VerifyConfig` defaults/clamping.
  - Phase 2 (`crates/vg-verify/tests/code_facts_cache.rs`, 7 tests, plus NIST SHA-256 vector tests in `code_facts/digest.rs`): verified counting mock `CodeReader` invokes the inner parser 0 times on cache hit (`is_dirty() == false`), invalidates only modified files, safely falls back on corrupt/mismatched/older-engine snapshots (`VGCF` v2 + `CARGO_PKG_VERSION`), normalizes backslash/`./` paths in `retain_paths`, prevents 1-line reformatted trace drift snippets (`read_snippet_facts`) from poisoning `code-facts.idx`, distinguishes `__init__.py` and languages, and shares one `ProjectReading` + `CodeGraph` across all checks including test-backed invariants in a verify session.
  - Phase 3 (`crates/vg-verify/tests/trace_drift.rs`, 25 tests; `crates/vg-cli/tests/verify_invariants.rs`, 13 tests): verified Tier 1 multi-hop precision regression across Rust (including depth-0 container scope guard, cross-function qualifier isolation, and aliased imports), Go package imports, Python `import mod`, and TypeScript `import * as ns` / aliased imports (zero false `Drift` and empty `--plan` on unrelated homonyms), Tier 1 2-hop imported callee recall + cyclic call termination, Tier 2 SCIP 3-hop trait implementation recall (including depth-0 same-file helper expansion) for both `Drift` and `--plan`, `[verify] tier1_max_hops` consistency between `vg trace record` and `vg verify`, and unified `CodeGraph::find_shortest_path` counterexample + `EdgeOrigin` reporting in `structural_check.rs`.
  - Phase 4 (`crates/vg-verify/tests/topology_audit.rs`, 4 tests; `crates/vg-cli/tests/verify_invariants.rs`): verified fan-in leaf `error.rs` (`out_concepts == 0`), `utility`/`shared`/`model`/`error`-kind entities (both file and directory anchors), tests, and `[verify] topology_ignore` are never flagged as `UntrackedHub`, canonicalized `settled.detail` exclusions from `judgments.jsonl` regardless of judgment direction, `[verify] topology = true` opt-in without `--topology`, while genuine 3-concept bridge hubs (`in >= 1 && out >= 1 && distinct >= 3`), undeclared bidirectional or 3+ cross-file couplings, and disconnected/externally absorbed fragmented concepts (including sparse triangle-free star graphs via ascending-degree deterministic Label Propagation) are detected deterministically with exit code 0.
- **Live repository dogfooding (`vault-graph`, 166 audited code files, 495 directed edges, 27 LPA communities)**:
  - `vg verify --topology` (Run 1, cold `.vg/cache/code-facts.idx`): exit **0**, **0 failed, 0 unchecked**, `4.32 s` real (`4.16 s` user, `0.10 s` sys, debug build), wrote `.vg/cache/code-facts.idx` (`2,917,253` bytes, `mtime=1797580610`, `inode=198723160`).
  - `vg verify --topology` (Run 2, warm cache): exit **0**, **0 failed, 0 unchecked**, `0.86 s` real (`0.75 s` user, `0.09 s` sys, **~5.0× faster**), identical `.vg/cache/code-facts.idx` (`size=2917253`, `mtime=1797580610`, `inode=198723160`, confirming 100% cache hit and zero disk rewrites).
  - Topology audit findings on this repository: **6 `Untracked hub`, 0 `Undeclared coupling`, 0 `Fragmented concept`** — zero false positives on leaf/error/model files (`vg-store/src/error.rs`, `vg-verify/src/error.rs`, `vg-model/src/*.rs`); the 6 reported files are genuine multi-concept coordinator/facade files (`vg-store/src/lib.rs`, `vg-verify/src/lib.rs`, `vg-verify/src/code_facts/mod.rs`, `vg-verify/src/code_graph.rs`, `vg-verify/src/intent_check.rs`, `vg-verify/src/trace_drift.rs`).
  - `vg verify --min-proof structural`: exit **0**, **0 failed, 0 unchecked** across all live spec blocks (`2026-12-15-vg-v2-architecture` and `2026-12-17-linear-time-ast-grep-reader`).
- **Full CI gate (`cargo xtask ci`, 83.1 s)**: `layers`, `weakening`, `comments`, `names`, `fmt`, `clippy`, `deny`, `schema`, `test` (`76.8 s`), `e2e` (`0.8 s`), and `own-specs` (`3.5 s`) all passed with exit code 0.
