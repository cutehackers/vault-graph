#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vg_model::{
    CodeVerified, Evidence, Fact, Kind, KindId, Proposal, ProposalId, ProposalItem, Published,
    RelationDefinition, Source, Term, TermId, Triple,
};
use vg_store::Store;

const VG: &str = env!("CARGO_BIN_EXE_vg");

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn run(mut command: Command, stdin: &str) -> Run {
    let mut child = command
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

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut command = Command::new(VG);
    command
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("PATH", put_fake_claude_first_on_path());
    run(command, stdin)
}

fn put_fake_claude_first_on_path() -> std::ffi::OsString {
    static PATH: std::sync::OnceLock<std::ffi::OsString> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fake-claude");
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("claude");
        if !script.exists() {
            let temp = folder.join(format!("claude.{}", std::process::id()));
            std::fs::write(&temp, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
            std::fs::rename(&temp, &script).unwrap();
        }
        let rest = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(std::iter::once(folder).chain(std::env::split_paths(&rest))).unwrap()
    })
    .clone()
}

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(run_vg(dir.path(), &["setup"], "").ok);
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[model]\nbase_url = \"http://127.0.0.1:9\"\ntimeout_secs = 2\n",
    )
    .unwrap();
    dir
}

fn say(project: &Path, session: &str, prompt: &str) -> Run {
    let input = json!({ "session_id": session, "prompt": prompt });
    run_vg(project, &["hook", "prompt"], &input.to_string())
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
        "params": { "protocolVersion": "2025-11-25", "capabilities": {},
                    "clientInfo": { "name": "test", "version": "0" } },
    }));
    let _ = lines.next().unwrap().unwrap();
    send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    send(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }));
    let answer = loop {
        let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_ne!(
            line["method"], "elicitation/create",
            "no dialog is expected"
        );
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

fn make_evidence(path: &str, quote: &str) -> Evidence {
    Evidence {
        source: Source::Document { path: path.into() },
        quote: quote.into(),
    }
}

fn add_term(store: &Store, name: &str, kind: Option<&str>) -> TermId {
    let id = TermId::make(name).unwrap();
    store
        .publish_term(&Published::wrap_verified(
            Term {
                id: id.clone(),
                label: name.into(),
                aliases: vec![],
                parent: None,
                kind: kind.map(|kind| KindId::make(kind).unwrap()),
                evidence: make_evidence("docs/services.md", &format!("{name} exists.")),
            },
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
    id
}

fn add_fact(store: &Store, subject: &str, predicate: &str, object: &str) -> Fact {
    let triple = Triple {
        subject: TermId::make(subject).unwrap(),
        predicate: predicate.into(),
        object: TermId::make(object).unwrap(),
    };
    let statement = format!("{subject} {predicate} {object}");
    let mut fact = Fact::make_from_triple(
        triple,
        statement.clone(),
        make_evidence("docs/services.md", &format!("{statement}.")),
    )
    .unwrap();
    fact.valid_from = Some("2026-12-07".into());
    store
        .publish_fact(&Published::wrap_verified(
            fact.clone(),
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
    fact
}

fn make_small_graph(project: &Path) -> Store {
    let store = Store::open(project);
    for name in [
        "billing-api",
        "payments team",
        "postgres",
        "db-host",
        "unrelated-tool",
    ] {
        add_term(&store, name, None);
    }
    add_fact(&store, "payments team", "owns", "billing-api");
    add_fact(&store, "billing-api", "uses", "postgres");
    add_fact(&store, "postgres", "runs on", "db-host");
    add_fact(&store, "unrelated-tool", "uses", "db-host");
    store
}

fn propose_ten_kinds(store: &Store) {
    for number in 1..=10 {
        let name = format!("kind{number:02}");
        store
            .save_proposal(&Proposal {
                id: ProposalId::make(&format!("kind {name}")).unwrap(),
                created_at: number,
                announced: false,
                item: ProposalItem::Kind {
                    proposed: Kind {
                        id: KindId::make(&name).unwrap(),
                        label: name.clone(),
                        description: format!("Things of {name}."),
                    },
                    members: vec![],
                    examples: vec!["a".into(), "b".into(), "c".into()],
                },
            })
            .unwrap();
    }
}

fn list_kinds(project: &Path) -> Vec<String> {
    Store::open(project)
        .load()
        .unwrap()
        .kinds
        .iter()
        .map(|kind| kind.id.to_string())
        .collect()
}

#[test]
fn ten_proposals_are_approved_in_the_conversation_with_one_sentence_of_the_user() {
    let dir = make_project();
    let store = Store::open(dir.path());
    propose_ten_kinds(&store);
    assert!(
        say(dir.path(), "s1", "what waits for review?")
            .out
            .is_empty()
    );

    let list = call_mcp(dir.path(), "vg_review", &json!({ "action": "list" }));
    assert!(
        list.contains("  3. kind kind03: Things of kind03. e.g. a, b, c"),
        "{list}"
    );
    assert!(list.contains("  10. kind kind10"), "{list}");

    let without_words = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch" }),
    );
    assert!(without_words.starts_with("Refused."), "{without_words}");
    let earlier_words = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch", "words": "what waits for review?" }),
    );
    assert!(earlier_words.starts_with("Refused."), "{earlier_words}");
    assert!(list_kinds(dir.path()).is_empty());

    std::thread::sleep(Duration::from_millis(1100));
    assert!(say(dir.path(), "s1", "승인, 3번은 빼고").out.is_empty());
    let invented = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch", "words": "approve everything", "except": [] }),
    );
    assert!(invented.starts_with("Refused."), "{invented}");
    assert!(list_kinds(dir.path()).is_empty());

    let done = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch", "words": "승인, 3번은 빼고", "except": [3] }),
    );
    assert!(done.starts_with("Approved 9, rejected 1."), "{done}");
    let kinds = list_kinds(dir.path());
    assert_eq!(kinds.len(), 9);
    assert!(!kinds.contains(&"kind03".to_owned()));
    assert!(store.list_proposals().unwrap().is_empty());
}

#[test]
fn the_terminal_shows_one_numbered_line_per_proposal_and_approves_all_but_the_named_one() {
    let dir = make_project();
    propose_ten_kinds(&Store::open(dir.path()));
    let list = run_vg(dir.path(), &["review"], "");
    assert!(
        list.out
            .contains("  2. kind kind02: Things of kind02. e.g. a, b, c\n"),
        "{}",
        list.out
    );
    let done = run_vg(
        dir.path(),
        &["review", "approve", "--all", "--except", "2"],
        "",
    );
    assert!(done.ok, "{}", done.err);
    assert!(
        done.out.starts_with("Approved 9, rejected 1."),
        "{}",
        done.out
    );
    assert_eq!(list_kinds(dir.path()).len(), 9);
    assert!(
        run_vg(dir.path(), &["review"], "")
            .out
            .contains("Nothing is waiting")
    );
}

#[test]
fn the_stop_hook_shows_the_same_numbered_list_once_and_work_goes_on_without_an_answer() {
    let dir = make_project();
    propose_ten_kinds(&Store::open(dir.path()));
    let stop = |session: &str| {
        let input = json!({ "session_id": session, "stop_hook_active": false });
        run_vg(dir.path(), &["hook", "stop"], &input.to_string()).out
    };
    let first = stop("s1");
    assert!(
        first.contains("3. kind kind03: Things of kind03. e.g. a, b, c"),
        "{first}"
    );
    assert!(first.contains("approve_batch"), "{first}");
    assert!(stop("s1").is_empty());

    let input = json!({
        "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": "cargo build" },
    });
    assert!(
        run_vg(dir.path(), &["hook", "pre-tool"], &input.to_string())
            .out
            .is_empty()
    );
    assert!(say(dir.path(), "s1", "keep going").out.is_empty());
}

