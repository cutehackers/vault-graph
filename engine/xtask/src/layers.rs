use std::collections::BTreeSet;

use anyhow::{Context as _, ensure};
use serde_json::Value;

const ALLOWED_DEPENDENCIES: [(&str, &[&str]); 7] = [
    ("vg-model", &[]),
    ("vg-store", &["vg-model"]),
    ("vg-reason", &["vg-model", "vg-store"]),
    ("vg-build", &["vg-model", "vg-store", "vg-reason"]),
    ("vg-verify", &["vg-model", "vg-store"]),
    (
        "vg-cli",
        &["vg-build", "vg-verify", "vg-reason", "vg-store", "vg-model"],
    ),
    ("xtask", &["vg-model"]),
];

const ALLOWED_DEV_DEPENDENCIES: [(&str, &str); 1] = [("vg-build", "vg-verify")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edge {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) is_dev: bool,
}

pub(crate) fn parse_edges(metadata: &Value) -> anyhow::Result<Vec<Edge>> {
    let packages = metadata["packages"]
        .as_array()
        .context("cargo metadata has no packages")?;
    let names: BTreeSet<&str> = packages
        .iter()
        .filter_map(|package| package["name"].as_str())
        .collect();
    let mut edges = Vec::new();
    for package in packages {
        let from = package["name"].as_str().context("a package has no name")?;
        for dependency in package["dependencies"].as_array().into_iter().flatten() {
            let to = dependency["name"]
                .as_str()
                .context("a dependency has no name")?;
            if names.contains(to) {
                edges.push(Edge {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    is_dev: dependency["kind"].as_str() == Some("dev"),
                });
            }
        }
    }
    Ok(edges)
}

pub(crate) fn find_violations(edges: &[Edge], crates: &BTreeSet<String>) -> Vec<String> {
    let mut violations = Vec::new();
    for name in crates {
        if !ALLOWED_DEPENDENCIES.iter().any(|(known, _)| known == name) {
            violations.push(format!(
                "{name} is not in the layer table of xtask/src/layers.rs. Add it with the crates it may use."
            ));
        }
    }
    for edge in edges {
        let Some((_, allowed)) = ALLOWED_DEPENDENCIES
            .iter()
            .find(|(known, _)| *known == edge.from)
        else {
            continue;
        };
        let is_excepted = edge.is_dev
            && ALLOWED_DEV_DEPENDENCIES
                .iter()
                .any(|(from, to)| *from == edge.from && *to == edge.to);
        if !allowed.contains(&edge.to.as_str()) && !is_excepted {
            let kind = if edge.is_dev { "dev-" } else { "" };
            violations.push(format!(
                "{} must not have a {kind}dependency on {}",
                edge.from, edge.to
            ));
        }
    }
    violations
}

pub(crate) fn check(metadata: &Value) -> anyhow::Result<()> {
    let edges = parse_edges(metadata)?;
    let crates: BTreeSet<String> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| package["name"].as_str().map(str::to_owned))
        .collect();
    let violations = find_violations(&edges, &crates);
    ensure!(
        violations.is_empty(),
        "layer check failed:\n{}",
        violations.join("\n")
    );
    println!("layers: {} crates, {} edges ok", crates.len(), edges.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_metadata(edges: &[(&str, &str, Option<&str>)]) -> Value {
        let mut packages = Vec::new();
        for (name, _) in ALLOWED_DEPENDENCIES {
            let dependencies: Vec<Value> = edges
                .iter()
                .filter(|(from, _, _)| *from == name)
                .map(|(_, to, kind)| json!({ "name": to, "kind": kind }))
                .collect();
            packages.push(json!({ "name": name, "dependencies": dependencies }));
        }
        json!({ "packages": packages })
    }

    fn list_violations(edges: &[(&str, &str, Option<&str>)]) -> Vec<String> {
        let metadata = make_metadata(edges);
        let crates = metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|package| package["name"].as_str().unwrap().to_owned())
            .collect();
        find_violations(&parse_edges(&metadata).unwrap(), &crates)
    }

    #[test]
    fn the_documented_layers_pass() {
        let edges = [
            ("vg-cli", "vg-verify", None),
            ("vg-cli", "vg-build", None),
            ("vg-build", "vg-reason", None),
            ("vg-verify", "vg-store", None),
            ("vg-store", "vg-model", None),
            ("vg-build", "vg-verify", Some("dev")),
        ];
        assert_eq!(list_violations(&edges), Vec::<String>::new());
    }

    #[test]
    fn checking_that_depends_on_building_fails() {
        let found = list_violations(&[("vg-verify", "vg-build", None)]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("vg-verify must not have a dependency on vg-build"));
    }

    #[test]
    fn checking_that_depends_on_reasoning_fails_even_as_a_dev_dependency() {
        let found = list_violations(&[("vg-verify", "vg-reason", Some("dev"))]);
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn a_lower_layer_that_calls_an_upper_layer_fails() {
        assert_eq!(list_violations(&[("vg-store", "vg-reason", None)]).len(), 1);
        assert_eq!(list_violations(&[("vg-model", "vg-store", None)]).len(), 1);
        assert_eq!(list_violations(&[("vg-build", "vg-cli", None)]).len(), 1);
    }

    #[test]
    fn the_listed_dev_dependency_is_the_only_one_allowed_upward() {
        assert_eq!(list_violations(&[("vg-build", "vg-verify", None)]).len(), 1);
        assert_eq!(
            list_violations(&[("vg-reason", "vg-verify", Some("dev"))]).len(),
            1
        );
    }

    #[test]
    fn a_crate_missing_from_the_table_fails() {
        let metadata = json!({ "packages": [{ "name": "vg-new", "dependencies": [] }] });
        let crates = BTreeSet::from(["vg-new".to_owned()]);
        let found = find_violations(&parse_edges(&metadata).unwrap(), &crates);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("vg-new is not in the layer table"));
    }

    #[test]
    fn a_dependency_outside_the_workspace_is_not_judged() {
        let metadata = json!({ "packages": [
            { "name": "vg-model", "dependencies": [{ "name": "serde", "kind": null }] }
        ] });
        assert_eq!(parse_edges(&metadata).unwrap(), Vec::new());
    }
}
