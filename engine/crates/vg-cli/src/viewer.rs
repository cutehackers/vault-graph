use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vg_build::{Correction, Recorded};
use vg_model::{Approver, Evidence, Fact, HeldFact, KindId, Source};
use vg_store::{FrameVerdict, Ontology, Snapshot, Store};
use vg_verify::{FrameFit, NewLinkReview, ReviewLine};

use vg_build::NewLinkAnswer;

use crate::new_links::{
    draft_spec_blocks, format_pair, reopen_new_link, review_new_links, scan_new_links,
};
use crate::project;

const PAGE: &str = include_str!("../viewer/page.html");
const STYLE: &str = include_str!("../viewer/style.css");
const SCRIPTS: [&str; 6] = [
    include_str!("../viewer/model.js"),
    include_str!("../viewer/graph.js"),
    include_str!("../viewer/panels.js"),
    include_str!("../viewer/edit.js"),
    include_str!("../viewer/links.js"),
    include_str!("../viewer/app.js"),
];
const IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);
const REVIEW_FILE: &str = "review.json";
const CORRECTIONS_KEPT: usize = 30;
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

    fn describe_quote(&mut self, evidence: &Evidence) -> Value {
        json!({
            "document": evidence.source.label(),
            "quote": evidence.quote,
            "verified": self.has_quote(evidence),
        })
    }
}

fn find_kind_label(ontology: &Ontology, id: Option<&KindId>) -> Value {
    id.and_then(|id| ontology.kinds.iter().find(|kind| &kind.id == id))
        .map_or(Value::Null, |kind| Value::String(kind.label.clone()))
}

fn describe_frame_checks(ontology: &Ontology, fact: &Fact, held: Option<&HeldFact>) -> Value {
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
        .map(|triple| ontology.check_against_frame(triple))
    {
        Some(FrameVerdict::Fits) => json!({ "kinds_fit": true, "direction": true }),
        _ => json!({}),
    }
}

fn describe_fact(
    ontology: &Ontology,
    documents: &mut Documents<'_>,
    superseded: &[vg_model::FactId],
    fact: &Fact,
    held: Option<&HeldFact>,
) -> Option<Value> {
    let triple = fact.triple.as_ref()?;
    Some(json!({
        "id": fact.id.read_text(),
        "subject": ontology.label_of(&triple.subject),
        "predicate": triple.predicate,
        "object": ontology.label_of(&triple.object),
        "state": if held.is_some() { "held" } else { "published" },
        "reason": held.map(|held| held.reason.clone()),
        "confirmed": fact.confirmed,
        "valid_from": fact.valid_from,
        "supersedes": fact.supersedes.as_ref().map(ToString::to_string),
        "superseded": superseded.contains(&fact.id),
        "checks": describe_frame_checks(ontology, fact, held),
        "evidence": [documents.describe_quote(&fact.evidence)],
    }))
}

