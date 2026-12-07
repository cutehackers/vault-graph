# Vault-Graph engine architecture

The vg engine builds the concepts, relations, rules and facts of a project in advance, and checks Claude's work against them while Claude works.
This folder (`engine/`) is the whole engine, written from scratch in Rust. The Python code and the Vault in this repository are reference material only.

Each decision, with its reason and the rejected alternatives, is in [docs/decisions/](docs/decisions/). A mismatch between this document and the code is a bug.

## Three principles

1. Building goes through four model-based stages: chunk, extract, filter, reason. The large generative model is called once per chunk.
2. Checking never calls a model. The same input always gets the same verdict.
3. Only what can block work needs approval. What the user stated and concepts that pass the code checks are published immediately. A rule extracted by a model blocks nothing until a person approves it.

## Six layers

An upper layer calls lower layers only. Each layer is one crate, and each crate's `Cargo.toml` enforces the direction.

| Layer     | Crate       | Does                                                                                                                | Does not                           |
| --------- | ----------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| 6 surface | `vg-cli`    | The binary `vg`: terminal commands, three Claude Code hooks, three MCP tools. Takes input and calls the layers below. | Hold verdict logic.                |
| 5 verify  | `vg-verify` | Turns a tool call into an action. Puts the action into a sandbox copy and checks the rules. Finds terms in text.     | Call a model server. Write files.  |
| 4 build   | `vg-build`  | Chunks a document, extracts, filters, then publishes or queues for review. Handles approval and rejection.           | Produce verdicts.                  |
| 3 reason  | `vg-reason` | Expands hidden subclass relations from published concepts. Reports contradictions.                                   | Change the originals.              |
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
| `ConceptId`, `RuleId`, `FactId`, `ActionId`, `ProposalId` | Newtypes around `Slug`. They cannot be mixed up.                                                                                                                                     |
| `Evidence`                                                | A source (a document path or a user prompt) and a quote.                                                                                                                             |
| `Concept`                                                 | A name, aliases, an optional parent concept, evidence.                                                                                                                               |
| `Relation`                                                | Subject, predicate, object, evidence.                                                                                                                                                |
| `Fact`                                                    | A statement and evidence.                                                                                                                                                            |
| `ActionDef`                                               | States which tool, which input field and which regular expression make a tool call this action. Named groups of the expression become the parameters of the action.                  |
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
  .gitignore         keeps sessions/, cache/ and .lock out of git
  .lock              taken by every write, so sessions do not overwrite each other
  ontology/
    terms.ttl        concepts and relations (Turtle)
    actions.ttl      action definitions (Turtle)
    rules.ttl        published rules: SHACL shapes with vg annotations (Turtle)
    facts.ttl        published facts (Turtle)
    proposed/        review queue, one <id>.json per item
    log/
      verdicts.jsonl one line appended per check
      changes.jsonl  one line appended per publish, approval or rejection
  sessions/
    <session_id>.jsonl  user prompts as recorded by the engine itself
  cache/
    inferred.ttl     facts expanded by the reasoner; safe to delete
    built.json       content hash of every built document, so unchanged ones are skipped
```

The personal ontology has the same layout in `$VG_PERSONAL_DIR`, or `$HOME/.vg/ontology` when the variable is not set. A check reads it together with the project ontology.

Names are URNs. `urn:vg:ns:` is the vocabulary of the engine. `urn:vg:concept:`, `urn:vg:action:`, `urn:vg:rule:`, `urn:vg:fact:` and `urn:vg:param:` are the namespaces of items.

Every write takes the lock on `.vg/.lock`, writes the whole new text to a temporary file and renames it over the original. Each item the engine writes sits between `# vg:begin <iri>` and `# vg:end <iri>` comment lines, and a rule also carries itself as JSON in `vg:definition`. This is how the engine edits or retires one rule without touching what people wrote by hand. See [decision 0025](docs/decisions/0025-writes-are-locked-and-marked.md).

The query copy is not a file. Every run parses the original text into an in-memory graph. See [decision 0019](docs/decisions/0019-query-copy-in-memory.md).

## Build (layer 4)

`vg build <paths>` takes documents and folders. A folder means every `.md`, `.markdown` and `.txt` file in it. A document whose content hash is in `cache/built.json` is skipped unless `--force` is given. Each document runs four stages in order.

