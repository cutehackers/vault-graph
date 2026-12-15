#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use vg_model::{
    Approver, Entity, EntityId, Evidence, Kind, KindId, Published, RelationSchema, Source,
};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-14-scope";

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

fn run_vg(project: &Path, args: &[&str]) -> Run {
    let output = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_ok(project: &Path, args: &[&str]) -> String {
    let run = run_vg(project, args);
    assert_eq!(run.code, Some(0), "{args:?}\n{}{}", run.out, run.err);
    run.out
}

fn run_git(project: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(project)
        .args(["-c", "user.name=vg", "-c", "user.email=vg@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "change"]);
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn publish_kind(store: &Store, name: &str) -> KindId {
    let id = KindId::make(name).unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: id.clone(),
            label: name.into(),
            description: format!("Things of {name}."),
            parent: None,
        }))
        .unwrap();
    id
}

fn publish_entity(store: &Store, name: &str, kinds: Vec<KindId>, anchors: Vec<&str>) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: Vec::new(),
            kinds,
            anchors: anchors.into_iter().map(str::to_owned).collect(),
            evidence: Evidence {
                source: Source::Document {
                    path: "docs/design.md".into(),
                },
                quote: format!("{name} entity"),
            },
            merged_into: None,
        }))
        .unwrap();
}

fn make_m_block(id: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": "M",
        "title": format!("title of {id}"),
        "text": format!("body of {id}"),
        "file": "docs/specs/spec.html",
        "line": 5,
        "hash": "0a1b2c3d",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn import(project: &Path, blocks: Vec<Value>) {
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": blocks,
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    run_ok(project, &["intent", "import", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
}

#[test]
fn concept_level_diff_suppresses_duplicate_divergence_across_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    Store::open(root).init(Sharing::Team).unwrap();
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: src/refund/\n결제: src/payment/\n",
    );
    write_file(root, "src/lib.rs", "pub mod payment;\npub mod refund;\n");
    write_file(root, "src/refund/mod.rs", "pub mod a;\npub mod b;\n");
    write_file(root, "src/payment/mod.rs", "pub mod p;\n");
    write_file(
        root,
        "src/refund/a.rs",
        "use crate::payment::p::charge;\npub fn first() {}\n",
    );
    write_file(root, "src/payment/p.rs", "pub fn charge() {}\n");
    import(root, vec![make_m_block("M1", &[("at", "src/refund/a.rs")])]);
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund/b.rs",
        "use crate::payment::p::charge;\npub fn second() {}\n",
    );
    commit_all(root);

    let run = run_vg(root, &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Divergence"), "{}", run.out);
    assert!(!run.out.contains("New links:"), "{}", run.out);
}

#[test]
fn internal_files_collapse_while_cross_module_links_remain_divergence() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    Store::open(root).init(Sharing::Team).unwrap();
    write_file(root, "apps/web/package.json", "{ \"name\": \"web\" }\n");
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: apps/web/src/refund.ts apps/web/src/refund/api.ts\n",
    );
    write_file(
        root,
        "apps/web/src/refund/api.ts",
        "export function api() {}\n",
    );
    write_file(
        root,
        "apps/web/src/refund/part.ts",
        "export function part() {}\n",
    );
    write_file(
        root,
        "apps/web/src/refund.ts",
        "export function refund() {}\n",
    );
    write_file(
        root,
        "apps/web/src/ledger.ts",
        "export function book() {}\n",
    );
    import(
        root,
        vec![make_m_block("M1", &[("at", "apps/web/src/refund.ts")])],
    );
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "apps/web/src/refund/api.ts",
        "import { part } from './part';\nexport function api() { return part(); }\n",
    );
    write_file(
        root,
        "apps/web/src/refund.ts",
        "import { book } from './ledger';\nexport function refund() { return book(); }\n",
    );
    commit_all(root);

    let run = run_vg(root, &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(
        run.out.contains(
            "Divergence\tconcepts:환불 -> apps/web/src/ledger.ts\tapps/web/src/refund.ts"
        ),
        "{}",
        run.out
    );
    assert!(!run.out.contains("part.ts"), "{}", run.out);
    assert!(
        run.out.lines().any(|line| {
            line == "New links: 1 to settle, 0 waiting for a spec change, 0 hidden as implementation detail, 1 internal. Settle them with vg new-links"
        }),
        "{}",
        run.out
    );
}