#[test]
fn a_prompt_about_a_term_gets_the_facts_one_and_two_relations_away_and_nothing_else() {
    let dir = make_project();
    make_small_graph(dir.path());
    let out = say(dir.path(), "s1", "billing-api 배포 스크립트를 고쳐줘").out;
    assert!(
        out.starts_with("[vg] What the project knows that relates to this prompt:"),
        "{out}"
    );
    for line in [
        "- fact: payments team owns billing-api",
        "- fact: billing-api uses postgres",
        "- fact: postgres runs on db-host",
    ] {
        assert!(out.contains(line), "{out}");
    }
    assert!(!out.contains("unrelated-tool"), "{out}");
    assert!(out.chars().count() <= 1201);

    let found = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "billing-api" }));
    assert!(found.contains("term: billing-api"), "{found}");
    assert!(
        found.contains("fact: billing-api uses postgres (since 2026-12-07)"),
        "{found}"
    );
    assert!(
        found.contains("evidence: \"billing-api uses postgres.\" (docs/services.md)"),
        "{found}"
    );
}

#[test]
fn a_prompt_and_a_tool_call_that_touch_nothing_get_no_output_however_many_facts_there_are() {
    let dir = make_project();
    let store = make_small_graph(dir.path());
    for number in 0..300 {
        add_term(&store, &format!("module{number}"), None);
    }
    for number in 0..299 {
        add_fact(
            &store,
            &format!("module{number}"),
            "calls",
            &format!("module{}", number + 1),
        );
    }
    let started = Instant::now();
    let quiet = say(dir.path(), "s1", "오늘 점심 뭐 먹지");
    let elapsed = started.elapsed();
    assert_eq!(quiet.out, "");
    assert_eq!(quiet.err, "");
    assert!(elapsed < Duration::from_millis(300), "{elapsed:?}");

    for command in ["rm -rf billing-api", "git push --force origin main"] {
        let input = json!({
            "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": command },
        });
        let started = Instant::now();
        let call = run_vg(dir.path(), &["hook", "pre-tool"], &input.to_string());
        let elapsed = started.elapsed();
        assert_eq!(call.out, "", "{command}");
        assert!(elapsed < Duration::from_millis(300), "{elapsed:?}");
    }
}

fn run_git(dir: &Path, args: &[&str]) -> Run {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args);
    run(command, "")
}

fn list_tree(root: &Path) -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                out.push((
                    path.strip_prefix(root).unwrap().display().to_string(),
                    std::fs::read(&path).unwrap(),
                    std::fs::metadata(&path).unwrap().modified().unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

fn format_decision_page(title: &str, body: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\ntype: decision\nstatus: active\ncreated: \"2026-11-20\"\nupdated: \"2026-11-23\"\nsummary: \"Traffic moves only after the health check passes.\"\naliases:\n  - blue green\n---\n\n# {title}\n\n{body}\n"
    )
}

fn make_vault() -> tempfile::TempDir {
    let vault = tempfile::tempdir().unwrap();
    let decisions = vault.path().join("wiki/decisions");
    std::fs::create_dir_all(&decisions).unwrap();
    std::fs::write(
        decisions.join("blue-green.md"),
        format_decision_page(
            "Deploy billing-api with blue-green",
            "We deploy billing-api with two environments and switch traffic.",
        ),
    )
    .unwrap();
    std::fs::write(
        decisions.join("lunch.md"),
        format_decision_page("Lunch is at noon", "Nothing about any service."),
    )
    .unwrap();
    std::fs::write(
        vault.path().join("wiki/index.md"),
        "# Index\n\nbilling-api\n",
    )
    .unwrap();
    vault
}

#[test]
fn a_vault_decision_about_a_term_enters_the_context_and_the_vault_is_only_read() {
    let dir = make_project();
    make_small_graph(dir.path());
    let vault = make_vault();
    let before = list_tree(vault.path());
    let read_only = |on: bool| {
        let mode = if on { "a-w" } else { "u+w" };
        assert!(
            Command::new("chmod")
                .args(["-R", mode])
                .arg(vault.path())
                .status()
                .unwrap()
                .success()
        );
    };

    read_only(true);
    let added = run_vg(
        dir.path(),
        &["vault", "add", vault.path().to_str().unwrap()],
        "",
    );
    assert!(added.ok, "{}", added.err);
    assert!(added.out.contains("2 page(s)"), "{}", added.out);
    assert!(added.out.contains("1 linked to a term"), "{}", added.out);

    let out = say(dir.path(), "s1", "billing-api 배포 코드를 바꾸자").out;
    assert!(
        out.contains(
            "- decision: Deploy billing-api with blue-green (2026-11-23): Traffic moves only after the health check passes."
        ),
        "{out}"
    );
    assert!(!out.contains("Lunch"), "{out}");
    assert_eq!(say(dir.path(), "s1", "점심 메뉴 추천").out, "");
    let found = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "billing-api" }));
    assert!(found.contains("wiki/decisions/blue-green.md"), "{found}");
    read_only(false);
    assert_eq!(list_tree(vault.path()), before);

    std::fs::write(
        vault.path().join("wiki/decisions/blue-green.md"),
        format_decision_page(
            "Deploy billing-api with canaries",
            "We changed our mind about billing-api.",
        ),
    )
    .unwrap();
    let start = json!({ "session_id": "s2" });
    assert_eq!(
        run_vg(dir.path(), &["hook", "session-start"], &start.to_string()).out,
        ""
    );
    let out = say(dir.path(), "s2", "billing-api 배포 코드를 바꾸자").out;
    assert!(out.contains("Deploy billing-api with canaries"), "{out}");
}

