# A wrong block is repaired in the conversation: fix and allow once

Status: Decided while building the engine. The way the user confirms was decided by the user, see decision 0021

## Decision

`vg_rule fix` narrows a published rule from the conversation. The rule must block the given text now. The change is saved only when the rule still passes its own examples and the given text passes. That text is added to the rule as a further example it must allow.

`vg_rule allow_once` lets one blocked call pass one time. A recent verdict must have denied exactly that text. The allowance is for the exact text, is used up by the first call, expires after ten minutes, and is written to the change log. The rule is not changed.

Both run only after the user confirmed them in Claude Code's permission prompt ([decision 0021](0021-approval-in-conversation.md)). The deny reason of a blocked call tells Claude that both exist and that only the user can ask for them.

## Why

A wrong block must be repaired within a minute without leaving the conversation, or people disable the tool. But Claude must not be able to weaken a rule or let its own call through.

## Rejected alternatives and open points

- A terminal command only: rejected. It breaks the flow.
- An allowance per rule or per session: rejected. It is wider than what the user confirmed.
