# Adopting vg in a repository

This guide is for the person who adds `vg` to a repository and maintains its ontology, rules, and specs. Teammates only need [team.md](team.md).

You need a Mac with Apple Silicon (or build from source with `rustup`) and a supported coding agent ([Claude Code](https://claude.com/claude-code), Codex CLI, or Cursor). `vg` calls no local model server: your coding agent proposes knowledge through MCP or CLI, and `vg` verifies, pre-reasons, and enforces deterministically.

## 1. Install

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

The script downloads the newest engine release, checks its SHA-256, and installs `~/.local/bin/vg`. Run it again to update. `VG_VERSION=0.1.0` installs a pinned version and `VG_INSTALL_DIR` picks another folder. An older Python `vg` in the same folder is kept as `vg-py`.

To build from source instead: clone this repository and run `cargo xtask install` in `engine/`.

## 2. Connect the repository

Run this at the top folder of the repository:

```sh
vg setup
```

`vg setup` is idempotent and preserves existing hooks and MCP servers. Until git tracks `.vg/ontology`, it runs in **solo mode**: it writes only personal files (`.vg/` is ignored via `.vg/.gitignore`, hooks go into `.claude/settings.local.json`, and MCP registers locally) so `git status` stays clean.

When you are ready to share with teammates, switch to **team mode** and commit:

```sh
vg share
git add .vg .claude/settings.json .mcp.json
git commit -m "chore: add vg"
```

| What is committed | Why |
| --- | --- |
| `.vg/ontology/frame.toml` | Kinds (with optional parent hierarchy) and allowed/forbidden relation schemas. |
| `.vg/ontology/entities.jsonl` | Project entities (aliases, kinds, code anchors, evidence). |
| `.vg/ontology/facts.jsonl` | Published facts with evidence quotes. |
| `.vg/ontology/rules.jsonl` | Published blocking rules and their self-test examples. |
| `.vg/ontology/intent/*.json` | Approved design specs (decisions, invariants, acceptance criteria, relations). |
| `.vg/ontology/judgments.jsonl` | Append-only record of human review decisions. |
| `.vg/ontology/.gitattributes` | Tells git (`merge=union`) to keep entries from both sides on merge. |
| `.vg/ontology/format` | Internal schema version guard so older engines fail open instead of guessing. |
| `.vg/config.toml`, `.vg/.gitignore` | Shared hook (`stop_mode`), review (`auto_publish_*`), new-link policy, and trace settings, plus personal-file ignore rules. |
| `.claude/settings.json`, `.mcp.json` | Portable hooks (running `vg` from `PATH`) and the `vg` MCP server. |

Personal files stay out of git through `.vg/.gitignore`: recorded prompts (`sessions/`), compiled caches (`cache/graph.idx`, `cache/vault.json`, etc.), lock files, linked Vault paths (`local.toml`), logs (`ontology/log/`), pending proposals (`ontology/proposed/`), held facts (`ontology/held/`), and local git traces (`ontology/trace/`).

A teammate who has not installed `vg` is never blocked: their agent works as before, and session start prints one install line.

To also connect Codex CLI or Cursor:

| Command | What it writes | Notes |
| --- | --- | --- |
| `vg setup --codex` | `.codex/hooks.json`, `[mcp_servers.vg]` in `.codex/config.toml` | Codex reads `.codex/` in trusted projects after you review hooks with `/hooks`. |
| `vg setup --cursor` | `.cursor/hooks.json`, `.cursor/mcp.json` | Cursor runs project hooks in trusted workspaces; prompt context arrives after the first tool call. |
| `vg setup --git-hooks` | `.git/hooks/pre-push` (`# >>> vg pre-push >>>` block) | Idempotently adds `vg verify` before `git push` while preserving any existing hook (bypass once with `git push --no-verify`). |

Claude Code loads `.claude/settings.json` only from the folder a session starts in. If teammates start Claude Code in a subfolder (for example `packages/api`), run `vg setup` once in that subfolder and commit its settings files. All knowledge stays in the one `.vg/` folder at the repository root.

## 3. Bootstrap ontology and rules with your agent

Start Claude Code at the repository root, allow the `vg` MCP server, and delegate initial setup in conversation:

```text
Analyze this project's docs and code, then propose the initial vg ontology (entities, kinds, relation schemas) and team rules.
```

The agent submits structured proposals through `vg_propose` (or `vg propose <file|->` in the terminal). `vg` mechanically checks every quote against project files, validates facts against `frame.toml`, and self-tests every rule against its blocked and allowed examples. Nothing blocks until you approve it.

To state a rule, fact, or entity directly in your own words:

```text
Team rule: never force push to main. Open a pull request instead.
```

Claude calls `vg_state` with your exact quote. Because the quote matches your recorded message, the rule publishes immediately on your machine (and reaches teammates when you commit `.vg/ontology/`).

Rules can target both literal command patterns and ontology kinds or relations (`ParamIsKind`, `ParamHasRelation`): for example, one rule blocking `dropdb` on any entity of kind `production-database` automatically blocks every child database entity under that kind hierarchy.

Manage published rules from the terminal anytime:

```sh
vg rules                                      # list published rules and run their self-tests
vg rules test <id> 'git push -f origin main'  # print blocked or allowed
vg rules edit <id> --values main,release      # edit a rule (must still pass its self-test)
vg rules retire <id>                          # remove a rule
```

An id can be shortened to its prefix. When a rule blocks a command by mistake, add an exception instead of rewriting the whole pattern:

```sh
vg rules edit <id> --add-exception 'npm\s+publish\s+--dry-run' --also-allow 'npm publish --dry-run'
```

## 4. Review proposals, facts, and the browser viewer

Pending agent proposals show a non-blocking one-line digest at the end of a turn by default (`[hooks] stop_mode = "digest"`, configurable to `"block"` or `"off"` in `.vg/config.toml`), so you can batch review before opening a PR via `vg review` or `vg review open`. Optionally, enable `[review] auto_publish_grounded_entities = true` or `auto_publish_fitting_facts = true` to publish quote-grounded non-blocking items as `confirmed = false` for post-hoc opt-out review (`Rule`, `Kind`, `RelationSchema`, and `Merge` always require human approval):

```sh
vg review                                     # list pending proposals and concept bindings
vg review approve --all --except 3            # approve batch kinds/relations/concepts except #3
vg review approve <id>                        # approve a single rule, entity, fact, or merge
vg review reject <id>                         # reject a proposal (never proposed again)
```

Facts that contradict `frame.toml` (wrong kind or reversed direction) are held back with the reason instead of being published (`vg facts held`). Conflicting facts are reported without blocking (`vg facts conflicts`, `vg facts keep-both`). Outdated facts can be retired or replaced (`vg facts replace <old> --with <new>`, `vg facts retire <id>`).

Inspect or edit the graph in a browser:

```sh
vg view --open                                # generate standalone .vg/cache/graph.html and open it
vg review open                                # open editable local viewer (Ctrl-C or Enter to stop)
```

In `vg review open`, you can inspect the collapsible nested schema architecture view, assign or propose kinds, rename or merge entities (keeping a `merged_into` redirect so old references keep working), confirm/edit/replace facts, edit `frame.toml`, settle individual or whole groups of new code links (`이 그룹 모두 구현 세부`), and undo any correction under `수정 기록`.

Example `.vg/config.toml` for teams that want opt-in auto-publishing of quote-grounded, schema-fitting non-blocking items alongside the default PR-batch workflow:

```toml
[hooks]
stop_mode = "digest"                 # "digest" (default) | "block" | "off"

[review]
auto_publish_grounded_entities = true  # opt-in: publishes grounded entities with known kinds
auto_publish_fitting_facts = true      # opt-in: publishes FrameVerdict::Fits triples as confirmed = false

[new_links]
auto_detail_low_priority = true      # default: hides utility/shared links (forbidden still fails verify)
auto_detail_inside_frame = false     # opt-in: also hide links already allowed by frame.toml
```

Even with both `[review]` flags enabled, blocking or schema-mutating proposals (`Rule`, `RelationSchema` including `forbidden = true`, `Kind`, and `Merge`) always wait in `proposed/` until a person approves them.

To also run `vg verify` automatically before every `git push` without overwriting existing hooks:

```sh
vg setup --git-hooks                 # installs # >>> vg pre-push >>> block in .git/hooks/pre-push
                                     # bypass once with: git push --no-verify
```

To include your own Markdown notes, link a Vault:

```sh
vg vault add ~/vaults/my-vault
```

`vg` reads Vault pages deterministically by entity name matching and never writes to your Vault. Vault links are personal (`local.toml`) and never committed.

## 5. Specs, code verification, and CI

`vg` tracks approved design specs (`D` decisions, `I` invariants, `A` acceptance criteria, `M` design relations) in `.vg/ontology/intent/<spec-id>.json`. You can record them either from [bake](https://github.com/cutehackers/bake) (`bake spec export <id> | vg intent import -`) or directly without bake using `vg intent put` or the `vg_intent_put` MCP tool.

1. **Entity sync.** Importing or putting a spec automatically creates or enriches project entities with code anchors from `M` blocks and `at` places, and recompiles `.vg/cache/graph.idx`.
2. **Timely reminders.** When your agent opens a source file, the hook delivers up to 5 relevant spec items (invariants and decisions first), rules, facts, and Vault pages. When opening a test file listed in an `A` block's `check` field, it also injects the acceptance criteria and test naming prefixes (`i<n>_`, `a<n>_`).
3. **Static verification.** Run `vg verify` after coding (and in CI):
   - Checks that ontology files load, rules pass self-tests, and no merge leftovers remain.
   - Verifies `at` places, `M` design relations (including multi-hop barrel re-exports), and `I` invariants (matched by test name or `A` evidence).
   - Pass `--test-report <junit.xml>` to fail on failed or skipped invariant tests (without running tests itself).
   - Pass `--scip <index.scip>` (or place `index.scip` at the repo root or `.vg/cache/index.scip`) to automatically promote method calls, type references, and trait implementations to semantic verification.
   - Escalates code links that violate a `forbidden = true` relation schema in `frame.toml` to a failing `Forbidden link`.
4. **New links outside specs.** When changed code introduces a cross-concept link not in any `M` block (filtering out private internal helpers and, by default, `utility`/`shared` low-priority targets via `[new_links] auto_detail_low_priority = true`), `vg new-links`, `vg review open` (including group bulk-settle), and the Stop hook surface the remaining links to add to the spec or mark as an implementation detail. Forbidden relation violations always fail `vg verify`.
5. **Trace and `vg why`.** `vg trace record` runs in the background when the record branch moves, keeping the commit and evidence line of each converged promise. `vg why path/to/file:12` shows enclosing definitions, blame commit, spec promises, rules, and facts. AST-based Drift detection avoids false warnings from formatting or line-wrapping refactors.

Example GitHub Actions workflow (remove `paths` to verify every code pull request against specs):

```yaml
name: vg
on:
  pull_request:
    paths: [".vg/**"]
jobs:
  verify:
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - run: curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
      - run: ~/.local/bin/vg verify --base "origin/${{ github.base_ref }}" | tee -a "$GITHUB_STEP_SUMMARY"
```

## 6. Merges and changing documents

- **Merges**: `.vg/ontology/.gitattributes` configures `merge=union` for `*.jsonl`, so branches adding different entries merge cleanly. If two branches edit the same item or leave conflict markers, `vg doctor` and `vg verify` name the exact file and line to repair. Until repaired, hooks fail open and warn once per session.
- **Changed documents**: When a sentence quoted by a rule or fact disappears from its source file, `vg doctor` and `vg verify` warn without silently dropping the rule. Edit or retire it with `vg rules edit` / `vg rules retire` / `vg facts retire`.

## 7. Troubleshooting

Run `vg doctor` first. It checks the binary, ontology, rule self-tests, orphaned quotes, review queue, hooks, MCP config, record branch, trace status, and available updates (`VG_NO_UPDATE_CHECK=1` disables update checks).

| What you see | What it means | What to do |
| --- | --- | --- |
| Agent runs a command a rule should block | The rule pattern or entity kind did not match. | Run `vg rules test <id> '<command>'`, then `vg rules edit <id> ...`. |
| `[vg] The check did not run` | An ontology file is broken or uses an unsupported schema version. Nothing is blocked. | Run `vg doctor` and follow its fix line. |
| `[vg] ... vg is not installed` although it is | `~/.local/bin` is not on the `PATH` the agent sees. | Add `~/.local/bin` to your shell profile and restart the agent. |
| Agent does not offer `vg_*` tools | The MCP server was not allowed or configured. | Run `vg setup`, restart the agent, and allow `vg`. |

## Known limits

- Prebuilt releases currently target Apple Silicon Macs; other platforms can build from source with `cargo xtask install`.
- Bash rules parse commands with `tree-sitter-bash` AST (ignoring quoted text like `echo "a; dropdb billing-db"`, unwrapping `sudo`/`env`, and inspecting pipelines, subshells, and `bash -c`). Commands hidden inside external script files or shell aliases are not expanded.
- `--anywhere` rules match anywhere in the input text (useful for SQL passed to `psql -c`), including quoted strings.
- `allow_once` lets one exact call pass once within 10 minutes and requires confirmation in an interactive session (`Claude Code` 2.1.287+); in headless runs, use `vg rules edit` or `vg review approve` in a terminal.
- `vg verify` parses Rust, TypeScript, TSX, JavaScript, Python, Go, Java, YAML, and Dart out of the box (other languages report `Unchecked`). Optional `.scip` indexes add semantic method-call and interface-implementation checks.
- The browser viewer UI is in Korean.

For internal design details, see [ARCHITECTURE.md](../ARCHITECTURE.md).
