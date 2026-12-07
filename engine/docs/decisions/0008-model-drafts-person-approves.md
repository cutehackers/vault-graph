# The model drafts rules and a person approves them

Status: Confirmed by the user

## Decision

The model drafts blocking rules from documents and a person approves them. A rule that is not approved is never used for blocking.

## Why

Writing every rule by hand is slow. Using model output directly would let a wrongly extracted rule block real work.

## Rejected alternatives and open points

- A person writes all rules: rejected.
- Use extracted rules immediately: rejected.
