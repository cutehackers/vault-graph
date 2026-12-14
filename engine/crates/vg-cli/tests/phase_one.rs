#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{EntityId, KindId};
use vg_store::{GraphIndex as _, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut child = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        ok: output.status.success(),
    }
}

fn call_mcp(project: &Path, tool: &str, arguments: &Value) -> String {
    let mut child = Command::new(VG)
        .arg("mcp")
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut send = |message: Value| writeln!(stdin, "{message}").unwrap();
    send(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        },
    }));
    let _ = lines.next().unwrap().unwrap();
    send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    send(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }));
    let answer = loop {
        let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        if line["id"] == 2 {
            break line;
        }
    };
    drop(stdin);
    let _ = child.wait();
    answer["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {answer}"))
        .to_owned()
}

#[test]
fn full_cli_and_mcp_phase_one_workflow_without_any_model_server() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let init = run_vg(root, &["init"], "");
    assert!(init.ok, "{}", init.err);
    assert_eq!(
        fs::read_to_string(root.join(".vg/ontology/format"))
            .unwrap()
            .trim(),
        "2"
    );
    assert!(
        fs::read_to_string(root.join(".vg/ontology/.gitattributes"))
            .unwrap()
            .contains("*.jsonl merge=union")
    );

    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(
        root.join("docs/architecture.md"),
        "# Architecture\n\n\
billing-api is a service that reads billing-db.\n\
billing-db is a production database.\n\
legacy-billing-db was the previous name of billing-db.\n\
Never drop billing-db from the command line.\n",
    )
    .unwrap();

    let submission = json!({
        "kinds": [
            { "label": "service", "description": "A running backend service." },
            { "label": "database", "description": "A persistent data store." },
            {
                "label": "production database",
                "description": "A live customer database.",
                "parent": "database"
            }
        ],
        "relations": [
            {
                "predicate": "reads",
                "from": "service",
                "to": "database",
                "inverse": "read_by",
                "description": "Service reads from a database."
            }
        ],
        "entities": [
            {
                "label": "billing-api",
                "aliases": ["결제 API"],
                "kinds": ["service"],
                "anchors": ["src/billing/api.rs#BillingApi"],
                "source_path": "docs/architecture.md",
                "quote": "billing-api is a service that reads billing-db."
            },
            {
                "label": "billing-db",
                "aliases": ["결제 DB"],
                "kinds": ["production database"],
                "anchors": ["src/billing/db.rs#BillingDb"],
                "source_path": "docs/architecture.md",
                "quote": "billing-db is a production database."
            },
            {
                "label": "legacy-billing-db",
                "kinds": ["database"],
                "source_path": "docs/architecture.md",
                "quote": "legacy-billing-db was the previous name of billing-db."
            },
            {
                "label": "hallucinated-service",
                "kinds": ["service"],
                "source_path": "docs/architecture.md",
                "quote": "hallucinated-service does not appear in the doc."
            }
        ],
        "facts": [
            {
                "statement": "billing-api reads billing-db",
                "subject": "billing-api",
                "predicate": "reads",
                "object": "billing-db",
                "source_path": "docs/architecture.md",
                "quote": "billing-api is a service that reads billing-db."
            }
        ],
        "rules": [
            {
                "statement": "Never drop billing-db",
                "source_path": "docs/architecture.md",
                "quote": "Never drop billing-db from the command line.",
                "action_name": "drop database",
                "tool": "Bash",
                "field": "command",
                "pattern": "dropdb\\s+(?P<db>\\S+)",
                "constraint": "param_not_in",
                "param": "db",
                "values": ["billing-db"],
                "blocked_example": "dropdb billing-db",
                "allowed_example": "dropdb staging-db",
                "alternative": "Use a reviewed migration instead."
            }
        ]
    });

    let proposed = call_mcp(root, "vg_propose", &submission);
    assert!(proposed.contains("Queued for review: 9"), "{proposed}");
    assert!(proposed.contains("Refused: 1"), "{proposed}");
    assert!(proposed.contains("hallucinated-service"), "{proposed}");

    let listed = run_vg(root, &["review"], "");
    assert!(listed.ok, "{}{}", listed.out, listed.err);
    assert!(listed.out.contains("production database"), "{}", listed.out);
    let batch = run_vg(root, &["review", "approve", "--all"], "");
    assert!(batch.ok, "{}{}", batch.out, batch.err);
    assert!(
        batch.out.contains("Approved 4, rejected 0."),
        "{}",
        batch.out
    );

    let store = Store::open(root);
    let remaining = store.list_proposals().unwrap();
    assert_eq!(remaining.len(), 5, "{remaining:?}");
    for proposal in remaining {
        let approved = run_vg(root, &["review", "approve", proposal.id.read_text()], "");
        assert!(approved.ok, "{}{}", approved.out, approved.err);
    }

    let compiled = run_vg(root, &["compile"], "");
    assert!(compiled.ok, "{}{}", compiled.out, compiled.err);
    assert!(compiled.out.contains("3 entities"), "{}", compiled.out);
    assert!(
        compiled.out.contains("1 inferred kinds"),
        "{}",
        compiled.out
    );
    assert!(
        compiled.out.contains("1 inferred triples"),
        "{}",
        compiled.out
    );

    let index_path = root.join(".vg/cache/graph.idx");
    assert!(index_path.is_file());
    let index = store.open_graph_index();
    let gate = index.read_gate().unwrap().unwrap();
    let memory = index.read_memory().unwrap().unwrap();
    let billing_db = EntityId::make("billing-db").unwrap();
    let billing_api = EntityId::make("billing-api").unwrap();
    let db_kind = KindId::make("database").unwrap();
    assert!(gate.has_kind(&billing_db, &db_kind));
    assert_eq!(gate.resolve_name("결제 DB"), Some(&billing_db));
    assert_eq!(
        gate.resolve_anchor("src/billing/db.rs#BillingDb"),
        Some(&billing_db)
    );
    assert!(gate.has_relation(&billing_db, "read_by", &billing_api));
    assert_eq!(memory.inferred_triples.len(), 1);

    fs::remove_file(&index_path).unwrap();
    assert!(!index_path.exists());
    let blocked = run_vg(
        root,
        &[
            "check",
            "--tool",
            "Bash",
            "--input",
            r#"{"command":"dropdb billing-db"}"#,
        ],
        "",
    );
    assert!(blocked.ok, "{}", blocked.err);
    assert!(
        blocked.out.contains("Never drop billing-db"),
        "{}",
        blocked.out
    );
    assert!(
        index_path.is_file(),
        "graph.idx must auto-recompile on demand"
    );

    let merge_payload = json!({
        "merges": [{
            "source": "legacy-billing-db",
            "target": "billing-db",
            "reason": "Renamed to billing-db"
        }]
    });
    let merge_queued = run_vg(root, &["propose", "-"], &merge_payload.to_string());
    assert!(merge_queued.ok, "{}{}", merge_queued.out, merge_queued.err);
    let merge_proposal = store.list_proposals().unwrap().pop().unwrap();
    let merged = run_vg(
        root,
        &["review", "approve", merge_proposal.id.read_text()],
        "",
    );
    assert!(merged.ok, "{}{}", merged.out, merged.err);

    let gate = index.read_gate().unwrap().unwrap();
    let legacy = EntityId::make("legacy-billing-db").unwrap();
    assert_eq!(gate.resolve_entity_id(&legacy), billing_db);
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology
            .find_raw_entity(&legacy)
            .and_then(|entity| entity.merged_into.clone()),
        Some(billing_db)
    );

    let turtle = run_vg(root, &["export", "--turtle"], "");
    assert!(turtle.ok, "{}", turtle.err);
    assert!(turtle.out.contains("@prefix vg: <urn:vg:ns:> ."));
    assert!(
        turtle
            .out
            .contains("rdfs:subClassOf <urn:vg:kind:database>")
    );
    assert!(
        turtle
            .out
            .contains("vg:anchor \"src/billing/db.rs#BillingDb\"")
    );
    assert!(
        turtle
            .out
            .contains("vg:mergedInto <urn:vg:entity:billing-db>")
    );
    assert!(
        turtle.out.contains(
            "<urn:vg:entity:billing-db> <urn:vg:rel:read-by> <urn:vg:entity:billing-api> ."
        )
    );

    let prompt_input = json!({
        "session_id": "s-user",
        "prompt": "Register analytics-db as a database entity at src/analytics.rs#AnalyticsDb"
    });
    let _ = run_vg(root, &["hook", "prompt"], &prompt_input.to_string());
    let stated = call_mcp(
        root,
        "vg_state",
        &json!({
            "statement": "analytics-db is a database",
            "quote": "Register analytics-db as a database entity at src/analytics.rs#AnalyticsDb",
            "entity": {
                "label": "analytics-db",
                "kinds": ["database"],
                "anchors": ["src/analytics.rs#AnalyticsDb"]
            }
        }),
    );
    assert!(stated.starts_with("Published"), "{stated}");
    assert!(
        store
            .load()
            .unwrap()
            .find_named_entity("analytics-db")
            .is_some()
    );

    let header = index.read_header().unwrap().unwrap();
    let corrupt_header = vg_store::IndexHeader {
        magic: header.magic,
        version: header.version,
        fingerprint: header.fingerprint,
        gate_offset: vg_store::HEADER_BYTES as u64,
        gate_len: 4,
        route_offset: (vg_store::HEADER_BYTES + 4) as u64,
        route_len: 0,
        bundles_offset: (vg_store::HEADER_BYTES + 4) as u64,
        bundles_len: 0,
        memory_offset: (vg_store::HEADER_BYTES + 4) as u64,
        memory_len: 4,
    };
    let mut corrupt_bytes = Vec::from(corrupt_header.encode());
    corrupt_bytes.extend_from_slice(&[0xff; 8]);
    fs::write(&index_path, corrupt_bytes).unwrap();
    let healed_block = run_vg(
        root,
        &[
            "check",
            "--tool",
            "Bash",
            "--input",
            r#"{"command":"dropdb billing-db"}"#,
        ],
        "",
    );
    assert!(healed_block.ok, "{}", healed_block.err);
    assert!(
        healed_block.out.contains("Never drop billing-db"),
        "{}",
        healed_block.out
    );
    assert!(
        index.read_gate().unwrap().is_some(),
        "corrupt graph.idx body must self-heal on check"
    );

    use std::os::unix::fs::PermissionsExt as _;
    let cache_dir = root.join(".vg/cache");
    fs::set_permissions(&cache_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let readonly_export = run_vg(root, &["export", "--turtle"], "");
    fs::set_permissions(&cache_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(readonly_export.ok, "{}", readonly_export.err);
    assert!(readonly_export.out.contains("@prefix vg: <urn:vg:ns:> ."));
}

#[test]
fn propose_rejects_dangling_parent_kinds_same_batch_forbidden_facts_and_empty_statements() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    assert!(run_vg(root, &["init"], "").ok);
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(
        root.join("docs/arch.md"),
        "billing-db calls billing-api directly.\n\
billing-api is a backend service.\n\
billing-db is a production database.\n",
    )
    .unwrap();

    let submission = json!({
        "kinds": [
            { "label": "service", "description": "A service." },
            { "label": "database", "description": "A database." },
            { "label": "child-of-broken", "description": "Bad child.", "parent": "broken-middle" },
            { "label": "broken-middle", "description": "Missing parent.", "parent": "nonexistent-root" }
        ],
        "relations": [
            {
                "predicate": "calls",
                "from": "database",
                "to": "service",
                "forbidden": true,
                "description": "Databases must not call services."
            }
        ],
        "entities": [
            {
                "label": "billing-api",
                "kinds": ["service"],
                "source_path": "docs/arch.md",
                "quote": "billing-api is a backend service."
            },
            {
                "label": "billing-db",
                "kinds": ["database"],
                "source_path": "docs/arch.md",
                "quote": "billing-db is a production database."
            }
        ],
        "facts": [
            {
                "statement": "billing-db calls billing-api",
                "subject": "billing-db",
                "predicate": "calls",
                "object": "billing-api",
                "source_path": "docs/arch.md",
                "quote": "billing-db calls billing-api directly."
            },
            {
                "statement": "   ",
                "source_path": "docs/arch.md",
                "quote": "billing-api is a backend service."
            }
        ]
    });

    let proposed = call_mcp(root, "vg_propose", &submission);
    assert!(proposed.contains("Queued for review: 5"), "{proposed}");
    assert!(proposed.contains("Refused: 4"), "{proposed}");
    assert!(proposed.contains("child-of-broken"), "{proposed}");
    assert!(proposed.contains("broken-middle"), "{proposed}");
    assert!(proposed.contains("forbidden"), "{proposed}");
    assert!(proposed.contains("fact statement is empty"), "{proposed}");

    let prompt_input = json!({
        "session_id": "s-edge",
        "prompt": "Register cache-db with aliases redis and cache-db"
    });
    let _ = run_vg(root, &["hook", "prompt"], &prompt_input.to_string());

    let both_given = call_mcp(
        root,
        "vg_state",
        &json!({
            "statement": "cache-db rule and entity",
            "quote": "Register cache-db with aliases redis and cache-db",
            "entity": { "label": "cache-db" },
            "rule": {
                "action_name": "flush",
                "tool": "Bash",
                "field": "command",
                "pattern": "redis-cli flushall",
                "constraint": "never",
                "blocked_example": "redis-cli flushall"
            }
        }),
    );
    assert!(
        both_given.contains("give either `rule` or `entity`, not both"),
        "{both_given}"
    );

    let stated = call_mcp(
        root,
        "vg_state",
        &json!({
            "statement": "cache-db is a cache",
            "quote": "Register cache-db with aliases redis and cache-db",
            "entity": {
                "label": " cache-db ",
                "aliases": ["", "  redis ", "redis", "cache-db"],
                "anchors": ["./src/cache.rs#Cache", "src/cache.rs#Cache"]
            }
        }),
    );
    assert!(stated.starts_with("Published"), "{stated}");
    let store = Store::open(root);
    let entity = store
        .load()
        .unwrap()
        .find_named_entity("cache-db")
        .unwrap()
        .clone();
    assert_eq!(entity.label, "cache-db");
    assert_eq!(entity.aliases, vec!["redis".to_owned()]);
    assert_eq!(entity.anchors, vec!["src/cache.rs#Cache".to_owned()]);
}

