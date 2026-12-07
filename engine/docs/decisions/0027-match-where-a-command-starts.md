# A Bash rule matches only where a command starts

Status: Decided while building the engine. Follows the goal "do not introduce a shell parser"

## Decision

For an action on the `command` field of the `Bash` tool, the engine puts a fixed prefix in front of the pattern of the action. The prefix matches the start of a line, or one of `;`, `&`, `|`, `(`, `` ` ``, `$(`, then optional spaces, then any number of the words `sudo`, `command`, `exec`, `time`, `nohup`, `then`, `do`, `else` and of `VAR=value` assignments. So the pattern `git\s+push\s+--force` matches `cd repo && sudo git push --force` and does not match `echo "git push --force"`.

An action can set `anywhere` to turn the prefix off. The pattern then matches wherever the text appears. This is for forbidden text that is an argument of another command, such as SQL given to `psql -c`.

Values taken from named groups lose trailing shell punctuation (`)`, `;`, `&`, `|` and quotes), so `(git push --force origin main)` yields the branch `main`.

## Why

In the first real session a rule blocked a Python command that only contained the forbidden text. A tool that blocks `echo`, `grep` and commit messages about a rule teaches people to remove it. The goal rules out a shell parser, so the engine stays inside regular expressions.

## Rejected alternatives and open points

- Parse the command with a shell grammar: ruled out by the goal. It would also be a large dependency for a check that runs on every tool call.
- Leave it to each rule author to write the prefix: rejected. Models and people forget it, and every rule would repeat it.
- Known gaps: a separator inside quotes counts as a command start, so `echo "a; npm publish"` is blocked. A command inside a script file, an alias, `xargs` or `bash -c '...'` is not seen. Heredoc bodies are read as command lines.
