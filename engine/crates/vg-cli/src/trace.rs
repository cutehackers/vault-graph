use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use anyhow::Context as _;
use vg_model::trace::{TraceLink, write_trace_lines};
use vg_model::{IntentId, is_spec_id};
use vg_store::read_trace_text;
use vg_store::{ConceptMap, IntentLayer, Sharing, Store, read_concept_text, read_intent_text};
use vg_verify::{
    CodeReader, IntentFinding, IntentVerdict, ScipIndex, ShapeViolation, TraceJudgeOptions,
    TraceJudgment, TraceState, VerifyOptions, check_intent_with_options, check_trace_shape,
    find_broken_links, judge_trace_links_with_options, split_item_name,
};

use crate::TraceAction;
use crate::code_reader::load_code_reader;
use crate::gitflow::run_git;
use crate::links::{IntentStart, find_intent_start};
use crate::project;
use crate::sharing::find_sharing;
use crate::trace_git::{
    BlobCache, CommitTree, find_record_branch, is_shallow, list_first_parent, read_tree,
};
use crate::trace_status::{
    Rebuild, Start, TraceStatus, TraceTip, choose_start, read_tip, write_status, write_tip_after,
};

const TRACE_LOCK: &str = "trace-lock";
const INTENT_FOLDER: &str = ".vg/ontology/intent/";
const CONCEPT_FILE: &str = ".vg/ontology/concepts";

pub(crate) fn run_trace(explicit: Option<&Path>, action: TraceAction) -> anyhow::Result<()> {
    match action {
        TraceAction::Record { background } => {
            if background {
                record_in_background(explicit);
                Ok(())
            } else {
                record(explicit)
            }
        }
    }
}

type LinkKey = (String, IntentId, String, String);

#[derive(Debug, Default)]
struct Recording {
    commits: usize,
    changed: usize,
    without_line: usize,
    notices: Vec<String>,
}

enum Plan {
    Continue { from: String },
    Rebuild { reason: Option<String> },
}

fn record(explicit: Option<&Path>) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let Some(_lock) = take_recorder_lock(&store)? else {
        anyhow::bail!(
            "already recording: another `vg trace record` holds {}",
            store.locate_cache_file(TRACE_LOCK).display()
        );
    };
    let recorded = record_with_status(&store)?;
    let recording = &recorded.recording;
    for notice in &recording.notices {
        println!("{notice}");
    }
    println!(
        "recorded {} commits of {}: {} links changed, {} without an evidence line",
        recording.commits, recorded.branch, recording.changed, recording.without_line
    );
    Ok(())
}

fn record_in_background(explicit: Option<&Path>) {
    let Ok(store) = project::open_existing(explicit) else {
        return;
    };
    let Ok(Some(_lock)) = take_recorder_lock(&store) else {
        return;
    };
    let _ = record_with_status(&store);
}

fn take_recorder_lock(store: &Store) -> anyhow::Result<Option<File>> {
    let path = store.locate_cache_file(TRACE_LOCK);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(err)) => {
            Err(err).with_context(|| format!("cannot lock {}", path.display()))
        }
    }
}

struct Recorded {
    branch: String,
    tip: String,
    recording: Recording,
}

fn record_with_status(store: &Store) -> anyhow::Result<Recorded> {
    write_status(store, &TraceStatus::make_running(std::process::id()))?;
    match record_branch(store) {
        Ok(recorded) => {
            write_status(
                store,
                &TraceStatus::make_done(Some(recorded.tip.clone()), recorded.recording.commits),
            )?;
            Ok(recorded)
        }
        Err(err) => {
            let last = read_tip(store).map(|tip| tip.commit);
            let _ = write_status(
                store,
                &TraceStatus::make_failed(last, 0, &format!("{err:#}")),
            );
            Err(err)
        }
    }
}

