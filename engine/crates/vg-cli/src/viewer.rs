use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use serde_json::{Value, json};
use vg_build::{Correction, Recorded};
use vg_model::{Approver, Evidence, Fact, HeldFact, KindId, Source};
use vg_store::{FrameVerdict, Ontology, Snapshot, Store};

use crate::project;

const PAGE: &str = include_str!("../viewer/page.html");
const STYLE: &str = include_str!("../viewer/style.css");
const SCRIPTS: [&str; 5] = [
    include_str!("../viewer/model.js"),
    include_str!("../viewer/graph.js"),
    include_str!("../viewer/panels.js"),
    include_str!("../viewer/edit.js"),
    include_str!("../viewer/app.js"),
];
const IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);
const REQUEST_LIMIT: usize = 1024 * 1024;

struct Documents<'a> {
    folder: &'a Path,
    texts: BTreeMap<String, Option<String>>,
}

impl Documents<'_> {
    fn has_quote(&mut self, evidence: &Evidence) -> bool {
        let Source::Document { path } = &evidence.source else {
            return true;
        };
        if path.is_empty() || evidence.quote.is_empty() {
            return true;
        }
        let folder = self.folder;
        self.texts
            .entry(path.clone())
            .or_insert_with(|| {
                std::fs::read_to_string(folder.join(path))
                    .ok()
                    .map(|text| crate::graph::squash(&text))
            })
            .as_ref()
            .is_some_and(|text| text.contains(&crate::graph::squash(&evidence.quote)))
    }

    fn quote(&mut self, evidence: &Evidence) -> Value {
        json!({
            "document": evidence.source.label(),
            "quote": evidence.quote,
            "verified": self.has_quote(evidence),
        })
    }
}

fn kind_label(ontology: &Ontology, id: Option<&KindId>) -> Value {
    id.and_then(|id| ontology.kinds.iter().find(|kind| &kind.id == id))
        .map_or(Value::Null, |kind| Value::String(kind.label.clone()))
}

fn checks(ontology: &Ontology, fact: &Fact, held: Option<&HeldFact>) -> Value {
    if let Some(held) = held {
        return if held.reversed {
            json!({ "direction": false })
        } else {
            json!({ "kinds_fit": false })
        };
    }
    match fact
        .triple
        .as_ref()
        .map(|triple| ontology.frame_verdict(triple))
    {
        Some(FrameVerdict::Fits) => json!({ "kinds_fit": true, "direction": true }),
        _ => json!({}),
    }
}

fn relationship(
    ontology: &Ontology,
    documents: &mut Documents<'_>,
    superseded: &[vg_model::FactId],
    fact: &Fact,
    held: Option<&HeldFact>,
) -> Option<Value> {
    let triple = fact.triple.as_ref()?;
    Some(json!({
        "id": fact.id.as_str(),
        "source": ontology.label_of(&triple.subject),
        "predicate": triple.predicate,
        "target": ontology.label_of(&triple.object),
        "decision": if held.is_some() { "review" } else { "accepted" },
        "reason": held.map(|held| held.reason.clone()),
        "corrected": fact.confirmed.then_some("confirmed"),
        "valid_from": fact.valid_from,
        "supersedes": fact.supersedes.as_ref().map(ToString::to_string),
        "superseded": superseded.contains(&fact.id),
        "checks": checks(ontology, fact, held),
        "evidence": [documents.quote(&fact.evidence)],
    }))
}

