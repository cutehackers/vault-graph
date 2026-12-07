# Existing work is reference only

Status: Confirmed by the user

## Decision

The existing Python code, the Vault (llm-wiki) and the `onto` tool are reference material. The new engine does not use them as its data foundation.

## Why

The user redefined the product. vg is no longer a memory search tool. It is a tool that verifies work against an ontology. Fitting the old structure would constrain the new design.

## Rejected alternatives and open points

- Keep the Vault as the source and add verification on top: rejected. There would be two sources of truth, and the engine would be tied to the Vault page format.
