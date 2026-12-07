# Parent concept judgment is introduced in stages

Status: Confirmed by the user. Not built yet

## Decision

First, bge-m3 finds candidates and the large model picks one of them. When the two disagree the item goes to the review queue. Every judgment a person approves or corrects is recorded. When enough records exist, a trained decision model such as BERTSubs from DeepOnto replaces the first method. Java is acceptable at that stage.

## Why

BERTSubs needs fine-tuning for each ontology. There is no training material at the start.

## Rejected alternatives and open points

- Use a trained model from the start: rejected. There are no subclass pairs to train on.
