# Setup in a project

Build the binary once.

```sh
cd engine
cargo build --release
```

The binary is `engine/target/release/vg`. The examples below call it `vg`.

## Create the ontology folder

```sh
vg init
```

## Build from a document

Start the model server in one terminal and build in another.

```sh
vg models start
vg build docs/rules.md
vg review
vg review approve <id>
```

## Claude Code hooks

Add to `.claude/settings.json` of the project. Use the full path of the binary.

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "vg hook prompt" }] }],
    "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": "vg hook pre-tool" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "vg hook stop" }] }]
  }
}
```

## MCP server

Add to `.mcp.json` of the project.

```json
{ "mcpServers": { "vg": { "command": "vg", "args": ["mcp"] } } }
```
