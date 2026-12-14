use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use vg_model::IntentId;
use vg_store::{Store, read_intent_text};
use vg_verify::INTENT_LINKS;

use crate::gitflow::run_git;

const HEAD_LINE: &str = "vg-intent-links 2";
const SEEN_WORK: &str = "# work ";
pub(crate) const DEFAULT_BRANCHES: [&str; 5] = [
    "origin/HEAD",
    "origin/main",
    "origin/master",
    "main",
    "master",
];
const TRAILER: &str = "implements:";
const INTENT_FOLDER: &str = ".vg/ontology/intent/";
const RECORD: char = '\u{1e}';
const UNIT: char = '\u{1f}';
const LOG_FORMAT: &str = "--format=%x1e%H%x1f%P%x1f%B%x1f";
const REF_FILES: [&str; 6] = [
    "packed-refs",
    "refs/remotes/origin/HEAD",
    "refs/remotes/origin/main",
    "refs/remotes/origin/master",
    "refs/heads/main",
    "refs/heads/master",
];

#[derive(Debug, Default, PartialEq, Eq)]
struct Observed {
    branch: String,
    tip: String,
    seen_work: BTreeSet<String>,
    links: BTreeSet<(String, String)>,
}

impl Observed {
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let head = lines.next()?.strip_prefix(HEAD_LINE)?;
        let mut fields = head.split_whitespace();
        let (branch, tip) = (fields.next()?.to_owned(), fields.next()?.to_owned());
        if fields.next().is_some() {
            return None;
        }
        let mut observed = Self {
            branch,
            tip,
            ..Self::default()
        };
        for line in lines {
            if let Some(iri) = line.strip_prefix(SEEN_WORK) {
                observed.seen_work.insert(iri.to_owned());
            } else if let Some((iri, path)) = line.split_once('\t') {
                observed.links.insert((iri.to_owned(), path.to_owned()));
            }
        }
        Some(observed)
    }

    fn format(&self) -> String {
        let mut out = format!("{HEAD_LINE} {} {}\n", self.branch, self.tip);
        for iri in &self.seen_work {
            out.push_str(&format!("{SEEN_WORK}{iri}\n"));
        }
        for (iri, path) in &self.links {
            out.push_str(&format!("{iri}\t{path}\n"));
        }
        out
    }

    fn rename(&mut self, from: &str, to: &str) {
        let moved: Vec<String> = self
            .links
            .iter()
            .filter(|(_, path)| path == from)
            .map(|(iri, _)| iri.clone())
            .collect();
        for iri in moved {
            self.links.remove(&(iri.clone(), from.to_owned()));
            self.links.insert((iri, to.to_owned()));
        }
    }

    fn remove_path(&mut self, path: &str) {
        self.links.retain(|(_, have)| have != path);
    }

    fn link(&mut self, items: &[String], files: &BTreeSet<String>) {
        for item in items {
            for file in files {
                self.links.insert((item.clone(), file.clone()));
            }
        }
    }
}

#[derive(Debug, Default)]
struct Change {
    renamed: Vec<(String, String)>,
    removed: Vec<String>,
    present: BTreeSet<String>,
}

fn strip_prefix(prefix: &str, path: &str) -> Option<String> {
    path.strip_prefix(prefix)
        .filter(|rest| !rest.is_empty())
        .map(str::to_owned)
}