pub(crate) fn describe_graph(store: &Store) -> anyhow::Result<Value> {
    let ontology = store.load()?;
    let held = store.list_held_facts()?;
    let folder = store
        .locate_root()
        .parent()
        .unwrap_or(store.locate_root())
        .to_owned();
    let mut documents = Documents {
        folder: &folder,
        texts: BTreeMap::new(),
    };
    let terms: Vec<Value> = ontology
        .list_active_entities()
        .map(|entity| {
            let evidence = vec![documents.describe_quote(&entity.evidence)];
            json!({
                "id": entity.id.read_text(),
                "name": entity.label,
                "kind": find_kind_label(&ontology, entity.kinds.first()),
                "kinds": entity.kinds.iter().map(|kind| find_kind_label(&ontology, Some(kind))).collect::<Vec<_>>(),
                "aliases": entity.aliases,
                "anchors": entity.anchors,
                "evidence": evidence,
            })
        })
        .collect();
    let superseded = ontology.list_superseded();
    let mut facts = Vec::new();
    let mut statements = Vec::new();
    for fact in &ontology.facts {
        match describe_fact(&ontology, &mut documents, &superseded, fact, None) {
            Some(shown) => facts.push(shown),
            None => statements.push(json!({
                "statement": fact.statement,
                "quote": fact.evidence.quote,
                "document": fact.evidence.source.label(),
            })),
        }
    }
    for entry in &held {
        facts.extend(describe_fact(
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
        .map(|kind| {
            json!({
                "name": kind.label,
                "parent": find_kind_label(&ontology, kind.parent.as_ref()),
                "description": kind.description,
            })
        })
        .collect();
    let relation_definitions: Vec<Value> = ontology
        .relation_schemas
        .iter()
        .map(|definition| {
            json!({
                "predicate": definition.predicate,
                "from": find_kind_label(&ontology, Some(&definition.from)),
                "to": find_kind_label(&ontology, Some(&definition.to)),
                "inverse": definition.inverse,
                "forbidden": definition.forbidden,
                "description": definition.description,
            })
        })
        .collect();
    let title = folder.file_name().map_or_else(
        || "project".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    Ok(json!({
        "title": title,
        "terms": terms,
        "facts": facts,
        "statements": statements,
        "kinds": kinds,
        "relation_definitions": relation_definitions,
    }))
}

fn read_frame_key(frame: FrameFit) -> &'static str {
    match frame {
        FrameFit::Outside => "outside",
        FrameFit::Unchecked => "unchecked",
        FrameFit::Inside => "inside",
        FrameFit::LowPriority => "low_priority",
    }
}

fn describe_pair(from: &str, to: &str) -> Value {
    json!({ "from": from, "to": to, "pair": format_pair(from, to) })
}

fn describe_new_links(
    store: &Store,
    found: anyhow::Result<Result<NewLinkReview, String>>,
) -> Value {
    let found = found.unwrap_or_else(|err| Err(err.to_string()));
    let settled = vg_build::read_settled_links(store).map_err(|err| err.to_string());
    let (review, settled) = match (found, settled) {
        (Ok(review), Ok(settled)) => (review, settled),
        (Err(reason), _) | (_, Err(reason)) => {
            return json!({
                "checked": false,
                "reason": reason,
                "groups": [],
                "forbidden": [],
                "waiting": [],
                "hidden": [],
                "unmapped": [],
            });
        }
    };
    let describe_line = |line: &ReviewLine| {
        let mut shown = describe_pair(&line.link.from, &line.link.to);
        shown["file"] = json!(line.link.file);
        shown["evidence"] = json!(line.link.evidence);
        shown["reasons"] = json!(line.reasons);
        shown
    };
    let groups: Vec<Value> = review
        .groups
        .iter()
        .map(|group| {
            let lines: Vec<Value> = group.lines.iter().map(describe_line).collect();
            let concepts: Vec<Value> = group
                .list_concepts()
                .into_iter()
                .map(|(from, lines)| {
                    let lines: Vec<Value> = lines.iter().map(describe_line).collect();
                    json!({ "from": from, "lines": lines })
                })
                .collect();
            json!({
                "frame": read_frame_key(group.frame),
                "lines": lines,
                "concepts": concepts,
            })
        })
        .collect();
    let forbidden: Vec<Value> = review
        .forbidden
        .iter()
        .map(|link| {
            let mut shown = describe_pair(&link.from, &link.to);
            shown["file"] = json!(link.file);
            shown["evidence"] = json!(link.evidence);
            shown
        })
        .collect();
    let describe_all = |pairs: &mut dyn Iterator<Item = (&String, &String)>| -> Vec<Value> {
        pairs.map(|(from, to)| describe_pair(from, to)).collect()
    };
    json!({
        "checked": true,
        "groups": groups,
        "forbidden": forbidden,
        "internal": review.internal,
        "waiting": describe_all(&mut review.waiting.iter().map(|pair| (&pair.from, &pair.to))),
        "hidden": describe_all(&mut settled.detail.iter().map(|(from, to)| (from, to))),
        "unmapped": describe_all(&mut review.unmapped.iter().map(|pair| (&pair.from, &pair.to))),
    })
}

fn find_new_links_to_view(dir: &Path, store: &Store) -> Value {
    let found = scan_new_links(dir, store, None).and_then(|scan| match scan {
        Ok(scan) => review_new_links(store, &scan.links, scan.internal).map(Ok),
        Err(reason) => Ok(Err(reason)),
    });
    describe_new_links(store, found)
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn render_page(graph: &Value) -> String {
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

pub(crate) fn write_page(
    explicit: Option<&Path>,
    out: Option<PathBuf>,
    open: bool,
    source: Option<String>,
) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let dir = crate::setup::find_project_dir(explicit)?;
    let mut graph = describe_graph(&store)?;
    graph["new_links"] = find_new_links_to_view(&dir, &store);
    if let Some(source) = source
        .map(|path| vg_model::normalize_anchor(&path))
        .filter(|path| !path.is_empty())
    {
        graph["initial_document"] = json!(source);
    }
    let path = out.unwrap_or_else(|| store.locate_cache_file("graph.html"));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    std::fs::write(&path, render_page(&graph))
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

#[derive(Serialize, Deserialize)]
struct Applied {
    id: u64,
    correction: Correction,
    recorded: Vec<Recorded>,
    before: Snapshot,
}

#[derive(Serialize, Deserialize)]
struct SavedReview {
    after: Snapshot,
    next_id: u64,
    applied: Vec<Applied>,
}

fn read_saved_review(store: &Store) -> (Vec<Applied>, u64) {
    let saved = store
        .read_cache(REVIEW_FILE)
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str::<SavedReview>(&text).ok());
    match (saved, store.take_snapshot()) {
        (Some(saved), Ok(now)) if saved.after.has_the_same_originals(&now) => {
            (saved.applied, saved.next_id)
        }
        _ => (Vec::new(), 0),
    }
}

#[derive(Deserialize)]
struct NewLinkAsked {
    answer: String,
    pair: String,
}

#[derive(Deserialize)]
struct NewLinkReopened {
    pair: String,
}

#[derive(Deserialize)]
struct NewLinkGroupAsked {
    frame: String,
    answer: String,
}

struct Session<'a> {
    store: &'a Store,
    dir: PathBuf,
    drafts: Vec<Value>,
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
    fn make_json(status: u16, body: &Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: body.to_string(),
        }
    }

    fn make_error(status: u16, error: &str) -> Self {
        Self::make_json(status, &json!({ "error": error }))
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

    fn describe_editable_graph(&self) -> anyhow::Result<Value> {
        let mut graph = describe_graph(self.store)?;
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
        let mut new_links = find_new_links_to_view(&self.dir, self.store);
        new_links["edit"] = json!(true);
        new_links["drafts"] = Value::Array(self.drafts.clone());
        graph["new_links"] = new_links;
        Ok(graph)
    }

    fn settle_new_link(&mut self, body: &[u8]) -> anyhow::Result<Response> {
        let asked: NewLinkAsked = match serde_json::from_slice(body) {
            Ok(asked) => asked,
            Err(err) => {
                return Ok(Response::make_error(
                    400,
                    &format!("not a new-link answer: {err}"),
                ));
            }
        };
        let answer = match asked.answer.as_str() {
            "spec" => NewLinkAnswer::ToSpec,
            "detail" => NewLinkAnswer::Detail,
            other => {
                return Ok(Response::make_error(
                    400,
                    &format!("the answer is spec or detail, not {other}"),
                ));
            }
        };
        let listed = match scan_new_links(&self.dir, self.store, None)? {
            Ok(scan) => review_new_links(self.store, &scan.links, scan.internal)?,
            Err(reason) => return Ok(Response::make_error(409, &reason)),
        };
        let Some(link) = listed
            .groups
            .iter()
            .flat_map(|group| &group.lines)
            .map(|line| &line.link)
            .find(|link| format_pair(&link.from, &link.to) == asked.pair.trim())
        else {
            return Ok(Response::make_error(
                409,
                "this link is not a new link to settle now. Open the review page again",
            ));
        };
        vg_build::settle_new_link(
            self.store,
            Approver::Viewer,
            answer,
            &link.from,
            &link.to,
            &link.file,
            &link.evidence,
            "vg review open",
        )?;
        if answer == NewLinkAnswer::ToSpec {
            let pair = format_pair(&link.from, &link.to);
            let text = serde_json::to_string_pretty(&draft_spec_blocks(self.store, Some(&pair))?)?;
            self.drafts.retain(|draft| draft["pair"] != json!(pair));
            self.drafts.push(json!({ "pair": pair, "text": text }));
        }
        Ok(Response::make_json(200, &self.describe_editable_graph()?))
    }

    fn settle_new_link_group(&mut self, body: &[u8]) -> anyhow::Result<Response> {
        let asked: NewLinkGroupAsked = match serde_json::from_slice(body) {
            Ok(asked) => asked,
            Err(err) => {
                return Ok(Response::make_error(
                    400,
                    &format!("not a new-link group answer: {err}"),
                ));
            }
        };
        if asked.answer != "detail" {
            return Ok(Response::make_error(
                400,
                "group settling supports only detail",
            ));
        }
        if !matches!(
            asked.frame.as_str(),
            "outside" | "unchecked" | "inside" | "low_priority"
        ) {
            return Ok(Response::make_error(
                400,
                &format!("unknown new-link group `{}`", asked.frame),
            ));
        }
        let listed = match scan_new_links(&self.dir, self.store, None)? {
            Ok(scan) => review_new_links(self.store, &scan.links, scan.internal)?,
            Err(reason) => return Ok(Response::make_error(409, &reason)),
        };
        let Some(group) = listed
            .groups
            .iter()
            .find(|group| read_frame_key(group.frame) == asked.frame)
            .filter(|group| !group.lines.is_empty())
        else {
            return Ok(Response::make_error(
                409,
                "no new links to settle in this group. Open the review page again",
            ));
        };
        for line in &group.lines {
            vg_build::settle_new_link(
                self.store,
                Approver::Viewer,
                NewLinkAnswer::Detail,
                &line.link.from,
                &line.link.to,
                &line.link.file,
                &line.link.evidence,
                "vg review open (group)",
            )?;
        }
        Ok(Response::make_json(200, &self.describe_editable_graph()?))
    }

    fn reopen_new_link(&mut self, body: &[u8]) -> anyhow::Result<Response> {
        let asked: NewLinkReopened = match serde_json::from_slice(body) {
            Ok(asked) => asked,
            Err(err) => {
                return Ok(Response::make_error(
                    400,
                    &format!("not a pair to reopen: {err}"),
                ));
            }
        };
        if let Err(err) = reopen_new_link(self.store, Approver::Viewer, &asked.pair) {
            return Ok(Response::make_error(400, &err.to_string()));
        }
        if let Some((from, to)) = asked.pair.split_once("->") {
            let (from, to) = (from.trim(), to.trim());
            let both = [json!(format_pair(from, to)), json!(format_pair(to, from))];
            self.drafts.retain(|draft| !both.contains(&draft["pair"]));
        }
        Ok(Response::make_json(200, &self.describe_editable_graph()?))
    }

    fn save(&mut self) -> anyhow::Result<()> {
        let extra = self.applied.len().saturating_sub(CORRECTIONS_KEPT);
        self.applied.drain(..extra);
        let saved = SavedReview {
            after: self.store.take_snapshot()?,
            next_id: self.next_id,
            applied: std::mem::take(&mut self.applied),
        };
        let written = serde_json::to_string(&saved)
            .map_err(anyhow::Error::from)
            .and_then(|text| Ok(self.store.write_cache(REVIEW_FILE, &text)?));
        self.applied = saved.applied;
        written
    }

    fn apply(&mut self, body: &[u8]) -> anyhow::Result<Response> {
        let correction: Correction = match serde_json::from_slice(body) {
            Ok(correction) => correction,
            Err(err) => {
                return Ok(Response::make_error(
                    400,
                    &format!("not a correction: {err}"),
                ));
            }
        };
        let before = self.store.take_snapshot()?;
        match vg_build::correct(self.store, &correction, Approver::Viewer) {
            Ok(recorded) => {
                self.next_id += 1;
                self.applied.push(Applied {
                    id: self.next_id,
                    correction,
                    recorded,
                    before,
                });
                self.save()?;
                Ok(Response::make_json(200, &self.describe_editable_graph()?))
            }
            Err(err) => {
                self.store.restore(&before)?;
                Ok(Response::make_error(400, &err.to_string()))
            }
        }
    }

    fn take_back(&mut self, id: &str) -> anyhow::Result<Response> {
        let Some(position) = self
            .applied
            .iter()
            .position(|applied| applied.id.to_string() == id)
        else {
            return Ok(Response::make_error(
                404,
                "no such correction in this review",
            ));
        };
        let now = self.store.take_snapshot()?;
        let mut later = self.applied.split_off(position + 1);
        let Some(taken) = self.applied.pop() else {
            return Ok(Response::make_error(
                404,
                "no such correction in this review",
            ));
        };
        self.store.restore(&taken.before)?;
        let mut befores = Vec::new();
        let mut broken: Option<(String, String)> = None;
        for applied in &later {
            let before = self.store.take_snapshot()?;
            match vg_build::replay(self.store, &applied.correction, Approver::Viewer) {
                Ok(()) => befores.push(before),
                Err(err) => {
                    let action = serde_json::to_value(&applied.correction)
                        .ok()
                        .and_then(|value| value["action"].as_str().map(str::to_owned))
                        .unwrap_or_default();
                    broken = Some((
                        format!("the later correction `{action}` builds on this one: {err}"),
                        applied.id.to_string(),
                    ));
                    break;
                }
            }
        }
        if let Some((error, blocked_by)) = broken {
            self.store.restore(&now)?;
            self.applied.push(taken);
            self.applied.append(&mut later);
            return Ok(Response::make_json(
                409,
                &json!({ "error": error, "refused": true, "blocked_by": blocked_by }),
            ));
        }
        for (applied, before) in later.iter_mut().zip(befores) {
            applied.before = before;
        }
        self.applied.append(&mut later);
        vg_build::undo(self.store, &taken.recorded, Approver::Viewer)?;
        self.save()?;
        Ok(Response::make_json(200, &self.describe_editable_graph()?))
    }

    fn answer(&mut self, request: &Request) -> anyhow::Result<Response> {
        if !self.is_local(request) {
            return Ok(Response::make_error(403, "this address is not served"));
        }
        let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
        match (request.method.as_str(), path) {
            ("GET", "/") => {
                if query != format!("t={}", self.token) {
                    return Ok(Response::make_error(
                        403,
                        "open the address `vg review open` printed",
                    ));
                }
                Ok(Response {
                    status: 200,
                    content_type: "text/html; charset=utf-8",
                    body: render_page(&self.describe_editable_graph()?),
                })
            }
            _ if !self.has_token(request) => Ok(Response::make_error(403, "the token is missing")),
            ("POST", "/corrections") => self.apply(&request.body),
            ("POST", "/new-links") => self.settle_new_link(&request.body),
            ("POST", "/new-links/group") => self.settle_new_link_group(&request.body),
            ("POST", "/new-links/reopen") => self.reopen_new_link(&request.body),
            ("DELETE", path) => match path.strip_prefix("/corrections/") {
                Some(id) => self.take_back(id),
                None => Ok(Response::make_error(404, "not found")),
            },
            _ => Ok(Response::make_error(404, "not found")),
        }
    }
}

fn make_token() -> anyhow::Result<String> {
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

pub(crate) fn serve_review(
    explicit: Option<&Path>,
    port: u16,
    no_browser: bool,
) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let dir = crate::setup::find_project_dir(explicit)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).context("cannot open a local port")?;
    listener.set_nonblocking(true)?;
    let (applied, next_id) = read_saved_review(&store);
    let earlier = applied.len();
    let mut session = Session {
        store: &store,
        dir,
        drafts: Vec::new(),
        token: make_token()?,
        port: listener.local_addr()?.port(),
        applied,
        next_id,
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
                .unwrap_or_else(|err| Response::make_error(400, &err.to_string())),
            Err(err) => Response::make_error(400, &err.to_string()),
        };
        let _ = write_response(&stream, &response);
    }
    println!(
        "Review closed. {} correction(s) are saved, {} of them from before this review. Open the review again to take one back.",
        session.applied.len(),
        earlier.min(session.applied.len())
    );
    Ok(())
}