fn record_branch(store: &Store) -> anyhow::Result<Recorded> {
    let project = store
        .locate_root()
        .parent()
        .context("the .vg folder has no project folder")?;
    let configured = store.read_config()?.trace.branch;
    let branch =
        find_record_branch(project, configured.as_deref()).context("nothing was recorded")?;
    anyhow::ensure!(
        !is_shallow(project),
        "this clone is shallow, so the history of {} is not complete and nothing was recorded. Run `git fetch --unshallow` and record again",
        branch.name
    );
    let sharing = find_sharing(project);
    let (stored, unreadable) = read_stored_traces(store)?;
    let cached = read_tip(store);
    let plan = choose_plan(
        choose_start(project, cached.as_ref(), &branch.name, sharing, &branch.tip),
        &branch.name,
        unreadable.first(),
    );
    let mut recorded = Recorded {
        branch: branch.name,
        tip: branch.tip,
        recording: Recording::default(),
    };
    let Some(plan) = plan else {
        return Ok(recorded);
    };
    let (mut links, commits) = match plan {
        Plan::Continue { from } => (
            stored.clone(),
            list_first_parent(project, Some(&from), &recorded.tip)
                .context("cannot list the new commits of the record branch")?,
        ),
        Plan::Rebuild { reason } => {
            if let Some(reason) = reason {
                recorded
                    .recording
                    .notices
                    .push(format!("rebuilt from the start: {reason}"));
            }
            (
                BTreeMap::new(),
                list_first_commits(project, sharing, &recorded.tip)?,
            )
        }
    };
    check_commits(
        store,
        sharing,
        &commits,
        &mut links,
        &mut recorded.recording,
    )?;
    recorded.recording.changed = count_changed(&stored, &links);
    let traces = choose_written_traces(&stored, &links, &unreadable);
    let tip = TraceTip {
        commit: recorded.tip.clone(),
        branch: recorded.branch.clone(),
        sharing,
    };
    let notices = write_tip_after(store, &tip, || {
        if traces.is_empty() {
            return Ok(Vec::new());
        }
        if sharing == Sharing::Team {
            store.ignore_trace_folder()?;
        }
        write_checked_traces(store, &traces)
    })?;
    recorded.recording.notices.extend(notices);
    Ok(recorded)
}

fn check_commits(
    store: &Store,
    sharing: Sharing,
    commits: &[String],
    links: &mut BTreeMap<LinkKey, TraceLink>,
    recording: &mut Recording,
) -> anyhow::Result<()> {
    let project = store
        .locate_root()
        .parent()
        .context("the .vg folder has no project folder")?;
    let reader = load_code_reader()?;
    let reader = reader.as_ref();
    let config = store.read_config().unwrap_or_default();
    let verify_options = VerifyOptions {
        extra_assertions: &config.verify.extra_assertions,
        max_callee_hops: config.verify.read_max_callee_hops(),
        tier1_max_hops: config.verify.read_tier1_max_hops(),
        ..VerifyOptions::default()
    };
    let folder_intent = (sharing == Sharing::Solo)
        .then(|| read_folder_intent(store))
        .transpose()?;
    let cache = BlobCache::default();
    let mut without_line = BTreeSet::new();
    for commit in commits {
        let tree = read_tree(project, commit)
            .with_context(|| format!("cannot read the files of commit {commit}"))?;
        let (specs, map) = match &folder_intent {
            Some((specs, map)) => (specs.clone(), map.clone()),
            None => read_commit_intent(project, &tree, &cache),
        };
        let layer = merge_layers(specs, commit, &mut recording.notices);
        if layer.items.is_empty() {
            continue;
        }
        let files = tree.list_files();
        let findings = check_intent_with_options(
            &layer,
            &map,
            Some(&files),
            reader,
            |path: &Path| tree.read_file(project, &cache, path),
            None,
            commit,
            verify_options,
        )?;
        apply_findings(links, &findings, commit, &mut without_line);
    }
    recording.commits = commits.len();
    recording.without_line = without_line.len();
    Ok(())
}

fn choose_written_traces(
    stored: &BTreeMap<LinkKey, TraceLink>,
    links: &BTreeMap<LinkKey, TraceLink>,
    unreadable: &[String],
) -> BTreeMap<String, Vec<TraceLink>> {
    let mut traces = group_by_spec(links);
    let mut old = group_by_spec(stored);
    for spec in unreadable {
        old.insert(spec.clone(), Vec::new());
    }
    for spec in old.keys() {
        traces.entry(spec.clone()).or_default();
    }
    traces.retain(|spec, links| unreadable.contains(spec) || old.get(spec) != Some(links));
    traces
}

fn choose_plan(start: Start, branch: &str, unreadable: Option<&String>) -> Option<Plan> {
    if let Some(spec) = unreadable {
        return Some(Plan::Rebuild {
            reason: Some(format!("the trace file of {spec} could not be read")),
        });
    }
    match start {
        Start::Current => None,
        Start::Continue { from } => Some(Plan::Continue { from }),
        Start::Rebuild(rebuild) => Some(Plan::Rebuild {
            reason: match rebuild {
                Rebuild::Missing => None,
                Rebuild::Branch => Some(format!("the record branch is now {branch}")),
                Rebuild::Mode => Some("the project moved between solo and team".to_owned()),
                Rebuild::History => Some(format!("the history of {branch} was rewritten")),
            },
        }),
    }
}

