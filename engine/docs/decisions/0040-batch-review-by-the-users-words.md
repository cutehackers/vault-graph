# Kinds and relation definitions are approved as one list, with the user's words

Status: Confirmed by the user

## Decision

Proposed kinds, relation definitions and disagreements about a kind are reviewed as one numbered list. Each entry is one line with three examples.

- In the terminal, `vg review` shows the list. `vg review approve --all` approves it. `--except 3` rejects entry 3. `--choose 2=service` names the kind for a disagreement.
- In the conversation, the Stop hook shows the list once per session. Claude asks the user. The MCP tool `vg_review` with `approve_batch` takes the user's words, the excepted numbers and the choices.

Approval is the default. One sentence such as "승인, 3번은 빼고" ends the review. An entry the user excepts is rejected, and a rejected kind is not proposed again. Not answering blocks nothing: the list waits and the build goes on.

The engine accepts `approve_batch` only when the words Claude passes are in the user's latest recorded prompt and that prompt came after the list was shown. Without words, with words from an earlier prompt, or with words the user did not write, the tool refuses and says why.

The engine remembers which entries it showed, in `cache/batch.json`. Approval applies to exactly those entries, so a proposal that arrived later is not approved unseen.

## Why

A rule can block work, so its approval opens a dialog only the user can answer ([decision 0021](0021-approval-in-conversation.md)). A kind blocks nothing and is easy to correct in the viewer. A dialog per kind, or even one dialog per list, is more ceremony than the risk needs. The user's own words in the recorded prompt are proof enough, and the same proof already publishes stated rules ([decision 0031](0031-fix-and-allow-once-need-the-users-words.md)).

## Rejected alternatives and open points

- One approval per kind: rejected by the user. Ten kinds would take ten answers.
- The dialog of decision 0021 for the list: rejected. The numbers to except are free text, which the dialog's accept and decline cannot carry.
- Keeping an excepted entry for later: rejected. "Not this one" is an answer, and asking again next session breaks the rule to ask once.