#[test]
fn what_was_read_from_a_vault_never_enters_git() {
    let dir = make_project();
    make_small_graph(dir.path());
    let vault = make_vault();
    assert!(run_git(dir.path(), &["init", "-q", "-b", "main"]).ok);
    share_the_ontology(dir.path());
    assert!(
        run_vg(
            dir.path(),
            &["vault", "add", vault.path().to_str().unwrap()],
            ""
        )
        .ok
    );
    assert!(dir.path().join(".vg/cache/vault.json").is_file());
    assert!(dir.path().join(".vg/local.toml").is_file());

    assert!(run_git(dir.path(), &["add", "-A"]).ok);
    let tracked = run_git(dir.path(), &["ls-files"]).out;
    assert!(tracked.contains(".vg/ontology/facts.ttl"), "{tracked}");
    assert!(tracked.contains(".vg/ontology/frame.ttl"), "{tracked}");
    for personal in ["vault.json", "local.toml", "cache/", "held/", "proposed/"] {
        assert!(
            !tracked.contains(personal),
            "{personal} is tracked:\n{tracked}"
        );
    }
    let everything = std::fs::read_to_string(dir.path().join(".vg/ontology/facts.ttl")).unwrap()
        + &std::fs::read_to_string(dir.path().join(".vg/ontology/terms.ttl")).unwrap();
    assert!(!everything.contains("blue-green"));
}

#[test]
fn doctor_and_verify_name_the_facts_whose_sentence_left_the_document() {
    let dir = make_project();
    make_small_graph(dir.path());
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/services.md"),
        "payments team owns billing-api.\npostgres runs on db-host.\nunrelated-tool uses db-host.\n",
    )
    .unwrap();
    for command in ["doctor", "verify"] {
        let out = run_vg(dir.path(), &[command], "").out;
        assert!(
            out.contains(
                "1 fact(s) quote a sentence that is no longer in docs/services.md: billing-api uses postgres [billing-api-uses-postgres]. The facts stay"
            ),
            "{command}: {out}"
        );
    }
    let facts = run_vg(dir.path(), &["facts"], "").out;
    assert!(
        facts.contains("[billing-api-uses-postgres] billing-api uses postgres"),
        "{facts}"
    );
}

#[test]
fn doctor_says_when_terms_without_a_kind_pile_up() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for number in 0..12 {
        add_term(&store, &format!("thing{number:02}"), None);
    }
    let out = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        out.contains("12 term(s) have no kind, for example thing00, thing01"),
        "{out}"
    );
    assert!(out.contains("vg models start"), "{out}");

    let few = make_project();
    add_term(&Store::open(few.path()), "only-one", None);
    assert!(
        !run_vg(few.path(), &["doctor"], "")
            .out
            .contains("have no kind")
    );
}

fn read_request(stream: &mut std::net::TcpStream) -> (String, String) {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let count = stream.read(&mut buffer).unwrap_or(0);
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..count]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if body.len() >= length {
            let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            return (path, body.to_owned());
        }
    }
    (String::new(), String::new())
}

fn answer_as_a_model_server(path: &str, body: &str) -> Value {
    if path.ends_with("/embeddings") {
        let request: Value = serde_json::from_str(body).unwrap();
        let rows: Vec<Value> = request["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|text| {
                let text = text.as_str().unwrap();
                let vector = if text.contains("db-") {
                    [1.0, 0.0, 0.0]
                } else if text.contains("team-") {
                    [0.0, 1.0, 0.0]
                } else {
                    [0.0, 0.0, 1.0]
                };
                json!({ "embedding": vector })
            })
            .collect();
        return json!({ "data": rows });
    }
    if path.ends_with("/chat/completions") {
        let content = if body.contains("- db-") {
            json!({ "name": "database", "description": "A store of data." })
        } else {
            json!({ "name": "team", "description": "A group of people." })
        };
        return json!({ "choices": [{ "message": { "content": content.to_string() } }] });
    }
    json!({ "data": [] })
}

fn serve_models() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let (path, body) = read_request(&mut stream);
            let answer = answer_as_a_model_server(&path, &body).to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    address
}

#[test]
fn doctor_groups_the_terms_without_a_kind_and_puts_the_kinds_on_the_review_list() {
    let dir = make_project();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        format!(
            "[model]\nbase_url = \"{}\"\ntimeout_secs = 5\n",
            serve_models()
        ),
    )
    .unwrap();
    let store = Store::open(dir.path());
    for number in 0..6 {
        add_term(&store, &format!("db-{number:02}"), None);
        add_term(&store, &format!("team-{number:02}"), None);
    }
    let out = run_vg(dir.path(), &["doctor"], "").out;
    assert!(out.contains("12 term(s) have no kind"), "{out}");
    assert!(out.contains("vg grouped them"), "{out}");
    assert!(out.contains("kind database: A store of data."), "{out}");
    assert!(out.contains("kind team: A group of people."), "{out}");

    let waiting = run_vg(dir.path(), &["review"], "").out;
    assert!(
        waiting.contains("kind database: A store of data."),
        "{waiting}"
    );
    assert!(list_kinds(dir.path()).is_empty());

    let session = json!({ "session_id": "s1", "prompt": "db-00 은 어디에 있나?" });
    let asked = run_vg(dir.path(), &["hook", "prompt"], &session.to_string()).out;
    assert!(!asked.contains("database"), "{asked}");

    assert!(run_vg(dir.path(), &["review", "approve", "--all"], "").ok);
    assert_eq!(list_kinds(dir.path()), ["database", "team"]);
}

#[test]
fn a_relation_without_a_definition_is_kept_as_a_fact_and_proposed_when_it_is_seen_again() {
    let dir = make_project();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        format!(
            "[model]\nbase_url = \"{}\"\ntimeout_secs = 5\n",
            serve_models()
        ),
    )
    .unwrap();
    let store = Store::open(dir.path());
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: KindId::make("service").unwrap(),
            label: "service".into(),
            description: "Something that runs.".into(),
        }))
        .unwrap();
    for name in ["billing-api", "auth-api", "gateway"] {
        add_term(&store, name, Some("service"));
    }
    add_fact(&store, "billing-api", "calls", "auth-api");
    assert!(run_vg(dir.path(), &["frame", "propose"], "").ok);
    let facts = run_vg(dir.path(), &["facts", "list"], "").out;
    assert!(facts.contains("billing-api calls auth-api"), "{facts}");
    assert!(
        run_vg(dir.path(), &["facts", "held"], "")
            .out
            .contains("No fact")
    );
    let once = run_vg(dir.path(), &["review"], "").out;
    assert!(once.contains("Nothing is waiting"), "{once}");

    add_fact(&store, "gateway", "calls", "auth-api");
    assert!(run_vg(dir.path(), &["frame", "propose"], "").ok);
    let twice = run_vg(dir.path(), &["review"], "").out;
    assert!(
        twice.contains("relation calls: service -> service (seen 2)"),
        "{twice}"
    );
}

