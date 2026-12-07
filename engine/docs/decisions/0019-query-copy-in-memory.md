# The query copy is built in memory on every run

Status: In use today. The user decided on 2026-12-07 to add a disk cache of the query copy. Not built yet

## Decision

The query copy is not stored on disk. Every run parses the original Turtle text into an in-memory graph. The store layer parses with `oxttl` into the `oxrdf` data model. The verify layer uses the in-memory graph of rudof, which wraps the `oxigraph` crate without RocksDB. The engine does not depend on `oxigraph` directly and the SPARQL feature of the shacl crate is off.

## Why

The tech stack said Oxigraph without default features. Without them RocksDB is gone and Oxigraph runs in memory anyway. A measurement showed that one hook run with 200 rules takes 0.03 seconds including process start, so a disk copy is not needed. Lookups today only match subject and predicate, so SPARQL is not needed either. The dependency tree has 365 crates.

## Rejected alternatives and open points

- Use the store of the `oxigraph` crate directly with SPARQL: not needed today. Add it when SPARQL queries are needed.

## Update of 2026-12-07

Asked whether to keep building the query copy in memory on every run, the user chose to add a disk cache. It is not built yet and is listed under "Not built yet" in ARCHITECTURE.md. Until then every run parses the originals, which takes about 0.04 seconds for 200 rules. The cache must never be trusted over the originals: it has to be rebuilt whenever an original file changed.

## Update after the performance review of 2026-12-07

A check of a tool call no longer builds the whole query copy ([decision 0034](0034-a-check-reads-only-what-the-call-needs.md)). It takes 5 ms with 200 rules and 22 ms with 5,000. The disk cache the user chose is still not built. What it would speed up now is the prompt hook and the MCP tools, which read everything: 6 ms with 200 rules and 73 ms with 5,000.
