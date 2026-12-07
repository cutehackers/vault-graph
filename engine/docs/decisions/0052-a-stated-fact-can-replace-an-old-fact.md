# A fact the user states can replace an old fact

Status: Decided while building. It waits for the user's confirmation.

## Decision

`vg_state` takes an optional `replaces`: the old fact, as its statement or its id, exactly as vg showed it, or as the sentence it came from when only one current fact came from that sentence. The new fact is stored with a link to the old one, and the old fact is no longer returned by lookup, the prompt hook or the viewer's current list. The old fact stays in `facts.ttl`.

- A name that matches no current fact is refused, and nothing is recorded.
- The instructions of the MCP server tell Claude to use it when the user says a fact vg showed is wrong or out of date.
- The rule for the quote is unchanged: the new fact is published at once only when its quote is in the user's own messages.

## Why

A build replaces a fact when its sentence left the document. A fact the user corrected in the conversation was only added, and the old fact kept coming back in every later prompt. Memory tools for agents add what was said. vg is meant to keep one current answer, with the earlier one still readable.

The engine does not decide by itself that two facts contradict each other. "billing-api uses Redis" does not replace "billing-api uses PostgreSQL". The user's words and Claude's reading of them decide, and the record shows which fact replaced which.

## Limits

Claude must notice the correction and pass the old fact. The engine cannot check that the new fact is about the same thing as the old one. A wrong replacement is undone by retiring the new fact.
