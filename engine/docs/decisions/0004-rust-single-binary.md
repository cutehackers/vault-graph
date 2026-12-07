# The engine is written from scratch in Rust as one binary

Status: Confirmed by the user

## Decision

The engine is redesigned in Rust. One binary, `vg`, serves the terminal commands, the hooks and the MCP server.

## Why

A hook starts a new process for every tool call. Python start-up time alone uses a large part of the 0.3 second target. One binary keeps installation and hook configuration simple.

## Rejected alternatives and open points

- Keep improving the Python code: rejected. Start-up time and dependency installation are a burden.
