# One thing has one name, and names follow fixed rules

Status: Confirmed by the user. Two points wait for the user's answer

## Decision

The Names section of `ARCHITECTURE.md` holds a table of words and the rules. Code, files, the command line, the viewer and the documents use the same word for the same thing.

- The thing a document names is a **term**. The code said `Concept` and the command line said "term", so the code changed: `Concept` became `Term`, `ConceptId` became `TermId`, `ConceptInfo` became `StoredTerm`, `RuleInfo` became `StoredRule`. The JSON schema the generative model fills in changed with it (`terms`, `ExtractedTerm`).
- Abbreviations are spelled out: `RelationDef` became `RelationDefinition`, `ActionDef` became `ActionDefinition`.
- A page read from a Vault is a **Vault page**: `VaultNode` became `VaultPage`.
- The viewer came from the Python package with its own words. It now says term (용어) and fact (사실) on screen, in its scripts and in what it sends: `rename_term`, `merge_terms`, `reject_term`, `confirm_fact`, `reject_fact`, `change_fact`, `add_fact`, `set_kind`. The judgments log uses the same names.
- A function that answers yes or no starts with `is_` or `has_`. Every other function starts with a verb. 164 function names changed in the first pass, for example `Store::config` to `read_config`, `rejections` to `replay_rejections`, `frame_verdict` to `check_against_frame`. After the user's answer a second pass changed 106 more names in Rust and 32 in the viewer scripts, so constructors, conversions, value getters and test fixtures are verbs too: `Store::new` to `Store::make`, `Published::from_original` to `wrap_original`, `TermId::from_iri` to `parse_iri`, `Store::root` to `locate_root`, `vg_verify::blocks` to `is_blocking`, `vg_verify::lookup` to `look_up`, the viewer's `kindOf` to `findKindOf`, `h` to `buildElement` and `$` to `findElement`.
- `cargo xtask names` reads every Rust file under `crates/` and `xtask/` and every script of the viewer. It fails on a name whose last word is `Manager`, `Helper`, `Util`, `Utils`, `Data` or `Info`, and on a name with the word `cfg` or `ctx`. It skips text in quotes, Rust attributes such as `#[cfg(test)]` and the macro `cfg!`. `cargo xtask ci` runs it right after the comment check. Three tests cover it: clean names pass, every banned form is found, and one banned name in a folder fails the check.

## Why

The user set the standard after the comments were removed ([decision 0035](0035-code-carries-no-comments.md)). Without comments the name is the only explanation next to the code, so a name that says nothing, or two names for one thing, leaves the reader with nothing.

The check covers only what a program can decide. A program can see a suffix. It cannot see whether a name tells the truth, so the other rules are kept by review.

## What stayed

- Names a user sees were not changed: commands, their options, MCP tools and their parameters, file names under `.vg/`. Their help texts and descriptions are the same as before.
- Stored names inside the Turtle files changed after the user's answer: `vg:Concept` became `vg:Term`, `urn:vg:concept:` became `urn:vg:term:`, and `vg:RelationDef` became `vg:RelationDefinition`. The engine is not released, so no file is converted and the format number stays. An ontology built before this change is built again.
- The user answered that every function is named with a verb, so the three groups that had kept another name were renamed. What stays is only a name the engine cannot choose: a method of a trait from Rust or a library (`default`, `fmt`, `from`, `schema_name`, `json_schema`, `inline_schema`, `supported_protocol_versions`) and `main`. The MCP tools keep their published names `vg_lookup`, `vg_review`, `vg_rule` and `vg_state` in the `name` attribute, and the functions behind them are `serve_lookup`, `serve_review_tool`, `serve_rule` and `serve_state`.
- A test is named with the sentence it proves, for example `facts_alone_never_block_a_tool_call`. The sentence is the name, so it does not start with a verb. A function a test calls to prepare something is named with a verb like any other: `make_store`, `run_vg`, `add_term`.
- `init` and `state` are verbs here: `vg init` initializes a project and `vg_state` states a fact or a rule.
- The check does not look for names without a verb. A list of verbs would reject good names and accept bad ones.
