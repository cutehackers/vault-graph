use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io;
use std::path::Path;

use crate::git_blobs::BlobReader;
use crate::gitflow::run_git;
use crate::links::{DEFAULT_BRANCHES, RecordBranch, find_default_tip};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BranchError {
    Configured(String),
    Missing(Vec<String>),
}

impl fmt::Display for BranchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configured(name) => write!(
                formatter,
                "the record branch {name} set in config.toml is not in this repository"
            ),
            Self::Missing(tried) => write!(
                formatter,
                "no record branch is set and none of {} is in this repository",
                tried.join(", ")
            ),
        }
    }
}

impl std::error::Error for BranchError {}

pub(crate) fn find_record_branch(
    project: &Path,
    configured: Option<&str>,
) -> Result<RecordBranch, BranchError> {
    find_default_tip(project, configured).ok_or_else(|| match configured {
        Some(name) => BranchError::Configured(name.to_owned()),
        None => BranchError::Missing(
            DEFAULT_BRANCHES
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        ),
    })
}

#[derive(Default)]
pub(crate) struct BlobCache {
    texts: RefCell<HashMap<String, Vec<u8>>>,
    reader: OnceCell<BlobReader>,
}

impl BlobCache {
    fn read_with(
        &self,
        blob: &str,
        read: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<Vec<u8>> {
        if let Some(text) = self.texts.borrow().get(blob) {
            return Ok(text.clone());
        }
        let text = read()?;
        self.texts
            .borrow_mut()
            .insert(blob.to_owned(), text.clone());
        Ok(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommitTree {
    commit: String,
    blobs: BTreeMap<String, String>,
}

fn parse_tree_line(line: &str) -> Option<(String, String)> {
    let (head, path) = line.split_once('\t')?;
    let mut fields = head.split_whitespace();
    let _mode = fields.next()?;
    if fields.next()? != "blob" {
        return None;
    }
    let blob = fields.next()?;
    Some((path.to_owned(), blob.to_owned()))
}

pub(crate) fn read_tree(project: &Path, commit: &str) -> Option<CommitTree> {
    let listed = run_git(project, &["ls-tree", "-r", "-z", commit])?;
    let blobs = listed
        .split('\0')
        .filter(|line| !line.is_empty())
        .filter_map(parse_tree_line)
        .collect();
    Some(CommitTree {
        commit: commit.to_owned(),
        blobs,
    })
}

impl CommitTree {
    pub(crate) fn list_files(&self) -> Vec<String> {
        self.blobs.keys().cloned().collect()
    }

    pub(crate) fn read_file(
        &self,
        project: &Path,
        cache: &BlobCache,
        path: &Path,
    ) -> io::Result<Vec<u8>> {
        let name = path.to_string_lossy();
        let name = name.strip_prefix("./").unwrap_or(&name);
        let Some(blob) = self.blobs.get(name) else {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        };
        cache.read_with(blob, || {
            cache
                .reader
                .get_or_init(|| BlobReader::open(project))
                .read_object(blob)
        })
    }
}

pub(crate) fn list_first_parent(
    project: &Path,
    after: Option<&str>,
    tip: &str,
) -> Option<Vec<String>> {
    let range = after.map_or_else(|| tip.to_owned(), |after| format!("{after}..{tip}"));
    run_git(
        project,
        &["rev-list", "--first-parent", "--reverse", &range, "--"],
    )
    .map(|text| {
        text.lines()
            .map(str::trim)
            .filter(|hash| !hash.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

pub(crate) fn is_shallow(project: &Path) -> bool {
    run_git(project, &["rev-parse", "--is-shallow-repository"])
        .is_some_and(|text| text.trim() == "true")
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::process::Command;

    use super::*;

    fn git(dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "tester")
            .env("GIT_AUTHOR_EMAIL", "tester@example.com")
            .env("GIT_COMMITTER_NAME", "tester")
            .env("GIT_COMMITTER_EMAIL", "tester@example.com")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn write(dir: &Path, path: &str, text: &str) {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn commit_all(dir: &Path, message: &str) -> String {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", message]);
        git(dir, &["rev-parse", "HEAD"])
    }

    fn make_repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]);
        dir
    }

    #[test]
    fn a_cached_blob_is_read_once() {
        let cache = BlobCache::default();
        let reads = Cell::new(0);
        let read = || {
            reads.set(reads.get() + 1);
            Ok(b"text".to_vec())
        };
        assert_eq!(cache.read_with("abc", read).unwrap(), b"text");
        assert_eq!(cache.read_with("abc", read).unwrap(), b"text");
        assert_eq!(reads.get(), 1);
        cache.read_with("def", read).unwrap();
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn a_failed_read_is_not_cached() {
        let cache = BlobCache::default();
        assert!(
            cache
                .read_with("abc", || Err(io::Error::from(io::ErrorKind::NotFound)))
                .is_err()
        );
        assert_eq!(cache.read_with("abc", || Ok(b"x".to_vec())).unwrap(), b"x");
    }

    #[test]
    fn the_tree_lists_and_reads_the_files_of_its_commit_not_the_work_folder() {
        let dir = make_repository();
        write(dir.path(), "src/a.rs", "fn a() {}\n");
        write(dir.path(), "README.md", "one\n");
        let first = commit_all(dir.path(), "first");
        write(dir.path(), "src/a.rs", "fn changed() {}\n");
        write(dir.path(), "src/b.rs", "fn b() {}\n");
        let tree = read_tree(dir.path(), &first).unwrap();
        assert_eq!(tree.list_files(), vec!["README.md", "src/a.rs"]);
        let cache = BlobCache::default();
        assert_eq!(
            tree.read_file(dir.path(), &cache, Path::new("src/a.rs"))
                .unwrap(),
            b"fn a() {}\n"
        );
        assert_eq!(
            tree.read_file(dir.path(), &cache, Path::new("./README.md"))
                .unwrap(),
            b"one\n"
        );
        assert_eq!(
            tree.read_file(dir.path(), &cache, Path::new("src/b.rs"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn the_same_blob_in_two_commits_is_read_from_git_once() {
        let dir = make_repository();
        write(dir.path(), "src/a.rs", "fn a() {}\n");
        let first = commit_all(dir.path(), "first");
        write(dir.path(), "src/b.rs", "fn b() {}\n");
        let second = commit_all(dir.path(), "second");
        let cache = BlobCache::default();
        let path = Path::new("src/a.rs");
        let old = read_tree(dir.path(), &first).unwrap();
        let new = read_tree(dir.path(), &second).unwrap();
        old.read_file(dir.path(), &cache, path).unwrap();
        new.read_file(dir.path(), &cache, path).unwrap();
        new.read_file(dir.path(), &cache, Path::new("src/b.rs"))
            .unwrap();
        assert_eq!(cache.texts.borrow().len(), 2);
    }

    #[test]
    fn a_project_in_a_subfolder_sees_paths_under_its_own_folder() {
        let dir = make_repository();
        write(dir.path(), "app/src/a.rs", "fn a() {}\n");
        write(dir.path(), "other.txt", "x\n");
        let commit = commit_all(dir.path(), "first");
        let project = dir.path().join("app");
        let tree = read_tree(&project, &commit).unwrap();
        assert_eq!(tree.list_files(), vec!["src/a.rs"]);
        assert_eq!(
            tree.read_file(&project, &BlobCache::default(), Path::new("src/a.rs"))
                .unwrap(),
            b"fn a() {}\n"
        );
    }

    #[test]
    fn a_missing_commit_has_no_tree() {
        let dir = make_repository();
        assert!(read_tree(dir.path(), "0123456789abcdef0123456789abcdef01234567").is_none());
    }

    #[test]
    fn first_parent_commits_after_the_start_come_oldest_first() {
        let dir = make_repository();
        write(dir.path(), "a.txt", "1\n");
        let one = commit_all(dir.path(), "one");
        write(dir.path(), "a.txt", "2\n");
        let two = commit_all(dir.path(), "two");
        git(dir.path(), &["checkout", "-q", "-b", "work"]);
        write(dir.path(), "b.txt", "work\n");
        let work = commit_all(dir.path(), "work");
        git(dir.path(), &["checkout", "-q", "main"]);
        write(dir.path(), "a.txt", "3\n");
        let three = commit_all(dir.path(), "three");
        git(
            dir.path(),
            &["merge", "-q", "--no-ff", "-m", "merge", "work"],
        );
        let merge = git(dir.path(), &["rev-parse", "HEAD"]);
        assert_eq!(
            list_first_parent(dir.path(), Some(&one), &merge).unwrap(),
            vec![two.clone(), three.clone(), merge.clone()]
        );
        assert_eq!(
            list_first_parent(dir.path(), None, &merge).unwrap(),
            vec![one, two, three.clone(), merge.clone()]
        );
        assert!(
            !list_first_parent(dir.path(), Some(&three), &merge)
                .unwrap()
                .contains(&work)
        );
        assert!(
            list_first_parent(dir.path(), Some(&merge), &merge)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_missing_tip_lists_nothing() {
        let dir = make_repository();
        assert!(list_first_parent(dir.path(), None, "nope").is_none());
    }

    #[test]
    fn a_configured_branch_that_is_missing_is_named_in_the_error() {
        let dir = make_repository();
        write(dir.path(), "a.txt", "1\n");
        let tip = commit_all(dir.path(), "one");
        let error = find_record_branch(dir.path(), Some("release")).unwrap_err();
        assert_eq!(error, BranchError::Configured("release".to_owned()));
        assert!(error.to_string().contains("release"));
        let found = find_record_branch(dir.path(), Some("main")).unwrap();
        assert_eq!(found.name, "main");
        assert_eq!(found.tip, tip);
    }

    #[test]
    fn without_main_or_master_the_error_lists_every_name_tried() {
        let dir = make_repository();
        git(dir.path(), &["checkout", "-q", "-b", "work"]);
        write(dir.path(), "a.txt", "1\n");
        commit_all(dir.path(), "one");
        let error = find_record_branch(dir.path(), None).unwrap_err();
        let BranchError::Missing(tried) = &error else {
            panic!("expected the missing names, got {error:?}");
        };
        assert_eq!(tried, &DEFAULT_BRANCHES.map(str::to_owned).to_vec());
        let text = error.to_string();
        for name in DEFAULT_BRANCHES {
            assert!(text.contains(name), "{text}");
        }
    }

    #[test]
    fn a_shallow_clone_is_told_and_a_full_one_is_not() {
        let origin = make_repository();
        write(origin.path(), "a.txt", "1\n");
        commit_all(origin.path(), "one");
        write(origin.path(), "a.txt", "2\n");
        commit_all(origin.path(), "two");
        assert!(!is_shallow(origin.path()));
        let clones = tempfile::tempdir().unwrap();
        let shallow = clones.path().join("shallow");
        let source = format!("file://{}", origin.path().display());
        git(
            clones.path(),
            &[
                "clone",
                "-q",
                "--depth",
                "1",
                &source,
                shallow.to_str().unwrap(),
            ],
        );
        assert!(is_shallow(&shallow));
    }
}
