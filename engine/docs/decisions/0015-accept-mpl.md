# MPL 2.0 libraries are accepted

Status: Assumption. The user has not answered

## Decision

MPL 2.0 crates are accepted. Crates that allow only LGPL, GPL or AGPL are forbidden. `deny.toml` enforces this.

## Why

MPL 2.0 imposes no duty as long as its files are not modified. The dependency tree has two MPL 2.0 crates today, `colored` and `option-ext`. Both come in through the rudof shacl crate. `deny.toml` also allows CDLA-Permissive-2.0, the license of the root certificate data in `webpki-roots`. That crate comes in because `rudof_iri` depends on `reqwest`. The engine makes no TLS connection.

## Rejected alternatives and open points

- Forbid MPL too: then the rudof shacl crate cannot be used and the SHACL check must be written by hand.
