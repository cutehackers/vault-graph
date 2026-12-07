# Vault-Graph engine architecture

The vg engine builds the terms, relations, rules and facts of a project in advance, and checks Claude's work against them while Claude works.
This folder (`engine/`) is the whole engine, written from scratch in Rust. The Python code and the Vault in this repository are reference material only.

Each decision, with its reason and the rejected alternatives, is in [docs/decisions/](docs/decisions/). A mismatch between this document and the code is a bug.

## Three principles

1. Building goes through four model-based stages: chunk, extract, filter, reason. The large generative model is called once per chunk.
2. Checking never calls a model. The same input always gets the same verdict.
3. Only what can block work needs approval. What the user stated and terms that pass the code checks are published immediately. A rule extracted by a model blocks nothing until a person approves it.

## Six layers

An upper layer calls lower layers only. Each layer is one crate, and each crate's `Cargo.toml` enforces the direction.

| Layer     | Crate       | Does                                                                                                                | Does not                           |
| --------- | ----------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| 6 surface | `vg-cli`    | The binary `vg`: terminal commands, four Claude Code hooks, four MCP tools. Takes input and calls the layers below. | Hold verdict logic.                |
| 5 verify  | `vg-verify` | Turns a tool call into an action. Puts the action into a sandbox copy and checks the rules. Finds terms in text.     | Call a model server. Write files.  |
| 4 build   | `vg-build`  | Chunks a document, extracts, filters, then publishes or queues for review. Handles approval and rejection.           | Produce verdicts.                  |
| 3 reason  | `vg-reason` | Expands hidden subclass relations from published terms. Reports contradictions.                                   | Change the originals.              |
| 2 store   | `vg-store`  | Reads and writes the original text files, the review queue, the verdict log and the record of user prompts.          | Judge whether content is right.    |
| 1 model   | `vg-model`  | Data structures and vocabulary. Pure functions that render items as Turtle and SHACL text.                           | Touch files or the network.        |

Dependencies:

```text
vg-cli ──> vg-verify ──> vg-store ──> vg-model
   ├─────> vg-build ───> vg-reason ─> vg-model
   │           └───────> vg-store
   └─────> vg-store, vg-model
```

`vg-verify` does not depend on `vg-build` or `vg-reason`. A model call therefore cannot enter the checking path.

## Data structures (layer 1)

Every data structure is defined once, in `vg-model`. The JSON schema sent to the model, the review queue files and the input schemas of the MCP tools are generated from these definitions.

| Type                                                      | Meaning                                                                                                                                                                              |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Slug`                                                    | A string that is safe as an identifier. Whitespace and characters not allowed in an IRI are removed on construction.                                                                 |
| `TermId`, `RuleId`, `FactId`, `ActionId`, `ProposalId` | Newtypes around `Slug`. They cannot be mixed up.                                                                                                                                     |
| `Evidence`                                                | A source (a document path or a user prompt) and a quote.                                                                                                                             |
| `Term`                                                    | A name, aliases, an optional parent term, evidence.                                                                                                                               |
| `Relation`                                                | Subject, predicate, object, evidence.                                                                                                                                                |
| `Fact`                                                    | A statement and evidence.                                                                                                                                                            |
| `ActionDefinition`                                               | States which tool, which input field and which regular expression make a tool call this action. Named groups of the expression become the parameters of the action.                  |
| `Rule` | A statement, a target action, a constraint, evidence, and two example texts: one the rule must block and one it must let pass. |
| `Constraint`                                              | `Never` (the action is always forbidden), `ParamNotIn` (forbidden when the parameter has one of these values), `ParamIn` (allowed only when the parameter has one of these values). |
| `Proposal`                                                | An item waiting for review: a rule with its action definition, or a fact. Stored as one JSON file.                                                                                   |
| `Published<T>`                                            | A published item. The verify layer accepts only this type.                                                                                                                           |
| `ToolCall`                                                | A tool call Claude Code is about to make: tool name and input.                                                                                                                       |
| `Verdict`                                                 | `Allow`, or `Deny` with the list of violated rules.                                                                                                                                  |
| `Extraction`                                              | The shape of the JSON the generative model returns for one chunk.                                                                                                                    |

An item becomes `Published<T>` in one of four ways. A `Proposal` is approved with a person's `Approval`. The user stated it, proven by a `VerifiedQuote` found in what the user wrote. It passed the code checks of the filter stage, proven by `CodeVerified`. Or the store read it from the original files, which hold published items only (`Published::from_original`).

## Files (layer 2)

The originals are text files in the project folder. People can read them and version them with git.

```text
.vg/
  config.toml        model server address, model names, model folder, build limits
  .gitignore         keeps the personal files out of git: sessions/, cache/, .lock, ontology/log/, ontology/proposed/
  .lock              taken by every write, so sessions do not overwrite each other
  ontology/
    format           format number of these files, `1` today
    .gitattributes   `*.ttl merge=union`, so branches that each add an item merge without a conflict
    terms.ttl        terms (Turtle)
    actions.ttl      action definitions (Turtle)
    rules.ttl        published rules: SHACL shapes with vg annotations (Turtle)
    facts.ttl        published facts (Turtle)
    proposed/        review queue, one <id>.json per item
    log/
      verdicts.jsonl one line appended per check
      changes.jsonl  one line appended per publish, approval or rejection
  sessions/
    <session_id>.jsonl  user prompts as recorded by the engine itself
    <session_id>.asked, .problem   markers for what this session was already told
    allow-once.json     calls the user allowed once; each is used up once
  cache/
    inferred.ttl     facts expanded by the reasoner; safe to delete
    built.json       content hash of every built document, so unchanged ones are skipped
