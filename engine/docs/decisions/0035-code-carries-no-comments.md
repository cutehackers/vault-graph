# Code carries no comments

Status: Confirmed by the user

## Decision

Engine code has no comments. That covers line comments, block comments, doc comments (`///`, `//!`) and comments in test code.

- A name says what a thing is. When a name is not enough, the reason goes into `ARCHITECTURE.md` or a decision record.
- A sentence a program reads is an attribute, not a comment. Help texts of the command line are `#[command(about = "...")]` and `#[arg(help = "...")]`. Descriptions in a JSON schema that a model reads are `#[schemars(description = "...")]`. Descriptions of MCP tools are `#[tool(description = "...")]`.
- `cargo xtask ci` runs `cargo xtask comments` first. It reads every Rust file under `crates/` and `xtask/` and fails on the first comment, with file and line. It knows strings, raw strings, character literals and lifetimes, so `"https://..."` is not a comment. The viewer's files join the check when the viewer moves into the engine.
- `missing_docs` is no longer a workspace lint.

## Why

The user set the rule. A comment says once what the code did when it was written, and nothing checks it afterwards. A name is checked by every reader and every compile, and a decision record carries a date and a status.

When the comments were removed, the output of `--help` and `-h` of every command, the tool list of the MCP server and `docs/schema/extraction.schema.json` were compared before and after. They are the same byte for byte. That schema file was later split into `graph.schema.json` and `rules.schema.json` ([decision 0047](0047-two-requests-per-chunk-and-sentences-as-evidence.md)).

## Rejected alternatives and open points

- `#[doc = "..."]` attributes instead of doc comments: rejected. It is the same comment in another spelling.
- Checking `vendor/reasonable`: not done. It is another project's code with one patch ([decision 0018](0018-patched-reasonable.md)), and removing its comments would make every later comparison with the upstream source harder.
- Comments in `Cargo.toml`, `deny.toml` and `install.sh` stay. The rule is about code the engine compiles and the viewer.
