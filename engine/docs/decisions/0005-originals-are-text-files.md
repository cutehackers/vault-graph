# Originals are text files and the query copy is rebuildable

Status: Confirmed by the user

## Decision

The originals of the ontology are Turtle files under `.vg/ontology/` in the project folder. Pending proposals live in `proposed/` and records in `log/`. The query copy can always be rebuilt from the originals and is never the source.

## Why

People can read text files and review changes with git. If the copy breaks it is rebuilt from the originals.

## Rejected alternatives and open points

- Use a graph database as the source: rejected. People cannot easily review what changed.
