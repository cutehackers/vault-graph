# A prompt must name a term clearly before the hook speaks

Status: Decided while building. It waits for the user's confirmation.

## Decision

Lookup finds the terms a text names in three steps that call no model.

- The longest name is matched first, and the words it matched are not matched again. A prompt with "vg rules retire" names that term and not the term `vg`.
- A hyphen, an underscore and a space count as the same letter, and case does not count. "Billing API" names the term `billing-api`.
- Facts that touch a term the text names come first, ordered by the length of the names the text used. The fact of "vg rules retire" stands above a fact of "rules".
- The prompt hook prints no fact and no Vault page when the prompt names one term only and names it with one lowercase English word, such as "rules" or "branch". Rules about the term are still printed. `vg_lookup` and `vg lookup` are not limited this way, because there the caller asked.

## Why

After [decision 0047](0047-two-requests-per-chunk-and-sentences-as-evidence.md) a project holds more terms, and some are ordinary words. The prompt "why do the rules of the game feel unfair" printed facts about the rules of vg. The engine must print nothing for a prompt that is not about the project.

A flag from the model that marks ordinary words was tried and was not reliable: it called "PostgreSQL" ordinary and "rules" not. The rule of this record reads only the letters of the name.

## Limits

A real question that names one plain word only, such as "where are the rules stored", gets no facts from the hook. Claude can still call `vg_lookup`. A Korean ordinary word is not limited, because the rule knows English lowercase letters only.
