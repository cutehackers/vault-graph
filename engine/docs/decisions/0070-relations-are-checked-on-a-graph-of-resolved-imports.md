# Design relations are checked on a graph of resolved imports, not on names

Status: Asked for by the user on 2026-12-11, after the review of step 5 found that a name defined in another module or a library passed a design relation. The user asked for the essential form of the fix and no workaround, and approved this design at the spec gate. The spec is `docs/specs/2026-12-10-spec-verification-ripgrep/spec.html` (D11, D15, D29, D30). Built.

## Decision

- A design relation is checked by comparing two graphs through the concept map: the relations of the approved specs, and a code graph whose arrows go from a file to the project files its imports and string paths point to. Both in the spec and in the code is Convergence, only in the spec is Absence, and new in the code is Divergence. This is the comparison of a software reflexion model (Murphy, Notkin and Sullivan, 1995), whose terms step 5 already used.
- Names are never compared. `use thiserror::Error;` is not a link to a file that defines `Error`, and `use crate::other::Error;` links to `src/other.rs` only.
- The code graph is drawn for the files of the concept map each time the check runs and is not stored, so decision 1 of the plan (no code map) holds.
- An import resolves to project files, to the outside of the project, or to nothing with a reason. A relation that has no arrow and a link that cannot be resolved is Unchecked, not Absence.
- New links compare the graph of each changed file at the base with the graph now, instead of reading added lines.
- Resolving is one piece of code with three forms (a relative path, a prefix replaced by a folder, a name turned into a path) and a small table per language. Manifests (`Cargo.toml`, `go.mod`, `tsconfig.json`, `jsconfig.json`, `package.json`, `pubspec.yaml`, `pyproject.toml`) are read at that moment.

## Why

A name says nothing about where it is defined, so any check on names passes for the wrong module, and every fix on names adds a case per language. Where an import points is what the language itself decides, from its module rules and its manifest. Language servers and indexers know it too, but they start other programs or need a build, which the check does not do (I2 of the spec).

## Limits

- Re-exports are not followed: an arrow stops at the file that re-exports.
- Imports made by macros, dynamic imports and aliases the table does not know cannot be resolved, and leave the relation Unchecked when nothing else links.
- In Rust, a lowercase part that names no module file and is not the last part cannot be resolved, so a module declared inline with `mod name { }` is not followed. The case of a part is the Rust naming convention, which the compiler warns about, not a rule of the language.
- In Python and Java a name found nowhere in the project is taken as outside. In Java a missing class is unresolved only when the first two parts of its package are a folder of the project.
- The base graph of new links is resolved with the manifests of the working tree.
