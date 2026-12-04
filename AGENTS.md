# AGENTS.md

## Project Boundary

Vault Graph is a local long-term memory layer over Vault. It has one goal:
Claude does not miss a decision, rule, or correction that was already made, so
the user does not make the same correction twice. It delivers what is
valid now, distilled from captured work, with its state, date and source, and
calls no LLM at query time. Its indexes are
rebuildable derived data, not a durable knowledge source. Vault Graph never
creates, edits, renames, rewrites, or deletes Vault files directly. It changes
Vault only by running the Vault's own tools, so every change passes Vault's
validation. There are six such paths:

1. `publish-draft`: `remember`, `update_memory`, and `retire_memory` with
   `basis` `stated` (code in `src/vault_graph/operation/memory/`).
2. `review propose`: the same three tools with `basis` `inferred`. The fact
   waits in the Vault review queue until a person accepts or rejects it
   (path 6).
3. The capture launcher: `vg hook capture` runs the Vault hook launcher
   `vault_hooks.py capture --direct`, which runs the Vault's `sessions capture`.
   Vault Graph decides when it runs and which normalized file it passes. The
   Vault tool renders and writes; Vault Graph does not choose the Vault.
4. `import-source`: to keep a Claude Code auto-memory note as evidence, Vault
   Graph runs the Vault's `import-source`. The Vault command copies the file.
   Vault Graph never edits, moves, or deletes auto-memory files.
5. Fact attachment (the Vault command writes it next to the session): after a
   session is captured, Vault Graph extracts dated facts from it and runs the
   Vault's `sessions attach-facts`, which writes them as an attachment file
   next to the session part file (contracts
   `docs/contracts/vault-session-facts-v2.md` and
   `docs/contracts/vault-session-facts-v1.md`). Vault Graph sends input `/2`
   first and resends the same facts as `/1` when the Vault rejects `/2`.
6. `review resolve`: `vg review` runs the Vault's `review resolve` to accept
   or reject a waiting memory proposal. An accept makes the Vault publish it.
   It runs only from a `vg review` command a person typed. MCP tools, hooks,
   the dream worker, the fact worker, indexing, and recall never run it, and
   there is no MCP tool that accepts or rejects. Vault Graph cannot stop an
   agent that types `vg review accept` in a shell. The Vault command has the
   same limit.

Search, indexing, and recall never run write paths. Indexing may run
read-only Vault commands such as `memory-scan --json` and `review list --json`
and keep their results in Graph Home. Vault Graph never writes to `raw/` itself.

Vault Graph never writes machine-made content (summaries, lists, scores) to a
Vault. Only content an agent or a person decided goes in, through paths 1, 2,
and 4. Path 6 only accepts or rejects what path 2 proposed. The session fact
attachment is the only exception, and it is indexed only as a key to find the
original session. In memory management Vault Graph
builds the decision material deterministically; the calling agent decides what
to remember, update, or retire.

Dreaming (`vg dream`, off by default) is the one unattended judge. After a
captured session, and on macOS once a day at `run_at` local time (default
01:00, one launchd job that `vg dream on` installs and that runs every
registered project in turn), it runs a judge model, checks every
quote against the cited exchange in code, and sends only `basis` `inferred`
proposals through path 2. It never publishes, never changes `pin`, and never
targets a pinned page or the project brief.

Models: the dream judge and the session fact extractor use a local
`llama-server` with Gemma 4 by default. Claude (the logged-in `claude -p`,
without tools) runs only when the user chose it with
`vg dream on --judge claude` or `vg facts on --extractor claude`. Nothing
switches to Claude on its own, and no path sends a document to the Claude API.

## Product Scope

Every feature belongs to one of three loops. Do not add a command, MCP tool,
or adapter outside them without a decision in `docs/DECISIONS.md`.

1. Capture: `vg hook capture`, `vg session export`, and the MCP write tools
   `remember`, `update_memory`, `retire_memory`, `supersede_claim`,
   `restore_memory`, and `import_auto_memory`.
2. Refine: `vg review` (the only approval path), the MCP tools
   `list_memory_candidates` and `mark_candidates_reviewed`, the prompt
   `curate_memory`, `vg dream`, and `vg facts`.
3. Recall: `vg hook session-start`, `vg hook prompt`, the MCP tools `recall`,
   `search`, `explore_project`, and `trace`, and the CLI `vg search` and
   `vg trace`.

The concept dictionary (`vg concepts`) and the operating commands (`doctor`,
`init`, `setup`, `index`, `status`, `serve --mcp`, `vault`, `mcp`, `embedding`,
`reranker`) support the loops. `docs/FEATURES.md` lists the full surface and
what was removed on 2026-12-04.

## Source Documents

- Read `docs/SPEC.md` before changing architecture, indexing, retrieval, graph,
  or recall behavior.
- Read `docs/FEATURES.md` for the current commands, MCP tools, and what each
  one reads and writes.
