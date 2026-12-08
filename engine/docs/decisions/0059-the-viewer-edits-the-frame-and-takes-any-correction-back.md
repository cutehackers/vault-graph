# The viewer edits the frame and takes any correction back

Status: Asked for by the user on 2026-12-08. Built and clicked in a real browser.

## Context

The viewer changed terms and facts ([decision 0042](0042-viewer-is-built.md)). A kind or a relation definition changed only through a proposal and the review list, and only the latest correction could be taken back.

## Decision

**The frame.** The 틀 tab has three buttons per kind and per relation definition: 이름, 설명 and 지우기. 지우기 asks once more before it acts.

| Correction | What changes | Judgment |
| --- | --- | --- |
| Rename a kind | The kind, its terms, the relation definitions that use it, and the proposals that wait | `rename_kind` |
| Describe a kind | The description | `describe_kind` |
| Remove a kind | Its terms have no kind, and the relation definitions that use it are removed | `remove_kind` |
| Rename a relation definition | The definition and the relation of every fact between its two kinds, in either direction, held facts too. A fact that names a renamed fact as the one it replaces follows | `rename_relation` |
| Describe a relation definition | `vg:description` in `frame.ttl`, written only when it is not empty | `describe_relation` |
| Remove a relation definition | The definition | `remove_relation` |

A build reads `remove_kind` and `remove_relation` as rejections, so what a person removed is not proposed again.

**Taking back.** Every correction is saved with the originals and the proposals as they were before it. To take back correction N, the engine restores that state and applies the corrections after N again, without writing new judgments. If one of them fails, the engine restores the state from before the request and answers 409 with the name of that correction and the reason. A successful take-back appends an `undo` line to `judgments.jsonl`.

**Across reviews.** The last 30 corrections are written to `cache/review.json`. `vg review open` loads them when the originals are still the ones the last correction left. After a build or a command changed them, the list starts empty.

## Why

- A person who sees a wrong name in the frame should fix it where they see it.
- Restoring and applying again uses the same code as the corrections, so no correction needs code that reverses it.
- A refusal that names the later correction tells the person what to take back first.

## What is lost

- A take-back of an old correction rewrites the originals once per later correction.
- Only 30 corrections are kept, and they are personal: a teammate cannot take back what another person corrected. Git does that.

When a take-back is refused, the answer names the later correction that builds on it (`blocked_by`), and the page says which one in its own words, on as many lines as the sentence needs.
