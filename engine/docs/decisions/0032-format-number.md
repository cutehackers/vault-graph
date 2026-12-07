# The ontology folder carries a format number

Status: Decided while building the engine

## Decision

`.vg/ontology/format` holds one number, `1` today. An engine that finds a higher number does not read the ontology. Its hooks let every call pass and tell the user once per session to install the newer `vg`. `vg doctor` and `vg verify` fail with the install line. A missing file counts as format 1.

`vg --version` prints the version of the binary, and `vg doctor` warns when a newer engine release exists. The check asks the GitHub releases list with a three second limit and is skipped with `VG_NO_UPDATE_CHECK`.

The number changes only when an older engine would misread the files, not with every release.

## Why

Teammates update at different times. An older engine that reads newer files without understanding them would block or allow wrongly and nobody would notice. Stopping with a clear message is the safe failure.

## Rejected alternatives and open points

- Refuse to run when the engine and the files differ in any version: rejected. It forces the whole team to update at once.
- Engines built before the first release do not know the file and are not protected.
