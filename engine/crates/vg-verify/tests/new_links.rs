#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_model::{Entity, EntityId, Evidence, Kind, KindId, RelationSchema, Source};
use vg_store::{ConceptMap, IntentEntry, IntentLayer, Ontology, read_concept_text};
use vg_verify::{
    AstGrepReader, NewLink, NewLinkScan, ProjectState, find_new_links, scan_new_links_with_scope,
};

const ORDER_FILE: &str = "src/order.rs";
const REFUND_FILE: &str = "src/refund.rs";
const STORE_FILE: &str = "src/store.rs";
const REFUND: &str = "pub struct RefundRequest;\n";
const STORE: &str = "pub struct Store;\n";
const IMPORT_REFUND: &str = "use crate::refund::RefundRequest;\n";
const IMPORT_STORE: &str = "use crate::store::Store;\n";
const PLAIN_ORDER: &str = "pub fn order() {}\n";

type Files = BTreeMap<String, String>;

fn make_files(files: &[(&str, &str)]) -> Files {
    files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect()
}

fn make_m_item(block: &str, from: &str, to: &str, places: &[&str]) -> IntentEntry {
    let mut fields = vec![("from".to_owned(), from.to_owned())];
    if !to.is_empty() {
        fields.push(("to".to_owned(), to.to_owned()));
    }
    IntentEntry {
        iri: format!("s#{block}"),
        spec: "s".to_owned(),
        block: block.to_owned(),
        kind: "M".to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        fields,
        ..IntentEntry::default()
    }
}

fn make_layer(items: Vec<IntentEntry>) -> IntentLayer {
    IntentLayer {
        items,
        ..IntentLayer::default()
    }
}

