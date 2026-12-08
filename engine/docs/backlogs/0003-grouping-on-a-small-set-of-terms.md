# 0003. Grouping on a small set of terms

- Status: Done
- Area: Frame
- Added: 2026-12-08
- Closed by: `16ddb80`

## What is missing

With about ten terms the largest group is not proposed as a kind. Removing the mean vector removes what that group has in common.

## Why it matters

A new project starts small, so the first proposal of kinds misses the main kind.

## Done when

A project with ten terms gets its largest group proposed as a kind, and a test holds this.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [verification, fourth goal, scene 2](../verification.md)

## Notes

- 2026-12-08: fewer than `frame.small_set` terms (30) are grouped by comparing every pair ([decision 0058](../decisions/0058-a-small-set-of-terms-is-grouped-by-pairs.md)). Test `ten_terms_get_their_largest_group_proposed_as_a_kind`. With the real model a project of 22 terms got `api` with six terms proposed ([verification](../verification.md)). The cut at 30 is not measured (item 0002).