```

The personal ontology has the same layout in `$VG_PERSONAL_DIR`, or `$HOME/.vg/ontology` when the variable is not set. A check reads it together with the project ontology.

Names are URNs. `urn:vg:ns:` is the vocabulary of the engine. `urn:vg:concept:`, `urn:vg:action:`, `urn:vg:rule:`, `urn:vg:fact:` and `urn:vg:param:` are the namespaces of items.

Every write of a whole file takes the lock on `.vg/.lock`, writes the new text to a temporary file with a name of its own, flushes it to disk and renames it over the original. A process waits at most two seconds for the lock and then reports that another process holds it. A log line is appended in one write without the lock, so a hook never waits for another process to log. A log file that is a link is refused. The verdict log is set aside as `verdicts.jsonl.1` when it passes 4 MB, and a call that passed is logged with long input texts cut to 400 characters. A line that a dead process left half written is skipped when a log is read. Each item the engine writes sits between `# vg:begin <iri>` and `# vg:end <iri>` comment lines, and a rule also carries itself as JSON in `vg:definition`. This is how the engine edits or retires one rule without touching what people wrote by hand. See [decision 0025](docs/decisions/0025-writes-are-locked-and-marked.md).

The published ontology, `.gitattributes`, `format` and `config.toml` are committed. Logs, proposals, sessions and the cache are personal ([decision 0029](docs/decisions/0029-personal-files-and-union-merge.md)). An engine that finds a higher format number than it knows does not read the ontology ([decision 0032](docs/decisions/0032-format-number.md)).

The query copy is not a file. Every run parses the original text into an in-memory graph. See [decision 0019](docs/decisions/0019-query-copy-in-memory.md).

## Build (layer 4)

`vg build <paths>` takes documents and folders. A folder means every `.md`, `.markdown` and `.txt` file in it. A document whose content hash is in `cache/built.json` is skipped unless `--force` is given. Each document runs four stages in order.

