# A new term gets a kind when two models agree

Status: Confirmed by the user. The threshold is not tuned

## Decision

When kinds exist, a term without a kind is judged the way [decision 0013](0013-parent-concept-staged.md) describes for parent terms.

1. The embedding model compares the term (name and quote) with every kind (name and description) and keeps the `candidates` (3) closest kinds.
2. The large model sees the term and those candidates and picks one or "none".
3. The embedding model's own answer is the closest kind when its similarity is at least `attach_threshold` (0.45), and "none" below that.
4. If both answers name the same kind, the term gets it. Nothing waits for a person.
5. If both answers are "none", the term stays without a kind.
6. If the answers differ, the term stays without a kind and an entry joins the review list. The entry shows both answers. The default on approval is the large model's answer, and the person can name the other kind or none.

Only terms a build sees for the first time are judged. Terms that still have no kind are grouped later into proposals for new kinds ([decision 0038](0038-kinds-are-proposed-from-groups.md)).

## Why

One model alone is wrong too often to attach a kind in silence, and asking a person about every term stops the work. Agreement between two different models is the cheapest signal that needs no person.

## How this differs from decision 0013

Decision 0013 is about parent terms and is not built. This record uses its two-stage shape for kinds. The middle stage of 0013, a rule check between the two models, has no counterpart here.

## Rejected alternatives and open points

- Attaching the closest kind by embedding alone: rejected. The closest kind always exists, also for a term that fits none.
- `attach_threshold` is a guess. The user evaluates it later.
