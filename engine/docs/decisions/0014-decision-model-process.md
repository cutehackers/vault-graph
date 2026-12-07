# GLiNER-Relex runs as a separate process at build time only

Status: Assumption. The user has not answered. Not built yet

## Decision

GLiNER-Relex runs as a separate process at build time and the engine calls it by address. The engine does not include this process today. The `TermMerger` slot holds an implementation that merges terms whose embeddings are close.

## Why

GLiNER-Relex has no MLX build and no ONNX file, so it cannot be compiled into the Rust binary. The Python package `gliner` is not installed on this Mac.

## Rejected alternatives and open points

- Compile it into the binary: not possible.

Whether GLiNER-Relex works on mixed Korean and English documents is not verified. The user evaluates models.
