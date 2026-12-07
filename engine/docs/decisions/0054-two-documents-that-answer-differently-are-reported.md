# Two documents that answer differently are reported

Status: Decided while building. It waits for the user's confirmation.

## Decision

The engine reports two current facts as two answers when all of this holds:

- they have the same subject and the same relation,
- their objects differ and have the same kind,
- no single document gives two objects of that kind for that relation, for any subject,
- nobody recorded that both hold.

"billing-api uses MySQL" in one document and "billing-api uses PostgreSQL" in another are two answers once MySQL and PostgreSQL are both a `database`. "ledger-api calls auth-api" and "ledger-api calls report-api" in one document show that `calls` takes several services, so no pair of `calls` facts is reported.

Where it shows:

- `vg build` prints the count and the pairs at the end.
- `vg doctor` and `vg verify` warn. They do not fail.
- `vg diff` and `vg verify` list, under "Two answers after this branch", the pairs that a fact of the branch is part of.
- The prompt hook, the file note and `vg_lookup` add one line per pair when they show one of its facts, and tell Claude to ask the user which one holds. The hooks show two pairs at most.
- `vg facts conflicts` lists every pair with ids, sentences and documents.

How it ends:

- The document that is wrong is corrected and built again. The build replaces the fact on its own.
- `vg facts retire <id>` removes the wrong fact.
- In the conversation the user says which one holds. Claude calls `vg_state` with the user's words, the fact that holds in `statement` and the other in `replaces`. When `statement` is word for word a current fact, the other fact is retired and nothing new is stored. Otherwise the stated fact replaces the other one ([decision 0052](0052-a-stated-fact-can-replace-an-old-fact.md)).
- When both hold: `vg facts keep-both <id> <id>`, or `vg_state` with `holds_with` and the user's words. The judgment is written to `judgments.jsonl` for that subject, relation and kind, and the pair is not reported again.

Nothing is blocked and nothing is retired by the engine alone.

## Why

Documents of a team go out of date one at a time. A memory that returns both the old and the new answer hands the choice to the model without saying so. [Decision 0052](0052-a-stated-fact-can-replace-an-old-fact.md) left the engine unable to see this.

The frame has no mark for "this relation takes one value", and a person does not write the frame. The documents themselves show it: a relation that one document gives twice for one subject takes several values. A pair the user keeps is recorded, so the same question does not come back.

## Limits

- Objects without a kind are not compared. Until the first kinds are approved, nothing is reported.
- A relation that takes several values is reported until one document gives two of them or the user keeps a pair.
- A fact the user stated has no three parts and is not compared.
- Two relations with different names that mean the same are not compared.
- The viewer does not mark the pairs.
