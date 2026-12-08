# Every judgment a person makes is recorded

Status: Confirmed by the user

## Decision

`ontology/judgments.jsonl` gets one line for every judgment of a person: approving or rejecting an entry of the review list, choosing a kind for a disagreement, every correction in the viewer, retiring a fact, marking a fact as replaced, and taking a correction back. A line holds the time, who decided, the action, the target and the details.

The file is committed and merges by union like the Turtle files ([decision 0029](0029-personal-files-and-union-merge.md)).

The engine reads the log for one purpose today. What a person rejected (a kind, a relation definition, a term, a fact) is not proposed or published again by a later build. A line that takes a rejection back cancels it.

## Why

A correction that the next build undoes teaches the user not to correct. The log is what makes a "no" last. It is shared, so a teammate's build does not bring back what another teammate rejected.

The corrections are also the only labelled examples of where the models were wrong. The engine does not use them for that today, and collects nothing beyond this file.

## Rejected alternatives and open points

- Keeping the log personal, like the verdict log: rejected. Rejections would then hold on one machine only.
- Learning thresholds from the log: not built. The user evaluates models later.