pub(crate) fn graph(store: &Store) -> anyhow::Result<Value> {
    let ontology = store.load()?;
    let held = store.held_facts()?;
    let folder = store.root().parent().unwrap_or(store.root()).to_owned();
    let mut documents = Documents {
        folder: &folder,
        texts: BTreeMap::new(),
    };
    let entities: Vec<Value> = ontology
        .concepts
        .iter()
        .map(|concept| {
            let evidence: Vec<Value> = concept
                .evidence
                .iter()
                .map(|evidence| documents.quote(evidence))
                .collect();
            json!({
                "id": concept.id.as_str(),
                "name": concept.label,
                "kind": kind_label(&ontology, concept.kind.as_ref()),
                "aliases": concept.aliases,
                "decision": "accepted",
                "evidence": evidence,
            })
        })
        .collect();
    let superseded = ontology.superseded();
    let mut relationships = Vec::new();
    let mut statements = Vec::new();
    for fact in &ontology.facts {
        match relationship(&ontology, &mut documents, &superseded, fact, None) {
            Some(edge) => relationships.push(edge),
            None => statements.push(json!({
                "statement": fact.statement,
                "quote": fact.evidence.quote,
                "document": fact.evidence.source.label(),
            })),
        }
    }
    for entry in &held {
        relationships.extend(relationship(
            &ontology,
            &mut documents,
            &superseded,
            &entry.fact,
            Some(entry),
        ));
    }
    let kinds: Vec<Value> = ontology
        .kinds
        .iter()
        .map(|kind| json!({ "name": kind.label, "description": kind.description }))
        .collect();
    let definitions: Vec<Value> = ontology
        .relation_defs
        .iter()
        .map(|definition| {
            json!({
                "predicate": definition.predicate,
                "from": kind_label(&ontology, Some(&definition.from)),
                "to": kind_label(&ontology, Some(&definition.to)),
            })
        })
        .collect();
    let title = folder.file_name().map_or_else(
        || "project".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    Ok(json!({
        "title": title,
        "entities": entities,
        "relationships": relationships,
        "statements": statements,
        "kinds": kinds,
        "definitions": definitions,
    }))
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn page(graph: &Value) -> String {
    let title = graph["title"].as_str().unwrap_or("project");
    let payload = graph.to_string().replace('<', "\\u003c");
    PAGE.replace("__TITLE__", &escape_html(title))
        .replace("__STYLE__", STYLE)
        .replace("__SCRIPT__", &SCRIPTS.join("\n"))
        .replace("__DATA__", &payload)
}

fn open_in_browser(target: &str) {
    if let Err(err) = std::process::Command::new("open").arg(target).status() {
        eprintln!("vg: the browser was not opened: {err}");
    }
}

pub(crate) fn view(
    explicit: Option<&Path>,
    out: Option<PathBuf>,
    open: bool,
) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let path = out.unwrap_or_else(|| store.cache_path("graph.html"));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    std::fs::write(&path, page(&graph(&store)?))
        .with_context(|| format!("cannot write {}", path.display()))?;
    println!(
        "Wrote {}. It only shows the graph. To correct it run `vg review open`.",
        path.display()
    );
    if open {
        open_in_browser(&path.display().to_string());
    }
    Ok(())
}

struct Applied {
    id: u64,
    correction: Correction,
    recorded: Vec<Recorded>,
    before: Snapshot,
}

struct Session<'a> {
    store: &'a Store,
    token: String,
    port: u16,
    applied: Vec<Applied>,
    next_id: u64,
}

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

struct Response {
    status: u16,
    content_type: &'static str,
    body: String,
}

impl Response {
    fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: body.to_string(),
        }
    }

    fn refusal(status: u16, error: &str) -> Self {
        Self::json(status, &json!({ "error": error }))
    }
}

fn read_request(stream: &TcpStream) -> anyhow::Result<Request> {
    let mut reader = BufReader::new(stream.take(REQUEST_LIMIT as u64));
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().context("no method")?.to_owned();
    let path = parts.next().context("no path")?.to_owned();
    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_lowercase(), value.trim().to_owned());
        }
    }
    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    anyhow::ensure!(length <= REQUEST_LIMIT, "the request is too large");
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

fn write_response(mut stream: &TcpStream, response: &Response) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        response.status,
        response.content_type,
        response.body.len(),
        response.body
    )
}

