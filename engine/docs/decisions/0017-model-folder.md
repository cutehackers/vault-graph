# Models live in one folder and the engine configuration points to it

Status: Confirmed by the user

## Decision

Models live in `$HOME/llm/models`. The configuration value `models.dir` points to that folder. `vg models start` passes it as `HF_HUB_CACHE` when it starts the model server.

## Why

The model server looks for models in a folder with the Hugging Face cache layout. Passing an environment variable needs no change in the server.

## Rejected alternatives and open points

- Use the default cache folder: rejected. The user manages models in one place.
