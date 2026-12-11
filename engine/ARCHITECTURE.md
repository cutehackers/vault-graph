# Vault-Graph engine architecture

The vg engine builds a knowledge graph of a project in advance: terms, the kinds they belong to, facts with their evidence, and rules. While Claude works, the engine gives Claude the facts and past decisions that relate to the prompt, and checks Claude's tool calls against the rules.
This folder (`engine/`) is the whole engine, written from scratch in Rust. The Python tool this repository held before was removed once the engine replaced it, except the six packages in `packages/`, which the engine does not use ([decision 0007](docs/decisions/0007-same-repo-new-folder.md)).

Each decision, with its reason and the rejected alternatives, is in [docs/decisions/](docs/decisions/). A mismatch between this document and the code is a bug.

## Five principles

1. Building goes through four model-based stages: chunk, extract, filter, reason. The large generative model is called twice per chunk, once for terms and relations and once for rules, and after that only to judge the kind of new terms and to name a group of terms ([decision 0047](docs/decisions/0047-two-requests-per-chunk-and-sentences-as-evidence.md)).
2. Checking never calls a model. The same input always gets the same verdict.
3. Only what can block work needs approval. What the user stated and terms that pass the code checks are published immediately. A rule extracted by a model blocks nothing until a person approves it.
4. Only a rule blocks. A fact informs and never stops a tool call, however many facts there are ([decision 0037](docs/decisions/0037-frame-and-facts.md)).
5. The Vault is the original of what a person remembers. The engine reads it and never writes to it. Everything the engine reads from it can be made again.

## Six layers

An upper layer calls lower layers only. Each layer is one crate, and each crate's `Cargo.toml` enforces the direction.

| Layer     | Crate       | Does                                                                                                                | Does not                           |
| --------- | ----------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| 6 surface | `vg-cli`    | The binary `vg`: terminal commands, four Claude Code hooks, four MCP tools, the viewer. Takes input and calls the layers below. | Hold verdict logic.                |
| 5 verify  | `vg-verify` | Turns a tool call into an action. Puts the action into a sandbox copy and checks the rules. Finds terms in text and the facts and Vault pages around them. Checks that the code still holds what approved specs promise. | Call a model server. Write files.  |
| 4 build   | `vg-build`  | Chunks a document, extracts, filters, then publishes or queues for review. Proposes the frame, checks facts against it, reads Vault pages. Handles approval, rejection and corrections.           | Produce verdicts.                  |
| 3 reason  | `vg-reason` | Expands hidden subclass relations from published terms. Reports contradictions.                                   | Change the originals.              |
| 2 store   | `vg-store`  | Reads and writes the original text files, the review queue, the held facts, the logs, the cache and the record of user prompts.          | Judge whether content is right.    |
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
| `TermId`, `KindId`, `RelationId`, `RuleId`, `FactId`, `ActionId`, `ProposalId` | Newtypes around `Slug`. They cannot be mixed up.                                                                                                                                     |
| `Evidence`                                                | A source (a document path or a user prompt) and a quote.                                                                                                                             |
| `Term` | A name, aliases, an optional parent term, an optional kind, evidence. |
| `Kind` | A name and a one-sentence description. Part of the frame. |
| `RelationDefinition` | A relation and the two kinds it goes from and to. Part of the frame. |
| `Triple` | Subject term, relation, object term. |
| `Fact` | A statement and evidence. A fact from a relation also has a `Triple`. Optional: the day it became valid, the fact it replaces, and whether a person confirmed it. |
| `HeldFact` | A fact that does not fit the frame, or whose sentence names only one of its two terms, with the reason and whether its direction is reversed. |
| `Judgment` | One decision of a person: time, who, action, target, details. |
| `VaultPage` | One page of a linked Vault: title, type, date, status, summary, the terms it mentions and the terms it describes without naming them. |
| `ActionDefinition`                                               | States which tool, which input field and which regular expression make a tool call this action. Named groups of the expression become the parameters of the action.                  |
| `Rule` | A statement, a target action, a constraint, evidence, and two example texts: one the rule must block and one it must let pass. |
| `Constraint`                                              | `Never` (the action is always forbidden), `ParamNotIn` (forbidden when the parameter has one of these values), `ParamIn` (allowed only when the parameter has one of these values). |
| `Proposal`                                                | An item waiting for review: a rule with its action definition, a fact, a kind with its member terms, a relation definition, or a kind two models judged differently. Stored as one JSON file.                                                                                   |
| `Published<T>`                                            | A published item. The verify layer accepts only this type.                                                                                                                           |
| `ToolCall`                                                | A tool call Claude Code is about to make: tool name and input.                                                                                                                       |
| `Verdict`                                                 | `Allow`, or `Deny` with the list of violated rules.                                                                                                                                  |
| `Extraction`                                              | The shape of the JSON the generative model returns for one chunk.                                                                                                                    |

An item becomes `Published<T>` in one of four ways. A `Proposal` is approved with a person's `Approval`. The user stated it, proven by a `VerifiedQuote` found in what the user wrote. It passed the code checks of the filter stage, proven by `CodeVerified`. Or the store read it from the original files, which hold published items only (`Published::wrap_original`).

## Files (layer 2)

The originals are text files in the project folder. People can read them and version them with git.

```text
.vg/
  config.toml        model server address, model names, model folder, build limits
  local.toml         personal: the Vault folders linked to this project
  .gitignore         keeps the personal files out of git: sessions/, cache/, .lock, local.toml, ontology/log/, ontology/proposed/, ontology/held/. In solo mode its first line is `*`, so git ignores all of `.vg/`
  .lock              taken by every write, so sessions do not overwrite each other
  ontology/
    format           format number of these files, `1` today
    .gitattributes   `*.ttl merge=union` and `*.jsonl merge=union`, so branches that each add an item merge without a conflict
    terms.ttl        terms, each with its kind when it has one (Turtle)
    frame.ttl        the frame: kinds and relation definitions (Turtle)
    actions.ttl      action definitions (Turtle)
    rules.ttl        published rules: SHACL shapes with vg annotations (Turtle)
    facts.ttl        published facts (Turtle)
    intent/
      <spec-id>.ttl  the Intent layer: the blocks of one approved bake spec (Turtle)
    judgments.jsonl  one line appended per decision of a person
    proposed/        review queue, one <id>.json per item
    held/            facts held back, one <id>.json per fact with the reason
    log/
      verdicts.jsonl one line appended per check
      changes.jsonl  one line appended per publish, approval or rejection
  sessions/
    <session_id>.jsonl  user prompts as recorded by the engine itself
    <session_id>.asked, .problem and others   markers for what this session was already told
    allow-once.json     calls the user allowed once; each is used up once
  cache/
    answers/         the answers of the model per chunk, so an unchanged chunk is not asked again
    inferred.ttl     facts expanded by the reasoner; safe to delete
    built.json       content hash of every built document, so unchanged ones are skipped
    vault.json       the pages read from the linked Vaults
    file-index       the path index of the file hook: names of terms and what each term brings; safe to delete
    intent-places    the table from a file path to the Intent layer items on it, with its own fingerprint; safe to delete
    intent-links     the links from Intent layer items to files that the engine read from the history of the default branch; safe to delete
    review.json      the last 30 corrections made in the viewer, each with the files as they were before it
    batch.json       the entries of the review list as last shown
    graph.html       the page `vg view` writes
```

