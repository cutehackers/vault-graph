# Solo mode and team mode

Status: Asked for by the user on 2026-12-09 (step 2 of the plan "vg 스펙 연결 구현 계획"). At the spec gate the user decided that vg never writes an ignore file into another agent's folder or removes entries from it, that `vg doctor` checks by mode, and that the project memory of one person (`.vg/mine/`) is not built now. Built.

## Decision

- A project is in solo mode when `git ls-files .vg/ontology` prints nothing, also when the folder is not a git repository or git is missing. Otherwise it is in team mode. There is no option for it.
- Solo mode: `.vg/.gitignore` starts with `*`, so git ignores all of `.vg/`. `vg setup` writes the hooks to `.claude/settings.local.json` and registers the MCP server with `claude mcp add --scope local`. When `claude` is missing or fails, it prints the commands and goes on. When git does not ignore `.claude/settings.local.json`, it prints how to ignore it and writes no file.
- Team mode: `.vg/.gitignore` lists the personal files only, and `vg setup` writes `.claude/settings.json` and `.mcp.json` as before.
- vg writes no ignore file into `.claude/`, `.codex/` or `.cursor/`, and the project's `.gitignore` and `.git/info/exclude` stay as they are. In solo mode `vg setup` leaves vg entries already in the team files and warns that the hook may run twice. `--codex` and `--cursor` write their files as before, and in solo mode setup says that git shows them.
- `vg share` moves a project to team mode: the team list in `.vg/.gitignore`, the hooks in `.claude/settings.json`, the MCP server in `.mcp.json`, the vg hooks out of `.claude/settings.local.json` and the local MCP server removed. It names the files to commit and commits nothing. Outside a git repository it fails and changes nothing.
- `vg doctor` checks the hooks and the MCP server where the mode puts them, the local MCP server in `~/.claude.json`, and warns when a vg hook is in both settings files.

## Why

A person who tries vg alone should not change files the team commits. Until now `vg setup` always wrote `.claude/settings.json` and `.mcp.json`, and `git status` showed them. A teammate who clones a project whose `.vg/ontology` is committed is in team mode from the start.

## Limits

- Between `vg share` and `git add` the project is still in solo mode. A `vg setup` in that time puts the settings back into the personal files. `vg share` says to commit first.
- `vg share` cleans only the project folder. A subfolder set up in solo mode keeps its `settings.local.json` and its local MCP server.
- Whether Claude Code runs a hook twice when both settings files hold it, and which MCP server it uses when both the local scope and `.mcp.json` name `vg`, was not tried in a session.
