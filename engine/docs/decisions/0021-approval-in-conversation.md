# Approval in the conversation needs an approval word in the user's latest prompt

Status: Decided while building the engine. Needs the user's confirmation

## Decision

The MCP tool `vg_review` accepts an approval only when the latest user prompt recorded by the engine contains `승인` or `approve`. Otherwise it refuses and points to `vg review approve <id>` in the terminal. The Stop hook sends Claude back once when there are pending proposals the user has not been told about, so that Claude asks the user.

## Why

A person must approve. Claude calls MCP tools, so without a check Claude could approve the rules it extracted itself. The user wants approval to take one answer in the conversation.

## Rejected alternatives and open points

- No approval through MCP: rejected. Every approval would need the terminal.
- Accept without a check: rejected.

Limit: right after the user writes the approval word with another meaning, Claude could call approve.
