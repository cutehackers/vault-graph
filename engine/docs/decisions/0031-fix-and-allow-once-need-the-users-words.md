# Fixing a rule and allowing a call once need the user's words

Status: Decided while building the engine. Extends decision 0021. Needs the user's confirmation

## Decision

`vg_rule fix` narrows a published rule from the conversation. It is refused unless the latest recorded user prompt contains a word that says the rule is wrong (`잘못`, `오탐`, `고쳐`, `좁혀`, `wrong`, `mistake`, `false positive`, `narrow`, `fix`), and unless the rule blocks the given text now. The change is saved only when the rule still passes its own examples and the given text passes. That text is added to the rule as a further example it must allow.

`vg_rule allow_once` lets one blocked call pass one time. It is refused unless the latest user prompt contains `허용` or `allow`, and unless a recent verdict denied exactly that text. The allowance is for the exact text, is used up by the first call, expires after ten minutes, and is written to the change log. The rule is not changed.

The deny reason tells Claude about both, and says that only the user can ask for them.

## Why

A wrong block must be repaired within a minute without leaving the conversation, or people disable the tool. But Claude must not be able to weaken a rule or let its own call through. The engine records user prompts itself in the UserPromptSubmit hook, so it can check the user's words without trusting what Claude says.

## Rejected alternatives and open points

- A terminal command only: rejected. It breaks the flow, and the experience principle is one minute inside the conversation.
- An allowance per rule or per session: rejected. It is wider than what the user said.
- The word check is simple substring matching. A prompt such as "do not allow this" passes it. The allowance still needs the exact blocked text and a real denial, and it is logged.