#[test]
fn utility_and_shared_targets_appear_at_bottom_of_review() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    write_file(
        root,
        ".vg/config.toml",
        "[new_links]\nauto_detail_low_priority = false\n",
    );
    let service = publish_kind(&store, "service");
    let store_kind = publish_kind(&store, "store");
    let utility = publish_kind(&store, "utility");
    let shared = publish_kind(&store, "shared");
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("reads", &service, &store_kind).unwrap(),
        ))
        .unwrap();
    publish_entity(&store, "환불", vec![service.clone()], Vec::new());
    publish_entity(&store, "주문", vec![service], Vec::new());
    publish_entity(&store, "원장", vec![store_kind], Vec::new());
    publish_entity(&store, "포맷", vec![utility], Vec::new());
    publish_entity(&store, "공통", vec![shared], Vec::new());
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: src/refund.rs\n주문: src/order.rs\n원장: src/ledger.rs\n포맷: src/fmt.rs\n공통: src/common.rs\n미지정: src/unknown.rs\n",
    );
    write_file(
        root,
        "src/lib.rs",
        "pub mod common;\npub mod fmt;\npub mod ledger;\npub mod order;\npub mod refund;\npub mod unknown;\n",
    );
    write_file(root, "src/refund.rs", "pub fn refund() {}\n");
    write_file(root, "src/order.rs", "pub fn order() {}\n");
    write_file(root, "src/ledger.rs", "pub fn book() {}\n");
    write_file(root, "src/fmt.rs", "pub fn fmt_num() {}\n");
    write_file(root, "src/common.rs", "pub fn shared_id() {}\n");
    write_file(root, "src/unknown.rs", "pub fn unknown() {}\n");
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund.rs",
        "use crate::common::shared_id;\nuse crate::fmt::fmt_num;\nuse crate::ledger::book;\nuse crate::order::order;\nuse crate::unknown::unknown;\npub fn refund() {}\n",
    );
    commit_all(root);

    let out = run_ok(root, &["new-links"]);
    let outside_pos = out.find("Not in the frame:").unwrap();
    let unchecked_pos = out.find("Frame not checked:").unwrap();
    let inside_pos = out.find("In the frame:").unwrap();
    let low_pos = out.find("Low priority (utility/shared):").unwrap();
    assert!(outside_pos < unchecked_pos, "{out}");
    assert!(unchecked_pos < inside_pos, "{out}");
    assert!(inside_pos < low_pos, "{out}");
    assert!(out[low_pos..].contains("4. 환불 -> 공통"), "{out}");
    assert!(out[low_pos..].contains("5. 환불 -> 포맷"), "{out}");
}

#[test]
fn forbidden_link_fails_verify_even_when_internal_utility_or_settled_as_detail() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    let ui = publish_kind(&store, "ui");
    let db = publish_kind(&store, "db");
    let utility = publish_kind(&store, "utility");
    let mut forbidden = RelationSchema::make("calls", &ui, &db).unwrap();
    forbidden.forbidden = true;
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();
    publish_entity(&store, "화면", vec![ui], vec!["src/ui/page.rs#render"]);
    publish_entity(
        &store,
        "내부디비",
        vec![db.clone(), utility],
        vec!["src/ui/db_part.rs#Pool"],
    );
    publish_entity(&store, "저장소", vec![db], Vec::new());
    write_file(
        root,
        ".vg/ontology/concepts",
        "화면: src/ui/page.rs\n저장소: src/db/pool.rs\n",
    );
    write_file(root, "src/lib.rs", "pub mod db;\npub mod ui;\n");
    write_file(root, "src/ui/mod.rs", "pub mod db_part;\npub mod page;\n");
    write_file(root, "src/db/mod.rs", "pub mod pool;\n");
    write_file(root, "src/ui/page.rs", "pub fn render() {}\n");
    write_file(root, "src/ui/db_part.rs", "pub struct Pool;\n");
    write_file(root, "src/db/pool.rs", "pub fn query() {}\n");
    import(root, vec![make_m_block("M1", &[("at", "src/ui/page.rs")])]);
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/ui/page.rs",
        "use crate::ui::db_part::Pool;\nuse crate::db::pool::query;\npub fn render() {}\n",
    );
    vg_build::settle_new_link(
        &store,
        Approver::Terminal,
        vg_build::NewLinkAnswer::Detail,
        "화면",
        "저장소",
        "src/ui/page.rs",
        "use crate::db::pool::query;",
        "settled before forbidden",
    )
    .unwrap();
    commit_all(root);

    let run = run_vg(root, &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(
        run.out
            .contains("Forbidden link\tconcepts:화면 -> src/ui/db_part.rs\tsrc/ui/page.rs\tuse crate::ui::db_part::Pool;"),
        "{}",
        run.out
    );
    assert!(
        run.out.contains(
            "Forbidden link\tconcepts:화면 -> 저장소\tsrc/ui/page.rs\tuse crate::db::pool::query;"
        ),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("Intent layer: 2 failed, 0 unchecked"),
        "{}",
        run.out
    );
    assert!(
        !root.join(".vg/cache/verified-commit").exists(),
        "{}",
        run.out
    );
}

