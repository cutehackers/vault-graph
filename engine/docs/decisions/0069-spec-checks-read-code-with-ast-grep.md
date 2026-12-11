# Spec checks read code with ast-grep, pinned to one version and moved in one pull request

Status: Asked for by the user on 2026-12-10 (step 5 of the plan "vg 스펙 연결 구현 계획"). The spec is `docs/specs/2026-12-10-spec-verification-ripgrep/spec.html`. At the spec gate the user set the intent of step 5: after the work is implemented, the verification step checks that the promises an approved spec makes about the code are still in the code, and shows each judgment with one line of code. The user said that `vg verify` is for that step and not mainly for CI. The user rejected the ripgrep crates (`ignore`, `grep`) and asked for a Rust tool with good speed and stability instead of hand-written readers per language. The user approved ast-grep as proposed. Built.

## Decision

- `vg verify` prints an Intent layer section after its ontology part. Convergence passes, Absence and Invariant violation fail, Unchecked never fails, and Divergence is only reported. Each result is one line with no line number.
- The checks read only the files that the concept map, `at` and `check` name. They never walk the whole repository and never start `rg` or another program besides `git`.
- The facts of a file come from a `CodeReader` trait in `vg-verify/src/code_facts/`. Its one implementation, `AstGrepReader` in `code_facts/ast_grep.rs`, is the only code that uses ast-grep. It parses a file into a tree-sitter syntax tree in memory and keeps definitions, imports, paths in strings, names in code, test names and a syntax error flag. Nothing is stored. The verdicts read only these facts.
- Definitions come from the default outline rules that `ast-grep-outline` ships, plus a list of node kinds per language. A string or a comment is never code, because the parser marks it. No table of quote rules is written by hand.
- `ast-grep-core`, `ast-grep-language` and `ast-grep-outline` are pinned to `=0.51.3` in the workspace. `ast-grep-language` has its default features off, and each language is a feature of `vg-verify`.
- A tree is built with `AstGrep::try_new`. `AstGrep::new` calls `expect` inside, so it is not used.

## When the version moves

- A new version of ast-grep comes in one pull request that changes only the version and what the new version needs.
- In that pull request a person reads the differences of the golden examples in `crates/vg-verify/tests/code_facts/`. A grammar that no longer fits tree-sitter fails when it runs, not when it compiles, so the golden tests are the place it shows. `VG_WRITE_FACTS=1` writes the new facts, and the person reads every changed line before the pull request merges.
- A changed definition rule can change the verdict on the same code. The pull request says which verdicts change.

## When outline is replaced

The outline of ast-grep is marked experimental, came in 0.44.0 as an alpha preview, and its rules may still change. When outline is removed, or a version change breaks it in a way the golden examples cannot follow, the definitions are read with the tags queries of the same tree-sitter grammars instead. The `CodeReader` trait and the verdicts stay as they are.

## Why

A check that reads text cannot tell code from a string or a comment without a quote table per language, and a hand-written reader per language is what the user did not want. ast-grep is a set of MIT-licensed Rust libraries over tree-sitter, its dependency tree passes the license check, and it gave the same facts byte for byte on two runs over `engine/crates`. A tree-sitter tree is still useful when the file has a syntax error. The ripgrep crates search text and would need the quote tables. They are not needed, because the files to read are named by the concept map, `at` and `check`.

## Limits

- ast-grep is at 0.x and released 11 versions between 2026-06-10 and 2026-12-10. Every move of the version needs a person to read the golden differences.
- Re-exports and dynamic calls are not followed. Design relations no longer compare names ([decision 0070](0070-relations-are-checked-on-a-graph-of-resolved-imports.md)).
- Kotlin, Swift, C#, C, C++, Ruby, PHP and Scala are not read, and a place in them is Unchecked.
- A repository that already runs `vg verify` in CI and commits intent files can fail from the next run with an Absence.