#[test]
fn terms_the_two_models_judged_differently_come_below_the_kinds_with_both_answers() {
    let dir = make_project();
    let store = Store::open(dir.path());
    propose_ten_kinds(&store);
    let term = add_term(&store, "redis", None);
    store
        .save_proposal(&Proposal {
            id: ProposalId::make("kind of redis").unwrap(),
            created_at: 99,
            announced: false,
            item: ProposalItem::KindChoice {
                term,
                label: "redis".into(),
                by_embedding: Some(KindId::make("kind01").unwrap()),
                by_model: None,
            },
        })
        .unwrap();
    let out = run_vg(dir.path(), &["review"], "").out;
    let kinds = out
        .find("Proposed kinds and relation definitions:")
        .unwrap();
    let apart = out
        .find("The two models judged these differently.")
        .unwrap();
    let choice = out
        .find("11. kind of redis: the large model says none, the embedding model says kind01")
        .unwrap_or_else(|| panic!("{out}"));
    assert!(kinds < apart && apart < choice, "{out}");
    assert!(out.find("10. kind kind10").unwrap() < apart, "{out}");
}

#[test]
fn a_fact_whose_direction_is_reversed_is_held_and_listed_with_its_reason() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for kind in ["service", "team"] {
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: KindId::make(kind).unwrap(),
                label: kind.into(),
                description: format!("A {kind}."),
            }))
            .unwrap();
    }
    add_term(&store, "billing-api", Some("service"));
    add_term(&store, "payments team", Some("team"));
    let owns = RelationDefinition::make(
        "owns",
        &KindId::make("team").unwrap(),
        &KindId::make("service").unwrap(),
    )
    .unwrap();
    store
        .publish_relation_definition(&Published::wrap_original(owns))
        .unwrap();
    add_fact(&store, "billing-api", "owns", "payments team");
    let settled = run_vg(dir.path(), &["frame", "propose"], "");
    assert!(
        settled
            .out
            .contains("held back: billing-api owns payments team"),
        "{}{}",
        settled.out,
        settled.err
    );
    let held = run_vg(dir.path(), &["facts", "held"], "").out;
    assert!(
        held.contains("not published: the direction is reversed"),
        "{held}"
    );
    assert!(
        !run_vg(dir.path(), &["facts"], "")
            .out
            .contains("[billing-api-owns-payments-team]")
    );
}

#[test]
fn a_kind_the_user_names_in_the_conversation_is_proposed_and_not_approved_by_itself() {
    let dir = make_project();
    let store = make_small_graph(dir.path());

    let unknown = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "propose_kind", "kind": "database", "terms": ["mongo"] }),
    );
    assert!(
        unknown.contains("there is no term named `mongo`"),
        "{unknown}"
    );

    let proposed = call_mcp(
        dir.path(),
        "vg_review",
        &json!({
            "action": "propose_kind", "kind": "database", "terms": ["postgres"],
            "description": "A place where a service keeps its data.",
        }),
    );
    assert!(
        proposed.starts_with("Waiting in the review list"),
        "{proposed}"
    );
    assert!(list_kinds(dir.path()).is_empty());
    assert_eq!(store.load().unwrap().kinds.len(), 0);

    let list = call_mcp(dir.path(), "vg_review", &json!({ "action": "list" }));
    assert!(
        list.contains("  1. kind database: A place where a service keeps its data. e.g. postgres"),
        "{list}"
    );
    let without_words = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch" }),
    );
    assert!(without_words.starts_with("Refused."), "{without_words}");

    std::thread::sleep(Duration::from_millis(1100));
    assert!(say(dir.path(), "s1", "승인").out.is_empty());
    let done = call_mcp(
        dir.path(),
        "vg_review",
        &json!({ "action": "approve_batch", "words": "승인" }),
    );
    assert!(done.starts_with("Approved 1, rejected 0."), "{done}");
    assert_eq!(list_kinds(dir.path()), ["database"]);
}

#[test]
fn doctor_names_a_file_written_before_terms_were_renamed() {
    let dir = make_project();
    let clean = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        !clean.contains("was written before terms were renamed"),
        "{clean}"
    );

    std::fs::write(
        dir.path().join(".vg/ontology/terms.ttl"),
        "@prefix vg: <urn:vg:> .\n<urn:vg:concept:billing-api> a vg:Concept .\n",
    )
    .unwrap();
    let out = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        out.contains("terms.ttl in .vg/ontology was written before terms were renamed"),
        "{out}"
    );
    assert!(out.contains("run `vg build <documents>` again"), "{out}");
}

#[test]
fn doctor_names_a_published_fact_whose_sentence_names_one_term_only() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres", "payments team"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");
    let clean = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        !clean.contains("does not name both of their terms"),
        "{clean}"
    );

    let triple = Triple {
        subject: TermId::make("payments team").unwrap(),
        predicate: "owns".into(),
        object: TermId::make("billing-api").unwrap(),
    };
    let fact = Fact::make_from_triple(
        triple,
        "payments team owns billing-api".into(),
        make_evidence("docs/services.md", "They own billing-api."),
    )
    .unwrap();
    store
        .publish_fact(&Published::wrap_verified(
            fact,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
    let out = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        out.contains(
            "1 fact(s) quote a sentence that does not name both of their terms: payments team owns billing-api"
        ),
        "{out}"
    );
}

#[test]
fn a_prompt_that_names_only_one_plain_word_gets_no_facts() {
    let dir = make_project();
    let store = Store::open(dir.path());
    add_term(&store, "rules", None);
    add_term(&store, "vg rules retire", None);
    add_term(&store, "gateway", None);
    add_fact(&store, "vg rules retire", "removes", "rules");

    let unrelated = say(
        dir.path(),
        "s1",
        "why do the rules of the game feel unfair?",
    )
    .out;
    assert_eq!(unrelated, "");

    let named = say(dir.path(), "s2", "what does vg rules retire do?").out;
    assert!(named.contains("vg rules retire removes rules"), "{named}");

    let two_terms = say(dir.path(), "s3", "do the rules apply to the gateway?").out;
    assert!(
        two_terms.contains("vg rules retire removes rules"),
        "{two_terms}"
    );

    let asked = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "rules" }));
    assert!(asked.contains("vg rules retire removes rules"), "{asked}");
}

#[test]
fn a_short_term_inside_a_longer_named_term_is_not_looked_up() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["vg", "vg rules retire", "rules", "settings file"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "vg rules retire", "removes", "rules");
    add_fact(&store, "vg", "reads", "settings file");

    let found = call_mcp(
        dir.path(),
        "vg_lookup",
        &json!({ "text": "what does vg rules retire do?" }),
    );
    assert!(found.contains("vg rules retire removes rules"), "{found}");
    assert!(!found.contains("vg reads settings file"), "{found}");

    let short = call_mcp(
        dir.path(),
        "vg_lookup",
        &json!({ "text": "what does vg read?" }),
    );
    assert!(short.contains("vg reads settings file"), "{short}");
}

