# The extraction model is Qwen 2.5 on MLX

Status: Confirmed by the user

## Decision

The generative model is Qwen 2.5 running on MLX. The user selects and evaluates models. The engine calls an OpenAI-compatible endpoint with `response_format: json_schema`. The server is `mlx-omni-server`. The engine validates every response against the same schema again.

## Why

Calling a small model many times took more than 20 minutes per document. Calling a large model once per chunk and post-processing the result is faster. Forcing a schema removes retries caused by malformed output.

## Rejected alternatives and open points

- `mlx_lm.server`: rejected. It silently ignores `response_format` (mlx-lm issue 1007).
- llama-server with GGUF files: rejected. The user chose MLX.
