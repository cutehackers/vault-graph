# Logs and waiting proposals are personal, and rule files merge by union

Status: Decided while building the engine. Needs the user's confirmation

## Decision

`.vg/.gitignore` keeps these out of git: `sessions/`, `cache/`, `.lock`, `local.toml`, `ontology/log/`, `ontology/proposed/` and `ontology/held/`. What is committed is the published ontology (`*.ttl`), `judgments.jsonl`, `.gitattributes`, `format` and `config.toml`.

`.vg/ontology/.gitattributes` holds `*.ttl merge=union` and `*.jsonl merge=union`. Two branches that each add an item merge without a conflict, because each item is its own block between `# vg:begin` and `# vg:end`.

`vg doctor` and `vg verify` detect what a merge can still break, and name the item and the repair: conflict markers, the same block twice, and one block that holds the lines of two versions (both branches changed the same item).

## Why

Logs hold the commands and prompts of one person and change on every tool call. In git they would conflict constantly and expose private text. A proposal is a draft of one person. The team reviews a rule when it is published and arrives in a pull request, where `vg diff` explains it.

Union merge fits files that are a list of independent blocks. Its weak spot is two edits of the same block, which the check catches.

## Rejected alternatives and open points

- Commit the change log as the team's audit trail: rejected for now. Git history of the rule files is the shared record. The record of "allow once" is therefore personal.
- A custom merge driver: rejected. It needs configuration on every machine, which a committed file cannot do.
- Repairing a mixed block automatically: not built. A person chooses the version.