#[test]
fn low_priority_auto_hides_by_default_and_inside_frame_folds_when_opted_in_while_forbidden_still_fails()
 {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    let service = publish_kind(&store, "service");
    let store_kind = publish_kind(&store, "store");
    let utility = publish_kind(&store, "utility");
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("reads", &service, &store_kind).unwrap(),
        ))
        .unwrap();
    let mut forbidden = RelationSchema::make("calls", &store_kind, &service).unwrap();
    forbidden.forbidden = true;
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();
    publish_entity(&store, "환불", vec![service], Vec::new());
    publish_entity(&store, "원장", vec![store_kind], Vec::new());
    publish_entity(&store, "포맷", vec![utility], Vec::new());
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: src/refund.rs\n원장: src/ledger.rs\n포맷: src/fmt.rs\n",
    );
    write_file(
        root,
        "src/lib.rs",
        "pub mod fmt;\npub mod ledger;\npub mod refund;\n",
    );
    write_file(root, "src/refund.rs", "pub fn run() {}\n");
    write_file(root, "src/ledger.rs", "pub fn record() {}\n");
    write_file(root, "src/fmt.rs", "pub fn format_money() {}\n");
    let spec = json!({
        "format": 1,
        "spec": "2026-12-15-policy",
        "file": "docs/specs/policy/spec.html",
        "blocks": [{
            "id": "D1",
            "kind": "D",
            "title": "refund entrypoint",
            "text": "body",
            "file": "docs/specs/policy/spec.html",
            "line": 1,
            "hash": "aa",
            "fields": [{ "name": "at", "value": "src/refund.rs#run", "line": 2 }]
        }]
    });
    write_file(root, "spec.json", &spec.to_string());
    let imported = run_vg(root, &["intent", "import", "spec.json"]);
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    std::fs::remove_file(root.join("spec.json")).unwrap();
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund.rs",
        "use crate::ledger::record;\nuse crate::fmt::format_money;\npub fn run() { record(); format_money(); }\n",
    );
    commit_all(root);

    let default_run = run_vg(root, &["new-links"]);
    assert_eq!(
        default_run.code,
        Some(0),
        "{}{}",
        default_run.out,
        default_run.err
    );
    assert!(
        default_run.out.contains("환불 -> 원장"),
        "{}",
        default_run.out
    );
    assert!(
        !default_run.out.contains("환불 -> 포맷"),
        "utility target should auto-hide by default: {}",
        default_run.out
    );

    write_file(
        root,
        ".vg/config.toml",
        "[new_links]\nauto_detail_inside_frame = true\nauto_detail_low_priority = true\n",
    );
    let folded_run = run_vg(root, &["new-links"]);
    assert_eq!(
        folded_run.code,
        Some(0),
        "{}{}",
        folded_run.out,
        folded_run.err
    );
    assert!(
        !folded_run.out.contains("환불 -> 원장"),
        "inside-frame link should fold when opted in: {}",
        folded_run.out
    );

    write_file(
        root,
        "src/ledger.rs",
        "use crate::refund::run;\npub fn record() { run(); }\n",
    );
    commit_all(root);
    let verify_run = run_vg(root, &["verify"]);
    assert_eq!(
        verify_run.code,
        Some(1),
        "forbidden link must still fail verify: {}{}",
        verify_run.out,
        verify_run.err
    );
    assert!(
        verify_run.out.contains("Forbidden link"),
        "{}",
        verify_run.out
    );
}
