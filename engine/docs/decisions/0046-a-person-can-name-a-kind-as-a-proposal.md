# A person can name a kind, and it enters the review list as a proposal

Status: Confirmed by the user

## Decision

When the engine proposes no kind for some terms, a person can say the kind. What the person says does not go into the frame directly. It becomes a proposal like one the engine made, with the terms the person named as members, and waits in the review list.

- In the viewer, the kind select of a term has the entry "새 종류 제안…". It asks for a name and sends `propose_kind`. The term keeps no kind until the proposal is approved. Taking the correction back removes the term from the proposal.
- In the conversation, the user says for example "postgres and mysql are databases". Claude calls `vg_review` with `propose_kind`, the kind, the terms and one describing sentence. The answer says that nothing is approved yet.
- A second statement about the same kind adds its terms to the waiting proposal.
- A kind that exists already is refused with the hint to give the term that kind.
- The statement is recorded in `judgments.jsonl` as `propose_kind`.

Approval works as for every entry of the list ([decision 0040](0040-batch-review-by-the-users-words.md)).

## Why

The principle says that a person does not write the frame: the model proposes and the person confirms. A real project with twelve terms showed the gap. The grouping proposed nothing for five data stores, and nothing a person could do gave them a kind ([decision 0038](0038-kinds-are-proposed-from-groups.md)).

This is an exception to the principle, kept as small as it can be. A person names a kind only for terms in front of them, one sentence at a time. There is still no file of kinds to write and no list to maintain, and the statement passes the same review as a proposal of the model.

## Rejected alternatives and open points

- Leaving it as it was: rejected by the user. In a small project the frame would not grow.
- Putting the stated kind into the frame at once: rejected. Claude passes the statement on in the conversation, and without review a kind Claude misheard would be in the frame.
- A terminal command for it: not built. The viewer and the conversation cover it.