#[test]
fn propose_enrichment_keeps_existing_kinds_links_anchors_blocks_symlinks_and_detects_union_duplicates()
 {
    let outer = tempfile::tempdir().unwrap();
    let secret = outer.path().join("secret.md");
    fs::write(&secret, "secret external line\n").unwrap();
    let root = outer.path().join("project");
    fs::create_dir_all(root.join("docs")).unwrap();
    std::os::unix::fs::symlink(&secret, root.join("docs/escape.md")).unwrap();

    assert!(run_vg(&root, &["init"], "").ok);
    fs::write(
        root.join("docs/arch.md"),
        "billing-api is a service.\n\
billing-db is a production database.\n\
legacy-db was renamed.\n\
oldest-db was the first database.\n\
billing-db calls billing-api.\n\
billing-api reads Payment DB.\n\
billing-api reads oldest-db.\n",
    )
    .unwrap();

    let base_submission = json!({
        "kinds": [
            { "label": "service", "description": "A backend service." },
            { "label": "database", "description": "A database." },
            { "label": "production-database", "description": "A live database.", "parent": "database" }
        ],
        "relations": [
            {
                "predicate": "reads",
                "from": "service",
                "to": "database",
                "inverse": "read_by"
            },
            {
                "predicate": "calls",
                "from": "database",
                "to": "service",
                "forbidden": true
            }
        ],
        "entities": [
            {
                "label": "billing-api",
                "kinds": ["service"],
                "source_path": "docs/arch.md",
                "quote": "billing-api is a service."
            },
            {
                "label": "billing-db",
                "kinds": ["production-database"],
                "anchors": ["src/db.rs#BillingDb"],
                "source_path": "docs/arch.md",
                "quote": "billing-db is a production database."
            },
            {
                "label": "legacy-db",
                "kinds": ["database"],
                "source_path": "docs/arch.md",
                "quote": "legacy-db was renamed."
            },
            {
                "label": "oldest-db",
                "kinds": ["database"],
                "source_path": "docs/arch.md",
                "quote": "oldest-db was the first database."
            }
        ]
    });
    let proposed = call_mcp(&root, "vg_propose", &base_submission);
    assert!(proposed.contains("Queued for review: 9"), "{proposed}");
    assert!(run_vg(&root, &["review"], "").ok);
    assert!(run_vg(&root, &["review", "approve", "--all"], "").ok);
    let store = Store::open(&root);
    for proposal in store.list_proposals().unwrap() {
        assert!(run_vg(&root, &["review", "approve", proposal.id.read_text()], "").ok);
    }

    let edge_submission = json!({
        "entities": [
            {
                "label": "billing-db",
                "anchors": ["src/db_extra.rs#Extra"],
                "source_path": "docs/arch.md",
                "quote": "billing-db is a production database."
            },
            {
                "label": "Payment DB",
                "anchors": ["src/db.rs#BillingDb"],
                "source_path": "docs/arch.md",
                "quote": "billing-api reads Payment DB."
            },
            {
                "label": "symlink-escape",
                "source_path": "docs/escape.md",
                "quote": "secret external line"
            }
        ],
        "facts": [
            {
                "statement": "billing-db calls billing-api",
                "subject": "billing-db",
                "predicate": "calls",
                "object": "billing-api",
                "source_path": "docs/arch.md",
                "quote": "billing-db calls billing-api."
            },
            {
                "statement": "billing-api reads Payment DB",
                "subject": "billing-api",
                "predicate": "reads",
                "object": "Payment DB",
                "source_path": "docs/arch.md",
                "quote": "billing-api reads Payment DB."
            },
            {
                "statement": "billing-api reads oldest-db",
                "subject": "billing-api",
                "predicate": "reads",
                "object": "oldest-db",
                "source_path": "docs/arch.md",
                "quote": "billing-api reads oldest-db."
            }
        ]
    });
    let edge_report = call_mcp(&root, "vg_propose", &edge_submission);
    assert!(edge_report.contains("Refused: 2"), "{edge_report}");
    assert!(
        edge_report.contains("outside the project folder"),
        "{edge_report}"
    );
    assert!(edge_report.contains("forbidden"), "{edge_report}");

    for proposal in store.list_proposals().unwrap() {
        assert!(run_vg(&root, &["review", "approve", proposal.id.read_text()], "").ok);
    }
    let ontology = store.load().unwrap();
    let payment_fact = ontology
        .facts
        .iter()
        .find(|fact| fact.statement == "billing-api reads Payment DB")
        .unwrap();
    assert_eq!(
        payment_fact.triple.as_ref().unwrap().object.read_text(),
        "billing-db"
    );

    let first_merge = json!({
        "merges": [{ "source": "oldest-db", "target": "legacy-db", "reason": "step 1" }]
    });
    assert!(run_vg(&root, &["propose", "-"], &first_merge.to_string()).ok);
    for proposal in store.list_proposals().unwrap() {
        assert!(run_vg(&root, &["review", "approve", proposal.id.read_text()], "").ok);
    }
    let second_merge = json!({
        "merges": [{ "source": "legacy-db", "target": "billing-db", "reason": "step 2" }]
    });
    assert!(run_vg(&root, &["propose", "-"], &second_merge.to_string()).ok);
    for proposal in store.list_proposals().unwrap() {
        assert!(run_vg(&root, &["review", "approve", proposal.id.read_text()], "").ok);
    }

    let lookup = call_mcp(&root, "vg_query", &json!({ "text": "Check oldest-db now" }));
    assert!(lookup.contains("entity: billing-db"), "{lookup}");
    assert!(lookup.contains("billing-api reads oldest-db"), "{lookup}");

    let turtle = run_vg(&root, &["export", "--turtle"], "");
    assert!(turtle.ok, "{}", turtle.err);
    assert!(
        turtle
            .out
            .contains("vg:mergedInto <urn:vg:entity:legacy-db>")
    );
    assert!(
        turtle
            .out
            .contains("vg:mergedInto <urn:vg:entity:billing-db>")
    );
    assert!(
        turtle.out.contains(
            "<urn:vg:entity:billing-db> <urn:vg:rel:read-by> <urn:vg:entity:billing-api> ."
        ),
        "{}",
        turtle.out
    );

    let entities_path = root.join(".vg/ontology/entities.jsonl");
    let raw_entities = fs::read_to_string(&entities_path).unwrap();
    let first_line = raw_entities.lines().next().unwrap();
    fs::write(&entities_path, format!("{raw_entities}{first_line}\n")).unwrap();

    let verify_dup = run_vg(&root, &["verify"], "");
    assert!(!verify_dup.ok, "duplicate entity line must fail vg verify");
    assert!(
        verify_dup.out.contains("twice"),
        "{}{}",
        verify_dup.out,
        verify_dup.err
    );
    let doctor_dup = run_vg(&root, &["doctor"], "");
    assert!(!doctor_dup.ok, "duplicate entity line must fail vg doctor");
    assert!(
        doctor_dup.out.contains("twice"),
        "{}{}",
        doctor_dup.out,
        doctor_dup.err
    );
}
