use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde::de::DeserializeOwned;
use vg_model::{
    ActionDef, Concept, Fact, Proposal, ProposalId, Published, Relation, Rule, RuleId,
    VerifiedQuote, turtle, vocab,
};

use crate::{ChangeRecord, Config, Ontology, PromptRecord, StoreError, VerdictRecord};

const TERMS: &str = "terms.ttl";
const ACTIONS: &str = "actions.ttl";
const RULES: &str = "rules.ttl";
const FACTS: &str = "facts.ttl";

/// What `.vg/.gitignore` must hold: everything that belongs to one person or
/// one machine. The ontology itself is shared through git.
const IGNORED: [&str; 5] = [
    "sessions/",
    "cache/",
    ".lock",
    "ontology/log/",
    "ontology/proposed/",
];

/// Git joins both sides when two branches add items to the same original
/// file, instead of reporting a conflict.
const ATTRIBUTES: &str = "*.ttl merge=union\n";

/// Tool name under which consent records share the allowance file. No real
/// tool has this name.
const CONSENT: &str = "vg:consent";
/// Seconds a one-time allowance stays valid.
const ALLOWANCE_SECS: u64 = 600;
/// Longest wait for the lock of the store. A writer holds it for a few
/// milliseconds, so a longer wait means the holder hangs.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// Size at which the verdict log is set aside as `verdicts.jsonl.1`. The file
/// set aside before it is dropped.
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
/// How much of the end of the verdict log [`Store::recent_verdicts`] reads.
const LOG_TAIL_BYTES: u64 = 1024 * 1024;
/// Longest file name made from a session identifier.
const MAX_NAME_BYTES: usize = 80;

/// A problem in an original file that a person has to repair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalProblem {
    /// Git left conflict markers in the file.
    Conflict {
        /// File name.
        file: String,
        /// Items the engine wrote that lie inside the conflict.
        items: Vec<String>,
    },
    /// The same item is in the file more than once, as after a merge in which
    /// both sides changed it.
    Duplicate {
        /// File name.
        file: String,
        /// The item.
        item: String,
    },
    /// One block holds the lines of two versions of the item. Git's union
    /// merge does this when both sides changed the same item.
    Mixed {
        /// File name.
        file: String,
        /// The item.
        item: String,
    },
}

/// One call the user allowed once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
struct Allowance {
    tool: String,
    text: String,
    at: u64,
    /// The session that opened a consent record. Empty for an allowance.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    session: String,
}

/// Turns any text into a file name. A long text is cut and gets a hash of
/// the whole text, so it stays unique and within the limit of the file system.
fn file_safe(text: &str) -> String {
    let mut name: String = text
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if name.len() > MAX_NAME_BYTES {
        // FNV-1a, 64 bit.
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        name.truncate(MAX_NAME_BYTES - 17);
        name.push_str(&format!("-{hash:016x}"));
    }
    name
}

/// The files of one project: the `.vg` folder, plus the optional personal ontology.
///
/// Every operation that writes takes an exclusive lock on `.vg/.lock`, so
/// several Claude Code sessions can use the same project at once. Whole files
/// are replaced by writing a temporary file and renaming it.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    personal: Option<PathBuf>,
}

fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn begin_marker(iri: &str) -> String {
    format!("# vg:begin <{iri}>\n")
}

fn end_marker(iri: &str) -> String {
    format!("# vg:end <{iri}>\n")
}

/// Removes the block the engine wrote for `iri`. Returns `None` when there is no such block.
fn without_block(text: &str, iri: &str) -> Option<String> {
    let begin = begin_marker(iri);
    let end = end_marker(iri);
    let start = text.find(&begin)?;
    let stop = start + text[start..].find(&end)? + end.len();
    let mut out = String::with_capacity(text.len());
    out.push_str(text[..start].trim_end_matches('\n'));
    out.push('\n');
    out.push_str(&text[stop..]);
    Some(out)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(StoreError::io(parent))?;
    }
    // The name is new on every call and the file must not exist yet, so a
    // file or link somebody else put there is never written through.
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".tmp{}.{}.{}",
        std::process::id(),
        crate::now(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            // Without this a power loss right after the rename can leave an
            // empty file under the final name.
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(StoreError::io(path))
}

/// Whether the file is empty or its last byte ends a line.
fn ends_a_line(file: &File) -> bool {
    let Ok(len) = file.metadata().map(|meta| meta.len()) else {
        return true;
    };
    let mut last = *b"\n";
    len == 0 || file.read_at(&mut last, len - 1).is_err() || last[0] == b'\n'
}

/// Reads the complete lines in the last `max` bytes of a file.
fn tail_lines(path: &Path, max: u64) -> Result<(String, bool), StoreError> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok((String::new(), true));
        }
        Err(err) => return Err(StoreError::io(path)(err)),
    };
    let len = file.metadata().map_err(StoreError::io(path))?.len();
    let start = len.saturating_sub(max);
    file.seek(SeekFrom::Start(start))
        .map_err(StoreError::io(path))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(StoreError::io(path))?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if start > 0 {
        // The first line is cut somewhere in its middle.
        let cut = text.find('\n').map_or(text.len(), |at| at + 1);
        text.drain(..cut);
    }
    Ok((text, start == 0))
}

/// Parses one record per line. A line that is not a record is skipped: a
/// process that died while writing leaves one, and it must not make the
/// whole file unreadable.
fn records<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

