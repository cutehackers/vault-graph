# A fact is published when it fits the frame, and held when it does not

Status: Confirmed by the user

## Decision

A fact from a document needs evidence: its quote must be in the document. After that the frame decides.

| The two terms of the fact | The relation | What happens |
| --- | --- | --- |
| One or both have no kind | any | Published without a check. |
| Both have a kind | defined from the subject's kind to the object's kind | Published. |
| Both have a kind | defined only in the other direction | Held. The reason says the direction is reversed. |
| Both have a kind | defined, but only between other kinds | Held, and counted towards a proposal. |
| Both have a kind | no definition has this relation name | Published without a check, and counted towards a proposal. |

A published fact needs no confirmation. A held fact is kept with its reason in `ontology/held/`, one JSON file per fact, and is shown by `vg facts held` and in the viewer. It is never dropped.

A relation that is not defined is a hint that the frame is incomplete. When the same relation is seen between the same pair of kinds `definition_min_count` (2) times, counting published and held facts, the engine proposes the relation definition. It joins the review list. Once approved, the held facts that now fit are published. The user confirmed on 2026-12-08 that a relation seen once is not proposed: one wrong reading of the model would otherwise reach the review list.

After every change of the frame or of a kind the engine goes through all facts again: held facts that fit are published, and published facts that no longer fit are held. A fact a person confirmed in the viewer stays published.

A fact a person retired with `vg facts retire` or rejected in the viewer does not come back with the next build.

## Why

Asking a person about every fact stops the work, and publishing everything lets a reversed sentence into Claude's context. The frame is the check a person already approved, so a fact that passes it needs no second look.

Held facts are personal files. They are leftovers of one person's build, the next build makes them again, and committing them would put unreviewed text in front of the team.

## Rejected alternatives and open points

- Dropping what does not fit: rejected by the user. The fact may be right and the frame incomplete.
- Checking facts of terms without a kind: not possible. They are published so that a new project is useful before any kind exists.
- A wrong fact can still be published, when its terms have no kind or the frame allows it. The evidence sentence is shown with every fact, and the viewer corrects it ([decision 0042](0042-viewer-is-built.md)).