fn list_first_commits(project: &Path, sharing: Sharing, tip: &str) -> anyhow::Result<Vec<String>> {
    match sharing {
        Sharing::Solo => Ok(vec![tip.to_owned()]),
        Sharing::Team => {
            let start = match find_intent_start(project, tip) {
                IntentStart::Absent => return Ok(Vec::new()),
                IntentStart::FromRoot => None,
                IntentStart::After(start) => Some(start),
            };
            list_first_parent(project, start.as_deref(), tip)
                .context("cannot list the commits of the record branch")
        }
    }
}

fn read_stored_traces(
    store: &Store,
) -> anyhow::Result<(BTreeMap<LinkKey, TraceLink>, Vec<String>)> {
    let mut links = BTreeMap::new();
    let mut unreadable = Vec::new();
    for path in store.list_trace_files()? {
        let Some(spec) = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
        else {
            continue;
        };
        if !is_spec_id(&spec) {
            continue;
        }
        let read = std::fs::read_to_string(&path)
            .ok()
            .filter(|text| check_trace_shape(text).is_ok_and(|found| found.is_empty()))
            .and_then(|_| store.read_trace_file(&spec).ok());
        match read {
            Some(read) => {
                for link in read {
                    links.insert(make_key(&spec, &link), link);
                }
            }
            None => unreadable.push(spec),
        }
    }
    Ok((links, unreadable))
}

fn make_key(spec: &str, link: &TraceLink) -> LinkKey {
    (
        spec.to_owned(),
        link.item.clone(),
        link.place.clone(),
        link.file.clone(),
    )
}

type SpecIntent = Vec<(String, Result<IntentLayer, String>)>;

fn read_spec_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_folder_intent(store: &Store) -> anyhow::Result<(SpecIntent, ConceptMap)> {
    let mut specs = Vec::new();
    for path in store.list_intent_files()? {
        let read = std::fs::read_to_string(&path)
            .map_err(|err| err.to_string())
            .and_then(|text| read_intent_text(&path, &text).map_err(|err| err.to_string()));
        specs.push((read_spec_name(&path), read));
    }
    Ok((specs, store.read_concept_map()?))
}

fn read_commit_intent(
    project: &Path,
    tree: &CommitTree,
    cache: &BlobCache,
) -> (SpecIntent, ConceptMap) {
    let read_text = |path: &str| {
        tree.read_file(project, cache, Path::new(path))
            .map_err(|err| err.to_string())
            .and_then(|bytes| String::from_utf8(bytes).map_err(|err| err.to_string()))
    };
    let mut specs = Vec::new();
    for path in tree.list_files() {
        let Some(name) = path.strip_prefix(INTENT_FOLDER) else {
            continue;
        };
        if name.contains('/') || !name.ends_with(".json") {
            continue;
        }
        let read = read_text(&path).and_then(|text| {
            read_intent_text(Path::new(&path), &text).map_err(|err| err.to_string())
        });
        specs.push((read_spec_name(Path::new(&path)), read));
    }
    let map = read_text(CONCEPT_FILE)
        .map(|text| read_concept_text(&text))
        .unwrap_or_default();
    (specs, map)
}

fn merge_layers(specs: SpecIntent, commit: &str, notices: &mut Vec<String>) -> IntentLayer {
    let mut layer = IntentLayer::default();
    for (spec, read) in specs {
        match read {
            Ok(read) => {
                layer.items.extend(read.items);
                layer.work.extend(read.work);
            }
            Err(_) => notices.push(format!(
                "skipped {spec} at {commit}: its intent file cannot be read"
            )),
        }
    }
    layer
}

