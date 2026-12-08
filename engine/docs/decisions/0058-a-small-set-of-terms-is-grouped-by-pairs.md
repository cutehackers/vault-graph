# A small set of terms is grouped by pairs

Status: Asked for by the user on 2026-12-08. Built, and run with the real model on one project of 22 terms.

## Context

Kinds are proposed from groups of terms whose embeddings are close after the mean vector is subtracted ([decision 0038](0038-kinds-are-proposed-from-groups.md)). With about ten terms, most of them belong to one group, so the mean vector is what that group has in common. Subtracting it pulled the largest group apart and it was not proposed.

## Decision

When fewer than `frame.small_set` terms have no kind (30 by default), the engine groups them another way.

1. It measures the cosine of every pair of terms.
2. It takes the mean of the lower half of those scores as the score two unrelated terms get.
3. It rescales each score `s` to `(s - b) / (1 - b)`, where `b` is that mean.
4. It starts with one group per term and joins the two groups with the highest average score, while that average is at or above `frame.cluster_threshold`.

With `small_set` terms or more, the engine groups as before.

## Why

- The lower half of the pair scores is made of pairs from different groups even when one group holds most terms, so it measures the common part without removing what the group shares.
- Average linkage does not depend on the order of the terms, and ten to thirty terms are few enough to compare every pair.
- One threshold serves both ways, so a person tunes one number.

## What is lost

- The cut at 30 terms is a guess. It was not measured.
- A set where every term belongs to one group has no unrelated pair, so the lower half is not a background. Such a set can stay without a proposal.
