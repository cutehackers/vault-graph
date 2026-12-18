#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_model::{Entity, EntityId, Evidence, Kind, KindId, SettledLinks, Source};
use vg_store::{ConceptMap, IntentEntry, IntentLayer, Ontology, read_concept_text};
use vg_verify::{AstGrepReader, TopologyKind, TopologyOptions, audit_topology};

#[derive(Default)]
struct MemoryFiles {
    files: BTreeMap<String, String>,
}

impl MemoryFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.to_owned());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let key = path.to_string_lossy().replace('\\', "/");
        self.files
            .get(&key)
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
    }

    fn list_paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }
}

fn make_relation(block: &str, from: &str, to: &str) -> IntentEntry {
    IntentEntry {
        iri: format!("urn:vg:intent:2026-12-18-topo/{block}"),
        spec: "2026-12-18-topo".to_owned(),
        block: block.to_owned(),
        kind: "M".to_owned(),
        title: format!("{from} uses {to}"),
        source: "spec.md".to_owned(),
        fields: vec![
            ("from".to_owned(), from.to_owned()),
            ("rel".to_owned(), "uses".to_owned()),
            ("to".to_owned(), to.to_owned()),
        ],
        ..IntentEntry::default()
    }
}

fn add_typed_entity(ontology: &mut Ontology, id: &str, kind_name: &str, anchor: &str) {
    let kind_id = KindId::make(kind_name).unwrap();
    if !ontology.kinds.iter().any(|kind| kind.id == kind_id) {
        ontology.kinds.push(Kind {
            id: kind_id.clone(),
            label: kind_name.to_owned(),
            description: format!("{kind_name} kind"),
            parent: None,
        });
    }
    ontology.entities.push(Entity {
        id: EntityId::make(id).unwrap(),
        label: id.to_owned(),
        aliases: Vec::new(),
        kinds: vec![kind_id],
        anchors: vec![anchor.to_owned()],
        evidence: Evidence {
            source: Source::Document {
                path: "ARCHITECTURE.md".to_owned(),
            },
            quote: id.to_owned(),
        },
        merged_into: None,
    });
}

#[test]
fn fan_in_leaf_error_file_is_never_flagged_as_untracked_hub() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod error;\npub mod alpha;\npub mod beta;\npub mod gamma;\npub mod delta;\n",
        )
        .with("src/error.rs", "pub struct AppError;\n")
        .with(
            "src/alpha.rs",
            "use crate::error::AppError;\npub fn a() -> AppError { AppError }\n",
        )
        .with(
            "src/beta.rs",
            "use crate::error::AppError;\npub fn b() -> AppError { AppError }\n",
        )
        .with(
            "src/gamma.rs",
            "use crate::error::AppError;\npub fn g() -> AppError { AppError }\n",
        )
        .with(
            "src/delta.rs",
            "use crate::error::AppError;\npub fn d() -> AppError { AppError }\n",
        );
    let project_files = files.list_paths();
    let map = read_concept_text(
        "alpha: src/alpha.rs\nbeta: src/beta.rs\ngamma: src/gamma.rs\ndelta: src/delta.rs\n",
    );
    let audit = audit_topology(
        &IntentLayer::default(),
        &map,
        &Ontology::default(),
        &SettledLinks::default(),
        &project_files,
        &reader,
        |path| files.read(path),
        TopologyOptions::default(),
    );
    assert!(
        !audit
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UntrackedHub),
        "{:?}",
        audit.findings
    );
}

