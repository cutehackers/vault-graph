# The file hook reads a path index

Status: Asked for by the user on 2026-12-09 (step 1 of the plan "vg 스펙 연결 구현 계획"). The median was approved as the limit. Built. It extends [decision 0034](0034-a-check-reads-only-what-the-call-needs.md) to the file part of [decision 0053](0053-facts-about-a-file-arrive-when-it-is-changed.md).

## Decision

- `.vg/cache/file-index` holds the names of every term in lookup order, and for each term what it brings: its rules, its current facts, its neighbour terms, its Vault pages and the two answers its facts are part of. Each part is one JSON line, and a table gives its byte offset, so a reader parses only the parts it needs.
- The index starts with the size and modification time of each file it was built from: the five originals of the project and of the personal ontology, `judgments.jsonl`, `cache/inferred.ttl` and `cache/vault.json`. When one of them differs, the index is stale.
- The pre-tool hook finds the terms of the path in the index, stops when none has anything to show, marks the group as told for the session, and stops when it was told before. Only then does it read the parts and answer.
- A missing, stale, broken or unreadable index gives the same answer from the originals, and the hook writes the index again. When the lock is busy the write is skipped. The session-start hook also writes a stale index. Commands that change the ontology do not touch it.
- The answer is built by the same lookup code on the parts the index holds, so the index changes no answer. The verify layer builds the index, and the caller passes in the two answers, because `vg-verify` does not depend on `vg-build`.
- `cargo xtask measure` times a `Read` with 10,000 memories in three cases and fails when a median is over 10 ms or a run takes 300 ms.

## Why

The file hook parsed the whole ontology on every `Read` and `Edit`, and checked "already told" only after that, so a session that opens hundreds of files paid the parse every time. Parsing 10,000 terms and facts took 82 ms in the review of decision 0034.

Measured on 2026-12-09 with 5,000 terms and 5,000 facts, process start included: nothing named 4.2 ms median and 4.4 ms worst, first told 4.3 ms and 4.6 ms, already told 4.2 ms and 4.6 ms.

## Limits

- A file system whose modification times are coarse can miss a change that keeps the size of a file. The index is then stale until the next change.
- Building the index compares every fact without a triple and every rule with every term name.
- The prompt hook still reads everything.
