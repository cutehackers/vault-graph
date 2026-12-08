# A correction or convention Claude did not record is brought up once

Status: Decided while building. Confirmed by the user on 2026-12-08.

## Decision

The hooks look at the words of the user's prompt, without a model.

- **A correction.** The prompt is not a question, and it starts with a word of disagreement ("no,", "wrong", "actually", "아니", "틀렸") or contains "no longer", "not anymore", "is wrong", "더 이상", "이 아니라", "가 아니라". It counts only when the prompt also names a term that has a fact.
- **A convention.** The prompt is not a question and contains "we use", "we always", "we never", "our team", "from now on", "우리는", "우리 팀", "앞으로는".

What happens:

- The prompt hook adds one line under the facts it shows for a correction: record the user's words with `vg_state` and name the old fact in `replaces`.
- When the turn ends, the Stop hook reads the last prompt of the session. If it is a correction or a convention and the session called none of `vg_state`, `vg_rule` and `vg_review` since that prompt, the hook returns `decision: "block"` once and tells Claude to record it if it is one, and to say nothing if it is not.
- One reminder per prompt, three per session at most. `[hooks] remind_to_record = false` in the configuration turns the reminder off.
- The reminder comes before the list of pending proposals. That list is then shown at the end of a later turn.

The engine records nothing by itself. Claude decides whether the words are a fact or a rule, and `vg_state` still publishes only what is found in the user's own messages.

How this fits "ask once per session": that limit is about questions to the user, and the list of pending proposals keeps it. The reminder asks the user nothing. It gives Claude one more short turn, at most three times per session, and the user sees either a recorded fact or nothing.

## Why

Recording depended on Claude noticing. When the user ended the message with "just say yes", nothing was recorded, and the same correction had to be made again in the next session. Other memory tools send every message to a model to extract memories. That costs a model call per prompt and stores what nobody checked. Here the check costs a few string comparisons, and what is stored still carries the user's sentence.

## Limits

- The word lists are English and Korean and are fixed in the code.
- A correction without one of these words, such as "billing-api moved to PostgreSQL", brings no reminder.
- A prompt that only looks like one costs one extra short turn of Claude.
- The call log is how the hook knows that Claude recorded something. A call of `vg_review` that only lists also counts.
