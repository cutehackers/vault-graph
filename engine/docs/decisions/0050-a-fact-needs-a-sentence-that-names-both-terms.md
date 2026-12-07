# A fact needs a sentence that names both of its terms

Status: Decided while building. It waits for the user's confirmation.

## Decision

- A fact from a document is published only when its sentence contains a name of the subject and a name of the object. Otherwise it is held with the reason "the sentence of the document does not name X". Held facts are listed by `vg facts held` and in the viewer, where a person can confirm or reject them. A later change of the frame does not publish them.
- A fact is also held when the sentence shows its subject only inside the longer name of another term, with the reason "the sentence names X only inside the name of another term". The sentence "The `vg` MCP server gives Claude the tools" names `vg MCP server` and not `vg`. The object is not checked this way, because a sentence often names it with "it": "remove it with `vg rules retire`" is the evidence of "vg rules retire removes rules". Counted on 81 facts of six builds: the check for the subject holds 4 facts, all wrong. The same check for the object would hold 2 more, both right.
- `vg doctor` names the facts published before this decision whose sentence names one term only. It removes nothing.
- The merger does not join two names for a close embedding when both are written as code: a name with `/`, `.`, `_`, `-`, `*`, `:`, `\` or a digit. It joins them only when one is the path that ends with the other. A name in words is still joined with a name written as code, so "결제 서비스" can join "billing-api".
- The merger does not join a name with a name that adds a word to it, such as "vg" and "vg verify" or "engine" and "older engine". The longer name is a part or a kind of the shorter one, not another name for it. A longer name whose words all begin with a capital letter is a proper name, so "Claude" still joins "Claude Code".
- The merger does not join two names of the same length that differ in one whole word, such as "vg rules edit" and "vg rules retire". Two forms of one word, as in "payment team" and "payments team", are still joined.

## Why

The fourth goal recorded the wrong fact ".vg/ontology/.gitattributes stops older engine". The model had answered correctly with the term `.vg/ontology/format`. The merger joined the two paths, because their embeddings were closer than 0.86. Two different files, two services such as `billing-api` and `ledger-api`, and two versions have close embeddings and are different things.

The sentence check was measured on the facts of two built projects. Of 29 facts, 3 had a sentence that names one term only, and all 3 were wrong or empty of meaning: "vg opens Claude Code" from "It needs an interactive session of Claude Code.", "main 브랜치 allows pull request" from "대신 pull request를 연다.", and "vg writes vg setup files". None of the 26 others was lost.

A fact is held and not refused, because a pronoun can stand for a term ("It stores sessions in Redis"), and a person can see that.

## Limits

The check compares letters without regard to case. A name inside a longer word counts as named. A fact about a term the sentence names only with a pronoun is held until a person confirms it. A name the model itself lists as an alias is still joined without these checks.
