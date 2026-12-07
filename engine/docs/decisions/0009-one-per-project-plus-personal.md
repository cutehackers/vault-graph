# One ontology per project plus one personal ontology

Status: Confirmed by the user

## Decision

Each project has one `.vg/ontology`. Personal rules shared by all projects live in `$VG_PERSONAL_DIR`, or `$HOME/.vg/ontology` when the variable is not set. A check reads both together.

## Why

Project rules are versioned with the project. Personal rules are written once.

## Rejected alternatives and open points

- One global ontology: rejected. Terms of different projects would mix.