fn apply_findings(
    links: &mut BTreeMap<LinkKey, TraceLink>,
    findings: &[IntentFinding],
    commit: &str,
    without_line: &mut BTreeSet<LinkKey>,
) {
    let mut seen = BTreeSet::new();
    for finding in findings {
        if finding.verdict != IntentVerdict::Convergence {
            continue;
        }
        let Ok(item) = IntentId::make(&finding.spec, &finding.block) else {
            continue;
        };
        let key = (
            finding.spec.clone(),
            item.clone(),
            finding.place.clone(),
            finding.file.clone(),
        );
        if !seen.insert(key.clone()) {
            continue;
        }
        let line = finding.line.trim();
        if line.is_empty() {
            without_line.insert(key);
            continue;
        }
        match links.get_mut(&key) {
            Some(link) if link.evidence_line == line && link.target_hash == finding.target_hash => {
            }
            Some(link) => {
                line.clone_into(&mut link.evidence_line);
                finding.target_hash.clone_into(&mut link.target_hash);
                commit.clone_into(&mut link.commit);
            }
            None => {
                links.insert(
                    key,
                    TraceLink {
                        item,
                        place: finding.place.clone(),
                        file: finding.file.clone(),
                        evidence_line: line.to_owned(),
                        commit: commit.to_owned(),
                        target_hash: finding.target_hash.clone(),
                    },
                );
            }
        }
    }
}

fn count_changed(old: &BTreeMap<LinkKey, TraceLink>, new: &BTreeMap<LinkKey, TraceLink>) -> usize {
    let added = new
        .iter()
        .filter(|(key, link)| old.get(*key) != Some(*link))
        .count();
    let removed = old.keys().filter(|key| !new.contains_key(*key)).count();
    added + removed
}

fn group_by_spec(links: &BTreeMap<LinkKey, TraceLink>) -> BTreeMap<String, Vec<TraceLink>> {
    let mut grouped: BTreeMap<String, Vec<TraceLink>> = BTreeMap::new();
    for ((spec, ..), link) in links {
        grouped.entry(spec.clone()).or_default().push(link.clone());
    }
    grouped
}

fn format_dropped(link: &TraceLink, violations: &[ShapeViolation]) -> String {
    let reasons = violations
        .iter()
        .map(|violation| violation.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "dropped {}\t{}\t{}: {reasons}",
        link.item.read_text(),
        link.place,
        link.file
    )
}

fn write_checked_traces(
    store: &Store,
    traces: &BTreeMap<String, Vec<TraceLink>>,
) -> anyhow::Result<Vec<String>> {
    let mut notices = Vec::new();
    let mut checked = BTreeMap::new();
    for (spec, links) in traces {
        let broken = find_broken_links(links);
        for link in &broken {
            let violations = check_trace_shape(&write_trace_lines(std::slice::from_ref(link)))?;
            notices.push(format_dropped(link, &violations));
        }
        let kept: Vec<TraceLink> = links
            .iter()
            .filter(|link| !broken.contains(link))
            .cloned()
            .collect();
        if !kept.is_empty() && !check_trace_shape(&write_trace_lines(&kept))?.is_empty() {
            notices.push(format!(
                "kept {} as it was: its links still break the trace shape",
                store.locate_trace_file(spec).display()
            ));
            continue;
        }
        checked.insert(spec.clone(), kept);
    }
    store.write_traces(&checked)?;
    Ok(notices)
}

pub(crate) struct BrokenTrace {
    pub(crate) spec: String,
    pub(crate) file: String,
    pub(crate) problems: Vec<String>,
}

#[derive(Default)]
pub(crate) struct TraceFolder {
    pub(crate) files: usize,
    pub(crate) links: Vec<TraceLink>,
    pub(crate) broken: Vec<BrokenTrace>,
}

fn join_words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read_violation_text(message: &str) -> &str {
    match (message.find('"'), message.rfind('"')) {
        (Some(start), Some(end)) if start < end => &message[start + 1..end],
        _ => message,
    }
}

fn read_checked_trace(name: &Path, text: &str) -> Result<Vec<TraceLink>, Vec<String>> {
    match check_trace_shape(text) {
        Err(_) => Err(vec!["the file is not valid JSONL".to_owned()]),
        Ok(violations) if !violations.is_empty() => {
            let mut problems: Vec<String> = violations
                .iter()
                .map(|violation| {
                    join_words(&format!(
                        "a trace link breaks the trace shape: {}",
                        read_violation_text(&violation.message)
                    ))
                })
                .collect();
            problems.sort();
            Err(problems)
        }
        Ok(_) => read_trace_text(name, text).map_err(|error| vec![join_words(&error.to_string())]),
    }
}

