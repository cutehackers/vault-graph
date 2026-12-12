# Adopting vg in a repository

This guide is for the person who adds `vg` to a team repository and maintains its rules. Teammates only need [team.md](team.md).

You need a Mac with Apple Silicon and [Claude Code](https://claude.com/claude-code). The local model server is needed for `vg build`, for `vg frame propose` and for linking Vault pages by what they describe.

## 1. Install

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

The script downloads the newest engine release, checks its SHA-256 and installs it as `~/.local/bin/vg`. Run it again to update. `VG_VERSION=0.1.0` installs one version and `VG_INSTALL_DIR` picks another folder. An older Python `vg` in the same folder is kept as `vg-py`, and the settings that named it follow.

To build from source instead (any machine with `rustup`): clone this repository and run `cargo xtask install` in `engine/`.

## 2. Commit the settings

Run this at the top folder of the repository.

```sh
vg setup
vg share
git add .vg .claude/settings.json .mcp.json
git commit -m "chore: add vg"
```

`vg setup` can be run again at any time. It keeps hooks, settings and MCP servers that are already there. Until git tracks `.vg/ontology`, `vg setup` works in solo mode: it writes only personal files and `git status` shows nothing. `vg share` moves the settings to the files above so they can be committed. Commit right after `vg share` ([decision 0066](decisions/0066-solo-mode-and-team-mode.md)).

| What it writes | Why it is committed |
| --- | --- |
| `.vg/ontology/*.ttl` | The rules, as text. They are reviewed and merged like code. |
| `.vg/ontology/.gitattributes` | Tells git to keep the rules of both sides in a merge. |
| `.vg/ontology/format` | The format number. An older engine that meets a newer number stops checking and asks for an update instead of guessing. |
| `.vg/config.toml`, `.vg/.gitignore` | Model server settings, and the list of personal files. |
| `.claude/settings.json` | Four hooks. Each runs `vg` from `PATH`, so the file is the same for everyone. |
| `.mcp.json` | The `vg` MCP server, which gives Claude the tools to record, review and fix rules. |

Personal files stay out of git through `.vg/.gitignore`: recorded prompts (`sessions/`), the cache, the lock file, your linked Vault folders (`local.toml`), the logs (`ontology/log/`), what still waits for your decision (`ontology/proposed/`) and the facts held back (`ontology/held/`).

A teammate who has not installed `vg` is not blocked by anything. Their Claude Code works as before, and the start of each session shows one line that says how to install it.

Teammates who use another agent get the same rules and facts with one more flag. Neither was run in the agent itself: the files and the answers of the hooks follow its documentation and are covered by tests.

| Command | What it also writes | To know |
| --- | --- | --- |
| `vg setup --codex` | `.codex/hooks.json`, and `[mcp_servers.vg]` in `.codex/config.toml` | Codex CLI reads `.codex/` only in a project it trusts and runs a new hook after you review it with `/hooks`. |
| `vg setup --cursor` | `.cursor/hooks.json` and `.cursor/mcp.json` | Cursor runs project hooks only in a trusted workspace. The facts for a prompt arrive after the first tool call of that turn, because Cursor's prompt hook cannot add text for the model. |

Commit those files as well.

Claude Code reads `.claude/settings.json` only from the folder a session starts in. If people start Claude Code in a subfolder, for example `packages/api`, run `vg setup` once in that subfolder and commit the two files it writes there. The rules themselves stay in the one `.vg` folder at the top.

## 3. The first rule

Start Claude Code in the repository, allow the `vg` MCP server, and say the rule in your own words.

```text
Team rule: never force push to main. Open a pull request instead.
```

Claude turns the sentence into a rule: which command it is about, an example the rule must block, an example it must allow, and what to do instead. The engine tries the rule on its examples and refuses a rule that fails them. A rule you stated yourself needs no approval. Then ask Claude to run the forbidden command, and see it refused.

```sh
vg rules                                    # the published rules, with their examples tried now
vg rules test <id> 'git push -f origin main'   # prints blocked or allowed
vg rules edit <id> --values main,release    # change a rule; it must still pass its own examples
vg rules retire <id>                        # remove a rule
```

An id can be shortened to its start. `vg rules edit` also takes `--pattern`, `--blocked-example`, `--allowed-example`, `--also-allow`, `--alternative` and `--anywhere`.

When a rule blocks something it should let pass, add an exception instead of rewriting the pattern:

```bash
vg rules edit <id> --add-exception 'npm\s+publish\s+--dry-run' --also-allow 'npm publish --dry-run'
```

The rule keeps its pattern and lets pass what the exception matches. `--remove-exception` takes it back. An exception covers one command only: `npm publish --dry-run && npm publish` is still blocked.

Commit the change in `.vg/ontology/` on a branch and open a pull request.

## 4. Rules from documents

Written conventions can become rules. This uses a local model, so start the server in a second terminal with `vg models start`, then build from files or folders.

```sh
vg build docs/conventions.md docs/runbooks/
```

A rule the model wrote blocks nothing until a person approves it. When rules wait, Claude shows them once at the end of an answer in your next session and asks: approve, reject, or later. Say "later" and that session does not ask again. In the conversation you can ask Claude to show a waiting rule, try it on a command, change it and approve it. `vg` asks you to confirm an approval in a dialog inside Claude Code that shows the rule and its tried examples. Claude cannot approve on its own. The same is available in a terminal as `vg review`, `vg review test`, `vg review edit`, `vg review approve` and `vg review reject`.

## 5. Pull requests and CI

`vg diff` prints which rules a branch adds, changes or retires, as sentences with the examples each rule blocks and allows. It also lists the facts the branch adds, changes or removes, each with the sentence of its document. Reviewers read that instead of Turtle.

`vg verify` is the check to run when the work of a branch is implemented, and CI can run the same command. It fails when the rule files do not load, when a merge left something broken, or when a rule no longer passes its own examples. It warns when the sentence a rule quotes is gone from its document. Then it prints the same summary as `vg diff`.

When `.vg/ontology/intent/` holds an approved spec, `vg verify` also prints an Intent layer section: one line per promise of the spec, with the file and the evidence, usually the line of code it judged. It fails when a place named in `at` or a test named after an invariant is gone, and it says `Unchecked` where it cannot judge. Design relations are checked from the places the spec names in `at`; a line per concept in `.vg/ontology/concepts`, such as `refund: src/refund/`, is optional and adds places. `--test-report <file>` takes the JUnit XML of a test run you made, and a failed test named after an invariant then fails the check. vg runs no tests. [ARCHITECTURE.md](../ARCHITECTURE.md) has the details.

A repository that already runs `vg verify` in CI and commits intent files can see new failures from the next run on, as an `Absence` for a place or a test that is not in the code. Read the line, then fix the code or import the corrected spec. The workflow below runs only when `.vg/` changes, so it does not check code changes against the specs. Remove `paths` to check every pull request.

```yaml
name: vg
on:
  pull_request:
    paths: [".vg/**"]
jobs:
  rules:
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - run: curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
      - run: ~/.local/bin/vg verify --base "origin/${{ github.base_ref }}" | tee -a "$GITHUB_STEP_SUMMARY"
```

## 6. Specs

When a design is written as a spec with [bake](https://github.com/cutehackers/bake), `vg` carries its promises to the code. Nothing here calls a model and nothing blocks.

1. **Import.** bake runs `vg intent import` when you approve a spec. A bake that exports work records (after 0.9.3) runs it again when the task files are written. The blocks land in `.vg/ontology/intent/<spec-id>.ttl`. By hand: `bake spec export <spec-id> | vg intent import -`.
2. **Before an edit.** When Claude opens or changes a file, the hook hands it the approved items of that file, invariants and decisions first, at most five. An item is tied to a file by the `at` of its block and, when the export carries work records, by the files of the task that covers it. A spec without work records ties its invariants to every file it names.
3. **After the work.** `vg verify` prints one line per promise with the file and the line of code that shows it: `Convergence`, `Absence`, `Unchecked`. An invariant converges on a test whose name starts with the id of its criterion (`a1_...`) or of the invariant (`i1_...`).
4. **Structure no spec has.** When a file of a spec concept starts to use a file the spec does not tie to it, the end of the next answer lists the link, for example `refund -> src/ledger.ts`, and asks for one sentence: part of the spec, or an implementation detail. In a terminal: `vg new-links` and `vg new-links settle --spec 1 --detail 2`. "Part of the spec" gives a draft block: `vg new-links draft | bake spec amend`.
5. **Later.** `vg trace record` runs by itself after the record branch moves and keeps the line and commit of every promise that held. `vg why src/refund.ts:12` answers why a line is the way it is: the definition around it, the commit, and the spec items with who decided them. When a recorded line leaves the code, `vg verify` and `vg doctor` print a `Drift` warning and the hook says so at the file.

The trace is personal and is not committed. A teammate's `vg` records the same branch on their machine.

## 7. Merges

Two branches that each add a rule merge without a conflict, because `.gitattributes` tells git to keep both blocks. Two cases need a person, and `vg doctor` and `vg verify` name the rule and the repair for both.

- Both branches changed the same rule. Git keeps the lines of both versions in one block. Delete the lines of the version you do not want.
- A merge tool ignored `.gitattributes` and left conflict markers. Delete the three marker lines to keep the rules of both sides.

Until the file is repaired, the hooks let every call pass and say so at the start of the session.

## 8. When a document changes

A rule taken from a document quotes one sentence of it. When that sentence is no longer in the document, `vg doctor` and `vg verify` warn and name the rule. The rule keeps blocking. A person decides: leave it, change it with `vg rules edit`, or remove it with `vg rules retire`.

## 9. Facts, kinds and the viewer

`vg build` also takes terms and facts from the documents. A fact is "term, relation, term" with the sentence it comes from. Facts never block. When a prompt names a term, Claude gets the facts around that term as context, and nothing otherwise.

You do not write a list of kinds. After a build the engine groups the terms and proposes kinds such as "service" or "database", each with three examples. They appear as one numbered list, in `vg review` or once at the end of an answer in Claude Code. Approving is the default. Answer in one sentence, for example "approve, but not 3", or in a terminal:

```sh
vg review
vg review approve --all --except 3
```

When the engine proposes no kind for something, say it to Claude, for example "postgres and mysql are databases". The kind joins the same list and waits for your approval. Not answering blocks nothing. Once kinds exist, the engine also proposes which relation goes from which kind to which. From then on a fact that contradicts an approved definition, for example with its direction reversed, is held back with the reason instead of being published. `vg facts held` lists those.

A model wrote the facts, so some are wrong. Every fact shows its sentence. To read the graph, write it as one file:

```sh
vg view --open
```

To correct it, run `vg review open`. It opens the same page with editing and runs until you press Enter. There you change the kind of a term, or name a new kind for it when none fits, rename, merge or reject a term, confirm, reject, change or add a fact, and mark one fact as replacing an older one. In the 틀 tab you rename, describe or remove a kind or a relation definition. Every correction is listed under 보정 기록, and the × next to any of them takes it back, also after you closed the review and opened it again, as long as no build ran in between. What you reject does not come back with the next build.

Commit `terms.ttl`, `facts.ttl`, `frame.ttl` and `judgments.jsonl` like the rules. Held facts stay on your machine.

To bring your own notes in, link a Vault: `vg vault add ~/vaults/my-vault`. Each page becomes one entry that is offered to Claude when a prompt names a term the page mentions or describes. `vg` reads the Vault and never writes to it. The link and the entries are personal and are not committed.

When a sentence a fact quotes is rewritten, the next build replaces the fact if the new sentence says the same kind of thing about one of the two terms. When the sentence is gone, `vg doctor` and `vg verify` warn and name the fact. Remove it with `vg facts retire <id>` or correct it in the viewer. When two facts are both in the documents and one is out of date, run `vg facts replace <old> --with <new>`: the old fact stays in the file and Claude no longer hears it.

## When something does not work

Run `vg doctor` first. It checks the installed binary, the rule files, every rule against its examples, the hooks, the MCP server and the model server, and says when a newer release is out (`VG_NO_UPDATE_CHECK=1` turns that off).

| What you see | What it means | What to do |
| --- | --- | --- |
| Claude runs a command a rule should block | The rule does not match that command. | `vg rules test <id> '<command>'`, then `vg rules edit <id> --pattern '...'`. |
| "[vg] The check did not run" | A rule file is broken, or it was written by a newer engine. Nothing is blocked. | Follow `vg doctor`. |
| "[vg] ... vg is not installed" although it is | `~/.local/bin` is not on the `PATH` Claude Code sees. | Add it to your shell profile and restart Claude Code. |
| Claude does not offer the `vg_*` tools | The MCP server was not allowed. | Restart Claude Code in the project and allow the `vg` server. |
| "unrecognized subcommand" for an old command | That command belongs to the Python tool. | Use `vg-py`. |

## Known limits

- Apple Silicon Macs only. Other machines build from source and are not tested.
- A rule looks at the text of one tool input, usually the `command` of `Bash`, with a regular expression. It does not understand the shell. For `Bash` a rule matches only where a command starts: at the start of a line, after `;`, `&&`, `||`, `|`, `(` or `$(`, and after `sudo`, `env`-style `VAR=x` prefixes and a few similar words. So `echo`, `grep` or a commit message that only mentions the forbidden text passes.
- The same reason leaves gaps in both directions. A separator inside quotes still counts as a command start, so `echo "a; npm publish"` is blocked. A command hidden in a script file, an alias, `xargs` or `bash -c '...'` is not seen. Rules are a guard against mistakes, not against someone who wants to get around them.
- A rule with `--anywhere` matches the text wherever it appears. Use it when the forbidden text is an argument, such as SQL given to `psql -c`. It also blocks commands that only mention the text.
- "Allow once" lets one exact command pass one time within ten minutes. It can be asked for before or after the command was blocked.
- A line with several commands is blocked when one of them breaks a rule. Extra blanks and a line continued with a backslash make no difference. The record of it is in a personal log that is not committed.
- The personal log of checks keeps about 8 MB: the current file and the one before it. Recorded prompts of a session are removed 30 days after the session last wrote. A sentence you said longer ago can no longer prove a rule you state, so the rule then waits for approval like one from a document.
- A rule that a person typed into `rules.ttl`, outside the `# vg:begin` and `# vg:end` lines, still blocks. But every check then reads all rules and terms. `vg doctor` warns and shows the first such line.
- A rule is fast when its pattern starts with plain text, such as `git\s+push`. A pattern that starts with a group or holds `|` is compiled on every call of its tool. That costs about 0.1 ms each and matters only with hundreds of such rules.
- Approving a rule, narrowing a rule and "allow once" need your answer in a dialog that `vg` opens in Claude Code. It needs an interactive session of Claude Code 2.1.287 or later. In headless runs (`claude -p`) and older versions they are refused, and the terminal commands (`vg review approve`, `vg rules edit`) are the way. A hook on the `Elicitation` event could answer the dialog for you. `vg doctor` warns when your settings have one.
- Engines older than the first release do not know the format number and may read newer files without noticing. From the first release on, an engine that meets a newer format stops checking and tells the user to update.
- Claude Code loads hooks only from the folder a session starts in. See step 2 for subfolders.
- The numbers that decide how terms are grouped into kinds, and when a term gets a kind without asking, are not tuned. Expect to correct some kinds by hand.
- A fact whose terms have no kind is published without a check. The viewer is where a wrong one is corrected.
- The viewer page is in Korean.
- The Intent layer section of `vg verify` reads Rust, TypeScript, JavaScript, Python, Go, Java, YAML and Dart. A place in another language is `Unchecked`. It does not tell apart two symbols with the same name.

How the engine works inside is in [ARCHITECTURE.md](../ARCHITECTURE.md).
