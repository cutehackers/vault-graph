#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use vg_model::{Evidence, Fact, FactId, KindId, RuleId, Source, TermId, Triple, VaultPage};
use vg_store::{Ontology, Store, StoredRule, StoredTerm};
use vg_verify::{
    FILE_INDEX, FileIndex, FileIndexError, Fingerprint, IndexedConflict, IntentPlaces,
    build_file_index, list_fingerprint_sources, look_up_for_a_path,
};

fn make_evidence() -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/a.md".to_owned(),
        },
        quote: "quoted".to_owned(),
    }
}

fn make_term(id: &str, label: &str, aliases: &[&str]) -> StoredTerm {
    StoredTerm {
        id: TermId::make(id).unwrap(),
        label: label.to_owned(),
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        parent: None,
        kind: Some(KindId::make("service").unwrap()),
        evidence: Some(make_evidence()),
    }
}

fn make_triple_fact(id: &str, subject: &str, predicate: &str, object: &str) -> Fact {
    Fact {
        id: FactId::make(id).unwrap(),
        statement: format!("{subject} {predicate} {object}"),
        evidence: make_evidence(),
        triple: Some(Triple {
            subject: TermId::make(subject).unwrap(),
            predicate: predicate.to_owned(),
            object: TermId::make(object).unwrap(),
        }),
        valid_from: None,
        supersedes: None,
        confirmed: false,
    }
}

fn make_sentence_fact(id: &str, statement: &str) -> Fact {
    Fact {
        id: FactId::make(id).unwrap(),
        statement: statement.to_owned(),
        evidence: make_evidence(),
        triple: None,
        valid_from: None,
        supersedes: None,
        confirmed: true,
    }
}

fn make_rule(id: &str, statement: &str) -> StoredRule {
    StoredRule {
        id: RuleId::make(id).unwrap(),
        statement: statement.to_owned(),
        action: None,
        evidence: Some(make_evidence()),
        alternative: None,
        rule: None,
    }
}

fn make_page(path: &str, date: Option<&str>, mentions: &[&str], described: &[&str]) -> VaultPage {
    VaultPage {
        vault: "notes".to_owned(),
        path: path.to_owned(),
        title: path.to_owned(),
        kind: "note".to_owned(),
        date: date.map(str::to_owned),
        status: None,
        summary: String::new(),
        mentions: mentions
            .iter()
            .map(|id| TermId::make(id).unwrap())
            .collect(),
        described: described
            .iter()
            .map(|id| TermId::make(id).unwrap())
            .collect(),
        described_with: String::new(),
        modified: 0,
        size: 0,
    }
}

