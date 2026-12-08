# 0011. Understanding the shell

- Status: Open
- Area: Verify
- Added: 2026-12-08
- Closed by:

## What is missing

Rules match the text of a command with regular expressions.

## Why it matters

A command hidden in a subshell, a variable or a pipe can pass a rule that was meant to block it.

## Done when

A rule matches the commands a shell line would run, within the time limit of one check.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0027](../decisions/0027-match-where-a-command-starts.md)

## Notes
