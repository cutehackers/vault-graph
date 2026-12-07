# The reasoner is reasonable

Status: Confirmed by the user

## Decision

The reasoner is the Rust library reasonable (BSD-3-Clause). It is compiled into the binary and runs only at build time. Within OWL 2 RL it expands subclass and inverse relations and reports violations such as disjoint classes.

## Why

It needs no Java and is not LGPL. The user decided to avoid LGPL.

## Rejected alternatives and open points

- HermiT, Konclude, FaCT++, rustdl: rejected. They are LGPL or depend on LGPL code. HermiT also needs Java.