fn make_memory() -> (Ontology, Vec<VaultPage>, Vec<IndexedConflict>) {
    let terms = vec![
        make_term("billing-api", "billing-api", &["Billing API"]),
        make_term("payments", "payments", &[]),
        make_term("auth-service", "auth-service", &["AuthSvc"]),
        make_term("database", "Database", &[]),
        make_term("ledger", "ledger", &[]),
        make_term("user-store", "user_store", &[]),
        make_term("payment-team", "결제팀", &[]),
        make_term("api", "API", &[]),
        make_term("api-gateway", "api-gateway", &[]),
        make_term("orphan", "Orphan Term", &[]),
        make_term("redis-cache", "redis cache", &["Redis"]),
    ];
    let mut replaced = make_triple_fact("f-new-db", "billing-api", "depends_on", "database");
    replaced.supersedes = Some(FactId::make("f-old-db").unwrap());
    let facts = vec![
        make_triple_fact("f-old-db", "billing-api", "depends_on", "old-db"),
        make_triple_fact("f-auth-users", "auth-service", "uses", "user-store"),
        make_sentence_fact("f-idempotent", "The billing-api must be idempotent."),
        make_triple_fact("f-db-team", "database", "owned_by", "payment-team"),
        make_triple_fact("f-pay-billing", "payments", "calls", "billing-api"),
        replaced,
        make_triple_fact("f-ledger-db", "ledger", "feeds", "database"),
        make_sentence_fact("f-ledger-night", "Ledger closes nightly."),
        make_triple_fact("f-users-db", "user-store", "backed_by", "database"),
        make_triple_fact("f-gateway", "api-gateway", "routes", "billing-api"),
        make_sentence_fact("f-team", "결제팀이 담당한다."),
        make_triple_fact("f-ghost-talk", "billing-api", "talks_to", "ghost"),
        make_triple_fact("f-ghost-users", "ghost", "relates_to", "user-store"),
        make_triple_fact("f-cache", "billing-api", "depends_on", "redis-cache"),
        make_sentence_fact("f-rapid", "A rapid change happened."),
        make_triple_fact("f-self", "orphan", "mirrors", "orphan"),
    ];
    let mut rules = BTreeMap::new();
    for (id, statement) in [
        ("r-drop", "Never drop the database"),
        ("r-friday", "Do not deploy billing-api on Friday"),
        ("r-keys", "API keys rotate every month"),
        ("r-redis", "Flush the Redis only by hand"),
    ] {
        rules.insert(RuleId::make(id).unwrap(), make_rule(id, statement));
    }
    let ontology = Ontology {
        terms,
        facts,
        rules,
        ..Ontology::default()
    };
    let pages = vec![
        make_page("billing.md", Some("2026-01-02"), &["billing-api"], &[]),
        make_page("db.md", Some("2026-03-01"), &["database"], &["billing-api"]),
        make_page("auth.md", None, &["auth-service"], &[]),
        make_page(
            "older.md",
            Some("2025-01-01"),
            &["billing-api", "billing-api"],
            &[],
        ),
        make_page("ghost.md", None, &["ghost"], &[]),
    ];
    let conflicts = vec![
        IndexedConflict {
            subject: TermId::make("billing-api").unwrap(),
            predicate: "depends_on".to_owned(),
            kind: KindId::make("service").unwrap(),
            facts: vec![ontology.facts[5].clone(), ontology.facts[13].clone()],
        },
        IndexedConflict {
            subject: TermId::make("user-store").unwrap(),
            predicate: "backed_by".to_owned(),
            kind: KindId::make("service").unwrap(),
            facts: vec![ontology.facts[8].clone(), ontology.facts[12].clone()],
        },
    ];
    (ontology, pages, conflicts)
}

const PATHS: [&str; 26] = [
    "src/billing-api/handler.rs",
    "src/billing_api/mod.rs",
    "services/payments/main.go",
    "lib/ledger.rs",
    "db/Database.sql",
    "auth-service/user_store.py",
    "docs/결제팀/notes.md",
    "API/README.md",
    "src/api-gateway/routes.ts",
    "src/api/handler.rs",
    "orphan-term/a.md",
    "redis-cache/redis.conf",
    "src/payments/billing-api.rs",
    "nothing/here.txt",
    "src/rapid/x.rs",
    "auth-service/database/billing-api.rs",
    "user-store/ledger.rs",
    "AuthSvc/main.rs",
    "billing api docs.md",
    "src/api_gateway/billing.rs",
    "ghost/file.rs",
    "DATABASE/schema.sql",
    "src/payments-ledger/x.rs",
    "redis cache/billing-api/auth-service/x",
    "Redis/config",
    "",
];

fn measure_one_path(text: &str) -> Fingerprint {
    Fingerprint::measure(&[PathBuf::from(text)])
}

#[test]
fn the_index_answers_every_path_as_the_whole_lookup_does() {
    let (ontology, pages, conflicts) = make_memory();
    let text = build_file_index(
        &ontology,
        &pages,
        &conflicts,
        &IntentPlaces::default(),
        &measure_one_path("x"),
    )
    .unwrap();
    let index = FileIndex::parse(text).unwrap();
    let mut shown = 0;
    for path in PATHS {
        let whole = look_up_for_a_path(&ontology, &pages, path);
        let named = index.find_named_terms(path);
        let answer = index.look_up_named(&named, path).unwrap();
        assert_eq!(answer.lookup, whole, "{path}");
        assert_eq!(index.look_up_path(path).unwrap().lookup, whole, "{path}");
        let ids: Vec<TermId> = whole.terms.iter().map(|term| term.id.clone()).collect();
        assert_eq!(named.ids, ids, "{path}");
        assert_eq!(
            index.has_anything_to_show(&named),
            !whole.is_silent(),
            "{path}"
        );
        let expected: Vec<IndexedConflict> = conflicts
            .iter()
            .filter(|conflict| whole.facts.iter().any(|fact| conflict.is_about(fact)))
            .cloned()
            .collect();
        assert_eq!(
            answer.list_conflicts_about(&whole.facts),
            expected,
            "{path}"
        );
        for count in 0..whole.facts.len() {
            let part = &whole.facts[..count];
            let expected: Vec<IndexedConflict> = conflicts
                .iter()
                .filter(|conflict| part.iter().any(|fact| conflict.is_about(fact)))
                .cloned()
                .collect();
            assert_eq!(answer.list_conflicts_about(part), expected, "{path}");
        }
        if !whole.is_empty() {
            shown += 1;
        }
    }
    assert!(shown >= 12, "only {shown} paths found something");
}