pub(crate) fn read_trace_folder(store: &Store, dir: &Path) -> anyhow::Result<TraceFolder> {
    let mut folder = TraceFolder::default();
    for path in store.list_trace_files()? {
        let spec = read_spec_name(&path);
        if !is_spec_id(&spec) {
            continue;
        }
        folder.files += 1;
        let file = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let read = match std::fs::read_to_string(&path) {
            Ok(text) => read_checked_trace(Path::new(&file), &text),
            Err(error) => Err(vec![join_words(&format!("cannot read the file: {error}"))]),
        };
        match read {
            Ok(links) => folder.links.extend(links),
            Err(problems) => folder.broken.push(BrokenTrace {
                spec,
                file,
                problems,
            }),
        }
    }
    Ok(folder)
}

fn list_unreadable_specs(store: &Store, layer: &IntentLayer) -> anyhow::Result<Vec<String>> {
    if layer.broken.is_empty() {
        return Ok(Vec::new());
    }
    let mut unreadable = Vec::new();
    for path in store.list_intent_files()? {
        let is_readable =
            std::fs::read_to_string(&path).is_ok_and(|text| read_intent_text(&path, &text).is_ok());
        if !is_readable {
            unreadable.push(read_spec_name(&path));
        }
    }
    Ok(unreadable)
}

fn is_commit_name(commit: &str) -> bool {
    !commit.is_empty() && commit.chars().all(|letter| letter.is_ascii_hexdigit())
}

const SINGLE_ANCESTOR_CALLS: usize = 32;

fn list_head_commits(dir: &Path, links: &[TraceLink]) -> Option<BTreeSet<String>> {
    let distinct: BTreeSet<&str> = links.iter().map(|link| link.commit.as_str()).collect();
    if distinct.len() <= SINGLE_ANCESTOR_CALLS {
        return None;
    }
    let listed = run_git(dir, &["rev-list", "HEAD"])?;
    Some(listed.lines().map(str::to_owned).collect())
}

pub(crate) fn judge_trace_folder(
    store: &Store,
    dir: &Path,
    layer: &IntentLayer,
    folder: &TraceFolder,
) -> anyhow::Result<Vec<TraceJudgment>> {
    judge_trace_folder_with_scip(store, dir, layer, folder, None)
}

pub(crate) fn judge_trace_folder_with_scip(
    store: &Store,
    dir: &Path,
    layer: &IntentLayer,
    folder: &TraceFolder,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<Vec<TraceJudgment>> {
    let reader = (!folder.links.is_empty())
        .then(|| load_code_reader().ok())
        .flatten();
    let project_files = (!folder.links.is_empty())
        .then(|| crate::new_links::list_project_files(dir))
        .flatten();
    judge_trace_folder_with_reader(
        store,
        dir,
        layer,
        folder,
        project_files.as_deref(),
        reader.as_deref(),
        scip,
    )
}

pub(crate) fn judge_trace_folder_with_reader<R: CodeReader>(
    store: &Store,
    dir: &Path,
    layer: &IntentLayer,
    folder: &TraceFolder,
    project_files: Option<&[String]>,
    reader: Option<&R>,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<Vec<TraceJudgment>> {
    let unreadable = list_unreadable_specs(store, layer)?;
    let has_head = run_git(dir, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).is_some();
    let head_commits = has_head
        .then(|| list_head_commits(dir, &folder.links))
        .flatten();
    let config = store.read_config().unwrap_or_default();
    Ok(judge_trace_links_with_options(
        &folder.links,
        layer,
        &unreadable,
        reader,
        |path: &Path| std::fs::read(dir.join(path)),
        |commit: &str| match &head_commits {
            _ if !has_head => true,
            Some(commits) => commits.contains(commit),
            None => {
                is_commit_name(commit)
                    && run_git(dir, &["merge-base", "--is-ancestor", commit, "HEAD"]).is_some()
            }
        },
        TraceJudgeOptions {
            project_files,
            scip,
            tier1_max_hops: config.verify.read_tier1_max_hops(),
            max_callee_hops: config.verify.read_max_callee_hops(),
        },
    ))
}

pub(crate) fn format_item_name(layer: &IntentLayer, link: &TraceLink) -> String {
    let (spec, block) = split_item_name(link);
    let iri = link.item.format_iri();
    let block = layer
        .items
        .iter()
        .find(|item| item.iri == iri)
        .map_or_else(|| block.to_uppercase(), |item| item.block.clone());
    format!("{spec}:{block}")
}

pub(crate) fn count_state(judgments: &[TraceJudgment], state: TraceState) -> usize {
    judgments
        .iter()
        .filter(|judgment| judgment.state == state)
        .count()
}

pub(crate) fn list_drifts<'a>(
    layer: &IntentLayer,
    judgments: &'a [TraceJudgment],
) -> Vec<(String, &'a TraceJudgment)> {
    let mut drifts: Vec<(String, &TraceJudgment)> = judgments
        .iter()
        .filter(|judgment| judgment.state == TraceState::Drift)
        .map(|judgment| (format_item_name(layer, &judgment.link), judgment))
        .collect();
    drifts.sort_by(|(left_name, left), (right_name, right)| {
        (left_name, &left.link.place, &left.link.file).cmp(&(
            right_name,
            &right.link.place,
            &right.link.file,
        ))
    });
    drifts
}

fn find_current_line<'a>(findings: &'a [IntentFinding], link: &TraceLink) -> Option<&'a str> {
    findings
        .iter()
        .filter(|finding| {
            finding.verdict == IntentVerdict::Convergence
                && finding.place == link.place
                && finding.file == link.file
                && IntentId::make(&finding.spec, &finding.block).is_ok_and(|item| item == link.item)
        })
        .map(|finding| finding.line.trim())
        .find(|line| !line.is_empty() && *line != link.evidence_line)
}