fn parse_name_status<'a>(lines: impl Iterator<Item = &'a str>, prefix: &str) -> Change {
    let mut change = Change::default();
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        let Some(status) = fields.first().and_then(|status| status.chars().next()) else {
            continue;
        };
        match (status, fields.get(1), fields.get(2)) {
            ('R', Some(old), Some(new)) => {
                match (strip_prefix(prefix, old), strip_prefix(prefix, new)) {
                    (Some(old), Some(new)) => {
                        change.present.insert(new.clone());
                        change.renamed.push((old, new));
                    }
                    (Some(old), None) => change.removed.push(old),
                    (None, Some(new)) => {
                        change.present.insert(new);
                    }
                    (None, None) => {}
                }
            }
            ('C', Some(_), Some(new)) => {
                if let Some(new) = strip_prefix(prefix, new) {
                    change.present.insert(new);
                }
            }
            ('D', Some(path), None) => {
                if let Some(path) = strip_prefix(prefix, path) {
                    change.removed.push(path);
                }
            }
            (_, Some(path), None) => {
                if let Some(path) = strip_prefix(prefix, path) {
                    change.present.insert(path);
                }
            }
            _ => {}
        }
    }
    change
}

#[derive(Debug)]
struct Step {
    hash: String,
    parents: Vec<String>,
    body: String,
    change: Change,
}

fn parse_log(text: &str, prefix: &str) -> Vec<Step> {
    text.split(RECORD)
        .filter(|record| !record.trim().is_empty())
        .filter_map(|record| {
            let mut units = record.splitn(4, UNIT);
            let hash = units.next()?.trim().to_owned();
            let parents = units
                .next()?
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            let body = units.next()?.to_owned();
            let rest = units.next().unwrap_or("");
            let change = parse_name_status(
                rest.lines()
                    .map(str::trim_end)
                    .filter(|line| !line.is_empty()),
                prefix,
            );
            Some(Step {
                hash,
                parents,
                body,
                change,
            })
        })
        .collect()
}

fn list_implemented(body: &str) -> Vec<String> {
    let mut items = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        let Some(head) = line.get(..TRAILER.len()) else {
            continue;
        };
        if !head.eq_ignore_ascii_case(TRAILER) {
            continue;
        }
        let value = line.get(TRAILER.len()..).unwrap_or("");
        for reference in value.split(',') {
            let Some((spec, block)) = reference.trim().split_once(':') else {
                continue;
            };
            if let Ok(id) = IntentId::make(spec.trim(), block.trim()) {
                let iri = id.format_iri();
                if !items.contains(&iri) {
                    items.push(iri);
                }
            }
        }
    }
    items
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordBranch {
    pub(crate) name: String,
    pub(crate) tip: String,
}

fn read_commit(project: &Path, name: &str) -> Option<String> {
    run_git(
        project,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )
    .map(|text| text.trim().to_owned())
    .filter(|hash| !hash.is_empty())
}

pub(crate) fn find_default_tip(project: &Path, configured: Option<&str>) -> Option<RecordBranch> {
    if let Some(name) = configured {
        return read_commit(project, name).map(|tip| RecordBranch {
            name: name.to_owned(),
            tip,
        });
    }
    DEFAULT_BRANCHES.iter().find_map(|name| {
        read_commit(project, name).map(|tip| RecordBranch {
            name: (*name).to_owned(),
            tip,
        })
    })
}

pub(crate) fn find_default_branch(project: &Path) -> Option<String> {
    let found = find_default_tip(project, None)?;
    run_git(
        project,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--verify",
            "--quiet",
            &found.name,
        ],
    )
    .map(|text| text.trim().to_owned())
    .filter(|name| !name.is_empty() && name != "HEAD")
    .or(Some(found.name))
}

pub(crate) fn read_configured_branch(store: &Store) -> Option<String> {
    match store.read_config() {
        Ok(config) => config.trace.branch,
        Err(err) => {
            eprintln!("vg hook: the record branch was not read: {err}");
            None
        }
    }
}

fn is_ancestor(project: &Path, older: &str, newer: &str) -> bool {
    run_git(project, &["merge-base", "--is-ancestor", older, newer]).is_some()
}

pub(crate) enum IntentStart {
    Absent,
    FromRoot,
    After(String),
}