fn read_from(files: &Files, path: &Path) -> io::Result<Vec<u8>> {
    files
        .get(path.to_string_lossy().as_ref())
        .map(|text| text.as_bytes().to_vec())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

fn find_links(layer: &IntentLayer, map: &ConceptMap, now: &Files, base: &Files) -> Vec<NewLink> {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let now_paths: Vec<String> = now.keys().cloned().collect();
    let base_paths: Vec<String> = base.keys().cloned().collect();
    find_new_links(
        layer,
        map,
        &[ORDER_FILE.to_owned()],
        ProjectState {
            files: &now_paths,
            read_file: |path: &Path| read_from(now, path),
        },
        ProjectState {
            files: &base_paths,
            read_file: |path: &Path| read_from(base, path),
        },
        &reader,
    )
}

fn make_base() -> Files {
    make_files(&[
        (ORDER_FILE, PLAIN_ORDER),
        (REFUND_FILE, REFUND),
        (STORE_FILE, STORE),
    ])
}

fn make_now(order: &str) -> Files {
    make_files(&[
        (ORDER_FILE, order),
        (REFUND_FILE, REFUND),
        (STORE_FILE, STORE),
    ])
}

fn make_placed_items() -> Vec<IntentEntry> {
    vec![
        make_m_item("M1", "주문", "", &["src/order.rs#order"]),
        make_m_item("M2", "환불 요청", "", &["./src/refund.rs#RefundRequest"]),
    ]
}

#[test]
fn places_without_a_map_give_one_new_link() {
    let links = find_links(
        &make_layer(make_placed_items()),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert_eq!(
        links,
        vec![NewLink {
            from: "주문".to_owned(),
            to: "환불 요청".to_owned(),
            file: ORDER_FILE.to_owned(),
            evidence: IMPORT_REFUND.trim().to_owned(),
        }]
    );
}

#[test]
fn no_map_and_no_places_give_nothing() {
    let links = find_links(
        &make_layer(Vec::new()),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_known_spec_pair_is_not_a_new_link() {
    let mut items = make_placed_items();
    items.push(make_m_item("M3", "환불 요청", "주문", &[]));
    let links = find_links(
        &make_layer(items),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn one_known_pair_among_several_concepts_is_not_a_new_link() {
    let mut items = make_placed_items();
    items.push(make_m_item("M3", "결제", "환불 요청", &["src/order.rs"]));
    let links = find_links(
        &make_layer(items),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_shared_concept_is_not_a_new_link() {
    let mut items = make_placed_items();
    items.push(make_m_item("M3", "주문", "", &["src/refund.rs"]));
    let links = find_links(
        &make_layer(items),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_link_the_base_already_had_is_not_a_new_link() {
    let mut base = make_base();
    base.insert(ORDER_FILE.to_owned(), IMPORT_REFUND.to_owned());
    let now = make_now("use crate::refund::RefundRequest;\n\npub fn order() {}\n");
    let links = find_links(
        &make_layer(make_placed_items()),
        &ConceptMap::default(),
        &now,
        &base,
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_concept_the_base_already_reached_is_not_a_new_link() {
    let mut items = make_placed_items();
    items.push(make_m_item("M3", "환불 요청", "", &["src/store.rs"]));
    let mut base = make_base();
    base.insert(ORDER_FILE.to_owned(), IMPORT_STORE.to_owned());
    let now = make_now("use crate::refund::RefundRequest;\nuse crate::store::Store;\n");
    let links = find_links(&make_layer(items), &ConceptMap::default(), &now, &base);
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a_replaced_item_and_an_outside_place_give_no_concept() {
    let mut newer = make_m_item("M9", "배송", "", &[]);
    newer.supersedes = vec!["s#M2".to_owned()];
    let mut items = make_placed_items();
    items.push(newer);
    items.push(make_m_item("M4", "환불 요청", "", &["../src/refund.rs"]));
    let links = find_links(
        &make_layer(items),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert_eq!(
        links,
        vec![make_path_link(
            REFUND_FILE,
            "use crate::refund::RefundRequest;"
        )]
    );
}

fn make_path_link(to: &str, evidence: &str) -> NewLink {
    NewLink {
        from: "주문".to_owned(),
        to: to.to_owned(),
        file: ORDER_FILE.to_owned(),
        evidence: evidence.to_owned(),
    }
}

fn make_order_only() -> IntentLayer {
    make_layer(vec![make_m_item("M1", "주문", "", &["src/order.rs#order"])])
}

#[test]
fn a22_a_spec_file_reaching_a_file_outside_every_spec_is_named_by_the_path() {
    let links = find_links(
        &make_order_only(),
        &ConceptMap::default(),
        &make_now(IMPORT_STORE),
        &make_base(),
    );
    assert_eq!(
        links,
        vec![make_path_link(STORE_FILE, "use crate::store::Store;")]
    );
}

#[test]
fn a22_a_file_outside_every_spec_reaching_a_spec_file_is_no_new_link() {
    let layer = make_layer(vec![make_m_item(
        "M2",
        "환불 요청",
        "",
        &["src/refund.rs#RefundRequest"],
    )]);
    let links = find_links(
        &layer,
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a22_an_outside_file_the_base_already_reached_is_no_new_link() {
    let mut base = make_base();
    base.insert(ORDER_FILE.to_owned(), IMPORT_STORE.to_owned());
    let now = make_now(&format!("{IMPORT_STORE}pub fn order() {{}}\n"));
    let links = find_links(&make_order_only(), &ConceptMap::default(), &now, &base);
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a22_a_spec_pair_that_names_the_path_is_known() {
    let layer = make_layer(vec![make_m_item(
        "M1",
        "주문",
        STORE_FILE,
        &["src/order.rs#order"],
    )]);
    let links = find_links(
        &layer,
        &ConceptMap::default(),
        &make_now(IMPORT_STORE),
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn a22_a_settings_file_is_no_new_link() {
    let mut now = make_now(
        "pub fn order() -> [&'static str; 2] {\n    [\"conf/app.toml\", \"conf/app.yaml\"]\n}\n",
    );
    now.insert("conf/app.toml".to_owned(), "name = 1\n".to_owned());
    now.insert("conf/app.yaml".to_owned(), "name: 1\n".to_owned());
    let links = find_links(
        &make_order_only(),
        &ConceptMap::default(),
        &now,
        &make_base(),
    );
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn the_smallest_pair_is_reported_when_no_map_names_one() {
    let mut items = make_placed_items();
    items.push(make_m_item("M3", "결제", "", &["src/order.rs"]));
    items.push(make_m_item("M4", "반품", "", &["src/refund.rs"]));
    let links = find_links(
        &make_layer(items),
        &ConceptMap::default(),
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].from, "결제");
    assert_eq!(links[0].to, "반품");
}

#[test]
fn the_map_concept_is_reported_before_a_place_concept() {
    let items = vec![
        make_m_item("M1", "결제", "", &["src/order.rs"]),
        make_m_item("M2", "반품", "", &["src/refund.rs"]),
    ];
    let map = read_concept_text("주문: src/order.rs\n환불 요청: src/refund.rs\n");
    let links = find_links(
        &make_layer(items),
        &map,
        &make_now(IMPORT_REFUND),
        &make_base(),
    );
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].from, "주문");
    assert_eq!(links[0].to, "환불 요청");
}

#[test]
fn a_map_alone_works_as_before() {
    let map = read_concept_text("주문: src/order.rs\n환불 요청: src/refund.rs\n");
    let now = make_now(IMPORT_REFUND);
    let links = find_links(&make_layer(Vec::new()), &map, &now, &make_base());
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].from, "주문");
    assert_eq!(links[0].to, "환불 요청");
    let known = make_layer(vec![make_m_item("M1", "환불 요청", "주문", &[])]);
    assert!(find_links(&known, &map, &now, &make_base()).is_empty());
    assert!(find_links(&make_layer(Vec::new()), &map, &now, &now).is_empty());
    let same = read_concept_text("주문: src/order.rs, src/refund.rs\n");
    assert!(find_links(&make_layer(Vec::new()), &same, &now, &make_base()).is_empty());
}

fn scan_with_scope(
    layer: &IntentLayer,
    map: &ConceptMap,
    ontology: Option<&Ontology>,
    changed: &[&str],
    now: &Files,
    base: &Files,
) -> NewLinkScan {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let now_paths: Vec<String> = now.keys().cloned().collect();
    let base_paths: Vec<String> = base.keys().cloned().collect();
    let changed: Vec<String> = changed.iter().map(|path| (*path).to_owned()).collect();
    scan_new_links_with_scope(
        layer,
        map,
        ontology,
        &changed,
        ProjectState {
            files: &now_paths,
            read_file: |path: &Path| read_from(now, path),
        },
        ProjectState {
            files: &base_paths,
            read_file: |path: &Path| read_from(base, path),
        },
        &reader,
    )
}

fn make_entity_with_anchors(name: &str, kind: Option<&str>, anchors: &[&str]) -> Entity {
    Entity {
        id: EntityId::make(name).unwrap(),
        label: name.to_owned(),
        aliases: Vec::new(),
        kinds: kind
            .map(|kind| KindId::make(kind).unwrap())
            .into_iter()
            .collect(),
        anchors: anchors.iter().map(|anchor| (*anchor).to_owned()).collect(),
        evidence: Evidence {
            source: Source::Document {
                path: "docs/design.md".to_owned(),
            },
            quote: name.to_owned(),
        },
        merged_into: None,
    }
}

#[test]
fn concept_level_baseline_suppresses_duplicate_divergence_across_files() {
    let map = read_concept_text("환불: src/refund/\n결제: src/payment/\n");
    let base = make_files(&[
        ("src/refund/a.rs", "use crate::payment::p::charge;\n"),
        ("src/payment/p.rs", "pub fn charge() {}\n"),
    ]);
    let now = make_files(&[
        ("src/refund/a.rs", "use crate::payment::p::charge;\n"),
        ("src/refund/b.rs", "use crate::payment::p::charge;\n"),
        ("src/payment/p.rs", "pub fn charge() {}\n"),
    ]);
    let scan = scan_with_scope(
        &IntentLayer::default(),
        &map,
        None,
        &["src/refund/b.rs"],
        &now,
        &base,
    );
    assert!(scan.links.is_empty(), "{scan:?}");
    assert_eq!(scan.internal, 0);
}

#[test]
fn concept_level_baseline_uses_ontology_anchors_without_changing_now_pick() {
    let map = read_concept_text("결제: src/payment.rs\n");
    let layer = make_layer(vec![make_m_item("M1", "환불", "", &["src/refund/b.rs"])]);
    let ontology = Ontology {
        entities: vec![
            make_entity_with_anchors("환불", None, &["src/refund/a.rs#old_refund"]),
            make_entity_with_anchors("미매핑", None, &["src/unmapped.rs#Hidden"]),
        ],
        ..Ontology::default()
    };
    let base = make_files(&[
        ("src/refund/a.rs", "use crate::payment::Payment;\n"),
        ("src/payment.rs", "pub struct Payment;\n"),
        ("src/unmapped.rs", "use crate::payment::Payment;\n"),
    ]);
    let now = make_files(&[
        ("src/refund/a.rs", "use crate::payment::Payment;\n"),
        ("src/refund/b.rs", "use crate::payment::Payment;\n"),
        ("src/payment.rs", "pub struct Payment;\n"),
        ("src/unmapped.rs", "use crate::payment::Payment;\n"),
    ]);
    let scan = scan_with_scope(
        &layer,
        &map,
        Some(&ontology),
        &["src/refund/b.rs", "src/unmapped.rs"],
        &now,
        &base,
    );
    assert!(scan.links.is_empty(), "{scan:?}");
}

#[test]
fn internal_boundary_filter_collapses_submodules_and_nested_siblings_only() {
    let map = read_concept_text(
        "환불: src/refund.rs src/refund/mod.rs src/refund/index.ts pkg/mod/__init__.py apps/web/src/refund/api.ts apps/web/src/refund.ts\n",
    );
    let now = make_files(&[
        ("Cargo.toml", "[package]\nname = \"root\"\n"),
        ("src/lib.rs", "pub mod refund;\n"),
        ("apps/web/package.json", "{ \"name\": \"web\" }\n"),
        ("packages/shared/package.json", "{ \"name\": \"shared\" }\n"),
        (
            "src/refund.rs",
            "mod detail;\nuse crate::refund::detail::step;\n",
        ),
        ("src/refund/detail.rs", "pub fn step() {}\n"),
        (
            "src/refund/mod.rs",
            "mod detail;\nuse crate::refund::detail::step;\n",
        ),
        ("src/refund/index.ts", "import { run } from './detail';\n"),
        ("src/refund/detail.ts", "export function run() {}\n"),
        ("pkg/mod/__init__.py", "from .detail import calc\n"),
        ("pkg/mod/detail.py", "def calc():\n    pass\n"),
        (
            "apps/web/src/refund/api.ts",
            "import { run } from './detail';\nimport { cross } from '../../../../packages/shared/src/part';\n",
        ),
        (
            "apps/web/src/refund/detail.ts",
            "export function run() {}\n",
        ),
        (
            "packages/shared/src/part.ts",
            "export function cross() {}\n",
        ),
        (
            "apps/web/src/refund.ts",
            "import { book } from './ledger';\n",
        ),
        ("apps/web/src/ledger.ts", "export function book() {}\n"),
    ]);
    let base = make_files(&[
        ("Cargo.toml", "[package]\nname = \"root\"\n"),
        ("apps/web/package.json", "{ \"name\": \"web\" }\n"),
        ("packages/shared/package.json", "{ \"name\": \"shared\" }\n"),
    ]);
    let scan = scan_with_scope(
        &IntentLayer::default(),
        &map,
        None,
        &[
            "src/refund.rs",
            "src/refund/mod.rs",
            "src/refund/index.ts",
            "pkg/mod/__init__.py",
            "apps/web/src/refund/api.ts",
            "apps/web/src/refund.ts",
        ],
        &now,
        &base,
    );
    assert_eq!(scan.internal, 4, "{scan:?}");
    let targets: Vec<&str> = scan.links.iter().map(|link| link.to.as_str()).collect();
    assert_eq!(
        targets,
        vec!["apps/web/src/ledger.ts", "packages/shared/src/part.ts",],
        "{scan:?}"
    );
}

#[test]
fn forbidden_check_precedes_internal_boundary_collapse() {
    let ui = KindId::make("ui").unwrap();
    let db = KindId::make("db").unwrap();
    let mut forbidden = RelationSchema::make("calls", &ui, &db).unwrap();
    forbidden.forbidden = true;
    let ontology = Ontology {
        kinds: vec![
            Kind {
                id: ui.clone(),
                label: "ui".to_owned(),
                description: String::new(),
                parent: None,
            },
            Kind {
                id: db.clone(),
                label: "db".to_owned(),
                description: String::new(),
                parent: None,
            },
        ],
        relation_schemas: vec![forbidden],
        entities: vec![
            make_entity_with_anchors("화면", Some("ui"), &["src/ui/page.rs#render"]),
            make_entity_with_anchors("디비", Some("db"), &["src/ui/db_part.rs#query"]),
        ],
        ..Ontology::default()
    };
    let map = read_concept_text("화면: src/ui/page.rs\n");
    let base = make_files(&[
        ("src/lib.rs", "pub mod ui;\n"),
        ("src/ui/mod.rs", "pub mod db_part;\npub mod page;\n"),
        ("src/ui/db_part.rs", "pub fn query() {}\n"),
    ]);
    let now = make_files(&[
        ("src/lib.rs", "pub mod ui;\n"),
        ("src/ui/mod.rs", "pub mod db_part;\npub mod page;\n"),
        (
            "src/ui/page.rs",
            "use crate::ui::db_part::query;\npub fn render() {}\n",
        ),
        ("src/ui/db_part.rs", "pub fn query() {}\n"),
    ]);
    let scan = scan_with_scope(
        &IntentLayer::default(),
        &map,
        Some(&ontology),
        &["src/ui/page.rs"],
        &now,
        &base,
    );
    assert_eq!(scan.internal, 0, "{scan:?}");
    assert_eq!(
        scan.links,
        vec![NewLink {
            from: "화면".to_owned(),
            to: "src/ui/db_part.rs".to_owned(),
            file: "src/ui/page.rs".to_owned(),
            evidence: "use crate::ui::db_part::query;".to_owned(),
        }]
    );
}