fn clean_cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

pub(crate) fn format_trace_line(
    name: &str,
    judgment: &TraceJudgment,
    findings: &[IntentFinding],
) -> String {
    let link = &judgment.link;
    let commit: String = link.commit.chars().take(7).collect();
    let mut evidence = format!("{} (commit {commit})", link.evidence_line);
    if judgment.is_file_missing {
        evidence.push_str(&format!("; {} does not exist", link.file));
    }
    if let Some(line) = find_current_line(findings, link) {
        evidence.push_str(&format!(" | now: {line}"));
    }
    format!(
        "{}\t{}\t{}\t{}",
        judgment.state.read_name(),
        clean_cell(name),
        clean_cell(&link.file),
        clean_cell(&evidence)
    )
}

struct JudgedProject {
    project: std::path::PathBuf,
    layer: IntentLayer,
    judgments: Vec<TraceJudgment>,
}

fn judge_project(explicit: Option<&Path>) -> anyhow::Result<JudgedProject> {
    let store = project::open_existing(explicit)?;
    let project = store
        .locate_root()
        .parent()
        .context("the store has no project folder")?
        .to_owned();
    let layer = store.read_intent_layer()?;
    let folder = read_trace_folder(&store, &project)?;
    for trace in &folder.broken {
        eprintln!("vg: {} is broken and is not read", trace.file);
    }
    let judgments = judge_trace_folder(&store, &project, &layer, &folder)?;
    Ok(JudgedProject {
        project,
        layer,
        judgments,
    })
}

fn parse_item_name(target: &str) -> Option<IntentId> {
    let (spec, block) = target.split_once(':')?;
    let is_block = !block.is_empty() && block.chars().all(|letter| letter.is_ascii_alphanumeric());
    (is_spec_id(spec) && is_block)
        .then(|| IntentId::make(spec, block).ok())
        .flatten()
}

fn make_relative_path(project: &Path, target: &str) -> String {
    let given = Path::new(target);
    let relative = if given.is_absolute() {
        let root = project
            .canonicalize()
            .unwrap_or_else(|_| project.to_owned());
        let real = given.canonicalize().unwrap_or_else(|_| given.to_owned());
        real.strip_prefix(&root)
            .or_else(|_| given.strip_prefix(&root))
            .or_else(|_| given.strip_prefix(project))
            .unwrap_or(given)
            .to_string_lossy()
            .replace('\\', "/")
    } else {
        target.replace('\\', "/")
    };
    relative.trim_start_matches("./").to_owned()
}

fn list_lines_of(
    judged: &JudgedProject,
    is_wanted: impl Fn(&TraceLink) -> bool,
) -> Vec<(String, &TraceJudgment)> {
    let mut found: Vec<(String, &TraceJudgment)> = judged
        .judgments
        .iter()
        .filter(|judgment| is_wanted(&judgment.link))
        .map(|judgment| (format_item_name(&judged.layer, &judgment.link), judgment))
        .collect();
    found.sort_by(|(left_name, left), (right_name, right)| {
        (left_name, &left.link.place, &left.link.file).cmp(&(
            right_name,
            &right.link.place,
            &right.link.file,
        ))
    });
    found
}

