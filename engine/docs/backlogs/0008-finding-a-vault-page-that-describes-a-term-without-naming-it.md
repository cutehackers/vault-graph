# 0008. Finding a Vault page that describes a term without naming it

- Status: Done
- Area: Vault
- Added: 2026-12-08
- Closed by: `16ddb80`

## What is missing

Vault pages are matched to terms by the names of terms.

## Why it matters

A decision page that describes a thing in other words never reaches the context when that code is changed.

## Done when

A page is linked to a term it describes without naming it, with a test that shows an unrelated page is not linked. The Vault is still only read.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0044](../decisions/0044-vault-pages-are-nodes-in-the-cache.md)

## Notes

- 2026-12-08: a page is linked to at most two terms it describes, by embeddings with the mean of the terms removed ([decision 0061](../decisions/0061-a-vault-page-is-linked-to-a-term-it-describes.md)). Test `a_vault_page_that_describes_a_term_without_naming_it_is_linked_and_an_unrelated_one_is_not`. With the real model four of six test pages were linked and two unrelated ones were not, and the real Vault had the same checksum before and after ([verification](../verification.md)). The threshold 0.22 is not measured (item 0002).
