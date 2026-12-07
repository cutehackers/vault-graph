# A pending proposal is one JSON file

Status: Decided while building the engine

## Decision

A pending proposal is `.vg/ontology/proposed/<id>.json`. It is the `Proposal` type of layer 1 written as is. On approval the engine renders Turtle, appends it to the originals and deletes the JSON file.

## Why

Pending items must be read back, shown and edited. No code is needed to read Turtle back into data structures.

## Rejected alternatives and open points

- Keep proposals as Turtle: rejected. It needs code to read them back.
