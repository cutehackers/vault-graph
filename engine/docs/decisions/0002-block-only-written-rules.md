# Block only actions that violate a written rule

Status: Confirmed by the user

## Decision

When a violation is found the action is blocked. An action with no rule passes. The model proposes and the ontology decides. The action is applied to a sandbox copy and checked there. A refusal names the broken rule and its evidence.

## Why

This is the structure from the reference video (Meiling He, Ontology for AI Agents). Retrieval is enough for facts. Actions need a gate that decides. Blocking everything that has no rule would make work impossible.

## Rejected alternatives and open points

- Warn and let it pass: rejected. Nothing guarantees the rule is kept.
- Block every undefined action: rejected. Free-form tools such as Bash and Edit would become unusable.