1. Chunk. Paragraphs are embedded, and the text is cut where the semantic distance between neighbours is large. A table or code block is cut only when it alone is larger than the chunk limit, and then at line ends. Embedding sits behind the `Embedder` trait and is requested in batches of 32 texts.
2. Extract. The generative model is called once per chunk. The JSON schema of `Extraction` is attached to the request, and the response is parsed into the same type again. An answer that cannot be parsed costs that chunk only: it is listed in the report and the build goes on. The model sits behind the `ChatModel` trait.
3. Filter. The `TermMerger` trait merges terms with the same meaning. Then code checks each item. Is the quote really in the chunk? Are the subject and object of a relation known concepts? Do the tool and the input field look like names? Does the regular expression of an action compile? Is the parameter of a constraint a named group of that expression? Last, every rule runs its self-test: it must block its own `blocked_example` and let its `allowed_example` pass. A rule that fails is not queued, and the report says why. See [decision 0024](docs/decisions/0024-rules-test-themselves.md).
4. Publish and reason. Terms and facts that pass are published to `terms.ttl` immediately. Rules and their action definitions go to `proposed/`. Finally the reasoner expands subclass relations into `cache/inferred.ttl`.

The self-test runs the real check of the verify layer. The build layer reaches it through the `RuleTester` trait, which the binary implements with `vg_verify::blocks`, so the two layers still do not depend on each other.

The model server is called through an OpenAI-compatible address. The default is `mlx-omni-server` on MLX. Address and model names are in `.vg/config.toml`. The model does not see the JSON schema, because the server uses it only to constrain the output. The extraction prompt therefore explains every field and shows one example. When the server does not answer, `vg build` stops and says to run `vg models start`.

The thresholds of the chunk and merge steps are in the `[build]` section of the configuration. The defaults are not tuned for any model.

Review happens in the terminal with `vg review`, or in the conversation with the MCP tool `vg_review`. The list shows, for each rule, the quote, what the rule matches, and both examples with the result of trying them at that moment. `vg review test <id> '<text>'` tries any other text. `vg review edit <id>` changes the pattern, the values or the examples before approval, and saves only a rule that still passes its self-test. On approval the rule goes to `rules.ttl`, its action definition to `actions.ttl`, and a line to `changes.jsonl`.

A published rule is changed with `vg rules edit <id>` under the same self-test, and removed with `vg rules retire <id>`. Both append a line to `changes.jsonl`. A shape a person wrote by hand in `rules.ttl` is changed there.

Facts and rules the user states in the conversation arrive through the MCP tool `vg_state`. A rule must come with a `blocked_example` and pass its self-test, otherwise the tool refuses it with the reason. The engine then checks that the quote is in the recorded user prompts under `sessions/`. If it is, the item is published immediately. If not, it goes to the review queue.

## Verify (layer 5)

One tool call is checked in this order.

1. Find the action definitions in `actions.ttl` with the same tool name. If the text of the input field matches the regular expression, the call is that action. If no action matches, the call passes. For the `command` of `Bash` the expression matches only where a command starts, unless the action says `anywhere` ([decision 0027](docs/decisions/0027-match-where-a-command-starts.md)).
2. Build one node that stands for this call. The values of the named groups become properties of that node, without the quotes around them and the shell punctuation after them.
3. Validate the node against the SHACL shapes in `rules.ttl` that target a matched action. The validator sits behind the `RuleChecker` trait.
4. If a shape is violated the verdict is `Deny`, with the rule statement, quote, source and the alternative the rule names. Otherwise it is `Allow`.

The originals never change.

A check reads only what the call needs ([decision 0034](docs/decisions/0034-a-check-reads-only-what-the-call-needs.md)). `actions.ttl` is always read. An expression is compiled only when the input holds the plain text the expression starts with. `rules.ttl` is read only when an action matched, and only the blocks of that action are parsed. `terms.ttl`, `facts.ttl` and the reasoner output are not read at all, unless `rules.ttl` holds a shape that the engine did not write between its markers. Such a shape may refer to anything, so then the node is validated together with the concepts and inferred facts against every shape, as before.

An action whose expression does not compile is skipped, and the other rules keep working. A call that could be that action is reported as a failed check instead of passing in silence.

Only tool calls that are defined as actions can be checked. An action without a rule passes.

## Surface (layer 6)

There is one binary, `vg`. The install script or `cargo xtask install` installs it ([decisions 0023](docs/decisions/0023-engine-takes-the-name-vg.md) and [0033](docs/decisions/0033-release-tags-and-install-script.md)).

