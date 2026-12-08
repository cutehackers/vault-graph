# A person marks one fact as replacing another

Status: Asked for by the user on 2026-12-08. Built and run in a real project and in a real browser.

## Context

A fact can name the fact it replaces ([decision 0043](0043-fact-lifetime.md)). Only a build set that, when a sentence of the same document was rewritten, and Claude set it through `vg_state` ([decision 0052](0052-a-stated-fact-can-replace-an-old-fact.md)). A person who knew that one published fact made another one old had no way to say so.

## Decision

- `vg facts replace <old> --with <new>` records that the fact `<new>` replaces the fact `<old>`.
- The viewer has 옛 사실 대신하기 on a published fact. It offers the other current facts that share a term with it.
- Both write `vg:supersedes` on the new fact and one `replace_fact` line in `judgments.jsonl`, by `terminal` or by `viewer`.
- The old fact stays in `facts.ttl`. Lookup, the hooks and the report of two answers leave it out. `vg facts list` shows it as `replaced`, and the viewer as 대체됨.

The engine refuses a fact that replaces itself, an old fact that is already replaced, a new fact that already replaces another one, and a pair that would close a circle.

## Why

- Two documents can both be current files while one of them is out of date. A build cannot know which.
- Keeping the old fact keeps its sentence and its document, so the history can be read.

## What is lost

- A fact replaces one fact at most. Two old facts need two new facts or `vg facts retire`.
- The command has no undo of its own. The viewer takes its own correction back, and `git` restores `facts.ttl`.
