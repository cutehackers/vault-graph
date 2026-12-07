# The knowledge graph is a frame and the facts that fill it

Status: Confirmed by the user

## Decision

The engine keeps a knowledge graph of the project so that Claude remembers it. The graph has two parts.

- The **frame** is the ontology: kinds and relation definitions. A kind has a name and a one-sentence description. A relation definition says from which kind to which kind a relation goes. The frame is in `frame.ttl`.
- The **facts** fill the frame. A fact is "term, relation, term" with the original sentence and its evidence. Facts are in `facts.ttl`. A term may carry one kind, stored with the term in `terms.ttl`.

`vg build` extracts terms, relations and facts from documents. A relation between two known terms becomes a fact with a triple. A sentence the model reports as a fact stays a fact without a triple.

No list of kinds is built into the engine and no person writes one. The frame starts empty and grows from proposals ([decision 0038](0038-kinds-are-proposed-from-groups.md)).

`frame.ttl`, `terms.ttl` and `facts.ttl` are committed. Facts held back and the Vault cache are personal files ([decisions 0041](0041-facts-publish-when-they-fit-the-frame.md) and [0044](0044-vault-pages-are-nodes-in-the-cache.md)).

The engine is not released, so the format number in `ontology/format` stays `1` ([decision 0032](0032-format-number.md)).

## Why

Rules alone tell Claude what it must not do. They do not tell it what the project is. Facts with evidence do, and a frame makes them checkable: a fact that says a database calls a service can be caught when the frame says services call databases.

## Rejected alternatives and open points

- A fixed list of kinds in the engine: rejected by the user. Projects differ, and a wrong built-in list is worse than none.
- A list of kinds a person writes: rejected by the user. Nobody writes it.
- Blocking a tool call because of a fact: rejected by the user. Only a rule a person approved blocks. A test builds 300 facts with no rule and checks that every call passes.
- Raising the format number for the new files: not done before the first release.
