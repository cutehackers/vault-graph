# Concepts bind to terms by the user's sentence, new links wait for a verified commit, and "add to the spec" is a JSON draft for `bake spec amend`

Status: Asked for by the user on 2026-12-11. The spec is `docs/specs/2026-12-11-divergence-intent-fix/spec.html`. After [decision 0072](0072-new-links-are-settled-by-a-human-sentence.md) was built, the user asked whether the build matched the first intent of the plan "vg 스펙 연결 구현 계획". Three gaps are fixed here. In the interview the user chose to bind concepts to terms by the user's answer (answer 1), a JSON draft in the shape of the spec export blocks that a new `bake spec amend` adds to the approved spec (answer 2), and asking about new links only after `vg verify` passed, with `vg verify` writing that commit to the cache (answer 3). At the spec gate the user took the recommended answers: a concept line with no choice stays in the list after a plain "approve" (O1), and only changes outside `.vg/` count as changed code (O2). Built.

## Decision

- **Concept lines in the batch list.** Every concept of `.vg/ontology/concepts` that matches no term name or alias becomes a numbered line at the end of the batch list of [decision 0040](0040-batch-review-by-the-users-words.md): `concept 알림: no term matches, files src/notify/`. The lines are made when the list is read, and no file in `proposed/` holds them. The batch memory keeps them as `concept:<name>`. The Stop hook shows the list once per session also when only concept lines wait.
- **Two answers.** `<number>=term:<term>` says the concept is another spelling of that term, and adds the concept name to its aliases. `<number>=new:<kind>` makes a new term named after the concept, with the user's words as evidence. A kind that exists is set at once. A kind that does not exist becomes a kind proposal, as in [decision 0046](0046-a-person-can-name-a-kind-as-a-proposal.md), and the term gets it when the proposal is approved. Both write one `bind_concept` judgment:

  ```json
  {"at": 1765400000, "by": "conversation", "action": "bind_concept", "target": "알림", "details": {"concept": "알림", "term": "notification", "created": "false", "words": "3번은 notification의 다른 표기"}}
  ```

  The terminal answer is `vg review approve --all --choose 3=term:notification`, and the conversation answer is `approve_batch` with the same `choose`.
- **No answer, no binding.** A plain "approve" does not bind a concept line. It writes nothing for it, and the line comes back in the next list. An excepted concept line writes `concept_rejected` and is not asked again. A term that does not exist, or a new term whose id another term already has, fails only that line.
- **Taking it back.** `vg review unbind <concept>` removes the alias, or the term made for the concept, and writes an `undo` judgment for the `bind_concept` line.
- **One name match.** The folded-name match moved to `Ontology::find_named_term` in `vg-store`. The new-link frame groups, the `M` block frame check and the concept lines use it, so a bound concept leaves `Frame not checked` and its `M` blocks are checked against the frame.
- **The verified commit.** `vg verify` writes `HEAD` to `cache/verified-commit` when no check failed and `git status` shows no changed tracked file and no untracked, not-ignored file outside `.vg/`. It writes no other file. The Stop hook shows the new-link list only when that record equals `HEAD` and the code is still unchanged. Otherwise it says nothing about new links and sets no session marker, so a later Stop in the same session shows the list once `vg verify` passes. `vg new-links`, `vg diff` and the viewer show the list at any time.
- **Headings by concept.** Inside each frame group, the lines sit under one `From <concept>` heading per `from` concept. The order and the numbers do not change. The Stop hook, `vg new-links`, `vg diff` and the viewer show the same headings.
- **The draft is JSON.** "Add to the spec" records the answer with the user's `words` (in the terminal `vg new-links settle`, in the viewer `vg review open`), and prints the command `vg new-links draft "<from> -> <to>"`. `vg new-links draft [pair]` prints a JSON array of `SpecBlock`, one `M` block per pair that waits for a spec change. Its `id` is empty, its title is `<from> <rel> <to>`, and its fields are `from`, `rel`, `to`, `at` and `by`, such as `사람 (vg new-links 2026-12-11: "1번은 스펙에 추가")`. Claude runs `vg new-links draft | bake spec amend`. bake adds the blocks with the next `M` numbers to the approved spec of the current task, records them, and imports the spec again. When the imported spec has the pair, it no longer waits.

## Where this meets decisions 0067, 0069 and 0072

[Decision 0072](0072-new-links-are-settled-by-a-human-sentence.md) printed a one-line draft and let Claude edit the approved spec by hand. This decision replaces that draft and that hand edit with the JSON draft and `bake spec amend`. The engine still calls no bake command and writes no bake file, and bake writes nothing under `.vg/`. The two meet only through stdin and stdout, as in [decision 0067](0067-intent-layer-from-a-bake-spec.md). [Decision 0069](0069-spec-checks-read-code-with-ast-grep.md) had `vg verify` write nothing. It now writes one cache file, which can be deleted at any time: the Stop hook then waits for the next pass.

## Why

- **Concept lines.** Concept names in the map are written apart from the term names that builds extract. A concept matches a term only when the folded names are equal. On a clone of this repository all five new links were `Frame not checked`, so the frame order and the `M` block frame check did almost nothing. Guessing a similar name would let a model or a fuzzy match decide what a concept means. The person who wrote the map knows, so one sentence in the list the person already answers is enough. All concepts are asked, not only those in new links, because the `M` block check uses the same names.
- **Not approved by default.** A kind proposal has a fixed content to approve. A concept line has none until the user names a term or a kind, so a plain "approve" cannot decide it. Counting it as rejected would lose the binding for good after one careless word.
- **After the check.** Code that is still changing has links that are not decided yet. Asking about them at the first Stop of a session asks about work in progress. The record is a commit, not a time, so a new commit or a changed file hides the list until the next pass.
- **Outside `.vg/` only.** In team mode the judgments and terms are tracked. Counting `.vg/` would hide the list the moment the user binds a concept or settles a link, until the next commit and the next pass.
- **Headings.** The plan said the list is grouped by concept. Lines from one concept read as one subject.
- **JSON and `bake spec amend`.** A sentence draft left the structure of the block to Claude's hand edit, and the approved spec was protected only by an instruction. A block in the shape bake already exports can be checked by bake, written in the spec's own format, recorded and imported in one command. The `by` field carries the user's words into the spec, so a reviewer sees why the block was added.

## Limits

- The first list can be long in a project with few terms: one line per concept that matches no term.
- A bound term without a kind still leaves its new links in `Frame not checked`, now with the reason `the term <concept> has no kind`.
- `new:<kind>` makes a term from a concept name, which [the earlier spec](../../../docs/specs/2026-12-11-divergence-review/spec.html) chose not to do. It happens only with the user's words or the terminal command.
- After a pass, changes under `.vg/` such as a new concept map or intent file still count as verified. The list is computed again from those files, but it is not what `vg verify` checked.
- In an interactive session outside `/bake`, Claude may not know the task id that `bake spec amend` needs, and bake refuses without it.
- Answers written before this change have no `words`, so their draft `by` holds only the date.