1. Chunk. Paragraphs are embedded, and the text is cut where the semantic distance between neighbours is large. A table or code block is cut only when it alone is larger than the chunk limit, and then at line ends. Embedding sits behind the `Embedder` trait and is requested in batches of 32 texts.
2. Extract. The generative model is called once per chunk. The JSON schema of `Extraction` is attached to the request, and the response is parsed into the same type again. An answer that cannot be parsed costs that chunk only: it is listed in the report and the build goes on. The model sits behind the `ChatModel` trait.
3. Filter. The `TermMerger` trait merges terms with the same meaning. Then code checks each item. Is the quote really in the chunk? Are the subject and object of a relation known concepts? Do the tool and the input field look like names? Does the regular expression of an action compile? Is the parameter of a constraint a named group of that expression? Last, every rule runs its self-test: it must block its own `blocked_example` and let its `allowed_example` pass. A rule that fails is not queued, and the report says why. See [decision 0024](docs/decisions/0024-rules-test-themselves.md).
4. Publish and reason. Concepts and relations that pass are published to `terms.ttl` immediately. Rules and their action definitions go to `proposed/`. Finally the reasoner expands subclass relations into `cache/inferred.ttl`.

The self-test runs the real check of the verify layer. The build layer reaches it through the `RuleTester` trait, which the binary implements with `vg_verify::blocks`, so the two layers still do not depend on each other.

The model server is called through an OpenAI-compatible address. The default is `mlx-omni-server` on MLX. Address and model names are in `.vg/config.toml`. The model does not see the JSON schema, because the server uses it only to constrain the output. The extraction prompt therefore explains every field and shows one example. When the server does not answer, `vg build` stops and says to run `vg models start`.

The thresholds of the chunk and merge steps are in the `[build]` section of the configuration. The defaults are not tuned for any model.

Review happens in the terminal with `vg review`, or in the conversation with the MCP tool `vg_review`. The list shows, for each rule, the quote, what the rule matches, and both examples with the result of trying them at that moment. `vg review test <id> '<text>'` tries any other text. `vg review edit <id>` changes the pattern, the values or the examples before approval, and saves only a rule that still passes its self-test. On approval the rule goes to `rules.ttl`, its action definition to `actions.ttl`, and a line to `changes.jsonl`.

A published rule is changed with `vg rules edit <id>` under the same self-test, and removed with `vg rules retire <id>`. Both append a line to `changes.jsonl`. A shape a person wrote by hand in `rules.ttl` is changed there.

Facts and rules the user states in the conversation arrive through the MCP tool `vg_state`. A rule must come with a `blocked_example` and pass its self-test, otherwise the tool refuses it with the reason. The engine then checks that the quote is in the recorded user prompts under `sessions/`. If it is, the item is published immediately. If not, it goes to the review queue.

## Verify (layer 5)

One tool call is checked in this order.

1. Find the action definitions in `actions.ttl` with the same tool name. If the text of the input field matches the regular expression, the call is that action. If no action matches, the call passes.
2. Build the sandbox copy: the published concepts and inferred facts, plus one node that stands for this call. The values of the named groups become properties of that node.
3. Validate the copy against the SHACL shapes in `rules.ttl`. The validator sits behind the `RuleChecker` trait.
4. If a shape is violated the verdict is `Deny`, with the rule statement, quote and source. Otherwise it is `Allow`.

The copy is dropped after the check. The originals never change.

Only tool calls that are defined as actions can be checked. An action without a rule passes.

## Surface (layer 6)

There is one binary, `vg`. `cargo xtask install` installs it ([decision 0023](docs/decisions/0023-engine-takes-the-name-vg.md)).

| Command | Does |
| --- | --- |
| `vg setup` | Creates `.vg/ontology`, adds the three hooks to `.claude/settings.json` and the MCP server to `.mcp.json`. Settings that are already there are kept. Safe to run again. |
| `vg doctor` | Checks the installed binary, the ontology, every published rule against its example, the hooks, the MCP server and the model server. Each problem comes with its fix. |
| `vg init` | Creates `.vg/ontology` and the configuration file only. |
| `vg build <paths> [--force]` | Builds the ontology from documents and folders. |
| `vg review [list]` | Shows the review queue with quotes and tried examples. |
| `vg review test <id> <text>` | Tries a pending rule on a text and prints `blocked` or `allowed`. |
| `vg review edit <id> [--pattern] [--values] [--blocked-example] [--allowed-example]` | Changes a pending rule. |
| `vg review approve <id>`, `vg review reject <id>` | Decides a pending proposal. |
| `vg rules [list]` | Shows the published rules. |
| `vg rules test <id> <text>`, `vg rules edit <id> ...`, `vg rules retire <id>` | Tries, changes or removes a published rule. |
| `vg check --tool <name> --input <JSON>` | Checks one tool call against all rules and prints the verdict. |
| `vg models start` | Starts the model server with the configured model folder as `HF_HUB_CACHE`. |
| `vg hook prompt`, `vg hook pre-tool`, `vg hook stop` | The Claude Code hooks. |
| `vg mcp` | MCP server on standard input and output. |

