# Spec items reach the file that implements them, through code locations and links seen on the default branch

Status: Asked for by the user on 2026-12-10 (step 4 of the plan "vg 스펙 연결 구현 계획"). The spec is `docs/specs/2026-12-10-file-open-intent/spec.html`. At the spec gate the user set the intent of step 4: before Claude changes code, it should know the promises that code must keep, invariants first. The user did not want spec authors to keep code locations by hand. Line numbers in particular would make every code change a spec change. The user did not want the engine tied to bake. The user chose links seen when work reaches the default branch, from both JSON work records and commit lines, and kept only in the cache. Built.

## Decision

- The file hook tells Claude the Intent layer items on the file it opens, each item once per session, and blocks nothing.
- An item is on a file when its `at` names the file, for any kind, or when the engine saw it implemented in the file on the default branch. The second way gives invariants and decisions only.
- Two sources give the second way. One is the optional `work` field of the spec JSON: block ids and files, which bake fills from its tasks. The other is a commit message line `Implements: <spec-id>:<block id>`, which needs no tool. A work record links to the files that the first-parent commit that brought it in also changed. A commit line links to the files of its own commit.
- Renames on the default branch move a link, and a deletion drops it. A person never edits a link.
- The links are rebuilt from git history and the committed intent files and kept in `cache/intent-links`, never committed. Only new commits are read each time.
- A table from a path to its items lives in `cache/intent-places`, apart from the memory index. Its fingerprint covers the intent files, the links cache and the default branch refs. A new commit or import rebuilds only this table, and a memory change rebuilds only the memory index. A fresh file open stays under 10 ms.

## Why

A spec is written before its code, so a code location in a spec is a guess that someone must correct whenever code moves. The work that implements a spec knows which files it changed. bake's tasks already list the blocks and files of each piece of work, and bake checks that the changes stay inside them. Reading that from a JSON field, and the same thing from a commit line, keeps the engine free of any one tool. A link file in the repository would change in every session and conflict between branches, while history already holds everything needed to rebuild it.

## Limits

- Links are as coarse as a commit or a task. An invariant can show up on a file that is only loosely related to it.
- A commit without an `Implements:` line and a spec without work records add no link.
- In solo mode `.vg/` is not committed, so work records never reach history and only commit lines give links.
- When intent files reach the default branch in a commit of their own, before the code, their work records link to nothing.
- The first session in a repository with a long history reads it once, from the first commit that added an intent file.
- bake does not fill `work` yet. That change is in bake's repository.
- These links carry no evidence line. Step 7 records links with an evidence line and a commit in a trace of its own ([0071](0071-trace-layer-on-the-configured-branch.md)), and step 8 warns when a link loses its line and adds the files of those links to the path table, with the recorded line ([0074](0074-trace-drift-and-long-memory.md)).
- Since [0071](0071-trace-layer-on-the-configured-branch.md) the default branch is the record branch `[trace] branch` of `.vg/config.toml` when it is set, and the order above only when it is not.