| Command | Does |
| --- | --- |
| `vg setup [--absolute]` | Creates `.vg/ontology`, adds the four hooks to `.claude/settings.json` and the MCP server to `.mcp.json`. Settings that are already there are kept. Safe to run again. In a subfolder of a project it also writes the two settings files there. |
| `vg doctor` | Checks the installed binary, the ontology, leftovers of a merge, every published rule against its examples, quotes that left their document, the review queue, the hooks, the MCP server, the model server and whether a newer release is out. Each problem comes with its fix. |
| `vg verify [--base <rev>]` | The ontology part of `vg doctor` for CI, followed by the summary of `vg diff`. Exits with 1 on a failure. |
| `vg diff [--base <rev>]` | Says in Markdown sentences which rules the branch adds, changes or retires, with their examples. The base defaults to where the branch left the main branch. |
| `vg init` | Creates `.vg/ontology` and the configuration file only. |
| `vg build <paths> [--force]` | Builds the ontology from documents and folders. |
| `vg review [list]`, `test`, `edit`, `approve`, `reject` | Shows and decides the review queue. |
| `vg rules [list]`, `test`, `edit`, `retire` | Shows, tries, changes or removes published rules. |
| `vg check --tool <name> --input <JSON>` | Checks one tool call against all rules and prints the verdict. |
| `vg models start` | Starts the model server with the configured model folder as `HF_HUB_CACHE`. |
| `vg hook session-start`, `prompt`, `pre-tool`, `stop` | The Claude Code hooks. |
| `vg mcp` | MCP server on standard input and output. |
| `vg install [--bin-dir]` | Hidden. Copies the running binary to `~/.local/bin/vg`, after renaming a `vg` that is not this engine to `vg-py`. |

`vg setup` writes hook commands that run `vg` from `PATH` and do nothing when it is missing, so the settings files are the same for every teammate and are committed ([decision 0028](docs/decisions/0028-shared-settings-run-vg-from-path.md)). A `vg` hook that is already there is replaced instead of being added twice. A settings file that is not valid JSON stops the setup before anything is written.

The four hooks read JSON from standard input. They print nothing unless a rule is involved ([decision 0030](docs/decisions/0030-quiet-by-default.md)).

| Hook | Does | Emits |
| --- | --- | --- |
| session-start | Nothing when the engine is installed. The shell line of the hook prints the install notice when `vg` is not on `PATH`. | Nothing, or the notice. |
| prompt | Records the prompt under `sessions/`. Finds terms in it. | Only when the prompt relates to published rules or facts: at most five of each, 1200 characters, as context for Claude. |
| pre-tool | Asks the verify layer for a verdict and logs it. A denied call that the user allowed once passes and uses the allowance up. | Only when a rule blocks the call: `permissionDecision: "deny"` with the rule, its source and the alternative. |
| stop | Looks for pending proposals. | Once per session, `decision: "block"` with at most five proposals. Claude then asks the user: approve, reject or later. |

A hook never blocks Claude Code because of an internal error. When it cannot check, for example because a file it needs is not valid Turtle or has a newer format, it exits with 0, denies nothing, and tells the user once per session that the check did not run and to run `vg doctor`. A defect inside the engine is caught and reported the same way. A verdict that cannot be written to the log still stands: a blocked call stays blocked on a full or read-only disk. The session start also removes prompt records of sessions that did not write for 30 days. See [decision 0026](docs/decisions/0026-hooks-fail-open-and-say-so.md).

There are four MCP tools. The server instructions tell Claude which one belongs to which moment.

| Tool | Does |
| --- | --- |
| `vg_lookup` | Finds terms in a text and returns the terms, related rules and facts. |
| `vg_state` | Publishes a fact or rule the user stated, with examples and an alternative. If the quote is not in the recorded user prompts, the item goes to the review queue. The answer tells Claude to mention that teammates get the rule through a pull request. |
| `vg_review` | Lists, tries, edits, approves or rejects pending proposals. Before an approval the server asks the user to confirm it in a dialog ([decision 0021](docs/decisions/0021-approval-in-conversation.md)). |
| `vg_rule` | Lists and tries published rules, narrows a rule that blocked by mistake (`fix`), or lets one blocked call pass once (`allow_once`). Before either of the two the server asks the user to confirm it in a dialog. |

