# One thing has one name, and names follow fixed rules

Status: Confirmed by the user. Two points wait for the user's answer

## Decision

The Names section of `ARCHITECTURE.md` holds a table of words and the rules. Code, files, the command line, the viewer and the documents use the same word for the same thing.

- The thing a document names is a **term**. The code said `Concept` and the command line said "term", so the code changed: `Concept` became `Term`, `ConceptId` became `TermId`, `ConceptInfo` became `StoredTerm`, `RuleInfo` became `StoredRule`. The JSON schema the generative model fills in changed with it (`terms`, `ExtractedTerm`).
- Abbreviations are spelled out: `RelationDef` became `RelationDefinition`, `ActionDef` became `ActionDefinition`.
- A page read from a Vault is a **Vault page**: `VaultNode` became `VaultPage`.
- The viewer came from the Python package with its own words. It now says term (용어) and fact (사실) on screen, in its scripts and in what it sends: `rename_term`, `merge_terms`, `reject_term`, `confirm_fact`, `reject_fact`, `change_fact`, `add_fact`, `set_kind`. The judgments log uses the same names.
- A function that answers yes or no starts with `is_` or `has_`. Every other function starts with a verb. 164 function names changed, for example `Store::config` to `read_config`, `rejections` to `replay_rejections`, `frame_verdict` to `check_against_frame`.
- `cargo xtask names` reads every Rust file under `crates/` and `xtask/` and every script of the viewer. It fails on a name whose last word is `Manager`, `Helper`, `Util`, `Utils`, `Data` or `Info`, and on a name with the word `cfg` or `ctx`. It skips text in quotes, Rust attributes such as `#[cfg(test)]` and the macro `cfg!`. `cargo xtask ci` runs it right after the comment check. Three tests cover it: clean names pass, every banned form is found, and one banned name in a folder fails the check.

## Why

The user set the standard after the comments were removed ([decision 0035](0035-code-carries-no-comments.md)). Without comments the name is the only explanation next to the code, so a name that says nothing, or two names for one thing, leaves the reader with nothing.

The check covers only what a program can decide. A program can see a suffix. It cannot see whether a name tells the truth, so the other rules are kept by review.

## What stayed, and what waits for the user

- Names a user sees were not changed: commands, their options, MCP tools and their parameters, file names under `.vg/`. Their help texts and descriptions are the same as before.
- Stored names inside the Turtle files changed after the user's answer: `vg:Concept` became `vg:Term`, `urn:vg:concept:` became `urn:vg:term:`, and `vg:RelationDef` became `vg:RelationDefinition`. The engine is not released, so no file is converted and the format number stays. An ontology built before this change is built again.
- Three groups of functions keep a name that is not a verb: Rust's own constructor and conversion names, a method that only hands out a value its owner holds, and names something outside fixes (MCP tools, hook kinds, trait methods). The user's rule says every function is named with a verb, so this reading waits for the user too.
- The check does not look for names without a verb. A list of verbs would reject good names and accept bad ones.
