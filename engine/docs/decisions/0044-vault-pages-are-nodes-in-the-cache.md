# A Vault page is one node, read into the cache and never written

Status: Confirmed by the user

## Decision

The Vault stays the original of what a person remembers. The engine only reads it.

- `vg vault add <folder>` links a Vault to the project. The link is in `.vg/local.toml`, a personal file, because the path is one person's.
- Each page becomes one node: Vault name, path, title, the `type` of its front matter, date, status, a summary, and the terms of the project that its title, aliases or body mention. The summary is the `summary` field or the first paragraph, cut to 240 characters.
- No fact is extracted from the body of a page. The engine calls no generative model on a Vault. Since [decision 0061](0061-a-vault-page-is-linked-to-a-term-it-describes.md) the local embedding model reads the title, the summary and the start of a page.
- The nodes are in `.vg/cache/vault.json`. They are not committed and can be made again at any time. A page is read again only when its size or modification time changed, or the terms of the project changed.
- `vg_lookup` and the prompt hook return the pages that mention a term of the prompt, most mentions first, then newest. Pages with the status retired, superseded, deprecated, archived, rejected or draft are left out.
- `index.md`, `log.md` and `inbox.md` are skipped.

## Why

A decision page already is a reviewed statement. Extracting facts from it would restate what the page says with a model's errors added. Linking the page to the terms it names is enough to bring an old decision into the context when someone touches the same code.

## Rejected alternatives and open points

- Committing the nodes: rejected by the user. They are copies, and the Vault of one person is not the team's.
- Writing links back into the Vault: rejected by the user. The Vault writes only through its own tools.
- At first a page was found by the names of terms only. A page that describes a term without naming it is linked since [decision 0061](0061-a-vault-page-is-linked-to-a-term-it-describes.md).