#[test]
fn exempt_entities_tests_and_ignore_patterns_skip_untracked_hub_warnings() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod alpha;\npub mod beta;\npub mod gamma;\npub mod shared_bridge;\npub mod ignored_bridge;\n",
        )
        .with(
            "src/alpha.rs",
            "use crate::shared_bridge::run_shared;\nuse crate::ignored_bridge::run_ignored;\npub fn a() { run_shared(); run_ignored(); }\n",
        )
        .with(
            "src/beta.rs",
            "use crate::shared_bridge::run_shared;\nuse crate::ignored_bridge::run_ignored;\npub fn b() { run_shared(); run_ignored(); }\n",
        )
        .with("src/gamma.rs", "pub fn g() {}\n")
        .with(
            "src/shared_bridge.rs",
            "use crate::gamma::g;\npub fn run_shared() { g(); }\n",
        )
        .with(
            "src/ignored_bridge.rs",
            "use crate::gamma::g;\npub fn run_ignored() { g(); }\n",
        )
        .with(
            "tests/integration_test.rs",
            "use app::alpha::a;\nuse app::beta::b;\nuse app::gamma::g;\n#[test]\nfn checks_all() { a(); b(); g(); }\n",
        );
    let project_files = files.list_paths();
    let map = read_concept_text("alpha: src/alpha.rs\nbeta: src/beta.rs\ngamma: src/gamma.rs\n");
    let mut ontology = Ontology::default();
    add_typed_entity(
        &mut ontology,
        "shared-bridge",
        "utility",
        "src/shared_bridge.rs",
    );
    let ignore = vec!["src/ignored_*.rs".to_owned()];

    let audit = audit_topology(
        &IntentLayer::default(),
        &map,
        &ontology,
        &SettledLinks::default(),
        &project_files,
        &reader,
        |path| files.read(path),
        TopologyOptions {
            scip: None,
            ignore_patterns: &ignore,
        },
    );
    assert!(
        !audit
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UntrackedHub),
        "{:?}",
        audit.findings
    );
}

#[test]
fn detects_true_bridge_hub_undeclared_coupling_and_fragmented_concept_deterministically() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod bridge;\npub mod alpha1;\npub mod alpha2;\npub mod alpha3;\npub mod beta1;\npub mod beta2;\npub mod beta3;\npub mod gamma1;\npub mod gamma2;\npub mod gamma3;\npub mod delta1;\npub mod mixed_a;\npub mod mixed_b;\npub mod layer_a;\npub mod layer_b;\n",
        )
        .with(
            "src/bridge.rs",
            "use crate::gamma1::g1;\npub fn relay() { g1(); }\n",
        )
        .with(
            "src/alpha1.rs",
            "use crate::bridge::relay;\nuse crate::alpha2::a2;\nuse crate::alpha3::a3;\nuse crate::beta1::b1;\nuse crate::mixed_a::ma;\npub fn a1() { relay(); a2(); a3(); b1(); ma(); }\n",
        )
        .with(
            "src/alpha2.rs",
            "use crate::alpha1::a1;\nuse crate::alpha3::a3;\nuse crate::mixed_a::ma;\npub fn a2() { a1(); a3(); ma(); }\n",
        )
        .with(
            "src/alpha3.rs",
            "use crate::alpha1::a1;\nuse crate::alpha2::a2;\nuse crate::mixed_a::ma;\npub fn a3() { a1(); a2(); ma(); }\n",
        )
        .with(
            "src/beta1.rs",
            "use crate::bridge::relay;\nuse crate::alpha1::a1;\nuse crate::beta2::b2;\nuse crate::beta3::b3;\nuse crate::mixed_b::mb;\npub fn b1() { relay(); a1(); b2(); b3(); mb(); }\n",
        )
        .with(
            "src/beta2.rs",
            "use crate::beta1::b1;\nuse crate::beta3::b3;\nuse crate::mixed_b::mb;\npub fn b2() { b1(); b3(); mb(); }\n",
        )
        .with(
            "src/beta3.rs",
            "use crate::beta1::b1;\nuse crate::beta2::b2;\nuse crate::mixed_b::mb;\npub fn b3() { b1(); b2(); mb(); }\n",
        )
        .with(
            "src/gamma1.rs",
            "use crate::delta1::d1;\npub fn g1() { d1(); }\n",
        )
        .with(
            "src/gamma2.rs",
            "use crate::delta1::d1;\npub fn g2() { d1(); }\n",
        )
        .with(
            "src/gamma3.rs",
            "use crate::delta1::d1;\npub fn g3() { d1(); }\n",
        )
        .with("src/delta1.rs", "pub fn d1() {}\n")
        .with(
            "src/mixed_a.rs",
            "use crate::alpha1::a1;\nuse crate::alpha2::a2;\nuse crate::alpha3::a3;\npub fn ma() { a1(); a2(); a3(); }\n",
        )
        .with(
            "src/mixed_b.rs",
            "use crate::beta1::b1;\nuse crate::beta2::b2;\nuse crate::beta3::b3;\npub fn mb() { b1(); b2(); b3(); }\n",
        )
        .with(
            "src/layer_a.rs",
            "use crate::delta1::d1;\npub fn la() { d1(); }\n",
        )
        .with(
            "src/layer_b.rs",
            "use crate::delta1::d1;\npub fn lb() { d1(); }\n",
        );

    let project_files = files.list_paths();
    let map: ConceptMap = read_concept_text(
        "alpha: src/alpha*.rs\nbeta: src/beta*.rs\ngamma: src/gamma*.rs\ndelta: src/delta*.rs\nmixed: src/mixed_*.rs\nlayer: src/layer_*.rs\n",
    );
    let layer = IntentLayer {
        items: vec![
            make_relation("M1", "alpha", "mixed"),
            make_relation("M2", "beta", "mixed"),
        ],
        ..IntentLayer::default()
    };
    let settled = SettledLinks {
        detail: BTreeSet::from([("layer".to_owned(), "delta".to_owned())]),
        waiting: BTreeSet::new(),
    };

    let first = audit_topology(
        &layer,
        &map,
        &Ontology::default(),
        &settled,
        &project_files,
        &reader,
        |path| files.read(path),
        TopologyOptions::default(),
    );
    let second = audit_topology(
        &layer,
        &map,
        &Ontology::default(),
        &settled,
        &project_files,
        &reader,
        |path| files.read(path),
        TopologyOptions::default(),
    );
    assert_eq!(first, second);

    assert!(
        first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UntrackedHub
                && finding.subject == "src/bridge.rs"),
        "{:?}",
        first.findings
    );
    assert!(
        first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UndeclaredCoupling
                && finding.subject == "alpha <-> beta"),
        "{:?}",
        first.findings
    );
    assert!(
        first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UndeclaredCoupling
                && finding.subject == "gamma -> delta"),
        "{:?}",
        first.findings
    );
    assert!(
        !first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UndeclaredCoupling
                && (finding.subject.contains("mixed") || finding.subject.contains("layer"))),
        "{:?}",
        first.findings
    );
    assert!(
        first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::FragmentedConcept
                && finding.subject == "mixed"),
        "{:?}",
        first.findings
    );
    assert!(
        !first
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::FragmentedConcept
                && finding.subject == "layer"),
        "{:?}",
        first.findings
    );
}

