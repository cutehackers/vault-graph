use std::path::Path;

use vg_store::{Sharing, Store, StoreError};

use crate::gitflow::run_git;

pub(crate) const TRACE_STATUS: &str = "trace-status";
pub(crate) const TRACE_TIP: &str = "trace-tip";
const STATUS_HEAD: &str = "vg-trace-status 1";
const TIP_HEAD: &str = "vg-trace-tip 1";
const TOLD: &str = "told";
const STOPPED: &str = "the recorder stopped before it finished";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Running { process: u32 },
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TraceStatus {
    pub(crate) state: State,
    pub(crate) commit: Option<String>,
    pub(crate) count: usize,
    pub(crate) error: Option<String>,
    pub(crate) told: bool,
}

impl TraceStatus {
    pub(crate) fn make_running(process: u32) -> Self {
        Self {
            state: State::Running { process },
            commit: None,
            count: 0,
            error: None,
            told: false,
        }
    }

    pub(crate) fn make_done(commit: Option<String>, count: usize) -> Self {
        Self {
            state: State::Done,
            commit,
            count,
            error: None,
            told: false,
        }
    }

    pub(crate) fn make_failed(commit: Option<String>, count: usize, error: &str) -> Self {
        Self {
            state: State::Failed,
            commit,
            count,
            error: Some(error.to_owned()),
            told: false,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != STATUS_HEAD {
            return None;
        }
        let mut state = None;
        let mut process = None;
        let mut status = Self::make_done(None, 0);
        for line in lines {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "state" => state = Some(value.to_owned()),
                "process" => process = value.parse().ok(),
                "commit" => status.commit = Some(value.to_owned()),
                "count" => status.count = value.parse().unwrap_or(0),
                "error" => status.error = Some(value.to_owned()),
                TOLD => status.told = true,
                _ => {}
            }
        }
        status.state = match (state.as_deref()?, process) {
            ("running", Some(process)) => State::Running { process },
            ("done", _) => State::Done,
            ("failed", _) => State::Failed,
            _ => return None,
        };
        Some(status)
    }

    fn format(&self) -> String {
        let mut out = format!("{STATUS_HEAD}\n");
        match self.state {
            State::Running { process } => {
                out.push_str(&format!("state running\nprocess {process}\n"));
            }
            State::Done => out.push_str("state done\n"),
            State::Failed => out.push_str("state failed\n"),
        }
        if let Some(commit) = &self.commit {
            out.push_str(&format!("commit {commit}\n"));
        }
        out.push_str(&format!("count {}\n", self.count));
        if let Some(error) = &self.error {
            let error = error.replace(['\r', '\n'], " ");
            out.push_str(&format!("error {error}\n"));
        }
        if self.told {
            out.push_str(&format!("{TOLD}\n"));
        }
        out
    }

    fn settle(self, is_alive: impl Fn(u32) -> bool) -> Self {
        match self.state {
            State::Running { process } if !is_alive(process) => Self {
                state: State::Failed,
                error: Some(STOPPED.to_owned()),
                told: false,
                ..self
            },
            _ => self,
        }
    }

    pub(crate) fn is_finished(&self) -> bool {
        matches!(self.state, State::Done | State::Failed)
    }
}

pub(crate) fn write_status(store: &Store, status: &TraceStatus) -> Result<(), StoreError> {
    store.write_cache(TRACE_STATUS, &status.format())
}

fn read_status_with(store: &Store, is_alive: impl Fn(u32) -> bool) -> Option<TraceStatus> {
    store
        .read_cache(TRACE_STATUS)
        .ok()
        .flatten()
        .and_then(|text| TraceStatus::parse(&text))
        .map(|status| status.settle(is_alive))
}

pub(crate) fn read_status(store: &Store) -> Option<TraceStatus> {
    read_status_with(store, is_process_alive)
}

fn take_notice_with(store: &Store, is_alive: impl Fn(u32) -> bool) -> Option<TraceStatus> {
    let status = read_status_with(store, is_alive)?;
    if !status.is_finished() || status.told {
        return None;
    }
    let told = TraceStatus {
        told: true,
        ..status.clone()
    };
    write_status(store, &told).ok()?;
    Some(status)
}

pub(crate) fn take_notice(store: &Store) -> Option<TraceStatus> {
    take_notice_with(store, is_process_alive)
}

#[cfg(unix)]
fn is_process_alive(process: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &process.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(not(unix))]
fn is_process_alive(_process: u32) -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TraceTip {
    pub(crate) commit: String,
    pub(crate) branch: String,
    pub(crate) sharing: Sharing,
}