The personal ontology has the same layout in `$VG_PERSONAL_DIR`, or `$HOME/.vg/ontology` when the variable is not set. A check reads it together with the project ontology.

A project is in solo mode when git does not track `.vg/ontology`, also when the folder is not a git repository or git is missing. Otherwise it is in team mode. `vg init` and `vg setup` write `.vg/.gitignore` for the mode, and `vg share` moves a project to team mode ([decision 0066](docs/decisions/0066-solo-mode-and-team-mode.md)).

Names are URNs. `urn:vg:ns:` is the vocabulary of the engine. `urn:vg:term:`, `urn:vg:kind:`, `urn:vg:relation:`, `urn:vg:action:`, `urn:vg:rule:`, `urn:vg:fact:` and `urn:vg:param:` are the namespaces of items.

Every write of a whole file takes the lock on `.vg/.lock`, writes the new text to a temporary file with a name of its own, flushes it to disk and renames it over the original. A process waits at most two seconds for the lock and then reports that another process holds it. A log line is appended in one write without the lock, so a hook never waits for another process to log. A log file that is a link is refused. The verdict log is set aside as `verdicts.jsonl.1` when it passes 4 MB, and a call that passed is logged with long input texts cut to 400 characters. A line that a dead process left half written is skipped when a log is read. Each item the engine writes sits between `# vg:begin <iri>` and `# vg:end <iri>` comment lines, and a rule also carries itself as JSON in `vg:definition`. This is how the engine edits or retires one rule without touching what people wrote by hand. See [decision 0025](docs/decisions/0025-writes-are-locked-and-marked.md).

The published ontology with the frame, `judgments.jsonl`, `.gitattributes`, `format` and `config.toml` are committed. Logs, proposals, held facts, sessions, the Vault links and the cache are personal ([decision 0029](docs/decisions/0029-personal-files-and-union-merge.md)). An engine that finds a higher format number than it knows does not read the ontology ([decision 0032](docs/decisions/0032-format-number.md)).

The query copy is not a file. Every run parses the original text into an in-memory graph. See [decision 0019](docs/decisions/0019-query-copy-in-memory.md).

## Build (layer 4)

`vg build <paths>` takes documents and folders. A folder means every `.md`, `.markdown` and `.txt` file in it, without the folders named `target`, `node_modules` and `vendor` and without folders whose name starts with a dot. A document whose content hash is in `cache/built.json` is skipped unless `--force` is given. Every answer of the generative model is saved in `cache/answers/`, named by a hash of the model name, the instructions, the text and the schema. A changed document is cut into chunks again, and only a chunk whose text changed is sent to the model. `--force` asks again for every chunk. The folder can be deleted at any time ([decision 0048](docs/decisions/0048-model-answers-are-saved-and-reused.md)). Each document runs four stages in order.

1. Chunk. Paragraphs are embedded, and the text is cut where the semantic distance between neighbours is large. A table or code block is cut only when it alone is larger than the chunk limit, and then at line ends. Embedding sits behind the `Embedder` trait and is requested in batches of 32 texts.
2. Extract. The generative model is called twice per chunk. The first request asks for terms and relations with the JSON schema of `GraphExtraction`. The second asks for rules with the schema of `RuleExtraction`. Asked for all three at once, the model returned almost no relations. Each response is parsed into its type again, and the two are joined into one `Extraction`. The graph schema lists terms before relations, because the model fills the fields in that order and a relation can only use a term it already named. An answer that cannot be parsed costs that chunk only: it is listed in the report and the build goes on. The model sits behind the `ChatModel` trait.
3. Filter. The `TermMerger` trait merges terms with the same meaning. Two names written as code, such as paths, file names and names with a hyphen or a digit, are never merged for a close embedding. They are merged only when one is the path of the other, as `.gitattributes` and `.vg/ontology/.gitattributes`. A name is not merged with a name that adds a word to it (`vg` and `vg verify`), unless the longer one is a proper name written with capitals (`Claude` and `Claude Code`), and two names that differ in one whole word are not merged (`vg rules edit` and `vg rules retire`) ([decision 0050](docs/decisions/0050-a-fact-needs-a-sentence-that-names-both-terms.md)). Then code checks each item. Is the quote really in the chunk? A quote that differs from a passage of the chunk by a few words or by its markup is replaced by that passage, so the stored evidence is always text of the document. A quote that is only a section heading is not a sentence, and the item is refused. A relation whose quote is only a line of a fenced code block is refused too. When the sentence shows the subject of a relation only inside one longer piece of inline code, such as `vg` in `` `vg verify` is the check for CI ``, the subject becomes that code. A term whose quote is missing or a heading takes the quote of a relation that names it, when that quote is a sentence of the chunk. The report shows the refused quote. Are the subject and object of a relation known terms? Do the tool and the input field look like names? Does the regular expression of an action compile? Is the parameter of a constraint a named group of that expression? Last, every rule runs its self-test: it must block its own `blocked_example` and let its `allowed_example` pass. A rule that fails is not queued, and the report says why. See [decision 0024](docs/decisions/0024-rules-test-themselves.md).
4. Publish and reason. Terms that pass are published to `terms.ttl` immediately. A relation between two known terms becomes a fact with a triple, the original sentence and its evidence. The frame decides whether that fact is published to `facts.ttl` or held (see Frame). A fact from a document is also held when its sentence names only one of its two terms, or names its subject only inside the longer name of another term. The reason says which. A person can confirm it in the viewer. Rules and their action definitions go to `proposed/`. Finally the reasoner expands subclass relations into `cache/inferred.ttl`.

After the last document the build goes through all facts again, proposes kinds and relation definitions, and reads the linked Vaults.

The self-test runs the real check of the verify layer. The build layer reaches it through the `RuleTester` trait, which the binary implements with `vg_verify::is_blocking`, so the two layers still do not depend on each other.

The model server is called through an OpenAI-compatible address. The default is `mlx-omni-server` on MLX. Address and model names are in `.vg/config.toml`. The model does not see the JSON schema, because the server uses it only to constrain the output. The extraction prompt therefore explains every field and shows one example. When the server does not answer, `vg build` stops and says to run `vg models start`. Each request opens its own connection, because a request can take minutes and the server closes a connection that waited.

The sizes and thresholds of the chunk and merge steps are in the `[build]` section of the configuration. A chunk holds at most 1500 characters by default, because the model names far fewer terms in a larger chunk ([decision 0047](docs/decisions/0047-two-requests-per-chunk-and-sentences-as-evidence.md)). With `ask_for_missed = true` each chunk is asked once more for the terms and relations the first answer missed. It is off by default, because it added as many wrong facts as right ones in the measured builds ([decision 0051](docs/decisions/0051-a-second-request-for-missed-relations-is-off-by-default.md)). The thresholds are not tuned for any model.

Rules are reviewed one by one, in the terminal with `vg review` or in the conversation with the MCP tool `vg_review`. Kinds and relation definitions are reviewed as one list (see Frame). The list shows, for each rule, the quote, what the rule matches, and both examples with the result of trying them at that moment. `vg review test <id> '<text>'` tries any other text. `vg review edit <id>` changes the pattern, the values or the examples before approval, and saves only a rule that still passes its self-test. On approval the rule goes to `rules.ttl`, its action definition to `actions.ttl`, and a line to `changes.jsonl`.