impl Store {
    /// Shortest quote, in characters, that can prove a user statement.
    pub const MIN_QUOTE_CHARS: usize = 4;

    /// Format of the ontology folder this engine writes and the highest it reads.
    pub const FORMAT: u32 = 1;

    /// Opens the store of a project folder. Nothing is created.
    #[must_use]
    pub fn open(project: &Path) -> Self {
        Self {
            root: project.join(".vg"),
            personal: None,
        }
    }

    /// Adds the personal ontology folder that is read together with the project's.
    #[must_use]
    pub fn with_personal(mut self, dir: Option<PathBuf>) -> Self {
        self.personal = dir;
        self
    }

    /// The `.vg` folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// True when `vg init` has run for this project.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.ontology_dir().is_dir()
    }

    fn ontology_dir(&self) -> PathBuf {
        self.root.join("ontology")
    }

    fn proposed_dir(&self) -> PathBuf {
        self.ontology_dir().join("proposed")
    }

    fn sessions_dir(&self) -> PathBuf {
        self.root.join("sessions")
    }

    fn format_path(&self) -> PathBuf {
        self.ontology_dir().join("format")
    }

    /// Returns true the first time it is called for this session and key, and
    /// false every time after. Hooks use it to say a thing once per session.
    ///
    /// # Errors
    /// Fails when the marker cannot be written.
    pub fn mark_once(&self, session_id: &str, key: &str) -> Result<bool, StoreError> {
        let dir = self.sessions_dir();
        fs::create_dir_all(&dir).map_err(StoreError::io(&dir))?;
        let path = dir.join(format!("{}.{}", file_safe(session_id), file_safe(key)));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    fn allowance_path(&self) -> PathBuf {
        self.sessions_dir().join("allow-once.json")
    }

    fn allowances(&self) -> Vec<Allowance> {
        fs::read_to_string(self.allowance_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Lets one call of `tool` with exactly this input text pass once.
    /// The allowance is personal and expires after ten minutes.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn allow_once(&self, tool: &str, text: &str) -> Result<(), StoreError> {
        let path = self.allowance_path();
        self.locked(|| {
            let now = crate::now();
            let mut all = self.allowances();
            all.retain(|one| now.saturating_sub(one.at) < ALLOWANCE_SECS);
            all.push(Allowance {
                tool: tool.to_owned(),
                text: text.to_owned(),
                at: now,
                session: String::new(),
            });
            let json = serde_json::to_string(&all).map_err(StoreError::json(&path))?;
            write_atomic(&path, &json)
        })
    }

    /// Records that the user is being asked, in a Claude Code permission
    /// prompt, to confirm one request to the engine. `key` names the request.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn open_consent(&self, key: &str, session_id: &str) -> Result<(), StoreError> {
        let path = self.allowance_path();
        self.locked(|| {
            let now = crate::now();
            let mut all = self.allowances();
            // One session waits for one answer at a time, so an older record
            // of the session belongs to a prompt the user did not confirm.
            all.retain(|one| {
                now.saturating_sub(one.at) < ALLOWANCE_SECS
                    && !(one.tool == CONSENT && (one.session == session_id || one.text == key))
            });
            all.push(Allowance {
                tool: CONSENT.to_owned(),
                text: key.to_owned(),
                at: now,
                session: session_id.to_owned(),
            });
            let json = serde_json::to_string(&all).map_err(StoreError::json(&path))?;
            write_atomic(&path, &json)
        })
    }

    /// Drops the consent records this session opened and nobody used. The
    /// Stop hook calls it: when a turn ends, every prompt of the turn has
    /// been answered, so a record that is still there was declined.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn close_consents(&self, session_id: &str) -> Result<(), StoreError> {
        let open = |one: &Allowance| one.tool == CONSENT && one.session == session_id;
        if !self.allowances().iter().any(open) {
            return Ok(());
        }
        let path = self.allowance_path();
        self.locked(|| {
            let mut all = self.allowances();
            all.retain(|one| !open(one));
            let json = serde_json::to_string(&all).map_err(StoreError::json(&path))?;
            write_atomic(&path, &json)
        })
    }

    /// Removes the prompt records and markers of sessions that did not write
    /// for `max_age`. Returns how many files went. Never fails: this is
    /// housekeeping, and the next session tries again.
    #[must_use]
    pub fn prune_sessions(&self, max_age: Duration) -> usize {
        let Ok(entries) = fs::read_dir(self.sessions_dir()) else {
            return 0;
        };
        let now = SystemTime::now();
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path == self.allowance_path() {
                continue;
            }
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|at| now.duration_since(at).ok())
                .is_some_and(|age| age > max_age);
            if old && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                removed += usize::from(fs::remove_file(&path).is_ok());
            }
        }
        removed
    }

    /// Uses up the record of [`Store::open_consent`]. Returns true when the
    /// prompt for exactly this request was opened in the last ten minutes.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn take_consent(&self, key: &str) -> Result<bool, StoreError> {
        self.take_allowance(CONSENT, key)
    }

    /// Uses up a one-time allowance for this call. Returns true when there was one.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn take_allowance(&self, tool: &str, text: &str) -> Result<bool, StoreError> {
        let path = self.allowance_path();
        if !path.exists() {
            return Ok(false);
        }
        self.locked(|| {
            let now = crate::now();
            let mut all = self.allowances();
            all.retain(|one| now.saturating_sub(one.at) < ALLOWANCE_SECS);
            let found = all
                .iter()
                .position(|one| one.tool == tool && one.text == text);
            if let Some(index) = found {
                all.remove(index);
            }
            let json = serde_json::to_string(&all).map_err(StoreError::json(&path))?;
            write_atomic(&path, &json)?;
            Ok(found.is_some())
        })
    }

    /// Looks through the original files of the project for what a merge can
    /// leave behind: conflict markers, and items that are there twice.
    ///
    /// # Errors
    /// Fails when a file cannot be read.
    pub fn original_problems(&self) -> Result<Vec<OriginalProblem>, StoreError> {
        let mut out = Vec::new();
        for file in [TERMS, ACTIONS, RULES, FACTS] {
            let text = self.project_text(file)?;
            let mut seen: Vec<String> = Vec::new();
            let mut in_conflict = false;
            let mut conflicted: Vec<String> = Vec::new();
            let mut has_conflict = false;
            let mut current: Option<String> = None;
            let mut definitions = 0;
            for line in text.lines() {
                if line.trim_start().starts_with("vg:definition ") {
                    definitions += 1;
                    if let (2, Some(item)) = (definitions, &current) {
                        out.push(OriginalProblem::Mixed {
                            file: file.to_owned(),
                            item: item.clone(),
                        });
                    }
                }
                if line.starts_with("<<<<<<< ") {
                    in_conflict = true;
                    has_conflict = true;
                } else if line.starts_with(">>>>>>> ") {
                    in_conflict = false;
                } else if let Some(item) = line
                    .strip_prefix("# vg:begin <")
                    .and_then(|rest| rest.strip_suffix('>'))
                {
                    if in_conflict && !conflicted.iter().any(|have| have == item) {
                        conflicted.push(item.to_owned());
                    }
                    if seen.iter().any(|have| have == item) {
                        let problem = OriginalProblem::Duplicate {
                            file: file.to_owned(),
                            item: item.to_owned(),
                        };
                        if !out.contains(&problem) {
                            out.push(problem);
                        }
                    }
                    seen.push(item.to_owned());
                    current = Some(item.to_owned());
                    definitions = 0;
                }
            }
            if has_conflict {
                out.push(OriginalProblem::Conflict {
                    file: file.to_owned(),
                    items: conflicted,
                });
            }
        }
        Ok(out)
    }

    /// Path of the reasoner output.
    #[must_use]
    pub fn inferred_path(&self) -> PathBuf {
        self.root.join("cache").join("inferred.ttl")
    }

    fn built_path(&self) -> PathBuf {
        self.root.join("cache").join("built.json")
    }

    /// Path of the configuration file.
    #[must_use]
    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    /// Reads the configuration, or the defaults when there is no file.
    ///
    /// # Errors
    /// Fails when the file exists but is not valid.
    pub fn config(&self) -> Result<Config, StoreError> {
        Config::load(&self.config_path())
    }

    /// Runs `work` while holding the exclusive lock of this store.
    /// `work` must not call another locking method, or it would wait for itself.
    fn locked<T>(&self, work: impl FnOnce() -> Result<T, StoreError>) -> Result<T, StoreError> {
        fs::create_dir_all(&self.root).map_err(StoreError::io(&self.root))?;
        let path = self.root.join(".lock");
        let file: File = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(StoreError::io(&path))?;
        // A holder that hangs must not hang every hook with it.
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::WouldBlock) => return Err(StoreError::Busy { path }),
                Err(TryLockError::Error(err)) => return Err(StoreError::io(&path)(err)),
            }
        }
        // The lock is released when `file` is dropped.
        work()
    }

    /// Creates the folders, the four original files, the configuration file
    /// and a `.gitignore` that keeps prompts and caches out of git.
    /// Existing files are left alone.
    ///
    /// # Errors
    /// Fails when a folder or file cannot be created.
    pub fn init(&self) -> Result<(), StoreError> {
        for dir in [
            self.proposed_dir(),
            self.ontology_dir().join("log"),
            self.sessions_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(StoreError::io(&dir))?;
        }
        for file in [TERMS, ACTIONS, RULES, FACTS] {
            let path = self.ontology_dir().join(file);
            if !path.exists() {
                fs::write(&path, vocab::HEADER).map_err(StoreError::io(&path))?;
            }
        }
        let config = self.config_path();
        if !config.exists() {
            fs::write(&config, Config::default().to_toml()?).map_err(StoreError::io(&config))?;
        }
        let ignore = self.root.join(".gitignore");
        let mut ignored = match fs::read_to_string(&ignore) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(StoreError::io(&ignore)(err)),
        };
        let before = ignored.len();
        for line in IGNORED {
            if !ignored.lines().any(|have| have.trim() == line) {
                if !ignored.is_empty() && !ignored.ends_with('\n') {
                    ignored.push('\n');
                }
                ignored.push_str(line);
                ignored.push('\n');
            }
        }
        if ignored.len() != before {
            fs::write(&ignore, ignored).map_err(StoreError::io(&ignore))?;
        }
        let attributes = self.ontology_dir().join(".gitattributes");
        if !attributes.exists() {
            fs::write(&attributes, ATTRIBUTES).map_err(StoreError::io(&attributes))?;
        }
        let format = self.format_path();
        if !format.exists() {
            fs::write(&format, format!("{}\n", Self::FORMAT)).map_err(StoreError::io(&format))?;
        }
        Ok(())
    }

    fn read_original(&self, file: &str) -> Result<String, StoreError> {
        let mut text = String::new();
        let dirs = [Some(self.ontology_dir()), self.personal.clone()];
        for dir in dirs.into_iter().flatten() {
            let path = dir.join(file);
            match fs::read_to_string(&path) {
                Ok(part) => {
                    text.push_str(&part);
                    text.push('\n');
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(StoreError::io(path)(err)),
            }
        }
        Ok(text)
    }

    /// Reads the originals and builds the query copy in memory.
    ///
    /// # Errors
    /// Fails when a file cannot be read or is not valid Turtle.
    pub fn load(&self) -> Result<Ontology, StoreError> {
        self.check_format()?;
        let inferred = match fs::read_to_string(self.inferred_path()) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(StoreError::io(self.inferred_path())(err)),
        };
        Ontology::from_texts(
            self.read_original(TERMS)?,
            self.read_original(ACTIONS)?,
            self.read_original(RULES)?,
            self.read_original(FACTS)?,
            inferred,
        )
    }

    /// Reads only the published action definitions. A check of a tool call
    /// starts with these, and most calls need nothing else.
    ///
    /// # Errors
    /// Fails when a file cannot be read or is not valid Turtle.
    pub fn load_actions(&self) -> Result<Vec<Published<ActionDef>>, StoreError> {
        self.check_format()?;
        let only_actions = Ontology::from_texts(
            String::new(),
            self.read_original(ACTIONS)?,
            String::new(),
            String::new(),
            String::new(),
        )?;
        Ok(only_actions.actions)
    }

    /// The text of the rule files, project and personal.
    ///
    /// # Errors
    /// Fails when a file cannot be read.
    pub fn rules_text(&self) -> Result<String, StoreError> {
        self.read_original(RULES)
    }

    fn check_format(&self) -> Result<(), StoreError> {
        // A newer engine may write things this one would read wrongly. Refuse
        // loudly instead of checking with half an understanding.
        if let Ok(text) = fs::read_to_string(self.format_path())
            && let Ok(found) = text.trim().parse::<u32>()
            && found > Self::FORMAT
        {
            return Err(StoreError::NewerFormat {
                path: self.ontology_dir(),
                found,
                supported: Self::FORMAT,
            });
        }
        Ok(())
    }

    fn project_text(&self, file: &str) -> Result<String, StoreError> {
        let path = self.ontology_dir().join(file);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(vocab::HEADER.to_owned()),
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    /// Appends one item between markers, so the engine can find and remove it later.
    fn append_block(&self, file: &str, iri: &str, block: &str) -> Result<(), StoreError> {
        let mut text = self.project_text(file)?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        text.push_str(&begin_marker(iri));
        text.push_str(block);
        text.push_str(&end_marker(iri));
        write_atomic(&self.ontology_dir().join(file), &text)
    }

    fn remove_block(&self, file: &str, iri: &str) -> Result<bool, StoreError> {
        match without_block(&self.project_text(file)?, iri) {
            Some(text) => write_atomic(&self.ontology_dir().join(file), &text).map(|()| true),
            None => Ok(false),
        }
    }

    /// Appends a published concept to `terms.ttl`.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn publish_concept(&self, concept: &Published<Concept>) -> Result<(), StoreError> {
        let concept = concept.get();
        self.locked(|| self.append_block(TERMS, &concept.id.iri(), &turtle::concept(concept)))
    }

    /// Appends a published relation to `terms.ttl`.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn publish_relation(&self, relation: &Published<Relation>) -> Result<(), StoreError> {
        let relation = relation.get();
        let iri = format!(
            "{}#{}#{}",
            relation.subject.iri(),
            relation.predicate,
            relation.object.iri()
        );
        self.locked(|| self.append_block(TERMS, &iri, &turtle::relation(relation)))
    }

    /// Appends a published fact to `facts.ttl`.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn publish_fact(&self, fact: &Published<Fact>) -> Result<(), StoreError> {
        let fact = fact.get();
        self.locked(|| self.append_block(FACTS, &fact.id.iri(), &turtle::fact(fact)))
    }

    fn put_rule(&self, rule: &Rule, action: &ActionDef) -> Result<(), StoreError> {
        self.remove_block(RULES, &rule.id.iri())?;
        self.remove_block(ACTIONS, &action.id.iri())?;
        let known = self.load()?.actions.iter().any(|a| a.get().id == action.id);
        if !known {
            self.append_block(ACTIONS, &action.id.iri(), &turtle::action(action))?;
        }
        self.append_block(RULES, &rule.id.iri(), &turtle::rule(rule))
    }

    /// Writes a published rule to `rules.ttl` and its action definition to
    /// `actions.ttl`. A rule or action the engine wrote before under the same
    /// identifier is replaced, so this is also how a published rule is edited.
    ///
    /// # Errors
    /// Fails when a file cannot be read or written.
    pub fn publish_rule(
        &self,
        rule: &Published<Rule>,
        action: &Published<ActionDef>,
    ) -> Result<(), StoreError> {
        self.locked(|| self.put_rule(rule.get(), action.get()))
    }

    /// Removes a published rule the engine wrote. Its action definition goes
    /// too when no other rule targets it. Returns false when the engine wrote
    /// no rule with this identifier in this project.
    ///
    /// # Errors
    /// Fails when a file cannot be read or written.
    pub fn retire_rule(&self, id: &RuleId) -> Result<bool, StoreError> {
        self.locked(|| {
            let action = self
                .load()?
                .rules
                .get(id)
                .and_then(|info| info.action.clone());
            if !self.remove_block(RULES, &id.iri())? {
                return Ok(false);
            }
            if let Some(action) = action {
                let still_used = self
                    .load()?
                    .rules
                    .values()
                    .any(|info| info.action.as_ref() == Some(&action));
                if !still_used {
                    self.remove_block(ACTIONS, &action.iri())?;
                }
            }
            Ok(true)
        })
    }

    /// Writes the reasoner output to the cache.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn write_inferred(&self, text: &str) -> Result<(), StoreError> {
        self.locked(|| write_atomic(&self.inferred_path(), text))
    }

    /// Reads the content hashes of the documents that were built, by path.
    ///
    /// # Errors
    /// Fails when the cache file exists but cannot be read or parsed.
    pub fn built_hashes(&self) -> Result<BTreeMap<String, String>, StoreError> {
        let path = self.built_path();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(StoreError::json(&path)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    /// Remembers the content hash of a built document.
    ///
    /// # Errors
    /// Fails when the cache file cannot be read or written.
    pub fn remember_built(&self, document: &str, hash: &str) -> Result<(), StoreError> {
        self.locked(|| {
            let mut hashes = self.built_hashes()?;
            hashes.insert(document.to_owned(), hash.to_owned());
            let path = self.built_path();
            let text = serde_json::to_string_pretty(&hashes).map_err(StoreError::json(&path))?;
            write_atomic(&path, &text)
        })
    }

    fn proposal_path(&self, id: &ProposalId) -> PathBuf {
        self.proposed_dir().join(format!("{id}.json"))
    }

    /// Writes a proposal to the review queue, replacing one with the same id.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn save_proposal(&self, proposal: &Proposal) -> Result<(), StoreError> {
        let path = self.proposal_path(&proposal.id);
        let text = serde_json::to_string_pretty(proposal).map_err(StoreError::json(&path))?;
        self.locked(|| write_atomic(&path, &text))
    }

    /// Reads one proposal without removing it.
    ///
    /// # Errors
    /// Fails when no proposal has this id or the file cannot be read.
    pub fn proposal(&self, id: &ProposalId) -> Result<Proposal, StoreError> {
        let path = self.proposal_path(id);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(StoreError::json(&path)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Err(StoreError::UnknownProposal(id.to_string()))
            }
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    /// Reads the review queue, oldest first.
    ///
    /// # Errors
    /// Fails when a file cannot be read or parsed.
    pub fn proposals(&self) -> Result<Vec<Proposal>, StoreError> {
        let dir = self.proposed_dir();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(StoreError::io(dir)(err)),
        };
        let mut out = Vec::new();
        for entry in entries {
            let path = entry.map_err(StoreError::io(&dir))?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let text = match fs::read_to_string(&path) {
                    Ok(text) => text,
                    // Another session approved or rejected it after the folder was listed.
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(err) => return Err(StoreError::io(&path)(err)),
                };
                let proposal: Proposal =
                    serde_json::from_str(&text).map_err(StoreError::json(&path))?;
                out.push(proposal);
            }
        }
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(out)
    }

    /// Removes a proposal from the review queue and returns it. Of several
    /// sessions that take the same proposal at once, exactly one gets it.
    ///
    /// # Errors
    /// Fails when no proposal has this id or the file cannot be removed.
    pub fn take_proposal(&self, id: &ProposalId) -> Result<Proposal, StoreError> {
        self.locked(|| {
            let proposal = self.proposal(id)?;
            let path = self.proposal_path(id);
            fs::remove_file(&path).map_err(StoreError::io(&path))?;
            Ok(proposal)
        })
    }

    /// Appends one record as one line.
    ///
    /// The line goes out in a single write to a file opened for appending,
    /// which the operating system keeps whole among concurrent writers. So
    /// no lock is taken, and a hook never waits here for another process.
    fn append_json<T: Serialize>(&self, path: &Path, record: &T) -> Result<(), StoreError> {
        let mut line = serde_json::to_string(record).map_err(StoreError::json(path))?;
        line.push('\n');
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(StoreError::io(parent))?;
        }
        // A link in place of the log would send the records somewhere else.
        let mut handle = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .map_err(StoreError::io(path))?;
        if !ends_a_line(&handle) {
            line.insert(0, '\n');
        }
        handle
            .write_all(line.as_bytes())
            .map_err(StoreError::io(path))
    }

    fn read_json_lines<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, StoreError> {
        match fs::read(path) {
            Ok(bytes) => Ok(records(&String::from_utf8_lossy(&bytes))),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    fn verdict_log(&self) -> PathBuf {
        self.ontology_dir().join("log").join("verdicts.jsonl")
    }

    fn change_log(&self) -> PathBuf {
        self.ontology_dir().join("log").join("changes.jsonl")
    }

    /// Appends one verdict to the audit log.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn log_verdict(&self, record: &VerdictRecord) -> Result<(), StoreError> {
        let path = self.verdict_log();
        if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
            // Two processes may both do this. The second one moves a short
            // file over the long one, which loses old records and nothing else.
            let _ = fs::rename(&path, Self::set_aside(&path));
        }
        self.append_json(&path, record)
    }

    fn set_aside(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(".1");
        PathBuf::from(name)
    }

    /// The last `count` verdicts, oldest first, read from the end of the log
    /// without reading the whole file.
    ///
    /// # Errors
    /// Fails when the file cannot be read.
    pub fn recent_verdicts(&self, count: usize) -> Result<Vec<VerdictRecord>, StoreError> {
        let path = self.verdict_log();
        let (text, whole) = tail_lines(&path, LOG_TAIL_BYTES)?;
        let mut found: Vec<VerdictRecord> = records(&text);
        if whole && found.len() < count {
            // The log was set aside a moment ago.
            let (text, _) = tail_lines(&Self::set_aside(&path), LOG_TAIL_BYTES)?;
            let mut older: Vec<VerdictRecord> = records(&text);
            older.append(&mut found);
            found = older;
        }
        Ok(found.split_off(found.len().saturating_sub(count)))
    }

    /// Reads the audit log of verdicts since it was last set aside.
    ///
    /// # Errors
    /// Fails when the file cannot be read.
    pub fn verdicts(&self) -> Result<Vec<VerdictRecord>, StoreError> {
        Self::read_json_lines(&self.verdict_log())
    }

    /// Appends one change to the change log.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn log_change(&self, record: &ChangeRecord) -> Result<(), StoreError> {
        self.append_json(&self.change_log(), record)
    }

    /// Reads the change log.
    ///
    /// # Errors
    /// Fails when the file cannot be read or parsed.
    pub fn changes(&self) -> Result<Vec<ChangeRecord>, StoreError> {
        Self::read_json_lines(&self.change_log())
    }

    /// Records what the user wrote. The prompt hook calls this.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn record_prompt(&self, record: &PromptRecord) -> Result<(), StoreError> {
        let name = file_safe(&record.session_id);
        self.append_json(&self.sessions_dir().join(format!("{name}.jsonl")), record)
    }

    /// Reads every recorded user prompt of this project, oldest first.
    ///
    /// # Errors
    /// Fails when a file cannot be read or parsed.
    pub fn prompts(&self) -> Result<Vec<PromptRecord>, StoreError> {
        let dir = self.sessions_dir();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(StoreError::io(dir)(err)),
        };
        let mut out: Vec<PromptRecord> = Vec::new();
        for entry in entries {
            let path = entry.map_err(StoreError::io(&dir))?.path();
            if path.extension().is_some_and(|ext| ext == "jsonl") {
                out.extend(Self::read_json_lines::<PromptRecord>(&path)?);
            }
        }
        out.sort_by_key(|record| record.at);
        Ok(out)
    }

    /// The most recent recorded user prompt.
    ///
    /// # Errors
    /// Fails when a file cannot be read or parsed.
    pub fn latest_prompt(&self) -> Result<Option<PromptRecord>, StoreError> {
        Ok(self.prompts()?.pop())
    }

    /// Looks for the quote in the recorded user prompts. Whitespace and letter
    /// case are ignored. A quote shorter than [`Self::MIN_QUOTE_CHARS`] proves nothing.
    ///
    /// # Errors
    /// Fails when a file cannot be read or parsed.
    pub fn verify_quote(&self, quote: &str) -> Result<Option<VerifiedQuote>, StoreError> {
        let needle = normalize(quote);
        if needle.chars().count() < Self::MIN_QUOTE_CHARS {
            return Ok(None);
        }
        Ok(self
            .prompts()?
            .into_iter()
            .rev()
            .find(|record| normalize(&record.prompt).contains(&needle))
            .map(|record| VerifiedQuote {
                session_id: record.session_id,
                quote: quote.to_owned(),
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vg_model::{
        ActionId, Approval, Approver, Basis, CodeVerified, ConceptId, Constraint, Evidence,
        ProposalItem, RuleId, Source,
    };

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init().unwrap();
        (dir, store)
    }

    fn evidence() -> Evidence {
        Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: "main에는 \"force push\"를 하지 않는다".into(),
        }
    }

    fn rule_and_action() -> (Rule, ActionDef) {
        let action = ActionDef {
            id: ActionId::new("git force push").unwrap(),
            label: "git force push".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"git\s+push\s+--force\s+\S+\s+(?P<branch>\S+)".into(),
            anywhere: false,
        };
        let rule = Rule {
            id: RuleId::new("no force push to main").unwrap(),
            statement: "Never force push to main".into(),
            action: action.id.clone(),
            constraint: Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
            evidence: evidence(),
            basis: Basis::ModelExtracted,
            blocked_example: "git push --force origin main".into(),
            allowed_example: String::new(),
            also_allowed: Vec::new(),
            alternative: String::new(),
        };
        (rule, action)
    }

    #[test]
    fn published_items_are_read_back_from_the_originals() {
        let (_dir, store) = store();
        let concept = Concept {
            id: ConceptId::new("force push").unwrap(),
            label: "force push".into(),
            aliases: vec!["강제 푸시".into()],
            parent: None,
            evidence: evidence(),
        };
        store
            .publish_concept(&Published::verified(concept, CodeVerified::by_filter()))
            .unwrap();
        let (rule, action) = rule_and_action();
        store
            .publish_rule(
                &Published::from_original(rule),
                &Published::from_original(action.clone()),
            )
            .unwrap();

        let ontology = store.load().unwrap();
        assert_eq!(ontology.concepts.len(), 1);
        assert_eq!(ontology.concepts[0].aliases, vec!["강제 푸시".to_owned()]);
        assert_eq!(ontology.actions.len(), 1);
        assert_eq!(ontology.actions[0].get(), &action);
        let info = ontology.rules.values().next().unwrap();
        assert_eq!(info.statement, "Never force push to main");
        assert_eq!(info.action.as_ref(), Some(&action.id));
        assert_eq!(info.evidence.as_ref().unwrap().quote, evidence().quote);
        assert_eq!(
            info.rule.as_ref().unwrap().blocked_example,
            "git push --force origin main"
        );
    }

    #[test]
    fn a_rule_is_replaced_on_republish_and_removed_with_its_action_on_retire() {
        let (_dir, store) = store();
        let (mut rule, mut action) = rule_and_action();
        let publish = |rule: &Rule, action: &ActionDef| {
            store
                .publish_rule(
                    &Published::from_original(rule.clone()),
                    &Published::from_original(action.clone()),
                )
                .unwrap();
        };
        publish(&rule, &action);
        action.pattern = "git push -f (?P<branch>.+)".into();
        rule.statement = "edited".into();
        publish(&rule, &action);
        let ontology = store.load().unwrap();
        assert_eq!(ontology.rules.len(), 1);
        assert_eq!(ontology.rules[&rule.id].statement, "edited");
        assert_eq!(ontology.actions.len(), 1);
        assert_eq!(
            ontology.actions[0].get().pattern,
            "git push -f (?P<branch>.+)"
        );

        assert!(store.retire_rule(&rule.id).unwrap());
        let ontology = store.load().unwrap();
        assert!(ontology.rules.is_empty());
        assert!(ontology.actions.is_empty());
        assert!(!store.retire_rule(&rule.id).unwrap());
    }

    #[test]
    fn concurrent_writers_lose_nothing() {
        let (_dir, store) = store();
        std::thread::scope(|scope| {
            for worker in 0..8 {
                let store = store.clone();
                scope.spawn(move || {
                    for i in 0..25 {
                        store
                            .log_change(&ChangeRecord {
                                at: i,
                                event: "published".into(),
                                kind: "fact".into(),
                                id: format!("w{worker}-{i}"),
                                reason: "test".into(),
                            })
                            .unwrap();
                        let fact = Fact {
                            id: vg_model::FactId::new(&format!("w{worker} {i}")).unwrap(),
                            statement: format!("fact {worker} {i}"),
                            evidence: evidence(),
                        };
                        store.publish_fact(&Published::from_original(fact)).unwrap();
                    }
                });
            }
        });
        assert_eq!(store.changes().unwrap().len(), 200);
        assert_eq!(store.load().unwrap().facts.len(), 200);
    }

    #[test]
    fn a_proposal_is_not_part_of_the_loaded_ontology_until_taken_and_published() {
        let (_dir, store) = store();
        let (rule, action) = rule_and_action();
        let proposal = Proposal {
            id: ProposalId::new(rule.id.as_str()).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        };
        store.save_proposal(&proposal).unwrap();
        assert!(store.load().unwrap().rules.is_empty());
        assert_eq!(store.proposals().unwrap(), vec![proposal.clone()]);

        let taken = store.take_proposal(&proposal.id).unwrap();
        let approval = Approval {
            by: Approver::Terminal,
            at: 2,
        };
        let ProposalItem::Rule { action, rule } = taken.approve(&approval).into_inner() else {
            panic!("expected a rule");
        };
        store
            .publish_rule(
                &Published::from_original(rule),
                &Published::from_original(action),
            )
            .unwrap();
        assert_eq!(store.load().unwrap().rules.len(), 1);
        assert!(store.proposals().unwrap().is_empty());
        assert!(matches!(
            store.take_proposal(&proposal.id),
            Err(StoreError::UnknownProposal(_))
        ));
    }

    #[test]
    fn a_quote_is_verified_only_against_recorded_user_prompts() {
        let (_dir, store) = store();
        assert!(
            store
                .verify_quote("배포는 금요일에 하지 않는다")
                .unwrap()
                .is_none()
        );
        store
            .record_prompt(&PromptRecord {
                at: 10,
                session_id: "s1".into(),
                prompt: "기억해. 배포는   금요일에 하지 않는다.".into(),
            })
            .unwrap();
        let proof = store
            .verify_quote("배포는 금요일에 하지 않는다")
            .unwrap()
            .unwrap();
        assert_eq!(proof.session_id, "s1");
        assert!(store.verify_quote("배포").unwrap().is_none());
        assert_eq!(store.latest_prompt().unwrap().unwrap().at, 10);
    }

    #[test]
    fn the_personal_ontology_is_read_together_with_the_project() {
        let (_dir, store) = store();
        let personal = tempfile::tempdir().unwrap();
        let other = Store {
            root: personal.path().to_owned(),
            personal: None,
        };
        let (rule, action) = rule_and_action();
        other
            .publish_rule(
                &Published::from_original(rule),
                &Published::from_original(action),
            )
            .unwrap();
        let merged = store.with_personal(Some(personal.path().join("ontology")));
        assert_eq!(merged.load().unwrap().rules.len(), 1);
    }

    fn verdict(at: u64, command: &str) -> VerdictRecord {
        VerdictRecord {
            at,
            session_id: Some("s1".into()),
            call: vg_model::ToolCall {
                tool: "Bash".into(),
                input: serde_json::json!({ "command": command }),
            },
            verdict: vg_model::Verdict::Allow,
        }
    }

    #[test]
    fn a_line_cut_off_by_a_dead_process_does_not_hide_the_other_records() {
        let (_dir, store) = store();
        store.log_verdict(&verdict(1, "ls")).unwrap();
        let mut log = OpenOptions::new()
            .append(true)
            .open(store.verdict_log())
            .unwrap();
        log.write_all(br#"{"at":2,"session_id":"s1","call":{"to"#)
            .unwrap();
        drop(log);
        store.log_verdict(&verdict(3, "pwd")).unwrap();
        let at: Vec<u64> = store.verdicts().unwrap().iter().map(|v| v.at).collect();
        assert_eq!(at, [1, 3]);
        let recent: Vec<u64> = store
            .recent_verdicts(1)
            .unwrap()
            .iter()
            .map(|v| v.at)
            .collect();
        assert_eq!(recent, [3]);
    }

    #[test]
    fn a_full_verdict_log_is_set_aside_and_recent_verdicts_still_finds_the_last_ones() {
        let (_dir, store) = store();
        // Exactly at the limit, so the next record still fits and the one
        // after it starts a new file.
        let filler = vec![b'\n'; usize::try_from(MAX_LOG_BYTES).unwrap()];
        fs::create_dir_all(store.verdict_log().parent().unwrap()).unwrap();
        fs::write(store.verdict_log(), filler).unwrap();
        store.log_verdict(&verdict(1, "ls")).unwrap();
        store.log_verdict(&verdict(2, "pwd")).unwrap();
        assert!(Store::set_aside(&store.verdict_log()).exists());
        assert_eq!(store.verdicts().unwrap().len(), 1);
        let recent: Vec<u64> = store
            .recent_verdicts(5)
            .unwrap()
            .iter()
            .map(|v| v.at)
            .collect();
        assert_eq!(recent, [1, 2]);
    }

    #[test]
    fn a_link_in_place_of_the_log_is_not_written_through() {
        let (dir, store) = store();
        let outside = dir.path().join("outside.txt");
        fs::write(&outside, "mine\n").unwrap();
        fs::create_dir_all(store.verdict_log().parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, store.verdict_log()).unwrap();
        assert!(store.log_verdict(&verdict(1, "ls")).is_err());
        assert_eq!(fs::read_to_string(&outside).unwrap(), "mine\n");
    }

    #[test]
    fn a_very_long_session_id_still_gets_its_own_files() {
        let (_dir, store) = store();
        let long = "x".repeat(300);
        let other = format!("{long}y");
        assert!(store.mark_once(&long, "problem").unwrap());
        assert!(!store.mark_once(&long, "problem").unwrap());
        assert!(store.mark_once(&other, "problem").unwrap());
        store
            .record_prompt(&PromptRecord {
                at: 1,
                session_id: long,
                prompt: "main에는 force push 금지".into(),
            })
            .unwrap();
        assert!(store.verify_quote("force push 금지").unwrap().is_some());
    }

    #[test]
    fn a_lock_that_is_never_released_is_reported_instead_of_waited_for() {
        let (_dir, store) = store();
        let holder = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(store.root().join(".lock"))
            .unwrap();
        holder.lock().unwrap();
        let start = Instant::now();
        let result = store.allow_once("Bash", "ls");
        assert!(matches!(result, Err(StoreError::Busy { .. })), "{result:?}");
        assert!(start.elapsed() < LOCK_WAIT + Duration::from_secs(1));
        // Logging does not need the lock at all.
        store.log_verdict(&verdict(1, "ls")).unwrap();
        drop(holder);
        store.allow_once("Bash", "ls").unwrap();
    }

    #[test]
    fn a_consent_record_is_used_once_and_goes_when_the_session_moves_on() {
        let (_dir, store) = store();
        store.open_consent("approve|a", "s1").unwrap();
        assert!(store.take_consent("approve|a").unwrap());
        assert!(!store.take_consent("approve|a").unwrap());

        // A second prompt of the same session replaces the first.
        store.open_consent("approve|a", "s1").unwrap();
        store.open_consent("approve|b", "s1").unwrap();
        assert!(!store.take_consent("approve|a").unwrap());

        // The end of the turn closes what is left, for that session only.
        store.open_consent("approve|c", "s2").unwrap();
        store.close_consents("s1").unwrap();
        assert!(!store.take_consent("approve|b").unwrap());
        assert!(store.take_consent("approve|c").unwrap());
    }

    #[test]
    fn old_session_files_are_pruned_and_fresh_ones_stay() {
        let (_dir, store) = store();
        for session in ["old", "new"] {
            store
                .record_prompt(&PromptRecord {
                    at: 1,
                    session_id: session.into(),
                    prompt: "hello there".into(),
                })
                .unwrap();
        }
        store.allow_once("Bash", "ls").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(40 * 24 * 60 * 60);
        for name in ["old.jsonl", "allow-once.json"] {
            File::options()
                .write(true)
                .open(store.sessions_dir().join(name))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
        let month = Duration::from_secs(30 * 24 * 60 * 60);
        assert_eq!(store.prune_sessions(month), 1);
        assert!(!store.sessions_dir().join("old.jsonl").exists());
        assert!(store.sessions_dir().join("new.jsonl").exists());
        assert!(store.allowance_path().exists());
    }
}