fn format_iri_name(layer: &IntentLayer, iri: &str) -> String {
    layer.items.iter().find(|item| item.iri == iri).map_or_else(
        || iri.trim_start_matches(IntentId::NAMESPACE).to_owned(),
        |item| format!("{}:{}", item.spec, item.block),
    )
}

fn list_replaced_items(layer: &IntentLayer, start: &str) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::from([start.to_owned()]);
    let mut ordered = Vec::new();
    let mut waiting = vec![start.to_owned()];
    while let Some(iri) = waiting.pop() {
        let Some(item) = layer.items.iter().find(|item| item.iri == iri) else {
            continue;
        };
        for older in &item.supersedes {
            if seen.insert(older.clone()) {
                ordered.push(older.clone());
                waiting.push(older.clone());
            }
        }
    }
    ordered
}

fn list_item_lines(judged: &JudgedProject, item: &IntentId) -> Vec<String> {
    let iri = item.format_iri();
    let mut lines: Vec<String> = judged
        .layer
        .items
        .iter()
        .filter(|newer| newer.supersedes.contains(&iri))
        .map(|newer| {
            format!(
                "{} is replaced by {}:{}",
                format_iri_name(&judged.layer, &iri),
                newer.spec,
                newer.block
            )
        })
        .collect();
    let mut chain = vec![iri.clone()];
    chain.extend(list_replaced_items(&judged.layer, &iri));
    for wanted in chain {
        lines.extend(
            list_lines_of(judged, |link| link.item.format_iri() == wanted)
                .into_iter()
                .map(|(name, judgment)| format_trace_line(&name, judgment, &[])),
        );
    }
    lines
}

pub(crate) fn show_trace(explicit: Option<&Path>, target: &str) -> anyhow::Result<()> {
    let judged = judge_project(explicit)?;
    let (lines, has_links) = match parse_item_name(target) {
        Some(item) => {
            let lines = list_item_lines(&judged, &item);
            let has_links = lines.iter().any(|line| line.contains('\t'));
            (lines, has_links)
        }
        None => {
            let path = make_relative_path(&judged.project, target);
            let lines: Vec<String> = list_lines_of(&judged, |link| link.file == path)
                .into_iter()
                .map(|(name, judgment)| format_trace_line(&name, judgment, &[]))
                .collect();
            let has_links = !lines.is_empty();
            (lines, has_links)
        }
    };
    for line in &lines {
        println!("{line}");
    }
    if !has_links {
        println!("no trace links for {target}");
    }
    Ok(())
}

const UNMAPPED: &str = "unmapped";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
struct LivePlace {
    #[serde(skip)]
    is_unmapped: bool,
    concept: String,
    place: String,
    item: String,
    evidence_line: String,
}

fn list_live_places(store: &Store, judged: &JudgedProject) -> anyhow::Result<Vec<LivePlace>> {
    let map = store.read_concept_map()?;
    let mut places: Vec<LivePlace> = judged
        .judgments
        .iter()
        .filter(|judgment| judgment.state == TraceState::Alive)
        .map(|judgment| {
            let link = &judgment.link;
            let concept = map.find_concept(&link.file);
            let names_the_file = link.place.contains('#')
                && vg_verify::normalize_place(&link.place).as_deref() == Some(link.file.as_str());
            LivePlace {
                is_unmapped: concept.is_none(),
                concept: concept.unwrap_or(UNMAPPED).to_owned(),
                place: if names_the_file {
                    link.place.clone()
                } else {
                    link.file.clone()
                },
                item: format_item_name(&judged.layer, link),
                evidence_line: link.evidence_line.clone(),
            }
        })
        .collect();
    places.sort();
    places.dedup();
    Ok(places)
}