impl TraceTip {
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != TIP_HEAD {
            return None;
        }
        let (mut commit, mut branch, mut sharing) = (None, None, None);
        for line in lines {
            match line.split_once(' ') {
                Some(("commit", value)) if !value.is_empty() => commit = Some(value.to_owned()),
                Some(("branch", value)) if !value.is_empty() => branch = Some(value.to_owned()),
                Some(("mode", "solo")) => sharing = Some(Sharing::Solo),
                Some(("mode", "team")) => sharing = Some(Sharing::Team),
                _ => {}
            }
        }
        Some(Self {
            commit: commit?,
            branch: branch?,
            sharing: sharing?,
        })
    }

    fn format(&self) -> String {
        let mode = match self.sharing {
            Sharing::Solo => "solo",
            Sharing::Team => "team",
        };
        format!(
            "{TIP_HEAD}\ncommit {}\nbranch {}\nmode {mode}\n",
            self.commit, self.branch
        )
    }
}

pub(crate) fn read_tip(store: &Store) -> Option<TraceTip> {
    store
        .read_cache(TRACE_TIP)
        .ok()
        .flatten()
        .and_then(|text| TraceTip::parse(&text))
}

pub(crate) fn write_tip_after<T>(
    store: &Store,
    tip: &TraceTip,
    write_trace: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let written = write_trace()?;
    store.write_cache(TRACE_TIP, &tip.format())?;
    Ok(written)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rebuild {
    Missing,
    Branch,
    Mode,
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Start {
    Current,
    Continue { from: String },
    Rebuild(Rebuild),
}

fn choose_start_with(
    cached: Option<&TraceTip>,
    branch: &str,
    sharing: Sharing,
    tip: &str,
    is_ancestor: impl Fn(&str, &str) -> bool,
) -> Start {
    let Some(cached) = cached else {
        return Start::Rebuild(Rebuild::Missing);
    };
    if cached.branch != branch {
        Start::Rebuild(Rebuild::Branch)
    } else if cached.sharing != sharing {
        Start::Rebuild(Rebuild::Mode)
    } else if cached.commit == tip {
        Start::Current
    } else if is_ancestor(&cached.commit, tip) {
        Start::Continue {
            from: cached.commit.clone(),
        }
    } else {
        Start::Rebuild(Rebuild::History)
    }
}

pub(crate) fn choose_start(
    project: &Path,
    cached: Option<&TraceTip>,
    branch: &str,
    sharing: Sharing,
    tip: &str,
) -> Start {
    choose_start_with(cached, branch, sharing, tip, |older, newer| {
        run_git(project, &["merge-base", "--is-ancestor", older, newer]).is_some()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        (dir, store)
    }

    fn make_tip(commit: &str, branch: &str, sharing: Sharing) -> TraceTip {
        TraceTip {
            commit: commit.to_owned(),
            branch: branch.to_owned(),
            sharing,
        }
    }

    #[test]
    fn the_status_text_reads_back_the_same() {
        for status in [
            TraceStatus::make_running(42),
            TraceStatus::make_done(Some("abc".into()), 7),
            TraceStatus::make_failed(Some("abc".into()), 3, "git failed"),
            TraceStatus {
                told: true,
                ..TraceStatus::make_done(None, 0)
            },
        ] {
            assert_eq!(TraceStatus::parse(&status.format()), Some(status));
        }
    }

    #[test]
    fn an_error_text_over_several_lines_stays_one_line() {
        let status = TraceStatus::make_failed(None, 0, "first\nsecond\r\nthird");
        let read = TraceStatus::parse(&status.format()).unwrap();
        assert_eq!(read.error.as_deref(), Some("first second  third"));
    }

    #[test]
    fn text_without_the_head_line_or_a_state_is_not_a_status() {
        assert_eq!(TraceStatus::parse("state done\n"), None);
        assert_eq!(TraceStatus::parse("vg-trace-status 1\ncount 3\n"), None);
        assert_eq!(
            TraceStatus::parse("vg-trace-status 1\nstate running\n"),
            None
        );
    }

    #[test]
    fn running_without_its_process_reads_as_failed() {
        let (_dir, store) = make_store();
        write_status(&store, &TraceStatus::make_running(42)).unwrap();
        let read = read_status_with(&store, |_| false).unwrap();
        assert_eq!(read.state, State::Failed);
        assert_eq!(read.error.as_deref(), Some(STOPPED));
        assert!(!read.told);
        let alive = read_status_with(&store, |process| process == 42).unwrap();
        assert_eq!(alive.state, State::Running { process: 42 });
    }

    #[test]
    fn this_process_is_alive() {
        assert!(is_process_alive(std::process::id()));
    }

    #[cfg(unix)]
    #[test]
    fn an_ended_process_is_not_alive() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let process = child.id();
        child.wait().unwrap();
        assert!(!is_process_alive(process));
    }

    #[test]
    fn a_finished_status_is_told_once() {
        let (_dir, store) = make_store();
        write_status(&store, &TraceStatus::make_done(Some("abc".into()), 5)).unwrap();
        let told = take_notice_with(&store, |_| true).unwrap();
        assert_eq!(told.state, State::Done);
        assert_eq!(told.count, 5);
        assert_eq!(take_notice_with(&store, |_| true), None);
        assert!(read_status_with(&store, |_| true).unwrap().told);
    }

    #[test]
    fn a_failure_and_a_stopped_recorder_are_told_once() {
        let (_dir, store) = make_store();
        write_status(&store, &TraceStatus::make_failed(None, 0, "bad")).unwrap();
        assert_eq!(
            take_notice_with(&store, |_| true).unwrap().error.as_deref(),
            Some("bad")
        );
        assert_eq!(take_notice_with(&store, |_| true), None);
        write_status(&store, &TraceStatus::make_running(42)).unwrap();
        assert_eq!(take_notice_with(&store, |_| true), None);
        let stopped = take_notice_with(&store, |_| false).unwrap();
        assert_eq!(stopped.state, State::Failed);
        assert_eq!(take_notice_with(&store, |_| false), None);
    }

    #[test]
    fn no_status_tells_nothing() {
        let (_dir, store) = make_store();
        assert_eq!(read_status(&store), None);
        assert_eq!(take_notice(&store), None);
    }

    #[test]
    fn the_tip_text_reads_back_the_same() {
        for tip in [
            make_tip("abc", "main", Sharing::Solo),
            make_tip("def", "release/2", Sharing::Team),
        ] {
            assert_eq!(TraceTip::parse(&tip.format()), Some(tip));
        }
        assert_eq!(TraceTip::parse("vg-trace-tip 1\ncommit abc\n"), None);
    }

    #[test]
    fn the_tip_changes_only_after_the_trace_is_written() {
        let (_dir, store) = make_store();
        let old = make_tip("abc", "main", Sharing::Team);
        write_tip_after(&store, &old, || Ok(())).unwrap();
        assert_eq!(read_tip(&store), Some(old.clone()));
        let new = make_tip("def", "main", Sharing::Team);
        let failed = write_tip_after(&store, &new, || -> anyhow::Result<()> {
            assert_eq!(read_tip(&store), Some(old.clone()));
            anyhow::bail!("disk full")
        });
        assert!(failed.is_err());
        assert_eq!(read_tip(&store), Some(old));
        assert_eq!(write_tip_after(&store, &new, || Ok(3)).unwrap(), 3);
        assert_eq!(read_tip(&store), Some(new));
    }

    #[test]
    fn the_start_rebuilds_when_the_cache_branch_mode_or_history_do_not_match() {
        let cached = make_tip("abc", "main", Sharing::Team);
        let ancestor = |older: &str, newer: &str| older == "abc" && newer == "def";
        let choose = |cached: Option<&TraceTip>, branch: &str, sharing: Sharing, tip: &str| {
            choose_start_with(cached, branch, sharing, tip, ancestor)
        };
        assert_eq!(
            choose(None, "main", Sharing::Team, "def"),
            Start::Rebuild(Rebuild::Missing)
        );
        assert_eq!(
            choose(Some(&cached), "release", Sharing::Team, "def"),
            Start::Rebuild(Rebuild::Branch)
        );
        assert_eq!(
            choose(Some(&cached), "main", Sharing::Solo, "def"),
            Start::Rebuild(Rebuild::Mode)
        );
        assert_eq!(
            choose(Some(&cached), "main", Sharing::Team, "xyz"),
            Start::Rebuild(Rebuild::History)
        );
        assert_eq!(
            choose(Some(&cached), "main", Sharing::Team, "abc"),
            Start::Current
        );
        assert_eq!(
            choose(Some(&cached), "main", Sharing::Team, "def"),
            Start::Continue { from: "abc".into() }
        );
    }

    #[test]
    fn the_start_asks_git_whether_the_cached_commit_is_an_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(project)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(status.status.success());
            String::from_utf8_lossy(&status.stdout).trim().to_owned()
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let first = git(&["rev-parse", "HEAD"]);
        git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let second = git(&["rev-parse", "HEAD"]);
        git(&["reset", "-q", "--hard", &first]);
        git(&["commit", "-q", "--allow-empty", "-m", "other"]);
        let rewritten = git(&["rev-parse", "HEAD"]);
        let cached = make_tip(&first, "main", Sharing::Solo);
        assert_eq!(
            choose_start(project, Some(&cached), "main", Sharing::Solo, &second),
            Start::Continue {
                from: first.clone()
            }
        );
        let cached = make_tip(&second, "main", Sharing::Solo);
        assert_eq!(
            choose_start(project, Some(&cached), "main", Sharing::Solo, &rewritten),
            Start::Rebuild(Rebuild::History)
        );
    }
}