A published rule is changed with `vg rules edit <id>` under the same self-test, and removed with `vg rules retire <id>`. Both append a line to `changes.jsonl`. A shape a person wrote by hand in `rules.ttl` is changed there.

Facts and rules the user states in the conversation arrive through the MCP tool `vg_state`. A stated fact gets the day as its start of validity. With `replaces` it names the old fact it corrects, and that fact is no longer looked up ([decision 0052](docs/decisions/0052-a-stated-fact-can-replace-an-old-fact.md)). With `holds_with` it records that two facts shown as two answers both hold. A rule must come with a `blocked_example` and pass its self-test, otherwise the tool refuses it with the reason. The engine then checks that the quote is in the recorded user prompts under `sessions/`. If it is, the item is published immediately. If not, it goes to the review queue.

## Frame

The frame is the ontology: kinds and relation definitions in `frame.ttl`. Facts fill it ([decision 0037](docs/decisions/0037-frame-and-facts.md)). No person writes the frame and none is built into the engine.

**Proposing kinds.** For the terms without a kind, the embedding model embeds their names. With `small_set` terms or more (30 by default), the engine subtracts the mean vector and groups terms that are close. With fewer, the mean vector is mostly what the largest group has in common, so the engine compares every pair instead: it takes the mean of the lower half of the pair scores as the score of two unrelated terms, rescales every score against it, and joins the two closest groups while their average score stays at or above `cluster_threshold` ([decision 0058](docs/decisions/0058-a-small-set-of-terms-is-grouped-by-pairs.md)). The large model then gives a name and a one-sentence description per group. Each group becomes a proposal with its member terms ([decision 0038](docs/decisions/0038-kinds-are-proposed-from-groups.md)). This runs at the end of `vg build`, in `vg frame propose`, and in `vg doctor` once `untyped_notice` terms have no kind.

**A kind a person names.** When the engine proposes nothing, a person names the kind of a term in the viewer, or says it in the conversation and Claude passes it on with `vg_review` and `propose_kind`. The statement becomes a proposal in the review list and is approved like any other ([decision 0046](docs/decisions/0046-a-person-can-name-a-kind-as-a-proposal.md)).

**Judging the kind of a new term.** When kinds exist, the embedding model finds the closest kinds for each new term and the large model picks one or none. If both name the same kind, the term gets it. If both say none, the term stays without a kind. If they differ, an entry with both answers joins the review list ([decision 0039](docs/decisions/0039-kind-judgment.md)).

**Proposing relation definitions.** When the same relation is seen between the same pair of kinds `definition_min_count` times, the engine proposes the definition.

**Checking a fact.** A fact whose two terms both have a kind is checked. If its relation is defined from the subject's kind to the object's kind, it is published. If the relation is defined only the other way round, the fact is held as reversed. If the relation has definitions, and none of them is between these kinds, the fact is held. If no definition has that relation name at all, the fact is published without a check and counts towards a proposal of the definition. A fact with a term that has no kind is published without a check. A held fact stays in `ontology/held/` with its reason. After every change of the frame, held facts that fit are published and published facts that no longer fit are held, except those a person confirmed. A fact held for its sentence stays held ([decision 0041](docs/decisions/0041-facts-publish-when-they-fit-the-frame.md)).

**The review list.** Proposed kinds, relation definitions and differing judgments form one numbered list, one line per entry with three examples. `vg review` prints it, and `vg review approve --all [--except 3] [--choose 2=service]` decides it. In the conversation the Stop hook shows the list once per session, and `vg_review` with `approve_batch` decides it. The engine accepts that call only when the words Claude passes are in the user's latest recorded prompt and the prompt came after the list was shown. Approving is the default, an excepted entry is rejected, and an unanswered list blocks nothing ([decision 0040](docs/decisions/0040-batch-review-by-the-users-words.md)).

**Judgments.** Every decision of a person is one line in `judgments.jsonl`. A build reads it so that a rejected kind, relation definition, term or fact does not come back ([decision 0045](docs/decisions/0045-judgments-are-recorded.md)).

**Lifetime of a fact.** A fact carries the day it became valid and can name the fact it replaces. A build replaces a fact on its own when a sentence of the same document was rewritten: same relation, one term in common, and the old quote gone. A person marks it with `vg facts replace <old> --with <new>` or with 옛 사실 대신하기 in the viewer: both facts stay in `facts.ttl`, the new one names the old one, and a judgment `replace_fact` is recorded. A fact cannot replace itself, a fact that is already replaced, or a fact that would close a circle, and it replaces one fact at most ([decision 0060](docs/decisions/0060-a-person-marks-one-fact-as-replacing-another.md)). A replaced fact is no longer looked up. A fact whose quote left its document without a replacement is reported by `vg doctor` and `vg verify` as a warning ([decision 0043](docs/decisions/0043-fact-lifetime.md)).

**Two answers.** Two current facts with the same subject and relation and with different objects of the same kind are reported as two answers, unless one document gives two objects of that kind for that relation or the user recorded that both hold. A build, `vg doctor`, `vg verify`, `vg diff`, the hooks and `vg_lookup` show them. Nothing is blocked ([decision 0054](docs/decisions/0054-two-documents-that-answer-differently-are-reported.md)).

The thresholds are in the `[frame]` section of the configuration. They are not tuned.

## Vault pages

