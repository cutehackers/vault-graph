# 0002. Measured thresholds for grouping and kind judgment

- Status: Open
- Area: Frame
- Added: 2026-12-08
- Closed by:

## What is missing

The thresholds that group terms into kinds and judge the kind of a term are defaults taken from one project and one model. The same holds for `frame.small_set`, the number of terms under which pairs are compared, and for `vault_pages.describe_threshold`, the score at which a Vault page is linked to a term it describes.

## Why it matters

A threshold that is too loose proposes mixed kinds, and one that is too tight leaves most terms without a kind.

## Done when

The thresholds are measured on more than one project, the numbers are in `docs/verification.md`, and the defaults follow them. The user picks the models and does the evaluation.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)

## Notes

- 2026-12-08: `small_set` (30) and `describe_threshold` (0.22) were added with items 0003 and 0008. Each was tried on one project and is not measured.