pub(crate) fn find_intent_start(project: &Path, tip: &str) -> IntentStart {
    let Some(first) = run_git(
        project,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "--format=%H",
            tip,
            "--",
            INTENT_FOLDER,
        ],
    )
    .and_then(|text| text.lines().next().map(str::to_owned)) else {
        return IntentStart::Absent;
    };
    run_git(
        project,
        &["rev-parse", "--verify", "--quiet", &format!("{first}^")],
    )
    .map(|text| text.trim().to_owned())
    .filter(|hash| !hash.is_empty())
    .map_or(IntentStart::FromRoot, IntentStart::After)
}

fn find_first_range(project: &Path, tip: &str) -> String {
    match find_intent_start(project, tip) {
        IntentStart::After(start) => format!("{start}..{tip}"),
        IntentStart::Absent | IntentStart::FromRoot => tip.to_owned(),
    }
}

fn read_branch_commits(project: &Path, prefix: &str, step: &Step) -> Vec<Step> {
    let Some(first) = step.parents.first() else {
        return Vec::new();
    };
    let range = format!("{first}..{}", step.hash);
    run_git(
        project,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--no-merges",
            "-M",
            "--name-status",
            LOG_FORMAT,
            &range,
        ],
    )
    .map(|text| parse_log(&text, prefix))
    .unwrap_or_default()
}

fn observe_work(project: &Path, prefix: &str, observed: &mut Observed, step: &Step) {
    for path in &step.change.present {
        if !path.starts_with(INTENT_FOLDER) || !path.ends_with(".json") {
            continue;
        }
        let object = format!("{}:{prefix}{path}", step.hash);
        let Some(text) = run_git(project, &["show", &object]) else {
            continue;
        };
        let Ok(layer) = read_intent_text(Path::new(path), &text) else {
            continue;
        };
        for work in layer.work {
            if !observed.seen_work.insert(work.iri.clone()) {
                continue;
            }
            let files: BTreeSet<String> = work
                .files
                .iter()
                .filter_map(|file| vg_verify::normalize_place(file))
                .filter(|file| step.change.present.contains(file))
                .collect();
            observed.link(&work.items, &files);
        }
    }
}

fn observe_step(project: &Path, prefix: &str, observed: &mut Observed, step: &Step) {
    for (from, to) in &step.change.renamed {
        observed.rename(from, to);
    }
    for path in &step.change.removed {
        observed.remove_path(path);
    }
    observe_work(project, prefix, observed, step);
    observed.link(&list_implemented(&step.body), &step.change.present);
    if step.parents.len() > 1 {
        for commit in read_branch_commits(project, prefix, step) {
            let files: BTreeSet<String> = commit
                .change
                .present
                .into_iter()
                .filter(|path| step.change.present.contains(path))
                .collect();
            observed.link(&list_implemented(&commit.body), &files);
        }
    }
}

pub(crate) fn refresh_links(store: &Store) {
    let Some(project) = store.locate_root().parent() else {
        return;
    };
    let configured = read_configured_branch(store);
    let Some(RecordBranch { name: branch, tip }) = find_default_tip(project, configured.as_deref())
    else {
        if let Some(name) = configured {
            eprintln!(
                "vg hook: the record branch {name} is not in git, so the observed links were not read. Fetch it or run `vg setup --branch <name>`"
            );
        }
        return;
    };
    let cached = store
        .read_cache(INTENT_LINKS)
        .ok()
        .flatten()
        .and_then(|text| Observed::parse(&text))
        .filter(|cached| cached.branch == branch);
    if cached.as_ref().is_some_and(|cached| cached.tip == tip) {
        return;
    }
    let prefix = run_git(project, &["rev-parse", "--show-prefix"])
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    let (mut observed, range) = match cached {
        Some(cached) if is_ancestor(project, &cached.tip, &tip) => {
            let range = format!("{}..{tip}", cached.tip);
            (cached, range)
        }
        _ => (Observed::default(), find_first_range(project, &tip)),
    };
    let Some(log) = run_git(
        project,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--first-parent",
            "--reverse",
            "--diff-merges=first-parent",
            "-M",
            "--name-status",
            LOG_FORMAT,
            &range,
        ],
    ) else {
        return;
    };
    for step in parse_log(&log, &prefix) {
        observe_step(project, &prefix, &mut observed, &step);
    }
    observed.branch = branch;
    observed.tip = tip;
    if let Err(err) = store.write_cache(INTENT_LINKS, &observed.format()) {
        eprintln!("vg hook: the observed links were not written: {err}");
    }
}

