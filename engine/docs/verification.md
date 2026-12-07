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

Done on the development Mac with Claude Code in headless mode (`claude -p`, several turns with `--continue`), following [guide.md](guide.md) from the top.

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
