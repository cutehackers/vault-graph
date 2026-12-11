# New links are settled once by the user's sentence, and "add to the spec" edits the approved spec

Status: Asked for by the user on 2026-12-11 (step 6 of the plan, "스펙에 없는 연결은 1분 안에 정리한다"). The spec is `docs/specs/2026-12-11-divergence-review/spec.html`. That new links block nothing was approved earlier (decision 5 of the plan). At the spec gate the user took the recommended answer for a pair without direction as the key (O1), a new action in `judgments.jsonl` (O2), a middle group with its reason when the frame cannot be checked (O3), computing the list again only when the fingerprint changes (O4), a new command `vg new-links` (O6), and hiding settled pairs from `vg verify` with one count line (O7). For "add to the spec" (O5) the user chose none of the three answers offered and said: "이 경우에는 스펙을 수정하는 것을 허용하는 게 간단하게 해결되겠는데?" An approved spec may be edited to add the `M` block. Built.

## Decision

- A new link is a code arrow between two concepts that the branch adds and no approved `M` block has. Its key is the concept pair without direction. The file and the evidence line are shown and are not part of the key, so one answer covers the pair in every file and in both directions.
- The list is numbered from 1 and grouped by the frame, with no model: not in the frame, frame not checked (with the reason, such as `no term is named 알림`), in the frame. Terms are found by the same folded-name function as the `M` block frame check, so renaming a term changes both checks.
- An answer is one line in `judgments.jsonl`:

  ```json
  {"at": 1765400000, "by": "terminal", "action": "new_link_detail", "target": "환불 -> 결제", "details": {"file": "src/refund.rs", "evidence": "use crate::payment::Charge;"}}
  ```

  The action is `new_link_detail` or `new_link_to_spec`. `by` is `terminal`, `conversation` or `viewer`. An `undo` judgment takes an answer back, and for a pair with several answers the latest in force wins.
- Numbers apply only to the list last shown, kept in `cache/new-links.json`. Numbers not named stay for later.
- The user answers in the terminal (`vg new-links`, `settle`, `reopen`), in the conversation (`vg_review` `list` and `settle_new_links`, accepted only with the user's own words written after the list was shown, as in [decision 0040](0040-batch-review-by-the-users-words.md)), or in the viewer tab `새 연결`, which shows no numbers and settles each button by its pair so it never changes the numbered list the conversation answers. The Stop hook shows the list once per session.
- An implementation detail is not listed again by `vg verify`, the Stop hook, `vg new-links`, `vg diff` or the viewer. Only its count shows.
- "Add to the spec" records the answer and prints an `M` block draft (`from`, `rel`, `to`, `at`). Claude adds the draft to the approved spec of the current change and runs `bake spec intent <spec-id> import` again. Until an imported spec has the pair, it is a waiting line without a number and is not asked again. Importing again follows the new JSON, so the engine needs no new import path.

## Where this meets decision 0067

[Decision 0067](0067-intent-layer-from-a-bake-spec.md) says that an approved spec is not edited in bake, and that the engine never writes bake's files or calls bake. This decision lifts only the first part, and only for adding an `M` block that a new-link answer asked for. The engine still writes no bake file and calls no bake command: it writes the answer and prints the draft, and Claude edits the spec. Any other change to an approved spec is still a new spec with `replaces`. bake itself still tells its specifier to leave an approved spec as it is. Changing its specifier instructions and checks for this case is a follow-up in the bake repository.

## Why

New links pile up unless someone looks at them, and a person can settle a short list in one sentence if the list is short and stable. A model does not judge what a link means: the order comes from the frame and the answer from the user. Keying by the concept pair is the same key that an approved `M` block uses to remove a new link, so an answer and a spec agree. Recording in `judgments.jsonl` makes the answer last across sessions and, in team mode, across teammates, as [decision 0045](0045-judgments-are-recorded.md) does for rejections. The user wanted the essential form and did not want vg tied to bake. Writing a new spec for one relation was the recommended answer and costs a whole spec per relation. Editing the spec of the current change is simpler and keeps the design in one place.

## Limits

- The answer lines are committed in team mode, so their shape is hard to change later.
- When the current change has no spec, only the draft is printed, and the pair waits until some approved spec has it.
- `rel` is filled only when exactly one relation definition name fits the two terms. When it fits only in reverse, the draft swaps `from` and `to`.
- A concept renamed in the concept map no longer matches its answers. The pair comes back as new, and the old answer shows as `Settled link not in the concept map`.
- New links are still found per file, which is wider than per concept (left from step 5).
- Until bake changes, its own rule and checks may object to the edited spec.