#[test]
fn a_name_with_a_hyphen_is_found_when_the_text_writes_it_with_a_space() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres", "release_notes", "docs"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");
    add_fact(&store, "release_notes", "live in", "docs");

    let spaced = call_mcp(
        dir.path(),
        "vg_lookup",
        &json!({ "text": "why is the Billing API slow, and where are the release notes?" }),
    );
    assert!(spaced.contains("billing-api uses postgres"), "{spaced}");
    assert!(spaced.contains("release_notes live in docs"), "{spaced}");
}

#[test]
fn the_prompt_hook_shows_each_fact_with_its_sentence_and_document() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");

    let out = say(dir.path(), "s1", "why is billing-api slow on postgres?").out;
    assert!(
        out.contains(
            "- fact: billing-api uses postgres (\"billing-api uses postgres.\", docs/services.md)"
        ),
        "{out}"
    );
}

#[test]
fn the_fact_of_the_most_exactly_named_term_comes_first() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["rules", "ontology file", "vg rules retire"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "ontology file", "holds", "rules");
    add_fact(&store, "vg rules retire", "removes", "rules");

    let found = call_mcp(
        dir.path(),
        "vg_lookup",
        &json!({ "text": "retire one of the rules with vg rules retire" }),
    );
    let exact = found.find("vg rules retire removes rules").expect(&found);
    let loose = found.find("ontology file holds rules").expect(&found);
    assert!(exact < loose, "{found}");
}

fn share_the_ontology(dir: &Path) {
    assert!(run_git(dir, &["add", "-f", ".vg/ontology"]).ok);
    let done = run_git(dir, &["commit", "-q", "-m", "share the ontology"]);
    assert!(done.ok, "{}", done.err);
    assert!(run_vg(dir, &["init"], "").ok);
}

fn run_git_in(dir: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

#[test]
fn a_branch_shows_the_reviewer_the_facts_it_adds_and_removes_with_their_sentences() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres", "mysql", "payments team"] {
        add_term(&store, name, None);
    }
    let old = add_fact(&store, "billing-api", "uses", "mysql");
    add_fact(&store, "payments team", "owns", "billing-api");
    run_git_in(dir.path(), &["init", "-q", "-b", "main"]);
    share_the_ontology(dir.path());
    run_git_in(dir.path(), &["add", "-A"]);
    run_git_in(dir.path(), &["commit", "-q", "-m", "facts"]);
    run_git_in(dir.path(), &["checkout", "-q", "-b", "change"]);

    add_fact(&store, "billing-api", "uses", "postgres");
    let retired = run_vg(dir.path(), &["facts", "retire", old.id.read_text()], "");
    assert!(retired.ok, "{}", retired.err);

    let out = run_vg(dir.path(), &["diff", "--base", "main"], "").out;
    assert!(out.contains("### Added facts (1)"), "{out}");
    assert!(
        out.contains(
            "- billing-api uses postgres: \"billing-api uses postgres.\" (docs/services.md)"
        ),
        "{out}"
    );
    assert!(out.contains("### Removed facts (1)"), "{out}");
    assert!(out.contains("- billing-api uses mysql"), "{out}");
    assert!(!out.contains("payments team owns billing-api"), "{out}");
}

#[test]
fn a_fact_the_user_corrects_in_the_conversation_is_no_longer_looked_up() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "mysql", "postgres"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "mysql");
    let shown = say(dir.path(), "s1", "what does billing-api store its data in?").out;
    assert!(shown.contains("billing-api uses mysql"), "{shown}");

    say(
        dir.path(),
        "s1",
        "no, billing-api uses postgres since last month",
    );
    let recorded = call_mcp(
        dir.path(),
        "vg_state",
        &json!({
            "statement": "billing-api uses postgres since last month",
            "quote": "billing-api uses postgres since last month",
            "replaces": "billing-api uses mysql",
        }),
    );
    assert!(recorded.starts_with("Published"), "{recorded}");

    let found = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "billing-api" }));
    assert!(
        found.contains("billing-api uses postgres since last month"),
        "{found}"
    );
    assert!(!found.contains("billing-api uses mysql"), "{found}");
}

#[test]
fn a_fact_can_be_replaced_by_naming_the_sentence_it_came_from() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "mysql", "postgres"] {
        add_term(&store, name, None);
    }
    let sentence = "The billing service keeps its rows in MySQL.";
    let triple = Triple {
        subject: TermId::make("billing-api").unwrap(),
        predicate: "uses".into(),
        object: TermId::make("mysql").unwrap(),
    };
    let fact = Fact::make_from_triple(
        triple,
        "billing-api uses mysql".into(),
        make_evidence("docs/services.md", sentence),
    )
    .unwrap();
    store
        .publish_fact(&Published::wrap_verified(
            fact,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
    say(dir.path(), "s1", "billing-api uses postgres now");
    let recorded = call_mcp(
        dir.path(),
        "vg_state",
        &json!({
            "statement": "billing-api uses postgres now",
            "quote": "billing-api uses postgres now",
            "replaces": sentence,
        }),
    );
    assert!(recorded.starts_with("Published"), "{recorded}");
    let found = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "billing-api" }));
    assert!(!found.contains("billing-api uses mysql"), "{found}");
}

