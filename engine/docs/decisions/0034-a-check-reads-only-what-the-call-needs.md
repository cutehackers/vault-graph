# A check reads only what the call needs

Status: Decided while building the engine, after the performance and safety review of 2026-12-07

## Decision

The PreToolUse hook checks a tool call in steps, and each step reads a file only when the step before it needs it.

1. Read `actions.ttl`. Compile the expression of an action only when the input holds the plain text the expression starts with. No match: the call passes and nothing else is read.
2. Read `rules.ttl` as text. Take the blocks between the engine's markers that mention a matched action. Parse and validate only those, against a data graph that holds only the node of the call.
3. When `rules.ttl` holds anything outside the markers that is not a comment or a prefix, a person wrote a shape by hand. Then read everything and validate against every shape with the concepts and the reasoner output, as the first version did for every call.

The log of verdicts is written without the lock and never decides the verdict. An action whose expression does not compile is skipped, and the verdict of the other rules stands.

## Why

The review measured the first version. A call that matched an action was validated against all shapes and all concepts: 44 ms with 200 rules, 333 ms with 1,000 and 5.2 seconds with 5,000, because parsing the shapes grows faster than their number. A call that matched nothing still compiled every expression and parsed every file: 357 ms with 5,000 rules, and 82 ms with 200 rules beside 10,000 concepts and facts. The goal is that work which has nothing to do with a rule does not notice the engine.

A shape the engine wrote targets one action and looks only at properties of the call node, so the other shapes and the concepts cannot change its result. The tests compare both ways of checking on the same calls.

After the change the same calls take 4 to 5 ms with 200 rules, 8 ms with 1,000 and 19 to 23 ms with 5,000, and concepts and facts cost nothing. Process start is 3.5 ms of each.

The review also showed that a verdict was thrown away when the log could not be written, so a read-only `.vg` folder let a blocked call through. The log is a record. It must not be a condition.

## Rejected alternatives and open points

- One `RegexSet` for all actions: rejected. With 1,000 actions it passes the size limit of the regex crate, and it still has to be built on every run.
- The disk cache of [decision 0019](0019-query-copy-in-memory.md) as the fix: not needed for the check any more. It would still help the prompt hook, which reads everything and takes 73 ms with 5,000 rules.
- Finding the required text with `regex-syntax`: rejected for now. Parsing every expression costs more than the plain scan saves. The scan gives up on a pattern with `|` or one that starts with a group, and such a pattern is compiled on every call of its tool.
- A hand-written shape puts the project back on the slow path: 27 ms instead of 5 ms with 200 rules. `vg doctor` warns about it and shows the first such line.