#[test]
fn detects_fragmented_concept_on_sparse_star_graph_and_exempts_directory_anchored_entities() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod a1;\npub mod a2;\npub mod a3;\npub mod b1;\npub mod b2;\npub mod b3;\npub mod c1;\npub mod mixed_a;\npub mod mixed_b;\npub mod shared;\n",
        )
        .with("src/shared/mod.rs", "pub mod bridge;\n")
        .with(
            "src/shared/bridge.rs",
            "use crate::c1::c1;\npub fn relay() { c1(); }\n",
        )
        .with(
            "src/a1.rs",
            "use crate::a2::a2;\nuse crate::a3::a3;\nuse crate::b1::b1;\npub fn a1() { a2(); a3(); b1(); }\n",
        )
        .with(
            "src/a2.rs",
            "use crate::shared::bridge::relay;\npub fn a2() { relay(); }\n",
        )
        .with("src/a3.rs", "pub fn a3() {}\n")
        .with(
            "src/b1.rs",
            "use crate::b2::b2;\nuse crate::b3::b3;\npub fn b1() { b2(); b3(); }\n",
        )
        .with(
            "src/b2.rs",
            "use crate::shared::bridge::relay;\npub fn b2() { relay(); }\n",
        )
        .with("src/b3.rs", "pub fn b3() {}\n")
        .with("src/c1.rs", "pub fn c1() {}\n")
        .with(
            "src/mixed_a.rs",
            "use crate::a1::a1;\npub fn ma() { a1(); }\n",
        )
        .with(
            "src/mixed_b.rs",
            "use crate::b1::b1;\npub fn mb() { b1(); }\n",
        );
    let project_files = files.list_paths();
    let map = read_concept_text(
        "alpha: src/a*.rs\nbeta: src/b*.rs\ngamma: src/c*.rs\nmixed: src/mixed_*.rs\n",
    );
    let mut ontology = Ontology::default();
    add_typed_entity(&mut ontology, "shared-dir", "shared", "src/shared/");

    let audit = audit_topology(
        &IntentLayer::default(),
        &map,
        &ontology,
        &SettledLinks::default(),
        &project_files,
        &reader,
        |path| files.read(path),
        TopologyOptions::default(),
    );
    assert!(
        audit
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::FragmentedConcept
                && finding.subject == "mixed"),
        "{:?}",
        audit.findings
    );
    assert!(
        !audit
            .findings
            .iter()
            .any(|finding| finding.kind == TopologyKind::UntrackedHub
                && finding.subject == "src/shared/bridge.rs"),
        "{:?}",
        audit.findings
    );
}
