# 0018. Connecting Cursor

- Status: Open
- Area: Tools
- Added: 2026-12-08
- Closed by:

## What is missing

`vg setup --cursor` writes the hook and MCP files of Cursor from its documentation. No session of Cursor was run with them.

## Why it matters

A teammate who works in Cursor depends on files nobody has seen work.

## Done when

One real Cursor session is recorded: a rule blocks a call and a fact reaches the context.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [verification, Cursor](../verification.md)

## Notes

- 2026-12-08: the user asked for Cursor. `vg setup --cursor` is built in `931916f` ([decision 0057](../decisions/0057-setup-can-also-connect-cursor.md)). The item stays open until one real Cursor session is recorded: Cursor is not installed on the development machine.