pub(crate) fn show_trace_places(explicit: Option<&Path>, as_json: bool) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let judged = judge_project(explicit)?;
    let places = list_live_places(&store, &judged)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&places)?);
        return Ok(());
    }
    for place in &places {
        println!(
            "{}\t{}\t{}\t{}",
            clean_cell(&place.concept),
            clean_cell(&place.place),
            clean_cell(&place.item),
            clean_cell(&place.evidence_line)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_link(block: &str, line: &str) -> TraceLink {
        TraceLink {
            item: IntentId::make("2026-12-11-refund", block).unwrap(),
            place: format!("src/refund.rs#{block}"),
            file: "src/refund.rs".to_owned(),
            evidence_line: line.to_owned(),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            target_hash: String::new(),
        }
    }

    #[test]
    fn a7_a_link_that_breaks_the_shape_is_dropped_and_told_and_the_rest_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        let good = make_link("M1", "pub fn validate() {}");
        let empty = make_link("M2", "");
        let traces = BTreeMap::from([(
            "2026-12-11-refund".to_owned(),
            vec![good.clone(), empty.clone()],
        )]);
        let notices = write_checked_traces(&store, &traces).unwrap();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert!(
            notices[0].starts_with("dropped 2026-12-11-refund-m2\t"),
            "{notices:?}"
        );
        let text = std::fs::read_to_string(store.locate_trace_file("2026-12-11-refund")).unwrap();
        assert!(check_trace_shape(&text).unwrap().is_empty());
        assert_eq!(
            store.read_trace_file("2026-12-11-refund").unwrap(),
            vec![good]
        );
    }

    #[test]
    fn a4_the_current_line_follows_a_drift_line_only_for_the_same_place_converging_on_another_line()
    {
        let judgment = TraceJudgment {
            link: make_link("M1", "fn refund(a: u8) {}"),
            state: TraceState::Drift,
            is_file_missing: false,
        };
        let find = |verdict, place: &str, line: &str| IntentFinding {
            verdict,
            proof: vg_verify::ProofStrength::None,
            spec: "2026-12-11-refund".to_owned(),
            block: "M1".to_owned(),
            place: place.to_owned(),
            file: "src/refund.rs".to_owned(),
            evidence: line.to_owned(),
            line: line.to_owned(),
            commit: String::new(),
            target_hash: String::new(),
        };
        let name = "2026-12-11-refund:M1";
        let plain =
            "Drift\t2026-12-11-refund:M1\tsrc/refund.rs\tfn refund(a: u8) {} (commit 0123456)";
        let changed = find(
            IntentVerdict::Convergence,
            "src/refund.rs#M1",
            "  fn refund(a: u8, b: u8) {}",
        );
        assert_eq!(
            format_trace_line(name, &judgment, &[changed]),
            format!("{plain} | now: fn refund(a: u8, b: u8) {{}}")
        );
        for other in [
            find(IntentVerdict::Absence, "src/refund.rs#M1", "fn other() {}"),
            find(
                IntentVerdict::Convergence,
                "src/refund.rs#M2",
                "fn other() {}",
            ),
            find(
                IntentVerdict::Convergence,
                "src/refund.rs#M1",
                "fn refund(a: u8) {}",
            ),
            find(IntentVerdict::Convergence, "src/refund.rs#M1", ""),
        ] {
            assert_eq!(format_trace_line(name, &judgment, &[other]), plain);
        }
        let missing = TraceJudgment {
            is_file_missing: true,
            ..judgment
        };
        assert_eq!(
            format_trace_line(name, &missing, &[]),
            format!("{plain}; src/refund.rs does not exist")
        );
    }

    #[test]
    fn only_converged_spec_items_with_a_line_become_links() {
        let finding = |verdict, spec: &str, place: &str, line: &str| IntentFinding {
            verdict,
            proof: vg_verify::ProofStrength::None,
            spec: spec.to_owned(),
            block: if spec.is_empty() {
                String::new()
            } else {
                "M1".to_owned()
            },
            place: place.to_owned(),
            file: "src/a.rs".to_owned(),
            evidence: line.to_owned(),
            line: line.to_owned(),
            commit: "c".to_owned(),
            target_hash: String::new(),
        };
        let findings = vec![
            finding(
                IntentVerdict::Convergence,
                "2026-12-11-refund",
                "src/a.rs#f",
                "fn f() {}",
            ),
            finding(
                IntentVerdict::Absence,
                "2026-12-11-refund",
                "src/a.rs#g",
                "fn g() {}",
            ),
            finding(IntentVerdict::Convergence, "", "환불", "src/a.rs"),
            finding(
                IntentVerdict::Convergence,
                "2026-12-11-refund",
                "src/a.rs",
                "",
            ),
        ];
        let mut links = BTreeMap::new();
        let mut without_line = BTreeSet::new();
        apply_findings(&mut links, &findings, "c1", &mut without_line);
        assert_eq!(links.len(), 1);
        assert_eq!(without_line.len(), 1);
        let link = links.values().next().unwrap();
        assert_eq!(
            (link.place.as_str(), link.commit.as_str()),
            ("src/a.rs#f", "c1")
        );
        apply_findings(&mut links, &findings, "c2", &mut without_line);
        assert_eq!(links.values().next().unwrap().commit, "c1");
    }
}
