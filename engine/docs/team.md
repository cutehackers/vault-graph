# vg for teammates

Your project has rules that Claude Code must not break, such as "never force push to main". `vg` checks every command Claude is about to run against those rules and stops the ones that break a rule. You install it once. There is nothing to configure and no command to remember.

## Install

On a Mac with Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

This puts `vg` in `~/.local/bin`. If the installer says that folder is not on your `PATH`, add the line it prints to your shell profile. Then clone or pull the project and start Claude Code at the top folder of the repository. Allow the `vg` MCP server when Claude Code asks. The rules of the team apply from the first prompt.

To see it work, ask Claude to run a command your team forbids. Claude Code refuses it before it runs.

## What changes day to day

Nothing, until a command breaks a rule. `vg` prints nothing and asks nothing during ordinary work, and one check takes about 0.005 seconds.

## When Claude is blocked

Claude receives the rule, the sentence it comes from, and what to do instead, and goes on with the task that way. It tells you in one line what was blocked. You do not have to do anything.

## When a rule blocks the wrong thing

Say so in the conversation.

```text
That rule blocked this by mistake. It should only apply to the main branch.
```

Claude proposes an exception to the rule, and `vg` asks you to confirm the change in a dialog inside Claude Code. The dialog shows what the rule will allow, what it keeps blocking and the exception. The engine saves it only if the rule still blocks its own example and now lets your command pass. If you are in a hurry, say "allow it once": after you confirm the prompt, that one command passes one time, and the rule stays as it is. Claude cannot do either without your confirmation, and both are logged.

## Proposing or changing a rule

Tell Claude the rule in your own words, for example "Team rule: never run terraform destroy. Ask the infra team instead." It is in effect on your machine at once. For the team it is a change to the files in `.vg/ontology/`, so commit it on a branch and open a pull request like any code change. `vg diff` prints what your branch changes in plain sentences. Paste it into the pull request.

## What vg knows about the project

Besides rules, the repository holds facts taken from its documents, such as which service reads which database. When your prompt names one of the terms, Claude gets the facts around it. They never block anything. `vg view --open` shows them as a graph with the sentence behind each fact, and `vg review open` lets you correct a wrong one. Corrections are changes to the files in `.vg/ontology/`, so they go through a pull request too.

If the project imports approved specs, `vg` also records in `.vg/ontology/trace/` which spec items the code on the team's record branch keeps, with the line and commit that show it. This trace is never committed. `vg` builds the same one on every machine from git history in the background when a session starts, so do not add it to a pull request. `vg trace status` says whether it has finished.

Sometimes Claude shows a short numbered list of proposed kinds at the end of an answer. Say "approve", or "approve, but not 2". Saying nothing is fine.

## If something looks wrong

Run `vg doctor` in the project. It names each problem and its fix, and it says when a newer `vg` is out. Details for the person who maintains the setup are in [adopting.md](adopting.md).
