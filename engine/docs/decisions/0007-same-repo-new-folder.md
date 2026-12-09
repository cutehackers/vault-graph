# Build in a new folder of the same repository and delete Python as it is replaced

Status: Confirmed by the user

## Decision

The Rust engine lives in the `engine/` folder of this repository. Python code is deleted as the engine replaces it. After the first engine release (`engine-v0.1.0`) the user had all of it removed in one change: the code, its tests, its settings and its documents. The six packages in `packages/` stay, because they are useful on their own. The last commit that holds them is the tag `v0.8.2`.

## Why

One repository keeps history and documents together. Deleting everything at once would leave no usable tool in the meantime.

## Rejected alternatives and open points

- Create a new repository: rejected.
- Put the workspace at the repository root: rejected. File names would collide with the Python documents such as `docs/ARCHITECTURE.md`.