impl Session<'_> {
    fn is_local(&self, request: &Request) -> bool {
        let host = request.headers.get("host").map(String::as_str);
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ]
        .iter()
        .any(|allowed| host == Some(allowed.as_str()))
    }

    fn has_token(&self, request: &Request) -> bool {
        request.headers.get("x-token") == Some(&self.token)
    }

    fn editable_graph(&self) -> anyhow::Result<Value> {
        let mut graph = graph(self.store)?;
        let kinds: Vec<Value> = graph["kinds"]
            .as_array()
            .map(|kinds| kinds.iter().map(|kind| kind["name"].clone()).collect())
            .unwrap_or_default();
        let corrections: Vec<Value> = self
            .applied
            .iter()
            .map(|applied| {
                let mut entry = serde_json::to_value(&applied.correction).unwrap_or_default();
                entry["id"] = json!(applied.id);
                entry
            })
            .collect();
        graph["edit"] = json!({ "token": self.token, "kinds": kinds });
        graph["corrections"] = Value::Array(corrections);
        Ok(graph)
    }

    fn apply(&mut self, body: &[u8]) -> anyhow::Result<Response> {
        let correction: Correction = match serde_json::from_slice(body) {
            Ok(correction) => correction,
            Err(err) => return Ok(Response::refusal(400, &format!("not a correction: {err}"))),
        };
        let before = self.store.snapshot()?;
        match vg_build::correct(self.store, &correction, Approver::Viewer) {
            Ok(recorded) => {
                self.next_id += 1;
                self.applied.push(Applied {
                    id: self.next_id,
                    correction,
                    recorded,
                    before,
                });
                Ok(Response::json(200, &self.editable_graph()?))
            }
            Err(err) => {
                self.store.restore(&before)?;
                Ok(Response::refusal(400, &err.to_string()))
            }
        }
    }

    fn take_back(&mut self, id: &str) -> anyhow::Result<Response> {
        let Some(position) = self
            .applied
            .iter()
            .position(|applied| applied.id.to_string() == id)
        else {
            return Ok(Response::refusal(404, "no such correction in this review"));
        };
        if position + 1 != self.applied.len() {
            return Ok(Response::json(
                409,
                &json!({ "error": "later corrections build on this one", "refused": true }),
            ));
        }
        let applied = self.applied.remove(position);
        self.store.restore(&applied.before)?;
        vg_build::undo(self.store, &applied.recorded, Approver::Viewer)?;
        Ok(Response::json(200, &self.editable_graph()?))
    }

    fn answer(&mut self, request: &Request) -> anyhow::Result<Response> {
        if !self.is_local(request) {
            return Ok(Response::refusal(403, "this address is not served"));
        }
        let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        match (request.method.as_str(), path) {
            ("GET", "/") => {
                if query != format!("t={}", self.token) {
                    return Ok(Response::refusal(
                        403,
                        "open the address `vg review open` printed",
                    ));
                }
                Ok(Response {
                    status: 200,
                    content_type: "text/html; charset=utf-8",
                    body: page(&self.editable_graph()?),
                })
            }
            _ if !self.has_token(request) => Ok(Response::refusal(403, "the token is missing")),
            ("POST", "/corrections") => self.apply(&request.body),
            ("DELETE", path) => match path.strip_prefix("/corrections/") {
                Some(id) => self.take_back(id),
                None => Ok(Response::refusal(404, "not found")),
            },
            _ => Ok(Response::refusal(404, "not found")),
        }
    }
}

fn new_token() -> anyhow::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .context("cannot read random bytes")?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn watch_for_enter() -> Arc<AtomicBool> {
    let finished = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&finished);
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        flag.store(true, Ordering::SeqCst);
    });
    finished
}

pub(crate) fn review(explicit: Option<&Path>, port: u16, no_browser: bool) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).context("cannot open a local port")?;
    listener.set_nonblocking(true)?;
    let mut session = Session {
        store: &store,
        token: new_token()?,
        port: listener.local_addr()?.port(),
        applied: Vec::new(),
        next_id: 0,
    };
    let address = format!("http://127.0.0.1:{}/?t={}", session.port, session.token);
    println!("Review the graph at {address}");
    println!("Only this computer can open it. Press Enter here when you are done.");
    std::io::stdout().flush()?;
    if !no_browser {
        open_in_browser(&address);
    }
    let finished = watch_for_enter();
    let mut last_request = Instant::now();
    while !finished.load(Ordering::SeqCst) && last_request.elapsed() < IDLE_LIMIT {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
            Err(err) => return Err(err).context("the local port stopped answering"),
        };
        last_request = Instant::now();
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let response = match read_request(&stream) {
            Ok(request) => session
                .answer(&request)
                .unwrap_or_else(|err| Response::refusal(400, &err.to_string())),
            Err(err) => Response::refusal(400, &err.to_string()),
        };
        let _ = write_response(&stream, &response);
    }
    println!(
        "Review closed. {} correction(s) were saved.",
        session.applied.len()
    );
    Ok(())
}