fn add_fact_from(store: &Store, subject: &str, predicate: &str, object: &str, document: &str) {
    let triple = Triple {
        subject: TermId::make(subject).unwrap(),
        predicate: predicate.into(),
        object: TermId::make(object).unwrap(),
    };
    let statement = format!("{subject} {predicate} {object}");
    let fact = Fact::make_from_triple(
        triple,
        statement.clone(),
        make_evidence(document, &format!("{statement}.")),
    )
    .unwrap();
    store
        .publish_fact(&Published::wrap_verified(
            fact,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn make_two_answers(project: &Path) -> Store {
    let store = Store::open(project);
    add_term(&store, "billing-api", Some("service"));
    for name in ["mysql", "postgres"] {
        add_term(&store, name, Some("database"));
    }
    add_fact_from(&store, "billing-api", "uses", "mysql", "docs/old.md");
    add_fact_from(&store, "billing-api", "uses", "postgres", "docs/new.md");
    store
}

#[test]
fn two_documents_that_answer_differently_are_reported_and_the_user_chooses_one() {
    let dir = make_project();
    make_two_answers(dir.path());

    let listed = run_vg(dir.path(), &["facts", "conflicts"], "").out;
    assert!(listed.contains("[billing-api-uses-mysql]"), "{listed}");
    assert!(listed.contains("(docs/new.md)"), "{listed}");
    let doctor = run_vg(dir.path(), &["doctor"], "").out;
    assert!(
        doctor.contains("1 thing(s) have two answers in different documents"),
        "{doctor}"
    );
    let shown = say(dir.path(), "s1", "what does billing-api store its data in?").out;
    assert!(
        shown.contains(
            "two answers: \"billing-api uses mysql\" (docs/old.md) and \"billing-api uses postgres\" (docs/new.md)"
        ),
        "{shown}"
    );
    let found = call_mcp(dir.path(), "vg_lookup", &json!({ "text": "billing-api" }));
    assert!(found.contains("Ask the user which one holds"), "{found}");

    say(
        dir.path(),
        "s1",
        "postgres is the right one for billing-api",
    );
    let chosen = call_mcp(
        dir.path(),
        "vg_state",
        &json!({
            "statement": "billing-api uses postgres",
            "quote": "postgres is the right one for billing-api",
            "replaces": "billing-api uses mysql",
        }),
    );
    assert!(chosen.starts_with("Kept"), "{chosen}");

    let after = run_vg(dir.path(), &["facts", "conflicts"], "").out;
    assert!(
        after.contains("No two documents give different answers"),
        "{after}"
    );
    let facts = run_vg(dir.path(), &["facts", "list"], "").out;
    assert!(facts.contains("billing-api uses postgres"), "{facts}");
    assert!(!facts.contains("billing-api uses mysql"), "{facts}");
    let later = say(dir.path(), "s2", "what does billing-api store its data in?").out;
    assert!(!later.contains("two answers"), "{later}");
}

#[test]
fn a_branch_whose_fact_differs_from_a_fact_of_main_says_so_to_the_reviewer() {
    let dir = make_project();
    let store = Store::open(dir.path());
    add_term(&store, "billing-api", Some("service"));
    for name in ["mysql", "postgres"] {
        add_term(&store, name, Some("database"));
    }
    add_fact_from(&store, "billing-api", "uses", "mysql", "docs/old.md");
    run_git_in(dir.path(), &["init", "-q", "-b", "main"]);
    share_the_ontology(dir.path());
    run_git_in(dir.path(), &["add", "-A"]);
    run_git_in(dir.path(), &["commit", "-q", "-m", "facts"]);
    run_git_in(dir.path(), &["checkout", "-q", "-b", "change"]);
    add_fact_from(&store, "billing-api", "uses", "postgres", "docs/new.md");

    let out = run_vg(dir.path(), &["diff", "--base", "main"], "").out;
    assert!(
        out.contains("### Two answers after this branch (1)"),
        "{out}"
    );
    assert!(
        out.contains(
            "- \"billing-api uses mysql\" (docs/old.md) and \"billing-api uses postgres\" (docs/new.md)"
        ),
        "{out}"
    );
    let verify = run_vg(dir.path(), &["verify", "--base", "main"], "");
    assert!(verify.ok, "{}", verify.err);
    assert!(
        verify.out.contains("two answers in different documents"),
        "{}",
        verify.out
    );
}

#[test]
fn two_answers_the_user_says_both_hold_are_not_reported_again() {
    let dir = make_project();
    make_two_answers(dir.path());

    let unsaid = call_mcp(
        dir.path(),
        "vg_state",
        &json!({
            "statement": "billing-api uses mysql",
            "quote": "both are in use",
            "holds_with": "billing-api uses postgres",
        }),
    );
    assert!(unsaid.contains("not in what the user wrote"), "{unsaid}");

    say(dir.path(), "s1", "both are in use during the migration");
    let kept = call_mcp(
        dir.path(),
        "vg_state",
        &json!({
            "statement": "billing-api uses mysql",
            "quote": "both are in use",
            "holds_with": "billing-api uses postgres",
        }),
    );
    assert!(kept.starts_with("Recorded that"), "{kept}");
    let after = run_vg(dir.path(), &["facts", "conflicts"], "").out;
    assert!(
        after.contains("No two documents give different answers"),
        "{after}"
    );
    let facts = run_vg(dir.path(), &["facts", "list"], "").out;
    assert!(facts.contains("billing-api uses mysql"), "{facts}");
    assert!(facts.contains("billing-api uses postgres"), "{facts}");
}

#[test]
fn keep_both_in_the_terminal_ends_the_report_and_refuses_facts_that_do_not_differ() {
    let dir = make_project();
    let store = make_two_answers(dir.path());
    add_term(&store, "redis", Some("database"));
    add_term(&store, "ledger-api", Some("service"));
    add_fact_from(&store, "ledger-api", "uses", "redis", "docs/old.md");

    let wrong = run_vg(
        dir.path(),
        &[
            "facts",
            "keep-both",
            "billing-api-uses-mysql",
            "ledger-api-uses-redis",
        ],
        "",
    );
    assert!(!wrong.ok);
    assert!(wrong.err.contains("does not show"), "{}", wrong.err);

    let kept = run_vg(
        dir.path(),
        &[
            "facts",
            "keep-both",
            "billing-api-uses-mysql",
            "billing-api-uses-postgres",
        ],
        "",
    );
    assert!(kept.ok, "{}", kept.err);
    let doctor = run_vg(dir.path(), &["doctor"], "").out;
    assert!(!doctor.contains("two answers"), "{doctor}");
}

#[test]
fn a_relation_one_document_gives_twice_is_not_reported_as_two_answers() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "ledger-api", "auth-api", "report-api"] {
        add_term(&store, name, Some("service"));
    }
    add_term(&store, "feature flags", None);
    add_term(&store, "launch darkly", None);
    add_fact_from(&store, "ledger-api", "calls", "auth-api", "docs/old.md");
    add_fact_from(&store, "ledger-api", "calls", "report-api", "docs/old.md");
    add_fact_from(&store, "billing-api", "calls", "auth-api", "docs/old.md");
    add_fact_from(&store, "billing-api", "calls", "ledger-api", "docs/new.md");
    add_fact_from(
        &store,
        "billing-api",
        "uses",
        "feature flags",
        "docs/old.md",
    );
    add_fact_from(
        &store,
        "billing-api",
        "uses",
        "launch darkly",
        "docs/new.md",
    );

    let listed = run_vg(dir.path(), &["facts", "conflicts"], "").out;
    assert!(
        listed.contains("No two documents give different answers"),
        "{listed}"
    );
    let shown = say(dir.path(), "s1", "what does billing-api call?").out;
    assert!(shown.contains("billing-api calls"), "{shown}");
    assert!(!shown.contains("two answers"), "{shown}");
}

fn stop(project: &Path, session: &str) -> String {
    let input = json!({ "session_id": session, "stop_hook_active": false });
    run_vg(project, &["hook", "stop"], &input.to_string()).out
}

fn make_one_fact(project: &Path) {
    let store = Store::open(project);
    for name in ["billing-api", "mysql", "postgres"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "mysql");
}

#[test]
fn a_correction_claude_did_not_record_is_brought_up_once_when_the_turn_ends() {
    let dir = make_project();
    make_one_fact(dir.path());

    let shown = say(
        dir.path(),
        "s1",
        "no, billing-api uses postgres since last month",
    )
    .out;
    assert!(shown.contains("billing-api uses mysql"), "{shown}");
    assert!(
        shown.contains("If this prompt corrects a fact above"),
        "{shown}"
    );

    let reminder = stop(dir.path(), "s1");
    assert!(reminder.contains("\"decision\":\"block\""), "{reminder}");
    assert!(
        reminder.contains("may correct a fact vg showed"),
        "{reminder}"
    );
    assert!(
        reminder.contains("no, billing-api uses postgres since last month"),
        "{reminder}"
    );
    assert_eq!(stop(dir.path(), "s1"), "");
}

#[test]
fn a_correction_claude_recorded_brings_no_reminder() {
    let dir = make_project();
    make_one_fact(dir.path());
    say(
        dir.path(),
        "s1",
        "no, billing-api uses postgres since last month",
    );
    let call = json!({
        "session_id": "s1",
        "tool_name": "mcp__vg__vg_state",
        "tool_input": { "statement": "billing-api uses postgres", "quote": "billing-api uses postgres" },
    });
    run_vg(dir.path(), &["hook", "pre-tool"], &call.to_string());
    assert_eq!(stop(dir.path(), "s1"), "");
}

#[test]
fn a_convention_the_user_states_is_brought_up_and_ordinary_prompts_are_not() {
    let dir = make_project();
    make_one_fact(dir.path());

    say(dir.path(), "s1", "우리는 npm 말고 pnpm을 써");
    let reminder = stop(dir.path(), "s1");
    assert!(
        reminder.contains("may state a rule or fact of the project"),
        "{reminder}"
    );

    say(dir.path(), "s2", "billing-api의 테스트를 돌려 줘");
    assert_eq!(stop(dir.path(), "s2"), "");
    say(dir.path(), "s3", "no, run the other test");
    assert_eq!(stop(dir.path(), "s3"), "");
    say(dir.path(), "s4", "우리는 어떤 패키지 관리자를 써?");
    assert_eq!(stop(dir.path(), "s4"), "");
    let question = say(
        dir.path(),
        "s5",
        "아니, billing-api는 mysql을 쓰는 거 아니야?",
    )
    .out;
    assert!(!question.contains("If this prompt corrects"), "{question}");
    assert_eq!(stop(dir.path(), "s5"), "");
}

#[test]
fn the_reminder_stops_after_three_in_a_session_and_can_be_turned_off() {
    let dir = make_project();
    make_one_fact(dir.path());
    for number in 1..=3 {
        say(
            dir.path(),
            "s1",
            &format!("우리는 규칙 {number}번을 지킨다"),
        );
        assert!(stop(dir.path(), "s1").contains("decision"));
    }
    say(dir.path(), "s1", "우리는 규칙 4번을 지킨다");
    assert_eq!(stop(dir.path(), "s1"), "");

    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[hooks]\nremind_to_record = false\n",
    )
    .unwrap();
    say(dir.path(), "s2", "우리는 규칙 5번을 지킨다");
    assert_eq!(stop(dir.path(), "s2"), "");
}

