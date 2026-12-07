# Build in a new folder of the same repository and delete Python as it is replaced

Status: Confirmed by the user

## Decision

The Rust engine lives in the `engine/` folder of this repository. Python code is deleted part by part as the engine replaces it. Nothing has been deleted yet.

## Why

One repository keeps history and documents together. Deleting everything at once would leave no usable tool in the meantime.

## Rejected alternatives and open points

- Create a new repository: rejected.
- Put the workspace at the repository root: rejected. File names would collide with the Python documents such as `docs/ARCHITECTURE.md`.
