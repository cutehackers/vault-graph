# The query copy is built in memory on every run

Status: Decided while building the engine. Needs the user's confirmation

## Decision

The query copy is not stored on disk. Every run parses the original Turtle text into an in-memory graph. The store layer parses with `oxttl` into the `oxrdf` data model. The verify layer uses the in-memory graph of rudof, which wraps the `oxigraph` crate without RocksDB. The engine does not depend on `oxigraph` directly and the SPARQL feature of the shacl crate is off.

## Why

The tech stack said Oxigraph without default features. Without them RocksDB is gone and Oxigraph runs in memory anyway. A measurement showed that one hook run with 200 rules takes 0.03 seconds including process start, so a disk copy is not needed. Lookups today only match subject and predicate, so SPARQL is not needed either. The dependency tree has 365 crates.

## Rejected alternatives and open points

- Use the store of the `oxigraph` crate directly with SPARQL: not needed today. Add it when SPARQL queries are needed.
