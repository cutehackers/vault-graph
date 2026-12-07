# A rule carries examples and must pass its own test

Status: Decided while building the engine

## Decision

A rule carries two example texts for the input field of its action: `blocked_example`, which the rule must block, and `allowed_example`, which must pass and may be empty. Whoever writes the rule supplies them: the model at build time, Claude through `vg_state`, or a person through `vg review edit`.

The self-test runs the real check of the verify layer on a throwaway ontology that holds only this rule (`vg_verify::is_blocking`). A rule passes when the blocked example is blocked and the allowed example, if there is one, is allowed. The test runs in four places.

- `vg build`: a rule that fails is not put into the review queue. The build report names the rule and the reason.
- `vg_state`: a rule that fails is refused with the reason, so Claude can correct it in the same turn.
- `vg review edit` and `vg rules edit`: a change that fails is not saved.
- `vg doctor`: a published rule that no longer blocks its example is reported.

The build layer reaches the verify layer through the `RuleTester` trait, which the binary implements. The two layers still do not depend on each other.

## Why

The first real build produced a pattern that looked right and matched nothing a user would type: it took the remote name for the branch. A person reading a regular expression does not reliably see that. An example that is run does.

## Rejected alternatives and open points

- Let the reviewer catch it: rejected. It moves a mechanical check to a person.
- Ask the model to judge its own pattern: rejected. The check must not depend on a model.
- Open point: the examples come from the same author as the pattern, so a rule can pass with a pattern that is still too narrow. `vg review test <id> '<text>'` lets the reviewer try other texts before approving.
- A hand-written shape in `rules.ttl` has no examples and is not tested.