#[test]
fn setup_for_codex_writes_its_hooks_and_server_and_keeps_what_was_there() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join(".codex")).unwrap();
    std::fs::write(
        dir.path().join(".codex/config.toml"),
        "model = \"gpt-5\"\n\n[mcp_servers.other]\ncommand = \"other\"",
    )
    .unwrap();

    for _ in 0..2 {
        let done = run_vg(dir.path(), &["setup", "--codex"], "");
        assert!(done.ok, "{}", done.err);
    }
    let config = std::fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(config.starts_with("model = \"gpt-5\""), "{config}");
    assert!(config.contains("[mcp_servers.other]"), "{config}");
    assert_eq!(config.matches("[mcp_servers.vg]").count(), 1, "{config}");
    assert!(
        config.ends_with("[mcp_servers.vg]\ncommand = \"vg\"\nargs = [\"mcp\"]\n"),
        "{config}"
    );
    let hooks: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".codex/hooks.json")).unwrap(),
    )
    .unwrap();
    for event in ["SessionStart", "UserPromptSubmit", "PreToolUse", "Stop"] {
        assert_eq!(
            hooks["hooks"][event].as_array().unwrap().len(),
            1,
            "{event}"
        );
    }
    assert!(
        hooks["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("vg hook pre-tool")
    );
}

#[test]
fn a_patch_of_codex_brings_the_facts_of_the_part_it_changes() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");
    let input = json!({
        "session_id": "c1",
        "turn_id": "t1",
        "hook_event_name": "PreToolUse",
        "tool_name": "apply_patch",
        "tool_use_id": "u1",
        "tool_input": {
            "command": "*** Begin Patch\n*** Update File: services/billing-api/db.py\n@@\n-x = 1\n+x = 2\n*** End Patch"
        },
    });
    let out = run_vg(dir.path(), &["hook", "pre-tool"], &input.to_string()).out;
    assert!(out.contains("billing-api uses postgres"), "{out}");
    assert!(out.contains("additionalContext"), "{out}");
    assert!(!out.contains("permissionDecision"), "{out}");
}

fn change_file(project: &Path, session: &str, path: &str) -> String {
    let input = json!({
        "session_id": session,
        "tool_name": "Edit",
        "tool_input": { "file_path": path, "old_string": "a", "new_string": "b" },
    });
    run_vg(project, &["hook", "pre-tool"], &input.to_string()).out
}

#[test]
fn reading_or_changing_a_file_of_a_named_part_brings_its_facts_once_per_session() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres", "docs"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");
    add_fact(&store, "docs", "describe", "billing-api");

    let first = change_file(dir.path(), "s1", "services/billing-api/src/main.rs");
    assert!(
        first.contains("What the project knows about this file"),
        "{first}"
    );
    assert!(first.contains("billing-api uses postgres"), "{first}");
    assert!(first.contains("additionalContext"), "{first}");
    assert!(!first.contains("permissionDecision"), "{first}");

    let again = change_file(dir.path(), "s1", "services/billing-api/src/lib.rs");
    assert_eq!(again, "");
    let other_session = change_file(dir.path(), "s2", "services/billing-api/src/lib.rs");
    assert!(other_session.contains("billing-api uses postgres"));

    let plain = change_file(dir.path(), "s3", "docs/readme.md");
    assert_eq!(plain, "");
    let unrelated = change_file(dir.path(), "s3", "src/main.rs");
    assert_eq!(unrelated, "");

    let read = json!({
        "session_id": "s4",
        "tool_name": "Read",
        "tool_input": { "file_path": "services/billing-api/src/main.rs" },
    });
    let on_read = run_vg(dir.path(), &["hook", "pre-tool"], &read.to_string()).out;
    assert!(on_read.contains("billing-api uses postgres"), "{on_read}");
    assert_eq!(
        change_file(dir.path(), "s4", "services/billing-api/src/main.rs"),
        ""
    );
}