#[test]
fn the_memory_covers_every_case_the_index_must_keep() {
    let (ontology, pages, conflicts) = make_memory();
    let index = FileIndex::parse(
        build_file_index(
            &ontology,
            &pages,
            &conflicts,
            &IntentPlaces::default(),
            &measure_one_path("x"),
        )
        .unwrap(),
    )
    .unwrap();
    let billing = index.look_up_path("src/billing-api/handler.rs").unwrap();
    let ids: Vec<&str> = billing
        .lookup
        .facts
        .iter()
        .map(|fact| fact.id.read_text())
        .collect();
    assert!(ids.contains(&"f-idempotent"));
    assert!(ids.contains(&"f-db-team"));
    assert!(ids.contains(&"f-ghost-users"));
    assert!(!ids.contains(&"f-old-db"));
    assert_eq!(billing.lookup.rules.len(), 1);
    assert_eq!(billing.lookup.pages.len(), 3);
    assert_eq!(billing.list_conflicts_about(&billing.lookup.facts).len(), 2);
    assert!(
        index
            .look_up_path("lib/ledger.rs")
            .unwrap()
            .lookup
            .is_empty()
    );
    assert!(
        index
            .find_named_terms("services/payments/main.go")
            .is_empty()
    );
    let orphan = index.find_named_terms("orphan-term/a.md");
    assert!(!orphan.is_empty());
    assert!(index.has_anything_to_show(&orphan));
}

#[test]
fn a_broken_or_foreign_index_is_reported_and_never_read() {
    let (ontology, pages, conflicts) = make_memory();
    let text = build_file_index(
        &ontology,
        &pages,
        &conflicts,
        &IntentPlaces::default(),
        &measure_one_path("x"),
    )
    .unwrap();
    let other = text.replacen("vg-file-index 2", "vg-file-index 999", 1);
    assert!(matches!(
        FileIndex::parse(other),
        Err(FileIndexError::Format(_))
    ));
    assert!(FileIndex::parse(String::new()).is_err());
    assert!(FileIndex::parse("garbage".to_owned()).is_err());
    let mut cut = 0;
    for length in (0..text.len()).step_by(37) {
        let Some(part) = text.get(..length) else {
            continue;
        };
        match FileIndex::parse(part.to_owned()) {
            Err(_) => cut += 1,
            Ok(index) => {
                for path in PATHS {
                    let _ = index.look_up_path(path);
                }
            }
        }
    }
    assert!(cut > 0);
    let half = text.get(..text.len() / 2).map(str::to_owned);
    if let Some(half) = half {
        assert!(FileIndex::parse(half).is_err());
    }
    let shuffled = text.replace("billing-api", "billing-apX");
    if let Ok(index) = FileIndex::parse(shuffled) {
        for path in PATHS {
            let _ = index.look_up_path(path);
        }
    }
}

