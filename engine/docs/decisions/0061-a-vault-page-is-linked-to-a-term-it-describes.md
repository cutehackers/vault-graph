# A Vault page is linked to a term it describes

Status: Asked for by the user on 2026-12-08. Built and run with the real model on a test Vault of six pages and on the real Vault, which was only read.

## Context

A Vault page was linked to a term only when it contained the name of the term ([decision 0044](0044-vault-pages-are-nodes-in-the-cache.md)). A decision about monthly charging that never says `billing-api` was not offered with a prompt about `billing-api`.

## Decision

`vg vault add`, `vg vault sync` and the end of `vg build` also link by meaning.

1. Each term is embedded as its name and its quote. Each page is embedded as its title, its summary and its first 1200 characters.
2. The mean vector of the terms is subtracted from every term and from every page.
3. A page is linked to the terms it does not name whose cosine is at or above `vault_pages.describe_threshold` (0.22 by default), two at most, best first.
4. The links are stored as `described` on the page in `cache/vault.json`, with a mark made of the hash of the terms, the threshold and the method. Pages with a current mark are not embedded again.

Lookup counts a described term like a named one.

The session-start hook still calls no model. It reads changed pages, keeps `described` of unchanged pages, and leaves new links to the next `vg vault sync` or build. A model server that does not answer costs only these links, and the report says so.

## Why

- The raw cosine of bge-m3 did not separate the pages. On the test Vault, pages about the terms scored 0.72 to 0.74 and unrelated pages 0.63 to 0.69. After the mean of the terms was subtracted, the related pages scored 0.25 to 0.35 and the unrelated ones 0.13 and 0.18.
- Subtracting the mean of the terms, not of the pages, gives the same score to a page whether one page or the whole Vault is embedded.
- The engine still extracts nothing from a page and writes nothing to a Vault.

## What is lost

- 0.22 comes from six pages, 22 terms and one model. It is not measured.
- A project whose terms are general words such as `decision` or `status` gets most pages linked to them, by name already and now by description as well. In such a project 22 of the 39 pages of the real Vault were linked by description.
- A page in Korean scored lower against English terms (0.25 and 0.22), so one of its two terms fell under the threshold.
