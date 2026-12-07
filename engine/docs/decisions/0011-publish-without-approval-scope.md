# What the user stated and what passes code checks is published without approval

Status: Confirmed by the user

## Decision

Facts and rules the user states in the conversation are published immediately. The engine verifies that the sentence is present in what the user wrote. Concepts and relations that pass the code checks are also published immediately. Only rules extracted by the model and facts inferred by the model wait for approval. Approval takes one answer in the conversation.

## Why

Requiring approval for everything is inconvenient. A person only needs to see what can block work.

## Rejected alternatives and open points

- Everything goes through approval: rejected. The user said it is inconvenient.