#[test]
fn setup_for_cursor_writes_its_hooks_and_server_and_keeps_what_was_there() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join(".cursor")).unwrap();
    std::fs::write(
        dir.path().join(".cursor/hooks.json"),
        json!({ "version": 1, "hooks": { "stop": [{ "command": "./audit.sh" }] } }).to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".cursor/mcp.json"),
        json!({ "mcpServers": { "other": { "command": "other" } } }).to_string(),
    )
    .unwrap();

    for _ in 0..2 {
        let done = run_vg(dir.path(), &["setup", "--cursor"], "");
        assert!(done.ok, "{}", done.err);
    }
    let hooks: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".cursor/hooks.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(hooks["version"], 1);
    for (event, kind) in [
        ("sessionStart", "session-start"),
        ("beforeSubmitPrompt", "prompt"),
        ("preToolUse", "pre-tool"),
        ("postToolUse", "post-tool"),
    ] {
        let entries = hooks["hooks"][event].as_array().unwrap();
        assert_eq!(entries.len(), 1, "{event}");
        let command = entries[0]["command"].as_str().unwrap();
        assert!(
            command.contains(&format!("vg hook {kind} --cursor")),
            "{command}"
        );
    }
    let stops = hooks["hooks"]["stop"].as_array().unwrap();
    assert_eq!(stops.len(), 2, "{stops:?}");
    assert_eq!(stops[0]["command"], "./audit.sh");
    assert!(
        hooks["hooks"]["preToolUse"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("|| echo '{\"permission\":\"allow\"}'")
    );

    let mcp: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".cursor/mcp.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(mcp["mcpServers"]["other"]["command"], "other");
    assert_eq!(
        mcp["mcpServers"]["vg"],
        json!({ "type": "stdio", "command": "vg", "args": ["mcp"] })
    );
}

fn run_cursor_hook(project: &Path, kind: &str, fields: Value) -> Value {
    let mut input = json!({
        "conversation_id": "k1",
        "cursor_version": "3.0.0",
        "workspace_roots": [project],
    });
    for (name, value) in fields.as_object().unwrap() {
        input[name] = value.clone();
    }
    let out = run_vg(project, &["hook", kind, "--cursor"], &input.to_string()).out;
    serde_json::from_str(&out).unwrap()
}

#[test]
fn cursor_gets_the_facts_for_a_prompt_and_a_file_after_a_tool_call_and_only_once() {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "postgres", "ledger-api", "redis"] {
        add_term(&store, name, None);
    }
    add_fact(&store, "billing-api", "uses", "postgres");
    add_fact(&store, "ledger-api", "uses", "redis");

    let said = run_cursor_hook(
        dir.path(),
        "prompt",
        json!({ "prompt": "billing-api를 고치려고 해" }),
    );
    assert_eq!(said, json!({ "continue": true }));

    let read = json!({
        "tool_name": "Read",
        "tool_input": { "file_path": "services/ledger-api/db.py" },
    });
    let before = run_cursor_hook(dir.path(), "pre-tool", read.clone());
    assert_eq!(before, json!({ "permission": "allow" }));

    let after = run_cursor_hook(dir.path(), "post-tool", read.clone());
    let context = after["additional_context"].as_str().unwrap();
    assert!(context.contains("relates to this prompt"), "{context}");
    assert!(context.contains("billing-api uses postgres"), "{context}");
    assert!(context.contains("knows about this file"), "{context}");
    assert!(context.contains("ledger-api uses redis"), "{context}");

    assert_eq!(run_cursor_hook(dir.path(), "post-tool", read), json!({}));
}

#[test]
fn cursor_gets_a_waiting_list_as_a_follow_up_once_and_not_inside_a_follow_up() {
    let dir = make_project();
    make_one_fact(dir.path());
    let said = run_cursor_hook(
        dir.path(),
        "prompt",
        json!({ "prompt": "no, billing-api uses postgres since last month" }),
    );
    assert_eq!(said, json!({ "continue": true }));

    let inside = run_cursor_hook(
        dir.path(),
        "stop",
        json!({ "status": "completed", "loop_count": 1 }),
    );
    assert_eq!(inside, json!({}));

    let first = run_cursor_hook(
        dir.path(),
        "stop",
        json!({ "status": "completed", "loop_count": 0 }),
    );
    let message = first["followup_message"].as_str().unwrap();
    assert!(
        message.contains("may correct a fact vg showed"),
        "{message}"
    );

    let second = run_cursor_hook(
        dir.path(),
        "stop",
        json!({ "status": "completed", "loop_count": 0 }),
    );
    assert_eq!(second, json!({}));
}

#[test]
fn a_person_says_in_the_terminal_that_one_fact_replaces_another_and_claude_stops_hearing_the_old_one()
 {
    let dir = make_project();
    let store = make_small_graph(dir.path());
    add_term(&store, "mysql", None);
    add_fact(&store, "billing-api", "uses", "mysql");
    let before = say(dir.path(), "s1", "billing-api의 저장소를 바꾸자").out;
    assert!(before.contains("billing-api uses mysql"), "{before}");
    assert!(before.contains("billing-api uses postgres"), "{before}");

    let unknown = run_vg(
        dir.path(),
        &[
            "facts",
            "replace",
            "billing-api uses oracle",
            "--with",
            "billing-api uses postgres",
        ],
        "",
    );
    assert!(!unknown.ok);
    assert!(unknown.err.contains("no published fact"), "{}", unknown.err);

    let replaced = run_vg(
        dir.path(),
        &[
            "facts",
            "replace",
            "billing-api-uses-mysql",
            "--with",
            "billing-api uses postgres",
        ],
        "",
    );
    assert!(replaced.ok, "{}", replaced.err);
    assert!(
        replaced
            .out
            .contains("\"billing-api uses postgres\" replaces \"billing-api uses mysql\""),
        "{}",
        replaced.out
    );

    let after = say(dir.path(), "s2", "billing-api의 저장소를 바꾸자").out;
    assert!(!after.contains("billing-api uses mysql"), "{after}");
    assert!(after.contains("billing-api uses postgres"), "{after}");
    let listed = run_vg(dir.path(), &["facts"], "").out;
    assert!(
        listed.contains("replaces billing-api-uses-mysql"),
        "{listed}"
    );
    assert!(listed.contains(", replaced\n"), "{listed}");
    let judged = store.read_judgments().unwrap();
    assert!(
        judged
            .iter()
            .any(|judgment| judgment.action == "replace_fact"
                && judgment.target == "billing-api-uses-postgres"
                && judgment.details["replaces"] == "billing-api-uses-mysql")
    );

    let twice = run_vg(
        dir.path(),
        &[
            "facts",
            "replace",
            "billing-api-uses-mysql",
            "--with",
            "billing-api uses postgres",
        ],
        "",
    );
    assert!(!twice.ok);
    let backwards = run_vg(
        dir.path(),
        &[
            "facts",
            "replace",
            "billing-api uses postgres",
            "--with",
            "billing-api-uses-mysql",
        ],
        "",
    );
    assert!(!backwards.ok);
    assert!(
        backwards.err.contains("Take that back first"),
        "{}",
        backwards.err
    );
}