- Read `docs/ARCHITECTURE.md` for current source ownership, grouped paths,
  composition, and import compatibility before moving or adding modules.
- Follow `docs/CONVENTIONS.md` for Python style and naming.

## Documentation Operation Rules

Use these rules when writing specs, implementation plans, or prompt templates.

- Keep prompt templates compact. Move repeatable repository policy here instead
  of duplicating it inside every goal prompt.
- `docs/PATCH_LOG.md` records corrections made after review or verification.
  Use it only when a plan, spec, or implementation is changed because a mismatch,
  defect, or risk was found.
- New patch entries must match the existing project style:
  `## YYYY-MM-DD - <Short Title>`, then `**Trigger:**`, `**Scope:**`,
  `**Core Values Protected:**`, `**Changes Applied:**`, and
  `**Verification:**`.
- `docs/DECISIONS.md` records accepted product, architecture, and policy
  decisions only. Do not add pending decisions there.
- If a decision needs user judgment, keep it in the active plan under
  `Open Decisions` with context, options, trade-offs, and a recommendation.
  Move it to `docs/DECISIONS.md` only after approval, using the existing
  `Question`, `Decision`, `Reason`, and `Implications` style.
- For both logs, be short, specific, and evidence-linked. Do not copy long
  implementation-plan content into them.

## Output Style & Language Rules

### 1. Tone & Conciseness

- Be clear, concise, and direct. Avoid unnecessary fluff, fillers, or overly polite intros/outros.
- Focus strictly on answering the query or solving the problem.

### 2. Language Switching

- Match the user's input language (Respond in Korean if prompted in Korean, in English if prompted in English).

### 3. Korean Natural Prose (Crucial)

When responding in Korean:

- **No Hybrid English-Korean Verbs/Nouns with Suffixes:** NEVER combine English terms directly with Korean particle/verb suffixes.
  - ❌ **BAD:** "Execute합니다", "Deprecated되었습니다", "Passing하여", "Refactoring을 진행"
  - ✅ **GOOD:** "실행합니다", "더 이상 사용되지 않습니다(Deprecated)", "전달하여", "리팩토링을 진행"
- **Natural Grammar Structure:** Do not translate word-for-word from English thought chains. Rewrite sentences using native Korean word order (SOV) and idioms.
- **Technical Terms:** Keep code identifiers, API/Package names, and official technical keywords in their original English form, but wrap them in proper Korean syntax.

## 🤖 Software Engineering Philosophy

> **Core Principle:**
> "Always prioritize **'Deep Modules'**, **'Less Complexity'**, and **'Changeability'** over quick implementations."

### 1. Complexity & Changeability

- **Definition of Complexity:** Anything in the software structure that makes it hard to understand or modify.
- **The Goal:** Maintain a codebase where changes are easy and predictable. A good codebase is one that rewards future development rather than punishing it.
- **Anti-Entropy:** Actively resist "Software Entropy." Do not just add code; improve the design with every change. If a task increases entropy, **refactor first**, then implement.

### 2. Deep Modules vs. Shallow Modules

- **Deep Modules (Preferred):** High functionality hidden behind a simple, stable interface. These modules encapsulate complexity and reduce the cognitive load for both humans and AI.
- **Shallow Modules (Avoid):** Small pieces of code with complex interfaces that expose internal logic. These lead to fragmented, fragile systems.
- **Information Hiding:** Hide implementation details. The consumer of a module should never need to know _how_ it works, only _what_ it does.

### 3. Strategic Programming

- **Think Strategically:** Don't just solve the immediate problem (Tactical Programming). Design for the long-term health of the system.
- **Shared Design Concept:** Before coding, ensure a shared understanding of the architecture. Reach a "shared mental model" through rigorous planning and questioning (e.g., "Grilling" process).
- **Ubiquitous Language:** Use consistent terminology across documentation, design, and code to minimize communication gaps.

### 4. Development Workflow & Safety

- **Test-Driven Safety:** Use **TDD** and **Static Typing** (like Dart/Flutter) as a "speed limit." Never outrun your headlights; take small, verifiable steps.
- **Interface-First:** Focus on designing robust interfaces. Delegate the tactical implementation to the AI while keeping it strictly within the defined boundaries.
- **Modern Standards:** Always prioritize improved versions of methods and current industry standards over legacy or deprecated patterns.

### 5. Human-AI Collaboration Role

- **Human:** **Strategic Leader & Architect.** Focus on high-level design, module boundaries, and complexity management.
- **AI:** **Tactical Programmer.** Execute implementation details, refactor according to the philosophy, and ensure code adheres to the strategic boundaries.

## Coding Guidelines

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

### 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:

- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

### 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

### 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:

- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:

- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

### 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:

- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:

```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

---

**These guidelines are working if:** fewer unnecessary changes in diffs, fewer rewrites due to overcomplication, and clarifying questions come before implementation rather than after mistakes.