The dialog is an MCP elicitation: the server sends the description of the request to Claude Code, Claude Code shows it to the user with the choices to accept or decline, and the answer comes back to the same tool call. Claude cannot answer it. The server speaks MCP protocol 2025-11-25 at most, because later versions do not let a server send a request to the client. A client that cannot show the dialog gets a refusal that names the terminal command.

## Replaceable parts

Everything that touches the outside is a trait. Tests plug in fakes.

| Trait         | Crate       | Default implementation                                           |
| ------------- | ----------- | ---------------------------------------------------------------- |
| `ChatModel`   | `vg-build`  | `HttpChatModel`: OpenAI-compatible request with a JSON schema    |
| `Embedder`    | `vg-build`  | `HttpEmbedder`: the embeddings address of the same server        |
| `TermMerger`  | `vg-build`  | `EmbeddingMerger`: merges terms whose embeddings are close       |
| `Reasoner`    | `vg-reason` | `OwlRlReasoner`: wraps reasonable                                |
| `RuleChecker` | `vg-verify` | `ShaclChecker`: wraps the rudof shacl crate                      |
| `RuleTester`  | `vg-build`  | `GateTester` in `vg-cli`: runs `vg_verify::blocks`               |

## Names

One thing has one name. Code, files, the command line, the viewer and these documents use the word in the first column.

| Word | In code | Where it is kept | What it is |
| --- | --- | --- | --- |
| term | `Term`, `TermId`, `StoredTerm` | `ontology/terms.ttl` | A named thing of the project. The viewer shows it as 용어 |
| kind | `Kind`, `KindId` | `ontology/frame.ttl` | What a term is, with a one-sentence description. 종류 |
| relation definition | `RelationDefinition` | `ontology/frame.ttl` | A relation name with the kind it starts from and the kind it points to. 관계 정의 |
| frame | `kinds` and `relation_definitions` of `Ontology` | `ontology/frame.ttl` | The kinds and relation definitions together. 틀 |
| fact | `Fact`, `Triple` | `ontology/facts.ttl` | A subject, a relation name and an object, or one sentence, with its evidence. 사실 |
| held fact | `HeldFact` | `ontology/held/` | A fact that does not fit the frame, kept with the reason. 보관된 사실 |
| evidence | `Evidence` | inside each item | The quoted sentence and where it stands. 근거 문장 |
| rule | `Rule`, `StoredRule`, `ActionDefinition` | `ontology/rules.ttl`, `ontology/actions.ttl` | The only thing that blocks a tool call |
| proposal | `Proposal`, `ProposalItem` | `ontology/proposed/` | Something that waits for a person: a rule, a kind, a relation definition, a kind choice |
| batch | `list_batch`, `approve_batch` | `cache/batch.json` | The numbered list of proposals a person decides in one answer |
| judgment | `Judgment` | `ontology/judgments.jsonl` | One decision of a person, with who, when and what |
| correction | `Correction` | recorded as judgments | A change a person makes in the viewer |
| Vault page | `VaultPage` | `cache/vault.json` | One page read from a linked Vault |

Rules for every name in `crates/`, `xtask/` and the viewer:

- A name does the work a comment would do. When a name cannot say it, split the function or rename it.
- No suffix that says nothing (`Manager`, `Helper`, `Util`, `Data`, `Info`) and no abbreviation (`cfg`, `ctx`, `Def`). `cargo xtask ci` runs `cargo xtask names` and fails on the banned suffixes and on `cfg` and `ctx`.
- A function is named with a verb for what it does: `read_config`, `list_proposals`, `find_term`, `write_fact`. A function that answers yes or no starts with `is_` or `has_`.
- Three groups keep the name something outside the engine gives them: constructors and conversions in Rust's own style (`new`, `from_*`, `into_*`, `to_*`, `as_str`, `of_triple`), a method that only hands out a value its owner holds (`id`, `label`, `root`, `key`, `cache_path`), and a function that must carry a published name (the MCP tools `vg_lookup`, `vg_review`, `vg_rule`, `vg_state`, the hook kinds, trait methods of libraries).
- A function does one thing. A state that must not exist is left out of the type instead of being checked later. Code nobody calls is removed.