fn find_common_dir(project: &Path) -> Option<PathBuf> {
    let (base, dot_git) = project.ancestors().find_map(|dir| {
        let dot_git = dir.join(".git");
        dot_git.exists().then(|| (dir.to_owned(), dot_git))
    })?;
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let named = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
        if named.is_absolute() {
            named
        } else {
            base.join(named)
        }
    };
    match std::fs::read_to_string(git_dir.join("commondir")) {
        Ok(text) => {
            let named = PathBuf::from(text.trim());
            Some(if named.is_absolute() {
                named
            } else {
                git_dir.join(named)
            })
        }
        Err(_) => Some(git_dir),
    }
}

fn list_branch_ref_files(common: &Path, branch: &str) -> Vec<PathBuf> {
    let mut paths = vec![
        common.join("refs/heads").join(branch),
        common.join("refs/remotes").join(branch),
    ];
    if let Some(full) = branch.strip_prefix("refs/") {
        paths.push(common.join("refs").join(full));
    }
    paths
}

#[must_use]
pub(crate) fn list_ref_files(store: &Store) -> Vec<PathBuf> {
    let mut paths = vec![store.locate_config()];
    let Some(common) = store.locate_root().parent().and_then(find_common_dir) else {
        return paths;
    };
    paths.extend(REF_FILES.iter().map(|name| common.join(name)));
    if let Some(branch) = store
        .read_config()
        .ok()
        .and_then(|config| config.trace.branch)
    {
        paths.extend(list_branch_ref_files(&common, &branch));
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_implements_lines_in_any_case() {
        let body = "Fix refunds\n\nImplements: 2026-12-10-refund:I3, 2026-12-10-refund:D2\nimplements: bad, 2026-12-10-refund:I3\n";
        assert_eq!(
            list_implemented(body),
            [
                "urn:vg:intent:2026-12-10-refund-i3",
                "urn:vg:intent:2026-12-10-refund-d2"
            ]
        );
    }

    #[test]
    fn the_cache_text_reads_back_the_same() {
        let mut observed = Observed {
            branch: "release".into(),
            tip: "abc".into(),
            ..Observed::default()
        };
        observed.seen_work.insert("urn:vg:intent:s-work1".into());
        observed
            .links
            .insert(("urn:vg:intent:s-i3".into(), "src/refund.rs".into()));
        assert_eq!(Observed::parse(&observed.format()), Some(observed));
    }

    #[test]
    fn a_cache_without_a_branch_is_read_as_none() {
        assert_eq!(Observed::parse("vg-intent-links 1 abc\n"), None);
        assert_eq!(Observed::parse("vg-intent-links 2 abc\n"), None);
    }

    #[test]
    fn name_status_keeps_paths_under_the_project_prefix() {
        let change = parse_name_status(
            [
                "M\tapp/src/a.rs",
                "R090\tapp/src/b.rs\tapp/src/c.rs",
                "D\tapp/src/d.rs",
                "A\tother/e.rs",
                "R100\tapp/src/f.rs\tother/f.rs",
            ]
            .into_iter(),
            "app/",
        );
        assert_eq!(
            change.present.into_iter().collect::<Vec<_>>(),
            ["src/a.rs", "src/c.rs"]
        );
        assert_eq!(
            change.renamed,
            [("src/b.rs".to_owned(), "src/c.rs".to_owned())]
        );
        assert_eq!(change.removed, ["src/d.rs", "src/f.rs"]);
    }
}
