use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use vg_build::{NewLinkAnswer, Recorded};
use vg_model::{Approver, BlockKind, Judgment, SettledLinks, SpecBlock, SpecExport, SpecField};
use vg_store::{Ontology, Store, format_date, read_clock};
use vg_verify::{
    FrameFit, NewLink, NewLinkPolicy, NewLinkReview, ProjectState, ScipIndex, check_relations,
    list_new_link_review_with_files, list_new_link_review_with_policy,
    list_new_link_review_with_scope, scan_new_links_with_scip,
};

use crate::NewLinksAction;
use crate::code_reader::load_code_reader;
use crate::git_blobs::BlobReader;
use crate::gitflow::run_git;

const SHOWN_FILE: &str = "new-links.json";
const ARROW: &str = " -> ";
const REST: &str = "rest";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ShownLink {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) file: String,
    pub(crate) evidence: String,
}

impl ShownLink {
    pub(crate) fn wrap(link: &NewLink) -> Self {
        Self {
            from: link.from.clone(),
            to: link.to.clone(),
            file: link.file.clone(),
            evidence: link.evidence.clone(),
        }
    }

    fn unwrap_link(&self) -> NewLink {
        NewLink {
            from: self.from.clone(),
            to: self.to.clone(),
            file: self.file.clone(),
            evidence: self.evidence.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ShownNewLinks {
    #[serde(default)]
    pub(crate) shown_at: u64,
    #[serde(default)]
    pub(crate) shown: Vec<ShownLink>,
    #[serde(default)]
    pub(crate) fingerprint: String,
    #[serde(default)]
    pub(crate) links: Vec<ShownLink>,
    #[serde(default)]
    pub(crate) internal: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewLinkScan {
    pub(crate) fingerprint: String,
    pub(crate) links: Vec<NewLink>,
    pub(crate) internal: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NewLinkChoice {
    pub(crate) to_spec: Vec<usize>,
    pub(crate) detail: Vec<usize>,
    pub(crate) rest: Option<NewLinkAnswer>,
}

pub(crate) fn list_project_files(dir: &Path) -> Option<Vec<String>> {
    run_git(
        dir,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )
    .map(|listed| {
        let mut files = split_names(&listed);
        files.sort();
        files.dedup();
        files
    })
}

pub(crate) fn read_head(dir: &Path) -> String {
    run_git(dir, &["rev-parse", "HEAD"])
        .map(|head| head.trim().to_owned())
        .unwrap_or_default()
}

pub(crate) fn find_base_commit(dir: &Path, base: Option<&str>) -> Result<String, String> {
    if run_git(dir, &["rev-parse", "--git-dir"]).is_none() {
        return Err("this folder is not in a git repository".to_owned());
    }
    if let Some(base) = base {
        return run_git(
            dir,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{base}^{{commit}}"),
            ],
        )
        .map(|commit| commit.trim().to_owned())
        .ok_or_else(|| format!("cannot find the base commit {base}"));
    }
    ["origin/main", "origin/master", "main", "master"]
        .into_iter()
        .find_map(|main| run_git(dir, &["merge-base", "HEAD", main]))
        .map(|commit| commit.trim().to_owned())
        .ok_or_else(|| {
            "cannot find a base commit shared with origin/main, origin/master, main or master"
                .to_owned()
        })
}

fn split_names(listed: &str) -> Vec<String> {
    listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

fn list_changed_files(dir: &Path, base: &str) -> Option<Vec<String>> {
    let changed = run_git(
        dir,
        &[
            "-c",
            "core.quotepath=off",
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--relative",
            base,
            "--",
        ],
    )?;
    let untracked = run_git(
        dir,
        &[
            "-c",
            "core.quotepath=off",
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
        ],
    )?;
    let mut names = split_names(&changed);
    names.extend(split_names(&untracked));
    Some(names)
}

pub(crate) fn list_base_files(dir: &Path, base: &str) -> Option<Vec<String>> {
    run_git(dir, &["ls-tree", "-r", "-z", "--name-only", base]).map(|listed| split_names(&listed))
}

fn read_base_file(blobs: &BlobReader, base: &str, path: &Path) -> std::io::Result<Vec<u8>> {
    blobs.read_object(&format!("{base}:./{}", path.display()))
}

fn describe_file(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_nanos());
            format!("{} {modified}", meta.len())
        }
        Err(_) => "missing".to_owned(),
    }
}

fn describe_size(path: &Path) -> String {
    std::fs::metadata(path).map_or_else(|_| "missing".to_owned(), |meta| meta.len().to_string())
}

pub(crate) fn compute_fingerprint(
    dir: &Path,
    store: &Store,
    base: &str,
    changed: &[String],
) -> anyhow::Result<String> {
    let mut text = format!(
        "vg {}\nhead {}\nbase {base}\n",
        env!("CARGO_PKG_VERSION"),
        read_head(dir)
    );
    let mut names: Vec<&String> = changed.iter().collect();
    names.sort();
    names.dedup();
    for name in names {
        let _ = writeln!(text, "changed {name} {}", describe_file(&dir.join(name)));
    }
    for path in store.list_intent_files()? {
        let _ = writeln!(text, "intent {} {}", path.display(), describe_file(&path));
    }
    let _ = writeln!(
        text,
        "concepts {}",
        describe_file(&store.locate_concept_file())
    );
    let _ = writeln!(
        text,
        "frame {}",
        describe_file(&store.locate_root().join("ontology").join("frame.toml"))
    );
    let _ = writeln!(
        text,
        "entities {}",
        describe_file(&store.locate_root().join("ontology").join("entities.jsonl"))
    );
    let _ = writeln!(
        text,
        "judgments {}",
        describe_size(&store.locate_root().join("ontology").join("judgments.jsonl"))
    );
    Ok(vg_model::shorten_hash(&text))
}

fn compute_links(
    dir: &Path,
    store: &Store,
    base: Option<&str>,
    project_files: Option<&[String]>,
    remembered: Option<&ShownNewLinks>,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<Result<NewLinkScan, String>> {
    let base = match find_base_commit(dir, base) {
        Ok(base) => base,
        Err(reason) => return Ok(Err(reason)),
    };
    let Some(project_files) = project_files else {
        return Ok(Err("git cannot list the project files here".to_owned()));
    };
    let (Some(changed), Some(base_files)) =
        (list_changed_files(dir, &base), list_base_files(dir, &base))
    else {
        return Ok(Err(format!("git cannot read the changes since {base}")));
    };
    let fingerprint = compute_fingerprint(dir, store, &base, &changed)?;
    if let Some(remembered) = remembered.filter(|shown| shown.fingerprint == fingerprint) {
        return Ok(Ok(NewLinkScan {
            fingerprint,
            links: remembered
                .links
                .iter()
                .map(ShownLink::unwrap_link)
                .collect(),
            internal: remembered.internal,
        }));
    }
    let layer = store.read_intent_layer()?;
    let map = store.read_concept_map()?;
    let ontology = store.load()?;
    let reader = load_code_reader()?;
    let reader = reader.as_ref();
    let blobs = BlobReader::open(dir);
    let scan = scan_new_links_with_scip(
        &layer,
        &map,
        Some(&ontology),
        &changed,
        ProjectState {
            files: project_files,
            read_file: |path: &Path| std::fs::read(dir.join(path)),
        },
        ProjectState {
            files: &base_files,
            read_file: |path: &Path| read_base_file(&blobs, &base, path),
        },
        reader,
        scip,
    );
    Ok(Ok(NewLinkScan {
        fingerprint,
        links: scan.links,
        internal: scan.internal,
    }))
}

pub(crate) fn find_new_links_since_with_scip(
    dir: &Path,
    base: Option<&str>,
    project_files: Option<&[String]>,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<Result<NewLinkScan, String>> {
    compute_links(dir, &Store::open(dir), base, project_files, None, scip)
}

pub(crate) fn scan_new_links(
    dir: &Path,
    store: &Store,
    base: Option<&str>,
) -> anyhow::Result<Result<NewLinkScan, String>> {
    let remembered = read_shown_new_links(store)?;
    compute_links(
        dir,
        store,
        base,
        list_project_files(dir).as_deref(),
        Some(&remembered),
        None,
    )
}

pub(crate) fn read_shown_new_links(store: &Store) -> anyhow::Result<ShownNewLinks> {
    match store.read_cache(SHOWN_FILE)? {
        Some(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
        None => Ok(ShownNewLinks::default()),
    }
}

fn remember_shown_new_links(store: &Store, shown: &ShownNewLinks) -> anyhow::Result<()> {
    store.write_cache(SHOWN_FILE, &serde_json::to_string(shown)?)?;
    Ok(())
}

fn order_pair(left: &str, right: &str) -> (String, String) {
    if left <= right {
        (left.to_owned(), right.to_owned())
    } else {
        (right.to_owned(), left.to_owned())
    }
}

fn split_pair(target: &str) -> Option<(String, String)> {
    let (from, to) = target.split_once("->")?;
    let (from, to) = (from.trim(), to.trim());
    (!from.is_empty() && !to.is_empty()).then(|| (from.to_owned(), to.to_owned()))
}

pub(crate) fn review_new_links(
    store: &Store,
    links: &[NewLink],
    internal: usize,
) -> anyhow::Result<NewLinkReview> {
    let ontology = store.load()?;
    let settled = vg_build::read_settled_links(store)?;
    let layer = store.read_intent_layer()?;
    let map = store.read_concept_map()?;
    let config = store.read_config()?.new_links;
    let policy = NewLinkPolicy {
        auto_detail_inside_frame: config.auto_detail_inside_frame,
        auto_detail_low_priority: config.auto_detail_low_priority,
    };
    Ok(list_new_link_review_with_policy(
        links,
        &ontology,
        &settled,
        &layer,
        &map,
        &|name| is_project_file(store, name),
        internal,
        policy,
    ))
}

fn is_project_file(store: &Store, name: &str) -> bool {
    store
        .locate_root()
        .parent()
        .is_some_and(|dir| dir.join(name).is_file())
}

fn list_numbered_links(review: &NewLinkReview) -> Vec<ShownLink> {
    review
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .map(|line| ShownLink::wrap(&line.link))
        .collect()
}

pub(crate) fn show_new_links(
    dir: &Path,
    store: &Store,
    base: Option<&str>,
) -> anyhow::Result<Result<NewLinkReview, String>> {
    let scan = match scan_new_links(dir, store, base)? {
        Ok(scan) => scan,
        Err(reason) => return Ok(Err(reason)),
    };
    let review = review_new_links(store, &scan.links, scan.internal)?;
    let earlier = read_shown_new_links(store)?;
    let shown = list_numbered_links(&review);
    let shown_at = if earlier.shown == shown && !shown.is_empty() {
        earlier.shown_at
    } else {
        read_clock()
    };
    remember_shown_new_links(
        store,
        &ShownNewLinks {
            shown_at,
            shown,
            fingerprint: scan.fingerprint,
            links: scan.links.iter().map(ShownLink::wrap).collect(),
            internal: scan.internal,
        },
    )?;
    Ok(Ok(review))
}

pub(crate) fn read_frame_name(frame: FrameFit) -> &'static str {
    match frame {
        FrameFit::Outside => "Not in the frame:",
        FrameFit::Unchecked => "Frame not checked:",
        FrameFit::Inside => "In the frame:",
        FrameFit::LowPriority => "Low priority (utility/shared):",
    }
}

pub(crate) fn format_pair(from: &str, to: &str) -> String {
    format!("{from}{ARROW}{to}")
}

pub(crate) fn format_concept_heading(from: &str) -> String {
    format!("From {from}")
}

pub(crate) fn format_unmapped(review: &NewLinkReview) -> Vec<String> {
    review
        .unmapped
        .iter()
        .map(|pair| {
            format!(
                "Settled link not in the concept map: {}",
                format_pair(&pair.from, &pair.to)
            )
        })
        .collect()
}

pub(crate) fn format_review(review: &NewLinkReview) -> String {
    let count: usize = review.groups.iter().map(|group| group.lines.len()).sum();
    let mut out = String::new();
    if count == 0 {
        out.push_str("No new links to settle.\n");
    } else {
        let _ = writeln!(out, "New links to settle ({count})");
        for group in &review.groups {
            let _ = writeln!(out, "\n{}", read_frame_name(group.frame));
            for (from, lines) in group.list_concepts() {
                let _ = writeln!(out, "{}", format_concept_heading(from));
                for line in lines {
                    let _ = write!(
                        out,
                        "{}. {} in {}: {}",
                        line.number,
                        format_pair(&line.link.from, &line.link.to),
                        line.link.file,
                        line.link.evidence
                    );
                    if !line.reasons.is_empty() {
                        let _ = write!(out, " ({})", line.reasons.join("; "));
                    }
                    out.push('\n');
                }
            }
        }
    }
    if !review.forbidden.is_empty() {
        let _ = writeln!(
            out,
            "\nForbidden by the frame ({}):",
            review.forbidden.len()
        );
        for link in &review.forbidden {
            let _ = writeln!(
                out,
                "- {} in {}: {}",
                format_pair(&link.from, &link.to),
                link.file,
                link.evidence
            );
        }
    }
    if !review.waiting.is_empty() {
        out.push_str("\nWaiting for a spec change:\n");
        for pair in &review.waiting {
            let _ = writeln!(out, "- {}", format_pair(&pair.from, &pair.to));
        }
    }
    if review.hidden > 0 {
        let _ = writeln!(
            out,
            "\nSettled as implementation detail and not shown: {}",
            review.hidden
        );
    }
    if review.internal > 0 {
        let _ = writeln!(out, "\nInternal (hidden): {}", review.internal);
    }
    let unmapped = format_unmapped(review);
    if !unmapped.is_empty() {
        out.push('\n');
        for line in unmapped {
            let _ = writeln!(out, "{line}");
        }
    }
    if count > 0 {
        out.push_str(
            "\nSettle:  vg new-links settle --spec 1 --detail 2,3   (--detail rest: every number not named)\n\
Undo:    vg new-links reopen \"<from> -> <to>\"\n",
        );
    }
    out
}

fn make_field(name: &str, value: &str) -> SpecField {
    SpecField {
        name: name.to_owned(),
        value: value.to_owned(),
        line: 0,
    }
}

fn make_draft_block(from: &str, rel: &str, to: &str, at: &str, by: &str) -> SpecBlock {
    let title = if rel.is_empty() {
        String::new()
    } else {
        format!("{from} {rel} {to}")
    };
    SpecBlock {
        id: String::new(),
        kind: BlockKind::M,
        title,
        text: String::new(),
        file: String::new(),
        line: 0,
        hash: String::new(),
        fields: vec![
            make_field("from", from),
            make_field("rel", rel),
            make_field("to", to),
            make_field("at", at),
            make_field("by", by),
        ],
    }
}

fn is_fitting(ontology: &Ontology, from: &str, rel: &str, to: &str) -> bool {
    let export = SpecExport {
        format: 1,
        spec: String::new(),
        file: String::new(),
        blocks: vec![make_draft_block(from, rel, to, "", "")],
        work: Vec::new(),
    };
    check_relations(ontology, &export).fitting == 1
}

fn pick_relation(ontology: &Ontology, from: &str, to: &str) -> (String, String, String) {
    let names: BTreeSet<&str> = ontology
        .relation_schemas
        .iter()
        .map(|definition| definition.predicate.as_str())
        .collect();
    let fitting: Vec<(&str, bool)> = names
        .into_iter()
        .filter_map(|name| {
            if is_fitting(ontology, from, name, to) {
                Some((name, true))
            } else if is_fitting(ontology, to, name, from) {
                Some((name, false))
            } else {
                None
            }
        })
        .collect();
    match fitting.as_slice() {
        [(rel, true)] => (from.to_owned(), (*rel).to_owned(), to.to_owned()),
        [(rel, false)] => (to.to_owned(), (*rel).to_owned(), from.to_owned()),
        _ => (from.to_owned(), String::new(), to.to_owned()),
    }
}

fn has_relation(ontology: &Ontology, from: &str, to: &str) -> bool {
    !pick_relation(ontology, from, to).1.is_empty()
}

fn describe_person(judgment: &Judgment) -> String {
    let date = format_date(judgment.at);
    let words = judgment
        .details
        .get("words")
        .map(|words| words.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    if words.is_empty() {
        format!("사람 (vg new-links {date})")
    } else {
        format!("사람 (vg new-links {date}: \"{words}\")")
    }
}

pub(crate) fn draft_spec_blocks(
    store: &Store,
    pair: Option<&str>,
) -> anyhow::Result<Vec<SpecBlock>> {
    let wanted = match pair {
        Some(pair) => {
            let Some((from, to)) = split_pair(pair) else {
                anyhow::bail!("write the pair as \"<from> -> <to>\", for example \"환불 -> 결제\"");
            };
            Some(order_pair(&from, &to))
        }
        None => None,
    };
    let ontology = store.load()?;
    let settled = vg_build::read_settled_links(store)?;
    let layer = store.read_intent_layer()?;
    let map = store.read_concept_map()?;
    let review = list_new_link_review_with_files(&[], &ontology, &settled, &layer, &map, &|name| {
        is_project_file(store, name)
    });
    let answers = vg_build::list_new_link_answers(store)?;
    let mut blocks = Vec::new();
    for waiting in &review.waiting {
        let key = order_pair(&waiting.from, &waiting.to);
        if wanted.as_ref().is_some_and(|wanted| *wanted != key) {
            continue;
        }
        let Some(judgment) = answers.get(&key).and_then(|list| list.last()) else {
            continue;
        };
        let (from, rel, to) = pick_relation(&ontology, &waiting.from, &waiting.to);
        let at = judgment.details.get("file").map_or("", String::as_str);
        blocks.push(make_draft_block(
            &from,
            &rel,
            &to,
            at,
            &describe_person(judgment),
        ));
    }
    if let (Some(pair), true) = (pair, blocks.is_empty()) {
        anyhow::bail!(
            "{} is not waiting for a spec change, so there is no draft for it",
            pair.trim()
        );
    }
    Ok(blocks)
}

fn check_choice(choice: &NewLinkChoice, count: usize) -> anyhow::Result<()> {
    anyhow::ensure!(
        count > 0,
        "no new-link list was shown yet, so the numbers mean nothing. Run `vg new-links` first"
    );
    anyhow::ensure!(
        !choice.to_spec.is_empty() || !choice.detail.is_empty() || choice.rest.is_some(),
        "name numbers with --spec or --detail"
    );
    if let Some(wrong) = choice
        .to_spec
        .iter()
        .chain(&choice.detail)
        .find(|number| **number == 0 || **number > count)
    {
        anyhow::bail!(
            "there is no number {wrong}. The list has {count} entries. Nothing was written"
        );
    }
    if let Some(both) = choice
        .to_spec
        .iter()
        .find(|number| choice.detail.contains(number))
    {
        anyhow::bail!(
            "number {both} is both added to the spec and an implementation detail. Nothing was written"
        );
    }
    Ok(())
}

fn list_current_pairs(
    dir: &Path,
    store: &Store,
) -> anyhow::Result<Option<BTreeSet<(String, String)>>> {
    let Ok(scan) = scan_new_links(dir, store, None)? else {
        return Ok(None);
    };
    let ontology = store.load()?;
    let layer = store.read_intent_layer()?;
    let map = store.read_concept_map()?;
    let review = list_new_link_review_with_scope(
        &scan.links,
        &ontology,
        &SettledLinks::default(),
        &layer,
        &map,
        &|name| is_project_file(store, name),
        scan.internal,
    );
    Ok(Some(
        review
            .groups
            .iter()
            .flat_map(|group| &group.lines)
            .map(|line| order_pair(&line.link.from, &line.link.to))
            .collect(),
    ))
}

pub(crate) fn settle_shown_new_links(
    dir: &Path,
    store: &Store,
    by: Approver,
    words: &str,
    choice: &NewLinkChoice,
) -> anyhow::Result<Vec<String>> {
    let mut remembered = read_shown_new_links(store)?;
    check_choice(choice, remembered.shown.len())?;
    let current = list_current_pairs(dir, store)?;
    let ontology = store.load()?;
    let mut out = Vec::new();
    for (number, link) in (1..).zip(&remembered.shown) {
        let answer = if choice.to_spec.contains(&number) {
            Some(NewLinkAnswer::ToSpec)
        } else if choice.detail.contains(&number) {
            Some(NewLinkAnswer::Detail)
        } else {
            choice.rest
        };
        let pair = format_pair(&link.from, &link.to);
        let Some(answer) = answer else {
            out.push(format!("{number}. {pair}: later"));
            continue;
        };
        vg_build::settle_new_link(
            store,
            by,
            answer,
            &link.from,
            &link.to,
            &link.file,
            &link.evidence,
            words,
        )?;
        let mut line = match answer {
            NewLinkAnswer::ToSpec => format!("{number}. {pair}: add to the spec"),
            NewLinkAnswer::Detail => format!("{number}. {pair}: implementation detail"),
        };
        if current
            .as_ref()
            .is_some_and(|pairs| !pairs.contains(&order_pair(&link.from, &link.to)))
        {
            line.push_str(", not a new link now");
        }
        out.push(line);
        if answer == NewLinkAnswer::ToSpec {
            out.push(format!("   draft: vg new-links draft \"{pair}\""));
            if !has_relation(&ontology, &link.from, &link.to) {
                out.push(
                    "   rel is empty: no single relation schema fits, so fill rel in the draft before piping it"
                        .to_owned(),
                );
            }
        }
    }
    if !choice.to_spec.is_empty() || choice.rest == Some(NewLinkAnswer::ToSpec) {
        out.push(
            "Add the drafts to the spec of this change: `vg new-links draft | bake spec amend`. bake imports the spec again. Until an imported spec has the pair, it waits and is not asked again.".to_owned(),
        );
    }
    remembered.shown.clear();
    remembered.shown_at = 0;
    remember_shown_new_links(store, &remembered)?;
    Ok(out)
}

pub(crate) fn reopen_new_link(store: &Store, by: Approver, pair: &str) -> anyhow::Result<String> {
    let Some((from, to)) = split_pair(pair) else {
        anyhow::bail!("write the pair as \"<from> -> <to>\", for example \"환불 -> 결제\"");
    };
    let shown = format_pair(&from, &to);
    let answers = vg_build::list_new_link_answers(store)?;
    let Some(judgments) = answers
        .get(&order_pair(&from, &to))
        .filter(|list| !list.is_empty())
    else {
        anyhow::bail!(
            "{shown} has no settled answer, so there is nothing to reopen. Nothing was written"
        );
    };
    let recorded: Vec<Recorded> = judgments
        .iter()
        .map(|judgment| Recorded {
            at: judgment.at,
            action: judgment.action.clone(),
            target: judgment.target.clone(),
        })
        .collect();
    vg_build::undo(store, &recorded, by)?;
    Ok(format!(
        "Reopened {shown}. The next list asks about it again."
    ))
}

fn parse_numbers(
    values: &[String],
    answer: NewLinkAnswer,
    rest: &mut Option<NewLinkAnswer>,
) -> anyhow::Result<Vec<usize>> {
    let mut numbers = Vec::new();
    for value in values {
        let value = value.trim();
        if value == REST {
            anyhow::ensure!(
                rest.is_none_or(|earlier| earlier == answer),
                "only one of --spec and --detail can be rest"
            );
            *rest = Some(answer);
            continue;
        }
        numbers.push(
            value
                .parse::<usize>()
                .map_err(|_| anyhow::anyhow!("{value} is not a number or rest"))?,
        );
    }
    Ok(numbers)
}

pub(crate) fn run_new_links(
    explicit: Option<&Path>,
    action: Option<NewLinksAction>,
) -> anyhow::Result<()> {
    let dir = crate::setup::find_project_dir(explicit)?;
    let store = crate::project::open_existing(explicit)?;
    match action {
        None => match show_new_links(&dir, &store, None)? {
            Ok(review) => print!("{}", format_review(&review)),
            Err(reason) => println!("New links not checked: {reason}"),
        },
        Some(NewLinksAction::Settle { spec, detail }) => {
            let mut rest = None;
            let choice = NewLinkChoice {
                to_spec: parse_numbers(&spec, NewLinkAnswer::ToSpec, &mut rest)?,
                detail: parse_numbers(&detail, NewLinkAnswer::Detail, &mut rest)?,
                rest,
            };
            for line in settle_shown_new_links(
                &dir,
                &store,
                Approver::Terminal,
                "vg new-links settle",
                &choice,
            )? {
                println!("{line}");
            }
        }
        Some(NewLinksAction::Draft { pair }) => {
            let blocks = draft_spec_blocks(&store, pair.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&blocks)?);
        }
        Some(NewLinksAction::Reopen { pair }) => {
            println!("{}", reopen_new_link(&store, Approver::Terminal, &pair)?);
        }
    }
    Ok(())
}
