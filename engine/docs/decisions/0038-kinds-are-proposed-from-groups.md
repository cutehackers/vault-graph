# Kinds are proposed from groups of similar terms

Status: Confirmed by the user. The thresholds are not tuned

## Decision

`vg frame propose`, and `vg build` at its end, propose kinds for the terms that have none.

1. The embedding model (bge-m3 by default) embeds the name of every term without a kind.
2. The engine subtracts the mean vector from every vector and groups the terms whose cosine similarity to the first term of a group is at least `cluster_threshold` (0.2). A group needs at least `min_terms` (2) terms. A set smaller than `small_set` (30) is grouped by pairs instead ([decision 0058](0058-a-small-set-of-terms-is-grouped-by-pairs.md)).
3. The large model reads each group and answers with a kind name and one sentence that describes it. An empty answer drops the group.
4. Each group becomes one proposal: the kind, its member terms and three of them as examples.

A kind that was rejected before is not proposed again. `vg doctor` proposes the same way once the terms without a kind reach `untyped_notice` (10), and lists the groups in its report.

The `type` a Vault page carries in its front matter is kept as written. The engine does not judge it.

## Why

A person approves a list faster than they write one. Grouping first means the large model names a few groups instead of judging every term.

Only names are embedded, and the mean is removed, because of what the first real run showed. With name and quote together, every pair of terms from one project was more than 0.5 alike and all terms fell into one group. The shared part of the vectors is the project itself, so removing it leaves what tells the terms apart.

## Rejected alternatives and open points

- Asking the large model for kinds straight from all terms: rejected. The answer changes from run to run and the request grows with the project.
- The two thresholds come from one project and one model. Nothing measured them. The user evaluates models and thresholds later.
- On a small set the method missed the largest group, which [decision 0058](0058-a-small-set-of-terms-is-grouped-by-pairs.md) changed. In a real project with twelve terms without a kind, five of them data stores, the data stores shared so much of the mean vector that they were not grouped. A person can name the kind for such terms, and the statement enters the review list ([decision 0046](0046-a-person-can-name-a-kind-as-a-proposal.md)).
- A group can be wrong. The approval list shows three examples for that reason, and the viewer changes the kind of a single term.