`vg setup` writes the full path of the running binary into both settings files. A `vg` hook that is already there is pointed at this binary instead of being added twice. A settings file that is not valid JSON stops the setup before anything is written.

The three hooks read JSON from standard input.

| Hook     | Receives                                | Does                                                         | Emits                                                                                                              |
| -------- | --------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| prompt   | `session_id`, `prompt`                  | Records the prompt under `sessions/`. Finds terms in it.     | Matching concepts, related rules and the number of pending proposals on standard output. Claude reads this text.   |
| pre-tool | `session_id`, `tool_name`, `tool_input` | Asks the verify layer for a verdict and logs it.             | On deny, JSON with `permissionDecision: "deny"` and the reason. On allow, nothing.                                 |
| stop     | `session_id`, `stop_hook_active`        | Looks for pending proposals the user has not been told about. | If there are any, `decision: "block"` with the list, once. Claude then asks the user for approval.                 |

A hook never blocks Claude Code because of an internal error. When it cannot check, for example because an original file is not valid Turtle, it exits with 0, denies nothing, and prints a `systemMessage` that tells the user the check did not run and to run `vg doctor`. On a prompt the same text is added to Claude's context. See [decision 0026](docs/decisions/0026-hooks-fail-open-and-say-so.md).

There are three MCP tools.

| Tool        | Input                         | Does                                                                                                                                  |
| ----------- | ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `vg_lookup` | `text`                        | Finds terms in the text and returns concepts, related rules and facts.                                                                |
| `vg_state`  | a fact or a rule with its examples, and a quote | Publishes what the user stated. If the quote is not in the recorded user prompts, the item goes to the review queue.                  |
| `vg_review` | `action`, `id`                | Lists, approves or rejects pending proposals. Approval is accepted only when the latest user prompt contains an approval word.        |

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

## Code rules

- Library crates define error types with `thiserror`. `anyhow` is used only in `vg-cli` and `xtask`.
- Library crates contain no `unwrap`, `expect` or `panic!`. Clippy enforces this. Test code is exempt.
- `unsafe` is forbidden. Public items have doc comments.
- Lint configuration lives in one place, the workspace `Cargo.toml`. Every crate inherits it.
- `cargo deny check` checks licenses. A crate that allows only LGPL, GPL or AGPL fails the check.
- Repeated tasks live in `cargo xtask`. `cargo xtask ci` runs fmt, clippy, test and deny, and checks that the generated schema file is current. `cargo xtask measure` times a check. `cargo xtask schema` rewrites the JSON schema of `Extraction` in `docs/schema/`. `cargo xtask install` builds the release binary and installs it as `vg`.

## Measurements and verification

Measured times and what was verified in a real Claude Code session are in [docs/verification.md](docs/verification.md). The user guide is [docs/guide.md](docs/guide.md).

## Not built yet

These are decided but not built.

- The viewer: bringing the Python-side viewer into the engine ([decision 0010](docs/decisions/0010-viewer.md)).
- The separate process that merges terms with GLiNER-Relex. The `TermMerger` slot holds an embedding-based implementation today ([decision 0014](docs/decisions/0014-decision-model-process.md)).
- Parent concept judgment ([decision 0013](docs/decisions/0013-parent-concept-staged.md)).
- Answer checking in the Stop hook: finding undefined terms or out-of-range values in Claude's answer.
- Editing a pending rule from the conversation. `vg_review` lists, approves and rejects. Editing is a terminal command.
- Checking with the remaining files when one original is broken. Today one broken file turns all checks off, and the hooks say so.
- A packaged download. The engine is installed by building it from this repository.
- Deleting the Python code the engine replaces ([decision 0007](docs/decisions/0007-same-repo-new-folder.md)).
