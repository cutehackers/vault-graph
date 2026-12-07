# Writes take a lock, replace files whole, and mark each item

Status: Decided while building the engine

## Decision

Every write of the store takes an exclusive lock on `.vg/.lock` first. The lock is an operating system file lock, so it is released when the process ends for any reason.

An original file is never changed in place. The store writes the whole new text to a temporary file in the same folder and renames it over the original. A reader therefore sees the old file or the new file, never half of one.

Each item the engine writes sits between two comment lines, `# vg:begin <iri>` and `# vg:end <iri>`. The engine edits or retires a rule by replacing or removing that block. A rule also carries `vg:definition`, the rule as JSON, so the engine can read back exactly what it wrote. Text outside the markers belongs to people and is never touched.

Log files are appended under the same lock, one line per record.

## Why

Several Claude Code sessions run hooks in the same project at the same time. Without a lock two approvals could each read the file, add their rule and write, and one rule would be lost. Editing needs a way to find one item in a text file without parsing and rewriting everything people wrote by hand.

## Rejected alternatives and open points

- A lock file that is created and deleted: rejected. A crashed process would leave it behind and block everyone.
- Rewrite the whole file from parsed triples on every edit: rejected. It would destroy comments and hand-written shapes.
- Open point: an editor that saves an original file while the engine writes can still lose one of the two versions. The files are in git, so the loss is visible.

## Update after the safety review of 2026-12-07

- Waiting for the lock ends after two seconds with an error that names the lock file. Before, a stopped process that held the lock made every hook hang.
- Log lines are appended in one write without the lock. A hook does not wait for another process to log.
- The temporary file gets a name of its own on every write and must not exist yet, and it is flushed to disk before the rename.
- A log file that is a symbolic link is refused.
