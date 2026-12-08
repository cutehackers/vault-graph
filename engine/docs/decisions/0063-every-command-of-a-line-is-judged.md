# Every command of a line is judged, and "allow once" works before the call was tried

Status: The user asked on 2026-12-08 to make the flow of approving, fixing and allowing once ready for release from the user's point of view. Built and run with the release binary.

## Context

A real session and a review of the flow showed four places where a user would be surprised.

- A line with the same command twice was judged by its first match only. `git push --force origin dev && git push --force origin main` passed a rule that forbids a force push to `main`.
- A pattern a model wrote as `npm\spublish` matched one blank only, so `npm  publish` passed.
- "Allow it once" was refused unless the call had been tried and blocked first. A user who says "run it, and allow it once" got a refusal and had to ask twice.
- The dialog of "allow once" showed the command and not the rule it sets aside.

## Decision

- Every match of an action's pattern in the text is judged as a call of its own, with its own parameters. The call is blocked when one of them breaks a rule. At most 32 different matches of one action are judged.
- Before matching, the `command` of `Bash` is read as one line: a backslash at a line end joins the lines, and a run of blanks and tabs counts as one blank.
- `allow_once` takes the text of a call that a rule blocks now, also when the call was not tried yet. When no rule blocks the text, the answer is "Not needed" and the user is not asked.
- The dialog of `allow_once` shows the call and the sentence of every rule it sets aside.
- The description of `pattern` that a model reads now says to write `\s+` between words, to match every usual spelling of an option, and to use `[^;&|]*` instead of `.*`.

## Why

- A rule that a second command on the same line gets past does not do what its sentence says, and the person who approved it cannot see that from the rule.
- The allowance is still decided by the user in a dialog and still covers one exact text one time, so asking before the first try loses no protection.

## Rejected alternatives and open points

- Hand-written shapes in `rules.ttl` are judged for every match and, when a line has more than one match, once more with all matches together, as before this decision.
- A pattern with `.*` can still reach into the next command of a line. The engine does not rewrite a pattern a person approved. The guidance to the model and `vg review test` are the means against it.
- The dialogs are in English, like every other text of the engine outside the viewer.
