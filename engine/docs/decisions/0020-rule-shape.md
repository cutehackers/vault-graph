# A rule is an action definition plus one of three constraints, rendered as SHACL

Status: Decided while building the engine

## Decision

An action definition names a tool, an input field and a regular expression. The named groups of the expression are the parameters of the action. A rule names a target action and a constraint. There are three constraints: `Never`, `ParamNotIn` and `ParamIn`. The engine renders a rule as a SHACL shape in `rules.ttl`. A SHACL shape written by hand is checked as well.

## Why

A Claude Code tool call is free-form text. It can only be checked after something turns it into an action of the ontology. A model that writes SHACL directly produces wrong shapes. Choosing one of three fixed constraints lets the engine always produce a correct shape.

## Rejected alternatives and open points

- The model writes SHACL: rejected.
- Block by regular expression alone: rejected. It cannot be checked together with the concept hierarchy.

The model writes the regular expression, so it can be wrong. That is why a person approves rules.