Stored names that still differ from the word above: the Turtle files write a term as `vg:Concept` under `urn:vg:concept:` and a relation definition as `vg:RelationDef`. See decision 0036.

## Code rules

- Library crates define error types with `thiserror`. `anyhow` is used only in `vg-cli` and `xtask`.
- Library crates contain no `unwrap`, `expect` or `panic!`. Clippy enforces this. Test code is exempt.
- `unsafe` is forbidden.
- Code carries no comments: no line or block comments, no doc comments (`///`, `//!`), none in tests. A name says what a thing is, and this file or a decision record says why. Sentences a program reads, such as help texts and JSON schema descriptions, are attributes (`#[arg(help = "...")]`, `#[schemars(description = "...")]`). `cargo xtask ci` fails when a Rust file under `crates/` or `xtask/`, or a script, style sheet or page of the viewer, has a comment. `vendor/` holds another project's code and is not checked. See decision 0035.
- Lint configuration lives in one place, the workspace `Cargo.toml`. Every crate inherits it.
- `cargo deny check` checks licenses. A crate that allows only LGPL, GPL or AGPL fails the check.
- Repeated tasks live in `cargo xtask`. `cargo xtask ci` runs the comment check, fmt, clippy, test and deny, and checks that the generated schema file is current. `cargo xtask measure` times a check. `cargo xtask schema` rewrites the JSON schema of `Extraction` in `docs/schema/`. `cargo xtask install` builds the release binary and installs it as `vg`. `cargo xtask dist` packs the release asset and its checksum into `target/dist`.
- Two workflows in `.github/workflows` cover the engine: `engine-ci.yml` runs `cargo xtask ci` and the install script on pull requests that touch `engine/`, and `engine-release.yml` builds the asset for a tag `engine-vX.Y.Z`.

## Measurements and verification

Measured times and what was verified in a real Claude Code session are in [docs/verification.md](docs/verification.md). The guide for teammates is [docs/team.md](docs/team.md), the guide for the person who adds vg to a repository is [docs/adopting.md](docs/adopting.md), and the list of things to check by hand in the interactive screen is [docs/checklist.md](docs/checklist.md).

## Not built yet

These are decided but not built.

- The viewer: bringing the Python-side viewer into the engine ([decision 0010](docs/decisions/0010-viewer.md)).
- The separate process that merges terms with GLiNER-Relex. The `TermMerger` slot holds an embedding-based implementation today ([decision 0014](docs/decisions/0014-decision-model-process.md)).
- Parent term judgment ([decision 0013](docs/decisions/0013-parent-concept-staged.md)).
- Answer checking in the Stop hook: finding undefined terms or out-of-range values in Claude's answer.
- Checking with the remaining rules when `actions.ttl` or `rules.ttl` is broken. A broken `terms.ttl` or `facts.ttl` no longer turns the checks of tool calls off, because a check does not read them. The session start still reports them.
- The disk cache of the query copy ([decision 0019](docs/decisions/0019-query-copy-in-memory.md)). A check no longer builds the whole query copy, so the cache would only speed up the prompt hook and the MCP tools.
- Builds for Linux, Windows and Intel Macs, and a Homebrew package. The release holds one asset for Apple Silicon Macs.
- A published release. The workflow and the install script exist, and no `engine-v` tag has been pushed yet, so the install line works only after the first release.
- Understanding the shell. Rules match text with regular expressions ([decision 0027](docs/decisions/0027-match-where-a-command-starts.md)).
- Repairing a rule block that a merge mixed from two versions. `vg doctor` names it and a person repairs it.
- A shared record of "allow once". The change log is a personal file.
- Loading the hooks in a session that starts in a subfolder without its own settings. Claude Code decides that, and `vg setup` in the subfolder is the way around it.
- Deleting the Python code the engine replaces ([decision 0007](docs/decisions/0007-same-repo-new-folder.md)).
