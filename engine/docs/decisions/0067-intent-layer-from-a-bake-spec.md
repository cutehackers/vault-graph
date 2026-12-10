# The Intent layer is read from a bake spec as JSON

Status: Asked for by the user on 2026-12-09 (step 3 of the plan "vg 스펙 연결 구현 계획"). At the spec gate the user decided that bake and the engine change together, that the engine has a check command and an import command, that all eight kinds of blocks are kept, that `at` is kept on any block, that a name without a term is reported and no term is made, and that importing again follows the new JSON and warns about removed blocks. Built.

## Decision

- The engine reads a spec only as the JSON that `bake spec export` prints. Its shape is `SpecExport` in `vg-model` with format number 1, and `docs/schema/spec-export.schema.json` is generated from it.
- The JSON holds the blocks of the spec file and then the blocks of its research files. Each block names the file that holds it, and its line is a line of that file. A decision's `basis` often names a fact kept in a research file, so leaving those blocks out would break the link and lose the fact's place.
- `vg intent check` reports and writes nothing. `vg intent import` reports and writes `.vg/ontology/intent/<spec-id>.ttl`. bake calls check at its spec gate and import after approval. The engine never reads bake's folders, and bake never writes `.vg`.
- One spec is one file. Import writes it whole, sorted by kind and number, with no time in it, so the same JSON gives the same bytes. Item names carry the spec id, so two specs may use the same block id.
- Design relations are checked against the frame by the function that checks facts. A mismatch is a report line and blocks nothing. A name that matches no term is reported as `unchecked`, and no term is made.
- Importing again follows the new JSON. A removed block and each link from another intent file to it are printed as warnings.

## Why

Decisions made at a spec gate were kept only in the spec. Later steps of the plan give Claude the design of a file it opens and check the code against it, and both need the design in the project memory, with each block's place in the spec and its code location. bake owns the spec format, so the engine reads a JSON contract and not the HTML. Reporting instead of blocking follows the rule that only a rule blocks. An approved spec is not edited in bake, so a removed block means a spec was changed after approval, and a warning says so without letting earlier files change the bytes.

## Limits

- Names are matched only when they are equal after folding. A spec that names its concepts in another language than the terms gets `unchecked` lines.
- The commands of bake are in its repository and reach users with its next release.
