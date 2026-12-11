use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use anyhow::Context as _;
use vg_model::trace::{TraceLink, write_trace_file};
use vg_model::{IntentId, is_spec_id};
use vg_store::{ConceptMap, IntentLayer, Sharing, Store, read_concept_text, read_intent_text};
use vg_verify::{
    AstGrepReader, IntentFinding, IntentVerdict, RuleChecker, ShaclChecker, ShapeViolation,
    check_intent, check_trace_shape, find_broken_links,
};

use crate::TraceAction;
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
    let (stored, unreadable) = read_stored_traces(store, &ShaclChecker)?;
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
        write_checked_traces(store, &ShaclChecker, &traces)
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
    let reader = AstGrepReader::load().context("cannot load the code readers")?;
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
        let findings = check_intent(
            &layer,
            &map,
            Some(&files),
            &reader,
            |path: &Path| tree.read_file(project, &cache, path),
            None,
            commit,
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
    checker: &impl RuleChecker,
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
            .filter(|text| check_trace_shape(checker, text).is_ok_and(|found| found.is_empty()))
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
        if name.contains('/') || !name.ends_with(".ttl") {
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
            Some(link) if link.evidence_line == line => {}
            Some(link) => {
                line.clone_into(&mut link.evidence_line);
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
    checker: &impl RuleChecker,
    traces: &BTreeMap<String, Vec<TraceLink>>,
) -> anyhow::Result<Vec<String>> {
    let mut notices = Vec::new();
    let mut checked = BTreeMap::new();
    for (spec, links) in traces {
        let broken = find_broken_links(checker, links)?;
        for link in &broken {
            let violations =
                check_trace_shape(checker, &write_trace_file(std::slice::from_ref(link)))?;
            notices.push(format_dropped(link, &violations));
        }
        let kept: Vec<TraceLink> = links
            .iter()
            .filter(|link| !broken.contains(link))
            .cloned()
            .collect();
        if !kept.is_empty() && !check_trace_shape(checker, &write_trace_file(&kept))?.is_empty() {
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
        let notices = write_checked_traces(&store, &ShaclChecker, &traces).unwrap();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert!(
            notices[0].starts_with("dropped 2026-12-11-refund-m2\t"),
            "{notices:?}"
        );
        let text = std::fs::read_to_string(store.locate_trace_file("2026-12-11-refund")).unwrap();
        assert!(check_trace_shape(&ShaclChecker, &text).unwrap().is_empty());
        assert_eq!(
            store.read_trace_file("2026-12-11-refund").unwrap(),
            vec![good]
        );
    }

    #[test]
    fn only_converged_spec_items_with_a_line_become_links() {
        let finding = |verdict, spec: &str, place: &str, line: &str| IntentFinding {
            verdict,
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
