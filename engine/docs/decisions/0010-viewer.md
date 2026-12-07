# Reuse the current viewer and read it as a single file

Status: Confirmed by the user. Not built yet

## Decision

The viewer from the Python side is reused. Reading uses one HTML file that contains its styles, scripts and data, with no process. Only approval and editing use a short-lived process started by `vg review`.

## Why

The current viewer is already a single HTML file and reads only two lists, `entities` and `relationships`. A page opened from a file cannot write into the project folder, so saving needs a process.

## Rejected alternatives and open points

- Let the page download the approvals as a file: rejected. Every approval would take two steps and the page could not tell whether the originals changed.

Today `vg review` works in the terminal only.
