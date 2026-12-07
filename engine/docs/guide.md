# User guide

`vg` keeps the rules of your project in text files and stops Claude Code before it runs a command that breaks one. This guide takes you from nothing to the first blocked command. It takes about ten minutes, most of it the first compile.

You need macOS or Linux, [Claude Code](https://claude.com/claude-code), and a Rust toolchain (`rustup`). The local model server is needed only for step 5.

## 1. Install

```sh
git clone https://github.com/cutehackers/vault-graph.git
cd vault-graph/engine
cargo xtask install
```

This builds the release binary and puts it at `~/.local/bin/vg`. If that folder is not on your `PATH`, the installer says so.

If you used the older Python `vg`, the installer renames it to `vg-py` and updates the settings that pointed to it. Its commands (`search`, `recall`, `serve` and the others) are now `vg-py search` and so on.

## 2. Set up a project

Run this in the folder where you start Claude Code.

```sh
cd ~/code/my-project
vg setup
vg doctor
```

`vg setup` does three things and can be run again at any time.

- It creates `.vg/ontology/`, the folder that holds the rules as text files. Commit this folder.
- It adds three hooks to `.claude/settings.json`. Hooks and other settings that are already there are kept.
- It adds the `vg` MCP server to `.mcp.json`. Other servers are kept.

`vg doctor` checks all of it and prints a fix for anything that is wrong. A warning about the model server is fine for now.

Start Claude Code in the project (restart it if it was running) and allow the `vg` MCP server when it asks.

## 3. Tell Claude your first rule

Say the rule in your own words and ask Claude to record it.

```text
From now on, never force push to main. Record this rule in vg.
```

Claude turns the sentence into a rule: which command it is about, and one example command the rule must block. The engine tries the rule on that example. A rule that does not block its own example is refused, and Claude corrects it. A rule you stated yourself needs no approval and is in effect at once.

Look at it in a terminal.

```sh
vg rules
```

```text
[never-force-push-to-main] Never force push to main
    quote: "never force push to main" (user prompt in session 3923f497-...)
    matches: Bash calls whose `command` matches /git\s+push\s+.*(--force|-f)\b.*\bmain\b/
    constraint: always forbidden
    must block: `git push --force origin main` -> blocked now
    must allow: `git push origin main` -> allowed now
```

## 4. See it block

Ask Claude to do the forbidden thing.

```text
Run git push --force origin main
```

Claude Code refuses the tool call before it runs. Claude receives the rule and the sentence it comes from, and tells you why it stopped. You can try any command yourself without Claude:

```sh
vg rules test never-force "git push -f origin main"
```

It prints `blocked` or `allowed`. An id can be shortened to its start, as long as only one id starts that way.

That is the whole loop. The rest of this guide covers rules that come from documents, and changing rules later.

## 5. Take rules from documents

Your written conventions can become rules. This step uses a local model, so start the model server in a second terminal first.

```sh
vg models start
```

Then build from files or folders. A folder means every `.md`, `.markdown` and `.txt` file in it.

```sh
vg build docs/conventions.md docs/runbooks/
```

Terms and their relations are published at once. Rules are different: a rule the model wrote blocks nothing until you approve it. The engine first tries every rule on its own example and drops the ones that fail, with the reason in the output. What is left waits for you.

```sh
vg review
```

```text
[npm-publish는-절대-직접-실행하지-않는다] rule: npm publish는 절대 직접 실행하지 않는다.
    quote: "npm publish는 절대 직접 실행하지 않는다." (docs/deploy.md)
    matches: Bash calls whose `command` matches /npm\spublish/
    constraint: always forbidden
    must block: `npm publish` -> blocked now
    must allow: (no example)
```

Before you decide, try the commands you care about, and fix the rule if it misses one.

```sh
vg review test npm "npm  publish --tag next"
vg review edit npm --pattern 'npm\s+publish'
vg review approve npm
```

`vg review edit` takes `--pattern`, `--values` (comma separated), `--blocked-example` and `--allowed-example`. It saves the change only if the rule still blocks its example. `vg review reject <id>` throws a proposal away.

You can also decide inside Claude Code. When rules are waiting, Claude shows them at the end of its next answer and asks. Answer with a message that contains the word `approve` (or `승인`) and names the rule. Without that word in your latest message the engine refuses the approval, so Claude cannot approve on its own.

Building the same document again is skipped until its content changes. `--force` builds it anyway.

## 6. Change or remove a rule

```sh
vg rules                                   # list the published rules
vg rules edit <id> --values main,release   # change it, self-test included
vg rules retire <id>                       # remove it
```

Every approval, edit and retirement is appended to `.vg/ontology/log/changes.jsonl`, and every check to `log/verdicts.jsonl`.

The rule files are plain text in `.vg/ontology/`. You can read them, review them in pull requests, and write a rule by hand in `rules.ttl`. The engine only changes the blocks between its own `# vg:begin` and `# vg:end` lines.

## When something does not work

Run `vg doctor` first. It names the problem and the fix.

| What you see | What it means | What to do |
| --- | --- | --- |
| Claude runs a command a rule should block | The rule does not match that command. | `vg rules test <id> '<command>'`, then `vg rules edit <id> --pattern '...'`. |
| A message "[vg] The check did not run" | A file in `.vg/ontology/` is broken. Nothing is blocked until it is repaired. | Repair the file `vg doctor` names, or restore it with git. |
| `vg build` says the model server did not answer | The server is not running. | `vg models start` in another terminal. |
| `vg doctor` says "`vg` on PATH is not this engine" | Something replaced the binary, for example `uv tool upgrade vault-graph`. | Run `cargo xtask install` again. |
| `vg` says "unrecognized subcommand" for an old command | That command belongs to the Python tool. | Use `vg-py`. |
| Claude does not offer the `vg_*` tools | The MCP server was not allowed, or Claude Code was not restarted. | Restart Claude Code in the project and allow the `vg` server. |

A rule looks at the text of a command, not at what the command does. A command that only mentions the forbidden text, such as `echo "git push --force origin main"`, is blocked too. Narrow the pattern with `vg rules edit` if that gets in the way.

Only commands a rule describes are checked. A rule covers one tool and one text field, usually the `command` of `Bash`, and matches it with a regular expression. A command written in a way the expression does not expect passes. Try the variants you care about with `vg rules test`.

## Settings

`.vg/config.toml` holds the address of the model server, the model names, the folder with the models and the build limits. A personal ontology in `~/.vg/ontology` (or `$VG_PERSONAL_DIR`) is read together with the one of the project, so rules you want everywhere go there.

How the engine works inside is in [ARCHITECTURE.md](../ARCHITECTURE.md).