`vg vault add <folder>` links a Vault. The link is in the personal file `local.toml`. Each page of the Vault becomes one node in `cache/vault.json`: title, type, date, status, summary and the terms of the project that the page mentions. The engine extracts no fact from a page, calls no generative model on it, and writes nothing to the Vault. A page is read again only when it changed ([decision 0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).

A page can also describe a term without naming it. `vg vault add`, `vg vault sync` and the end of `vg build` embed each term as its name with its quote, and each page as its title, its summary and its first 1200 characters. The mean vector of the terms is subtracted from both sides, and a page is linked to at most two terms it does not name whose score is at or above `describe_threshold` in the `[vault_pages]` section (0.22 by default). The links are kept in `cache/vault.json` until the terms, the page or the threshold change. The session-start hook reads changed pages without the embedding model and keeps the links of unchanged pages. When the model server does not answer, the pages are still linked by name and the report says what was skipped ([decision 0061](docs/decisions/0061-a-vault-page-is-linked-to-a-term-it-describes.md)). The threshold comes from one test Vault and one model, and nothing measured it.

## Intent layer

The Intent layer holds the design of approved bake specs, one file per spec in `ontology/intent/<spec-id>.ttl` ([decision 0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md)). The engine never reads a spec itself. bake turns a spec into JSON with `bake spec export`, and the engine reads only that JSON. Its shape is `SpecExport` in `vg-model`, written to `docs/schema/spec-export.schema.json`: a format number (`1` today), the spec id, the spec file, and the blocks. The blocks are those of the spec file and then those of its research files. A block has its id, its kind (one of D, I, A, F, R, X, O, M), title, text, the file that holds it, the line of its title in that file, hash and fields. An engine that finds a higher format number reads nothing. Broken JSON, a missing field, an unknown kind, an id used twice or a spec id that is not `<date>-<slug>` stop the command with 1 and the name of the field.

`vg intent check <file|->` reports and writes nothing. `vg intent import <file|->` prints the same report, writes the file, and prints `wrote .vg/ontology/intent/<spec-id>.ttl`. Both exit with 0 when the report has lines. They exit with 1 for broken JSON, a project without `.vg`, or a lock held longer than two seconds, and then nothing is written. bake runs check at its spec gate and import after approval, through `bake spec intent <spec-id> check|import`.

The report checks each design relation (an M block with `from`, `rel`, `to`) against the frame with the same function that checks facts. `from` and `to` must match the name or an alias of a term after the folding of Lookup. `rel` is split into words at capitals first, so `hasRefund` is checked as `has refund`. A relation that fits is only counted. The others are one line each, named `reversed`, `undefined between kinds`, `no relation definition` or `unchecked` (a missing term, a term without a kind, or a missing field), and the last line is `fits: <n>`. The report creates no term and blocks nothing. Matching names that are only similar is not built.

Import writes the whole file again. Each block becomes one item `urn:vg:intent:<spec-id>-<block id>` of class `vg:IntentItem` between `# vg:begin` and `# vg:end` lines, with the spec id, the block id as written, kind, title, text, the file that holds the block (`vg:sourceFile`: the spec file or one of its research files), line and hash. Items are sorted by kind in the order D, I, A, F, R, X, O, M and then by number. `basis`, `depends`, `covers` and `decides` become `vg:basedOn`, `vg:dependsOn`, `vg:covers` and `vg:decides` links, and `replaces` becomes `vg:supersedes`. A bare id points into the same spec, `<spec-id>:<id>` into another. `at` is kept as written, on any kind of block, and the other fields keep their order in `vg:fields`. The file holds no time, no frame and no term, so the same JSON always gives the same bytes. Import prints `replaced item not found: <from> replaces <to>` when the replaced item is in no intent file yet, `warning: removed block <spec-id>:<id>` for each block the earlier file had and the JSON lacks, and `warning: <from> points to the removed block <to>` for each link from another intent file to such a block. It changes no file outside `ontology/intent/`.

The folder is not on the personal list, so it is committed in team mode and ignored with all of `.vg/` in solo mode.

The JSON may also hold `work`, a list of work records. Each record names block ids of the spec (`items`) and files of the repository (`files`). bake fills it from its tasks, and any other tool or person can fill it the same way. The field is optional, so the format number stays `1` and an engine that does not know it reads the rest. An item that is not a block of the spec stops the command with the field name, for example `work[0].items[1]`. Each record is written after the items as `urn:vg:intent:<spec-id>-work<n>` of class `vg:WorkRecord`, with a `vg:implements` link to each item and a `vg:changesFile` line for each file, in written order ([decision 0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)).

### Spec items on a file

When Claude opens a file, the file hook gives it the Intent layer items on that file ([decision 0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)). An item is on a file in two ways.

- Its `at` names the file. The part after `#` or `:` and a leading `./` are dropped, so `src/refund.rs#validate` and `src/refund.rs:3-9@abc` both name `src/refund.rs`. This works for any kind of block.
- The engine saw the item implemented in the file on the default branch. Only invariants (I) and decisions (D) come this way, because these links are coarse.

The engine sees two things in the history of the default branch, which is the first of `origin/HEAD`, `origin/main`, `origin/master`, `main` and `master` that exists. It walks the first-parent commits from the oldest. A work record links its items to the files of its `files` that the commit that first brought the record in also changed. A commit message line `Implements: <spec-id>:<block id>, ...` links those items to the files that its own commit changed. Commits that a merge brought in and squash commits count. A value that names no item is skipped. A rename in a later first-parent commit moves the link to the new path, and a deletion drops it. Links from `at` never move.

The links are not committed. Git history and the committed intent files hold everything they come from, so they are kept in `cache/intent-links` with the last commit read. The session-start hook reads only the commits after it, and reads from the first commit that added an intent file when the cache is missing or the branch was rewritten. The path table lives in `cache/intent-places`, apart from `cache/file-index`. Its fingerprint covers the intent files, `cache/intent-links` and the git files of the default branch refs. A new import or a new commit makes only this table stale, and the next file open reads the new commits and writes the table again without rebuilding the memory index. A changed memory file rebuilds only `cache/file-index`. Without git or a default branch, only links from `at` count.

Items that another item replaces are left out. The hook tells invariants first, then decisions, then design relations and the other kinds, at most five and 1200 characters. Each item is told once per session: the hook marks every item it tells, so an invariant told with one file is not told again with another, and items beyond the first five come at a later open. Paths are compared after both sides are made relative to the project: a relative path is joined to the hook's folder, the nearest folder that exists is resolved through links, and the project folder is cut off.

### Spec promises in the code (`vg verify`)

`vg verify` checks, after the work is implemented, that the code still holds what the approved specs promise ([decision 0069](docs/decisions/0069-spec-checks-read-code-with-ast-grep.md)). It is the command of the verification step. CI can run the same command, and does not have to. It reads the intent files, the concept map and the files these name, and nothing else. It runs no test, calls no model, starts no search program and writes no file. Without an intent file the section is not printed.

The concept map `.vg/ontology/concepts` is a text file a person writes, one line per concept: `name: pattern pattern`. A pattern is a file path, a folder ending in `/`, `*` or `**`, and a pattern without `/` matches at any depth. The first line with a matching pattern owns a file, so each concept names its code once. The files of the project are those of `git ls-files --cached --others --exclude-standard`: a new file counts before it is added, and an ignored file never counts. A map line that cannot be read is printed as `Bad map line` and counts as a failure. A map line whose patterns match no file is an Absence.

Each result is one line of four fields split by tabs: the result, `<spec-id>:<block id>`, the file and the evidence. A map line has `concepts:<name>` as its id. No line holds a line number, and a line break inside the evidence is printed as ` | `. Convergence passes. Absence and Invariant violation fail. Unchecked means the engine cannot judge the place, and it never fails. Divergence is reported only. The section ends with `Intent layer: <n> failed, <m> unchecked`, and the failures are added to those of the ontology for the exit code. An intent file that cannot be read is one failure line `Broken intent` without line or column, and the other files are still checked. A result with no code file names the intent file. Items that another item replaces are not checked.

- **Places.** Every `at` of every item is checked. A missing or unreadable file is an Absence, and a path outside the project is Unchecked. Without `#` an existing file converges. With `#Symbol`, the last part of the symbol after `.` or `:` must be defined in the file. The evidence is the line of the definition, or `<file> defines no <name>`, with a note when the file has a syntax error.
- **Design relations.** The check compares two graphs through the concept map ([decision 0070](docs/decisions/0070-relations-are-checked-on-a-graph-of-resolved-imports.md)). The code graph has an arrow from a file to every project file that one of its imports or string paths points to. An M block with `from` and `to` converges on the first arrow from a file of `from` to a file of `to`, and the evidence is the line of that import. Names are never compared, so a name that another module or a library also defines is not a link. When every link of the files of `from` resolves and none reaches `to`, it is an Absence. When some link cannot be resolved and none reaches `to`, the relation is Unchecked and the evidence names those links. A file of `from` that cannot be read, such as a README or an image, is skipped, and the relation is Unchecked only when none could be read. A concept that is not in the map is Unchecked, and the evidence suggests a map line from the `at` of the block. A concept that owns no file is Unchecked.
- **Invariants.** An I block is checked through the acceptance criteria (A) that cover it. Their `check` values that are file paths are read, and a value after `수동:` is not. The test names come from the parser, so a comment, a string or a helper function is not a test. After a leading `test_` or `Test`, the first word of the name is the id, as `i4_` and a letter, or `I4` followed by `-`, `_` or a space and a letter, or by a capital, or the spec slug followed by the id. A chain such as `i3_i5_` carries both ids, and another prefix is not the id. A test is what the language's test framework marks: Rust `#[test]` and attributes whose last part is `test` or `rstest`, Java `@Test`, `@ParameterizedTest`, `@RepeatedTest`, `@TestFactory` and `@TestTemplate`, JavaScript and TypeScript `test`, `it` and their `each`, `only` and `concurrent` forms but not `skip`, Python functions whose name starts with `test`, Go `Test` functions and a `t.Run` title inside one, and Dart `test` and `testWidgets`. The first such line converges. A check file in a language that is not read is Unchecked. No covering criterion, no check file and no named test are Absences. Only manual checks are Unchecked. Up to three lines that carry the id in another shape follow the Absence as candidates. When two specs have the same id in one file, the result is Unchecked until the spec name is put before the id. With `--test-report <file>` (JUnit XML), a failed case of that test is an Invariant violation, a test the report lacks or only skipped is an Absence, and a passed case converges. A report that cannot be read stops the command with 1 before any check.
- **New links.** For each file of one concept that changed between the base and the working tree, or that git does not track yet, the code graph is drawn at the base and now. An arrow to a file of another concept that is drawn now and not at the base gives `Divergence` with `concepts:<from> -> <to>`, once per pair, unless an M block names that pair either way. The base files are read with `git show` and listed with `git ls-tree`. The base is `--base`, or the merge-base of `HEAD` with the first of `origin/main`, `origin/master`, `main` and `master`. When there is none, the section prints `New links not checked: <reason>` and checks the rest. Without git, the map, the design relations and the new links are not checked, and the map and design relations are Unchecked.

The facts of a file come from `vg-verify` behind the `CodeReader` trait as `FileFacts`: definitions marked top level or member, imports and paths in strings, names in code, test names, and whether the file has a syntax error. `AstGrepReader` builds them in memory from the tree-sitter syntax tree of ast-grep, the only place that uses ast-grep. Definitions come from the default outline rules of `ast-grep-outline` where a language has them, and from a list of node kinds per language. A string or a comment is never code, because the parser marks it. The verdicts read only `FileFacts`, so their tests use facts written by hand. Rust, TypeScript, TSX, JavaScript, Python, Go, Java, YAML and Dart are read, each a cargo feature of `vg-verify` that is on by default. A file of Kotlin, Swift, C#, C, C++, Ruby, PHP or Scala, or of an unknown extension, is Unchecked. Golden examples per language are in `crates/vg-verify/tests/code_facts/`. Each result also keeps the commit of `HEAD` for later steps, and the line does not print it.

An import becomes arrows in `import_resolve`. Each import keeps the targets it names: Rust `use` trees are expanded into paths, and a `super::` inside an inline `mod` is counted from that module. A target resolves to project files, to the outside of the project, or to nothing, with a reason. Three forms are computed in one place: a path relative to the file, a prefix replaced by a folder, and a name turned into a path whose longest run that names a module file wins, since the rest names items in that file. Each language gives only its separator, its file forms and the prefixes read from its manifest at that moment:

| Language | Prefixes | File forms | Outside |
| --- | --- | --- | --- |
| Rust | `crate::`, `self::`, `super::`, the crate names in `Cargo.toml` (Cargo's default layout when none is listed) | `.rs`, `/mod.rs` | `std`, `core`, `alloc`, other crates |
| TypeScript, JavaScript | `./`, `../`, `paths` and `baseUrl` of `tsconfig.json` or `jsconfig.json` (comments, trailing commas and a relative `extends` are read), `name` in `package.json` | the extensions and `/index` | other bare names |
| Python | leading dots, the project root, `src`, and the folders of `pyproject.toml` and their `src` | `.py`, `/__init__.py` | names found in none of them |
| Go | `module` in `go.mod` | every non-test `.go` file of the folder | other module paths |
| Java | none; the package path is matched under any folder | `.java`, a `*` import is the folder | names found nowhere |
| Dart | `package:<name>/` is `lib/` of the `pubspec.yaml` with that name, and relative paths | the path itself | `dart:` and unknown packages |

A relative path or a project prefix that points to no file cannot be resolved, and neither can any import under a manifest that cannot be read. After the last module file of a name, one more part is an item of that file (`crate::refund::RefundRequest`, `shop.refund.RefundRequest`). More parts cannot be resolved, except in Rust, where a part that starts with a capital letter is a type and the rest are its members (`crate::refund::Status::Done`). In Java a name whose first two parts are a folder of the project and that names no file cannot be resolved. Re-exports are not followed: an arrow stops at the file that re-exports. Examples per language are in `crates/vg-verify/tests/import_resolve/`.

## Lookup

`vg_lookup` and the prompt hook find the terms a text names. Case does not count, and a hyphen, an underscore and a space count as the same letter. The longest name is matched first and its words are not matched again, so "vg rules retire" does not also name `vg`. They return the facts that have one of those terms as subject or object, then the facts one step further (those that touch a term reached in the first step), then facts without a triple whose statement names a term. They also return the rules about those terms and the Vault pages that mention or describe them, most links first, without pages whose status is retired, superseded, deprecated, archived, rejected or draft. Replaced facts are left out. Facts of a term the text named with a longer name come first. The prompt hook prints no fact and no page when the prompt names one term only, with one lowercase English word, and still prints the rules ([decision 0049](docs/decisions/0049-a-prompt-must-name-a-term-clearly.md)). Lookup reads files only and calls no model.

## Viewer

`vg view` writes `cache/graph.html`, one file with styles, scripts and data that opens without a process or a network. It shows the graph, the terms, the facts with their evidence, the held facts with their reasons, and the frame.

`vg review open` serves the same page with editing from a process on 127.0.0.1 that ends on Enter or after 30 minutes without a request. The page changes the kind of a term, proposes a new kind for it, renames, merges or rejects a term, confirms, rejects, changes or adds a fact, and marks one fact as replacing another. In the 틀 tab it renames, describes and removes a kind or a relation definition. Renaming a kind moves its terms, its relation definitions and the waiting proposals to the new name. Removing a kind leaves its terms without a kind and removes the relation definitions that use it. Renaming a relation definition renames the relation in every fact between those two kinds, held ones too. A removed kind or relation definition is not proposed again by a build.

Every correction is in the list 보정 기록, and any of them can be taken back, not only the latest. The engine restores the files to what they were before that correction and applies the later ones again. When a later one cannot be applied, nothing changes and the page names it. The list is kept in `cache/review.json`, so a correction of an earlier review can be taken back as long as no build or command changed the originals in between ([decision 0059](docs/decisions/0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)). Each request needs the random token of the address and a `Host` header for the local machine. Each correction is written to the originals at once and recorded in `judgments.jsonl` ([decision 0042](docs/decisions/0042-viewer-is-built.md)).

The viewer files are in `crates/vg-cli/viewer/` and are compiled into the binary. The text on the page is Korean.

## Verify (layer 5)

One tool call is checked in this order.

1. Find the action definitions in `actions.ttl` with the same tool name. If the text of the input field matches the regular expression, the call is that action. Every match in the text is judged as a call of its own, so a second command on the same line cannot hide behind the first, and for the `command` of `Bash` a run of blanks or a continued line counts as one blank ([decision 0063](docs/decisions/0063-every-command-of-a-line-is-judged.md)). If no action matches, the call passes. For the `command` of `Bash` the expression matches only where a command starts, unless the action says `anywhere` ([decision 0027](docs/decisions/0027-match-where-a-command-starts.md)). A match that one of the action's exceptions covers does not count: an exception is a short expression for calls the rule lets pass, it applies where the match starts, and for a command it cannot reach past `;`, `&` or `|` ([decision 0062](docs/decisions/0062-a-rule-has-exceptions.md)).
2. Build one node that stands for this call. The values of the named groups become properties of that node, without the quotes around them and the shell punctuation after them.
3. Validate the node against the SHACL shapes in `rules.ttl` that target a matched action. The validator sits behind the `RuleChecker` trait.
4. If a shape is violated the verdict is `Deny`, with the rule statement, quote, source and the alternative the rule names. Otherwise it is `Allow`.

The originals never change.

A check reads only what the call needs ([decision 0034](docs/decisions/0034-a-check-reads-only-what-the-call-needs.md)). `actions.ttl` is always read. An expression is compiled only when the input holds the plain text the expression starts with. `rules.ttl` is read only when an action matched, and only the blocks of that action are parsed. `terms.ttl`, `facts.ttl` and the reasoner output are not read at all, unless `rules.ttl` holds a shape that the engine did not write between its markers. Such a shape may refer to anything, so then the node is validated together with the terms and inferred facts against every shape, as before.

An action whose expression does not compile is skipped, and the other rules keep working. A call that could be that action is reported as a failed check instead of passing in silence.

Only tool calls that are defined as actions can be checked. An action without a rule passes.

## Configuration

`.vg/config.toml` is committed and holds what the team shares. Every key has a default, so an empty file works. The keys of `[frame]`, `[vault_pages]` and `[hooks]` are named where this document describes what they steer. The others:

| Key | Default | Steers |
| --- | --- | --- |
| `model.base_url` | `http://127.0.0.1:10240` | Address of the local model server. |
| `model.chat_model`, `model.embed_model` | Qwen2.5 14B 4-bit, bge-m3 (MLX) | The generative model and the embedding model. The user chooses them. |
| `model.timeout_secs` | 600 | How long one request to the model server may take. |
| `models.dir` | `~/llm/models` | Folder of the model files, given to the server as `HF_HUB_CACHE`. |
| `models.server_command`, `models.server_args` | `mlx-omni-server`, `--port 10240` | What `vg models start` runs. |
| `build.chunk_max_chars`, `build.chunk_min_chars` | 1500, 300 | Size of the pieces a document is cut into. |
| `build.chunk_threshold` | 0.45 | Similarity below which two neighbouring sentences start a new piece. |
| `build.merge_threshold` | 0.86 | Similarity above which two terms are merged into one. |
| `build.ask_for_missed` | false | Asks the model a second time for what it missed. |

`VG_NO_UPDATE_CHECK=1` turns off the look for a newer release in `vg doctor`, and `VG_RELEASES_URL` points that look at another address.

## Surface (layer 6)

There is one binary, `vg`. Every command takes `--project <folder>` to work on another project than the one of the current folder. The install script or `cargo xtask install` installs it ([decisions 0023](docs/decisions/0023-engine-takes-the-name-vg.md) and [0033](docs/decisions/0033-release-tags-and-install-script.md)).

| Command | Does |
| --- | --- |
| `vg setup [--absolute] [--codex] [--cursor]` | Creates `.vg/ontology`. In team mode it adds the four hooks to `.claude/settings.json` and the MCP server to `.mcp.json`. In solo mode it adds the hooks to `.claude/settings.local.json`, registers the MCP server with `claude mcp add --scope local`, and prints the commands when `claude` is missing. It leaves vg entries already in the team files as they are and warns that the hook may run twice. Settings that are already there are kept. Safe to run again. In a subfolder of a project it also writes the settings there, by the same mode. With `--codex` it also writes the same hooks to `.codex/hooks.json` and the MCP server to `.codex/config.toml` ([decision 0056](docs/decisions/0056-setup-can-also-connect-codex.md)). With `--cursor` it also writes five hooks to `.cursor/hooks.json` and the MCP server to `.cursor/mcp.json` ([decision 0057](docs/decisions/0057-setup-can-also-connect-cursor.md)). In solo mode it says that git shows those files. It writes no ignore file in `.claude/`, `.codex/` or `.cursor/` ([decision 0066](docs/decisions/0066-solo-mode-and-team-mode.md)). |
| `vg doctor` | Checks the installed binary, the ontology, leftovers of a merge, every published rule against its examples, quotes that left their document, published facts whose sentence does not name both of their terms, files still written with the names from before terms were renamed, terms without a kind, the review queue, the hooks and the MCP server where the mode puts them, a hook in both settings files, the model server and whether a newer release is out. Each problem comes with its fix. |
| `vg verify [--base <rev>] [--test-report <file>]` | The check of the verification step after implementation, which CI can also run. The ontology part of `vg doctor`, the summary of `vg diff`, and then the Intent layer section, which checks the code against the approved specs (see Spec promises in the code). Exits with 1 on a failure of either part. |
| `vg diff [--base <rev>]` | Says in Markdown sentences which rules the branch adds, changes or retires, with their examples, and which facts it adds, changes or removes, each with its sentence and document. At most 20 facts per list. The base defaults to where the branch left the main branch. |
| `vg init` | Creates `.vg/ontology` and the configuration file only, with `.vg/.gitignore` for the mode. |
| `vg intent check <file\|->`, `import <file\|->` | Reports the design relations of a bake spec JSON that do not fit the frame, and with `import` writes the spec to `ontology/intent/<spec-id>.ttl` ([decision 0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md)). |
| `vg share` | Moves a solo project to team mode: writes the team list to `.vg/.gitignore`, the hooks to `.claude/settings.json` and the MCP server to `.mcp.json`, removes the vg hooks from `.claude/settings.local.json` and the local MCP server, and names the files to commit. It does not commit, refuses outside a git repository and changes nothing when run again. |
| `vg build <paths> [--force]` | Builds terms, facts and rule proposals from documents and folders, then proposes the frame. |
| `vg review [list]`, `test`, `edit`, `approve`, `reject` | Shows and decides the review queue. `approve --all` decides the list of kinds and relation definitions. |
| `vg review open [--port] [--no-browser]` | Opens the graph in the browser to correct it. |
| `vg view [--out] [--open]` | Writes the graph as one HTML file to read. |
| `vg facts [list]`, `held`, `retire`, `replace <old> --with <new>` | Shows the published facts, the facts held back with their reasons, removes one for good, or marks one as replaced by another. |
| `vg facts conflicts`, `keep-both` | Lists the things two documents answer differently, or records that two such facts both hold. |
| `vg frame [show]`, `propose` | Shows the kinds and relation definitions, or proposes new ones. |
| `vg vault add`, `remove`, `list`, `sync` | Links a Vault folder and reads its pages. |
| `vg rules [list]`, `test`, `edit`, `retire` | Shows, tries, changes or removes published rules. |
| `vg check --tool <name> --input <JSON>` | Checks one tool call against all rules and prints the verdict. |
| `vg models start` | Starts the model server with the configured model folder as `HF_HUB_CACHE`. |
| `vg hook session-start`, `prompt`, `pre-tool`, `stop` | The Claude Code hooks. |
| `vg hook <kind> --cursor`, also with `post-tool` | The same hooks for Cursor: they read Cursor's input and always answer in its JSON. Facts go out after a tool call, because Cursor's prompt hook cannot add text for the model. |
| `vg mcp` | MCP server on standard input and output. |
| `vg install [--bin-dir]` | Hidden. Copies the running binary to `~/.local/bin/vg`, after renaming a `vg` that is not this engine to `vg-py`. |

`vg setup` writes hook commands that run `vg` from `PATH` and do nothing when it is missing, so the settings files are the same for every teammate and are committed in team mode ([decision 0028](docs/decisions/0028-shared-settings-run-vg-from-path.md)). A `vg` hook that is already there is replaced instead of being added twice. A settings file that is not valid JSON stops the setup before anything is written.

The four hooks read JSON from standard input. They print nothing unless a rule, a fact or a Vault page relates to what happens ([decision 0030](docs/decisions/0030-quiet-by-default.md)).

| Hook | Does | Emits |
| --- | --- | --- |
| session-start | Removes old prompt records, loads the ontology so that a broken file is reported, and reads the Vault pages that changed. Then it reads the new commits of the default branch into `cache/intent-links` and writes `cache/file-index` and `cache/intent-places` again when they are stale ([decision 0065](docs/decisions/0065-file-hook-reads-a-path-index.md), [decision 0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)). It calls no model. The shell line of the hook prints the install notice when `vg` is not on `PATH`. | Nothing, or the notice. |
| prompt | Records the prompt under `sessions/`. Finds terms in the prompt. | Only when the prompt names a term: the rules, the facts one or two steps from the term and the Vault pages that mention or describe it. Each fact comes with its sentence of the document, cut at 120 characters, and the name of the document. At most five of each, 1200 characters, as context for Claude. |
| pre-tool | Asks the verify layer for a verdict and logs it. A denied call that the user allowed once passes and uses the allowance up. | When a rule blocks the call: `permissionDecision: "deny"` with the rule, its source and the alternative. When the call reads or changes a file whose path names a term with a name of its own: the rules, facts and Vault pages about it as `additionalContext`, once per session for the same terms, without a permission decision ([decision 0053](docs/decisions/0053-facts-about-a-file-arrive-when-it-is-changed.md)). It finds the terms in `cache/file-index` and marks the group as told before it reads any original, so a group already told costs no parse. A missing, stale or broken index gives the same answer from the originals and is written again ([decision 0065](docs/decisions/0065-file-hook-reads-a-path-index.md)). When Intent layer items are on the file: their kind, block id, spec id and title, each item once per session, even when no fact is told. It finds them in `cache/intent-places` (see Spec items on a file). |
| stop | Reads the last prompt of the session and the call log. Looks for pending proposals. | When the last prompt looks like a correction of a known fact or a convention of the team and no vg tool recorded anything since: `decision: "block"` once per prompt, three times per session at most, telling Claude to record it with `vg_state` if it is one ([decision 0055](docs/decisions/0055-a-statement-claude-did-not-record-is-brought-up-once.md)). Otherwise, once per session, `decision: "block"` with the numbered list of kinds and relation definitions and at most five other proposals. Claude then asks the user. |

A hook never blocks Claude Code because of an internal error. When it cannot check, for example because a file it needs is not valid Turtle or has a newer format, it exits with 0, denies nothing, and tells the user once per session that the check did not run and to run `vg doctor`. A defect inside the engine is caught and reported the same way. A verdict that cannot be written to the log still stands: a blocked call stays blocked on a full or read-only disk. The session start also removes prompt records of sessions that did not write for 30 days. See [decision 0026](docs/decisions/0026-hooks-fail-open-and-say-so.md).

There are four MCP tools. The server instructions tell Claude which one belongs to which moment.

| Tool | Does |
| --- | --- |
| `vg_lookup` | Finds terms in a text and returns the terms, the rules about them, the facts one or two steps away and the Vault pages that mention or describe them. |
| `vg_state` | Publishes a fact or rule the user stated, with examples and an alternative. If the quote is not in the recorded user prompts, the item goes to the review queue. The answer tells Claude to mention that teammates get the rule through a pull request. |
| `vg_review` | Lists, tries, edits, approves or rejects pending proposals. Before the approval of a rule the server asks the user to confirm it in a dialog ([decision 0021](docs/decisions/0021-approval-in-conversation.md)). `approve_batch` decides the list of kinds and relation definitions with the user's own words. `propose_kind` puts a kind the user named into that list. |
| `vg_rule` | Lists and tries published rules, adds an exception to a rule that blocked by mistake (`fix`), or lets one blocked call pass once (`allow_once`). Before either of the two the server asks the user to confirm it in a dialog. |

The dialog is an MCP elicitation: the server sends the description of the request to Claude Code, Claude Code shows it to the user with the choices to accept or decline, and the answer comes back to the same tool call. Claude cannot answer it. The server speaks MCP protocol 2025-11-25 at most, because later versions do not let a server send a request to the client. A client that cannot show the dialog gets a refusal that names the terminal command.

## Replaceable parts

Everything that touches the outside is a trait. Tests plug in fakes.

| Trait         | Crate       | Default implementation                                           |
| ------------- | ----------- | ---------------------------------------------------------------- |
| `ChatModel`   | `vg-build`  | `HttpChatModel`: OpenAI-compatible request with a JSON schema    |
| `Embedder`    | `vg-build`  | `HttpEmbedder`: the embeddings address of the same server        |
| `TermMerger`  | `vg-build`  | `EmbeddingMerger`: merges terms whose embeddings are close, except two names written as code |
| `Reasoner`    | `vg-reason` | `OwlRlReasoner`: wraps reasonable                                |
| `RuleChecker` | `vg-verify` | `ShaclChecker`: wraps the rudof shacl crate                      |
| `RuleTester`  | `vg-build`  | `GateTester` in `vg-cli`: runs `vg_verify::is_blocking`               |

## Names

One thing has one name. Code, files, the command line, the viewer and these documents use the word in the first column.

| Word | In code | Where it is kept | What it is |
| --- | --- | --- | --- |
| term | `Term`, `TermId`, `StoredTerm` | `ontology/terms.ttl` | A named thing of the project. The viewer shows it as 용어 |
| kind | `Kind`, `KindId` | `ontology/frame.ttl` | What a term is, with a one-sentence description. 종류 |
| relation definition | `RelationDefinition` | `ontology/frame.ttl` | A relation name with the kind it starts from and the kind it points to. 관계 정의 |
| frame | `kinds` and `relation_definitions` of `Ontology` | `ontology/frame.ttl` | The kinds and relation definitions together. 틀 |
| fact | `Fact`, `Triple` | `ontology/facts.ttl` | A subject, a relation name and an object, or one sentence, with its evidence. 사실 |
| held fact | `HeldFact` | `ontology/held/` | A fact that does not fit the frame or whose sentence names only one of its terms, kept with the reason. 보관된 사실 |
| evidence | `Evidence` | inside each item | The quoted sentence and where it stands. 근거 문장 |
| rule | `Rule`, `StoredRule`, `ActionDefinition` | `ontology/rules.ttl`, `ontology/actions.ttl` | The only thing that blocks a tool call |
| proposal | `Proposal`, `ProposalItem` | `ontology/proposed/` | Something that waits for a person: a rule, a fact, a kind, a relation definition, a kind choice |
| batch | `list_batch`, `approve_batch` | `cache/batch.json` | The numbered list of proposals a person decides in one answer |
| judgment | `Judgment` | `ontology/judgments.jsonl` | One decision of a person, with who, when and what |
| correction | `Correction` | recorded as judgments | A change a person makes in the viewer |
| Vault page | `VaultPage` | `cache/vault.json` | One page read from a linked Vault |

Rules for every name in `crates/`, `xtask/` and the viewer:

- A name does the work a comment would do. When a name cannot say it, split the function or rename it.
- No suffix that says nothing (`Manager`, `Helper`, `Util`, `Data`, `Info`) and no abbreviation (`cfg`, `ctx`, `Def`). `cargo xtask ci` runs `cargo xtask names` and fails on the banned suffixes and on `cfg` and `ctx`.
- A function is named with a verb for what it does: `read_config`, `list_proposals`, `find_term`, `write_fact`. A function that answers yes or no starts with `is_` or `has_`.
- This holds for constructors, conversions and value getters too: `Store::make`, `TermId::parse_iri`, `Published::wrap_original`, `Store::locate_root`. The only names without a verb are trait methods that Rust or a library fixes (`default`, `fmt`, `from`, `json_schema`), `main`, and tests, which are named with the sentence they prove. The MCP tools keep their published names `vg_lookup`, `vg_review`, `vg_rule` and `vg_state`.
- A function does one thing. A state that must not exist is left out of the type instead of being checked later. Code nobody calls is removed.

The Turtle files use the same words: a term is `vg:Term` under `urn:vg:term:`, and a relation definition is `vg:RelationDefinition`. A file that still says `vg:Concept` is not read, and `vg doctor` and `vg verify` name it and say to build again.

## Code rules

- Library crates define error types with `thiserror`. `anyhow` is used only in `vg-cli` and `xtask`.
- Library crates contain no `unwrap`, `expect` or `panic!`. Clippy enforces this. Test code is exempt.
- `unsafe` is forbidden.
- Code carries no comments: no line or block comments, no doc comments (`///`, `//!`), none in tests. A name says what a thing is, and this file or a decision record says why. Sentences a program reads, such as help texts and JSON schema descriptions, are attributes (`#[arg(help = "...")]`, `#[schemars(description = "...")]`). `cargo xtask ci` fails when a Rust file under `crates/` or `xtask/`, or a script, style sheet or page of the viewer, has a comment. `vendor/` holds another project's code and is not checked. See decision 0035.
- Lint configuration lives in one place, the workspace `Cargo.toml`. Every crate inherits it.
- `cargo deny check` checks licenses. A crate that allows only LGPL, GPL or AGPL fails the check.
- Repeated tasks live in `cargo xtask`. `cargo xtask ci` runs the comment check, the name check, fmt, clippy, test and deny, and checks that the generated schema files are current. `cargo xtask measure` times a check, and a file opened with 10,000 memories in three cases: nothing named, first told and already told. It fails when a run takes 300 ms or a file median is over 10 ms. `cargo xtask schema` rewrites the two JSON schemas the model gets, `graph.schema.json` and `rules.schema.json`, in `docs/schema/`. `cargo xtask install` builds the release binary and installs it as `vg`. `cargo xtask dist` packs the release asset and its checksum into `target/dist`.
- Two workflows in `.github/workflows` cover the engine. `ci.yml` runs `cargo xtask ci` on every pull request and on pushes to `main` when engine code changed, and passes without it otherwise. `release.yml` is run by a person: it checks that CI on `main` checked the engine code it releases, builds the asset, tries the install script, and then creates the tag `engine-vX.Y.Z` and the release. See decision 0064. The steps are in [../docs/PUBLISH.md](../docs/PUBLISH.md).

## Measurements and verification

Measured times and what was verified in a real Claude Code session are in [docs/verification.md](docs/verification.md). The guide for teammates is [docs/team.md](docs/team.md), the guide for the person who adds vg to a repository is [docs/adopting.md](docs/adopting.md), and the list of things to check by hand in the interactive screen is [docs/checklist.md](docs/checklist.md).

## Not built yet

These are decided but not built.

- The separate process that merges terms with GLiNER-Relex. The `TermMerger` slot holds an embedding-based implementation today ([decision 0014](docs/decisions/0014-decision-model-process.md)).
- Parent term judgment ([decision 0013](docs/decisions/0013-parent-concept-staged.md)).
- Answer checking in the Stop hook: finding undefined terms or out-of-range values in Claude's answer.
- Checking with the remaining rules when `actions.ttl` or `rules.ttl` is broken. A broken `terms.ttl` or `facts.ttl` no longer turns the checks of tool calls off, because a check does not read them. The session start still reports them.
- The disk cache of the query copy ([decision 0019](docs/decisions/0019-query-copy-in-memory.md)). A check no longer builds the whole query copy, so the cache would only speed up the prompt hook and the MCP tools.
- Builds for Linux, Windows and Intel Macs, and a Homebrew package. The release holds one asset for Apple Silicon Macs.
- A published release. The workflow and the install script exist, and the version in `engine/Cargo.toml` is `0.1.0`, and no `engine-v` tag has been pushed yet, so the install line works only after the first release.
- Understanding the shell. Rules match text with regular expressions ([decision 0027](docs/decisions/0027-match-where-a-command-starts.md)).
- Repairing a rule block that a merge mixed from two versions. `vg doctor` names it and a person repairs it.
- A shared record of "allow once". The change log is a personal file.
- A run with Codex CLI or with Cursor. `vg setup --codex` and `vg setup --cursor` write their files from the documentation, and no session of either was run. `vg doctor` checks neither.
- Loading the hooks in a session that starts in a subfolder without its own settings. Claude Code decides that, and `vg setup` in the subfolder is the way around it.
- Tuned thresholds for grouping terms into kinds, for judging the kind of a term and for linking a Vault page to a term it describes. The defaults come from one project and one model, and nothing measured them.
- Matching a design relation to a term whose name is only similar, such as an alias in another language. The Intent layer report says `unchecked` for it.
- Telling apart two symbols with the same name, and following re-exports and dynamic calls, in `vg verify`. The concept map is written by hand and never made by the engine.
- Extracting facts from Vault pages. This is decided against, not postponed ([decision 0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).
