# Decision models belong to the build stage

Status: Confirmed by the user

## Decision

A small decision model merges terms and judges parent concepts in the third build stage. The verification stage has no model.

## Why

The core of the original proposal is that a generative model extracts and a decision model filters. Verification must be fast and deterministic.

## Rejected alternatives and open points

- Filter with code only: rejected. The design once did this and was reverted.