#[test]
fn an_index_written_to_the_cache_is_read_back_and_knows_its_fingerprint() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    fs::create_dir_all(dir.path().join(".vg/cache")).unwrap();
    assert!(FileIndex::read(&store).unwrap().is_none());
    let (ontology, pages, conflicts) = make_memory();
    let fingerprint = Fingerprint::measure_store(&store, None);
    let text = build_file_index(
        &ontology,
        &pages,
        &conflicts,
        &IntentPlaces::default(),
        &fingerprint,
    )
    .unwrap();
    store.write_cache(FILE_INDEX, &text).unwrap();
    assert!(
        store
            .locate_cache_file(FILE_INDEX)
            .ends_with(".vg/cache/file-index")
    );
    let index = FileIndex::read(&store).unwrap().unwrap();
    assert!(!index.is_stale(&fingerprint));
    assert!(index.is_stale(&measure_one_path("x")));
    assert_eq!(
        index.look_up_path("src/billing-api/a.rs").unwrap().lookup,
        look_up_for_a_path(&ontology, &pages, "src/billing-api/a.rs")
    );
}

fn read_modified(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

fn set_modified(path: &Path, time: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn every_source_changed_in_size_or_time_makes_the_index_stale_and_a_restore_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let personal = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    fs::create_dir_all(dir.path().join(".vg/cache")).unwrap();
    let sources = list_fingerprint_sources(&store, Some(personal.path()));
    assert_eq!(sources.len(), 14);
    assert!(sources.contains(&dir.path().join(".vg/cache/intent-links")));
    for name in [
        "terms.ttl",
        "actions.ttl",
        "rules.ttl",
        "facts.ttl",
        "frame.ttl",
    ] {
        assert!(sources.contains(&dir.path().join(".vg/ontology").join(name)));
        assert!(sources.contains(&personal.path().join(name)));
    }
    assert!(sources.contains(&dir.path().join(".vg/ontology/judgments.jsonl")));
    assert!(sources.contains(&dir.path().join(".vg/cache/inferred.ttl")));
    assert!(sources.contains(&dir.path().join(".vg/cache/vault.json")));
    let intent = dir.path().join(".vg/ontology/intent/2026-12-10-refund.ttl");
    fs::create_dir_all(intent.parent().unwrap()).unwrap();
    fs::write(&intent, "original\n").unwrap();
    let sources = list_fingerprint_sources(&store, Some(personal.path()));
    assert_eq!(sources.len(), 15);
    assert!(sources.contains(&intent));
    for path in &sources {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "original\n").unwrap();
    }
    let index = FileIndex::parse(
        build_file_index(
            &Ontology::default(),
            &[],
            &[],
            &IntentPlaces::default(),
            &Fingerprint::measure_store(&store, Some(personal.path())),
        )
        .unwrap(),
    )
    .unwrap();
    let measure = || Fingerprint::measure_store(&store, Some(personal.path()));
    assert!(!index.is_stale(&measure()));
    for path in &sources {
        let before = read_modified(path);

        fs::write(path, "changed in size\n").unwrap();
        set_modified(path, before);
        assert!(index.is_stale(&measure()), "size of {}", path.display());

        fs::write(path, "original\n").unwrap();
        set_modified(path, before);
        assert!(!index.is_stale(&measure()), "restore of {}", path.display());

        set_modified(path, before + Duration::from_nanos(1));
        assert!(index.is_stale(&measure()), "time of {}", path.display());
        set_modified(path, before);
        assert!(
            !index.is_stale(&measure()),
            "time restore of {}",
            path.display()
        );

        fs::remove_file(path).unwrap();
        assert!(index.is_stale(&measure()), "removal of {}", path.display());
        fs::write(path, "original\n").unwrap();
        set_modified(path, before);
        assert!(!index.is_stale(&measure()), "return of {}", path.display());
    }
    for path in &sources {
        fs::remove_file(path).unwrap();
    }
    let empty = FileIndex::parse(
        build_file_index(
            &Ontology::default(),
            &[],
            &[],
            &IntentPlaces::default(),
            &measure(),
        )
        .unwrap(),
    )
    .unwrap();
    for path in &sources {
        fs::write(path, "new\n").unwrap();
        assert!(empty.is_stale(&measure()), "creation of {}", path.display());
        fs::remove_file(path).unwrap();
        assert!(
            !empty.is_stale(&measure()),
            "removal again of {}",
            path.display()
        );
    }
    let without_personal = FileIndex::parse(
        build_file_index(
            &Ontology::default(),
            &[],
            &[],
            &IntentPlaces::default(),
            &Fingerprint::measure_store(&store, None),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(without_personal.is_stale(&measure()));
}
