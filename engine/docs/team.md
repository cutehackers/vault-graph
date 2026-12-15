# vg for teammates

Your project keeps its rules, facts, and approved specs in a deterministic knowledge graph. `vg` checks every tool call your coding agent is about to run against those rules, stops anything forbidden before it runs, and surfaces relevant facts, decisions, and invariants when you prompt or open files. You install it once. There is nothing to configure and no command to remember.

## Install

On a Mac with Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

This puts `vg` in `~/.local/bin`. If the installer says that folder is not on your `PATH`, add the line it prints to your shell profile. Then clone or pull the project and start Claude Code at the top folder of the repository. Allow the `vg` MCP server when Claude Code asks. Team rules apply from the first prompt.

To see it work, ask Claude to run a command your team forbids. Claude Code refuses it before it runs.

## What changes day to day

Nothing, until a rule applies or a file carries a promise. `vg` prints nothing and asks nothing during ordinary work, and each check takes about 5 milliseconds with no model calls.

## When Claude is blocked

Claude receives the rule, the sentence it comes from, and what to do instead, and continues another way. It tells you in one line what was blocked. You do not have to do anything.

## When a rule blocks the wrong thing

Say so in the conversation:

```text
That rule blocked this by mistake. It should only apply to the main branch.
```

Claude proposes an exception to the rule, and `vg` asks you to confirm the change in a dialog inside Claude Code. The dialog shows what the rule will allow, what it keeps blocking, and the new exception. The engine saves it only if the rule still blocks its own example and now lets your command pass. If you are in a hurry, say "allow it once": after you confirm the dialog, that exact command passes one time, and the rule stays unchanged. Claude cannot do either without your confirmation, and both are logged.

## Proposing or changing a rule

Tell Claude the rule in your own words, for example "Team rule: never run terraform destroy. Ask the infra team instead." It takes effect on your machine at once. For the team it is a change to `.vg/ontology/`, so commit it on a branch and open a pull request like any code change. `vg diff` prints what your branch changes in plain sentences so you can paste it into the pull request.

## What vg knows about the project

Besides rules, the repository holds entities, kinds, relation schemas, facts, and approved design specs under `.vg/ontology/`.

- When your prompt names a project entity, Claude gets the rules, facts, and spec promises around it.
- When Claude opens a source file or a test file tied to a spec, it receives the invariants, decisions, and acceptance criteria to keep true.
- Facts and specs never block tool calls.
- `vg view --open` shows the graph in a browser with the evidence behind each fact, and `vg review open` lets you edit it. Corrections update `.vg/ontology/` and go through a pull request like code.

If the project tracks approved specs, `vg` also records in `.vg/ontology/trace/` which spec items the code on the team's record branch keeps, with the line and commit that show it. This trace is never committed; `vg` builds the same one on every machine from git history in the background when a session starts. `vg trace status` says whether it has finished.

Sometimes Claude shows a short numbered list of proposed kinds, relation schemas, or new code links at the end of an answer. Answer in one sentence, such as "approve, but not 2" or "1 goes into the spec, the rest are details". Saying nothing is fine.

## If something looks wrong

Run `vg doctor` in the project. It names each problem and its fix, and says when a newer `vg` is out. Details for maintainers are in [adopting.md](adopting.md).
