# The generative model and embeddings run on one MLX server

Status: Confirmed by the user

## Decision

The generative model and bge-m3 embeddings run on one MLX server. GLiNER-Relex is an exception because it has no MLX build.

## Why

One server keeps configuration and operation simple.

## Rejected alternatives and open points

- Run embeddings with the Rust library fastembed: kept as the fallback if bge-m3 does not run on the MLX server.
