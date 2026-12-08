# The viewer is built: one file to read, a short-lived process to correct

Status: Confirmed by the user. Built. Taking back and editing the frame were changed by [decision 0059](0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)

## Decision

[Decision 0010](0010-viewer.md) is built. The viewer of the Python package was brought into `crates/vg-cli/viewer/` and is compiled into the binary.

- `vg view` writes `.vg/cache/graph.html`: one file with styles, scripts and data. It needs no process and no network. It shows the graph, the terms, the facts with their evidence, the facts held back with the reason, and the frame.
- `vg review open` starts a process that serves the same page with editing. It listens on 127.0.0.1 on a free port, opens the browser, and ends when the user presses Enter or after 30 minutes without a request.

The page can change the kind of a term, propose a new kind for it ([decision 0046](0046-a-person-can-name-a-kind-as-a-proposal.md)), rename a term, merge two terms, reject a term, confirm a fact, reject a fact, change a fact (subject, relation, object, so also its direction), add a fact, and take a correction back.

Every correction is written to the original files at once, followed by the same pass over all facts as after a build. Each one appends a line to the judgments log ([decision 0045](0045-judgments-are-recorded.md)).

Three things protect the process. It answers only on the loopback address. Every request must carry a random token that is part of the address the engine opened. The `Host` header must name 127.0.0.1 or localhost with the right port, so a page of another site cannot reach it through a name that points to the local machine.

Taking back restores the files as they were before the correction. At first only the latest correction could be taken back. Since [decision 0059](0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md) any correction can, and it is refused with a reason when a later correction builds on it.

A fact a person adds needs a quote and the document it is from.

The text on the page is Korean, as in the Python viewer.

## Why

Reading is the common case and must work from a file a person can open or send. Writing needs a process, since a page opened from a file cannot write into the project.

The server is written with the standard library. It serves one user for a few minutes, and a web framework would add dependencies for that.

## Rejected alternatives and open points

- A server that keeps running: rejected in decision 0010.
- Taking back any earlier correction: built later ([decision 0059](0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)).
- Editing kinds and relation definitions in the page: built later ([decision 0059](0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)).
- The page was checked in a real browser once. No test drives a browser; the tests call the same routes the page calls.
