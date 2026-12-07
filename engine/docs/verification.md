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

The test `one_check_with_200_rules_takes_less_than_300_ms` in `crates/vg-verify/tests/gate.rs` asserts the same limit inside the test process. In a debug build its worst run was 188 ms.

## Model server

Verified by running, not by evaluating quality. The user evaluates models.

- `vg models start` started `mlx-omni-server` with `HF_HUB_CACHE` set to the configured folder, and the server listed the models of that folder.
- The embeddings address served `mlx-community/bge-m3-mlx-fp16` and returned vectors of 1024 numbers.
- `vg build` on a Korean and English document of 13 lines made one call to `mlx-community/Qwen2.5-14B-Instruct-4bit` with the JSON schema and took 18 seconds. The answer parsed into `Extraction` without a retry.
- The first prompt gave no field explanations, and the model filled the rule fields wrongly. The model does not see the schema. After the prompt explained the fields and showed one example, the rule came back in the right shape.
- The pattern the model wrote captured the word after `--force`, so it recognizes `git push --force main` but not `git push --force origin main`. A person sees the pattern in `vg review` before approving. This is the reason rules need approval.

## Real Claude Code session

Verified with Claude Code 2.1.337 in headless mode (`claude -p`) in a throwaway project. Hooks were configured in `.claude/settings.json` and the MCP server in `.mcp.json`, as in [setup.md](setup.md).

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
