# A fact has a start date, can be replaced, and is reported when its sentence is gone

Status: Confirmed by the user

## Decision

- A fact carries `valid_from`, the day the engine first published it.
- A fact can carry `supersedes`, the fact it replaces. A replaced fact stays in `facts.ttl` and is shown as replaced in the viewer. `vg_lookup` and the prompt hook do not return it.
- A build replaces a fact on its own in one case. The new fact and the old one come from the same document, the old one's quote is no longer in that document, both use the same relation, and they share exactly one of their two terms. "The API reads Postgres" rewritten as "The API reads MySQL" is that case.
- When the quote of a published fact is no longer in its document and nothing replaced the fact, `vg doctor` and `vg verify` name the fact and the document. They report it as a warning. They do not remove the fact.

## Why

Documents change, and a fact without its sentence has lost its evidence. Removing it in silence would lose a decision that someone only reworded. Reporting it leaves the choice to a person, who can retire it or correct it in the viewer.

The automatic case is narrow on purpose. With the same relation and one shared term, the new sentence is almost always the old one rewritten. Anything looser would retire facts that are still true.

## Rejected alternatives and open points

- Failing `vg verify` on a lost quote: rejected. Rewording a sentence would break CI, and facts only inform.
- A command to mark one fact as replacing another: built later as `vg facts replace` and in the viewer ([decision 0060](0060-a-person-marks-one-fact-as-replacing-another.md)).
- An end date: not stored. A replaced fact ends when its successor starts.
