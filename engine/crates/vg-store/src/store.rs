use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vg_model::{
    ActionDefinition, Fact, FactId, HeldFact, Judgment, Kind, KindId, Proposal, ProposalId,
    Published, RelationDefinition, RelationId, Rule, RuleId, Term, TermId, VaultCache, VaultPage,
    VerifiedQuote, turtle, vocab,
};

use crate::{
    ChangeRecord, Config, LocalConfig, Ontology, PromptRecord, StoreError, Texts, VerdictRecord,
};

const TERMS: &str = "terms.ttl";
const ACTIONS: &str = "actions.ttl";
const RULES: &str = "rules.ttl";
const FACTS: &str = "facts.ttl";
const FRAME: &str = "frame.ttl";
const JUDGMENTS: &str = "judgments.jsonl";
const VAULT_FILE: &str = "vault.json";

pub(crate) const TRACE_IGNORED: &str = "ontology/trace/";

const IGNORED: [&str; 8] = [
    "sessions/",
    "cache/",
    ".lock",
    "local.toml",
    "ontology/log/",
    "ontology/proposed/",
    "ontology/held/",
    TRACE_IGNORED,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    Solo,
    Team,
}

const ATTRIBUTES: [&str; 2] = ["*.ttl merge=union", "*.jsonl merge=union"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    files: Vec<(String, String)>,
    held: Vec<HeldFact>,
    #[serde(default)]
    proposals: Vec<Proposal>,
}

impl Snapshot {
    #[must_use]
    pub fn has_the_same_originals(&self, other: &Self) -> bool {
        self.files == other.files && self.held == other.held
    }
}

const ALLOWANCE_SECS: u64 = 600;
const LOCK_WAIT: Duration = Duration::from_secs(2);
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const LOG_TAIL_BYTES: u64 = 1024 * 1024;
const MAX_NAME_BYTES: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalProblem {
    Conflict { file: String, items: Vec<String> },
    Duplicate { file: String, item: String },
    Mixed { file: String, item: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
struct Allowance {
    tool: String,
    text: String,
    at: u64,
}

fn make_file_safe(text: &str) -> String {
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
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        name.truncate(MAX_NAME_BYTES - 17);
        name.push_str(&format!("-{hash:016x}"));
    }
    name
}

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

fn make_begin_marker(iri: &str) -> String {
    format!("# vg:begin <{iri}>\n")
}

fn make_end_marker(iri: &str) -> String {
    format!("# vg:end <{iri}>\n")
}

fn cut_block(text: &str, iri: &str) -> Option<String> {
    let begin = make_begin_marker(iri);
    let end = make_end_marker(iri);
    let start = text.find(&begin)?;
    let stop = start + text[start..].find(&end)? + end.len();
    let mut out = String::with_capacity(text.len());
    out.push_str(text[..start].trim_end_matches('\n'));
    out.push('\n');
    out.push_str(&text[stop..]);
    Some(out)
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(StoreError::wrap_io(parent))?;
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".tmp{}.{}.{}",
        std::process::id(),
        crate::read_clock(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(StoreError::wrap_io(path))
}

fn has_complete_last_line(file: &File) -> bool {
    let Ok(len) = file.metadata().map(|meta| meta.len()) else {
        return true;
    };
    let mut last = *b"\n";
    len == 0 || file.read_at(&mut last, len - 1).is_err() || last[0] == b'\n'
}

fn read_tail_lines(path: &Path, max: u64) -> Result<(String, bool), StoreError> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok((String::new(), true));
        }
        Err(err) => return Err(StoreError::wrap_io(path)(err)),
    };
    let len = file.metadata().map_err(StoreError::wrap_io(path))?.len();
    let start = len.saturating_sub(max);
    file.seek(SeekFrom::Start(start))
        .map_err(StoreError::wrap_io(path))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(StoreError::wrap_io(path))?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if start > 0 {
        let cut = text.find('\n').map_or(text.len(), |at| at + 1);
        text.drain(..cut);
    }
    Ok((text, start == 0))
}

fn parse_records<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

impl Store {
    pub const MIN_QUOTE_CHARS: usize = 4;

    pub const FORMAT: u32 = 1;

    #[must_use]
    pub fn open(project: &Path) -> Self {
        Self {
            root: project.join(".vg"),
            personal: None,
        }
    }

    #[must_use]
    pub fn add_personal(mut self, dir: Option<PathBuf>) -> Self {
        self.personal = dir;
        self
    }

    #[must_use]
    pub fn locate_root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn has_ontology(&self) -> bool {
        self.locate_ontology().is_dir()
    }

    fn locate_ontology(&self) -> PathBuf {
        self.root.join("ontology")
    }

    fn locate_proposals(&self) -> PathBuf {
        self.locate_ontology().join("proposed")
    }

    fn locate_sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }

    fn format_path(&self) -> PathBuf {
        self.locate_ontology().join("format")
    }

    fn locate_mark(&self, session_id: &str, key: &str) -> PathBuf {
        self.locate_sessions().join(format!(
            "{}.{}",
            make_file_safe(session_id),
            make_file_safe(key)
        ))
    }

    #[must_use]
    pub fn has_mark(&self, session_id: &str, key: &str) -> bool {
        self.locate_mark(session_id, key).exists()
    }

    pub fn mark_once(&self, session_id: &str, key: &str) -> Result<bool, StoreError> {
        let dir = self.locate_sessions();
        fs::create_dir_all(&dir).map_err(StoreError::wrap_io(&dir))?;
        let path = self.locate_mark(session_id, key);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    fn locate_allowances(&self) -> PathBuf {
        self.locate_sessions().join("allow-once.json")
    }

    fn read_allowances(&self) -> Vec<Allowance> {
        fs::read_to_string(self.locate_allowances())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn allow_once(&self, tool: &str, text: &str) -> Result<(), StoreError> {
        let path = self.locate_allowances();
        self.run_locked(|| {
            let now = crate::read_clock();
            let mut all = self.read_allowances();
            all.retain(|one| now.saturating_sub(one.at) < ALLOWANCE_SECS);
            all.push(Allowance {
                tool: tool.to_owned(),
                text: text.to_owned(),
                at: now,
            });
            let json = serde_json::to_string(&all).map_err(StoreError::wrap_json(&path))?;
            write_atomic(&path, &json)
        })
    }

    #[must_use]
    pub fn prune_sessions(&self, max_age: Duration) -> usize {
        let Ok(entries) = fs::read_dir(self.locate_sessions()) else {
            return 0;
        };
        let now = SystemTime::now();
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path == self.locate_allowances() {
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

    pub fn take_allowance(&self, tool: &str, text: &str) -> Result<bool, StoreError> {
        let path = self.locate_allowances();
        if !path.exists() {
            return Ok(false);
        }
        self.run_locked(|| {
            let now = crate::read_clock();
            let mut all = self.read_allowances();
            all.retain(|one| now.saturating_sub(one.at) < ALLOWANCE_SECS);
            let found = all
                .iter()
                .position(|one| one.tool == tool && one.text == text);
            if let Some(index) = found {
                all.remove(index);
            }
            let json = serde_json::to_string(&all).map_err(StoreError::wrap_json(&path))?;
            write_atomic(&path, &json)?;
            Ok(found.is_some())
        })
    }

    pub fn find_original_problems(&self) -> Result<Vec<OriginalProblem>, StoreError> {
        let mut out = Vec::new();
        for file in [TERMS, ACTIONS, RULES, FACTS, FRAME] {
            let text = self.read_project_text(file)?;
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

    #[must_use]
    pub fn locate_inferred(&self) -> PathBuf {
        self.root.join("cache").join("inferred.ttl")
    }

    fn locate_built_hashes(&self) -> PathBuf {
        self.root.join("cache").join("built.json")
    }

    #[must_use]
    pub fn locate_config(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn read_config(&self) -> Result<Config, StoreError> {
        Config::load(&self.locate_config())
    }

    pub fn write_record_branch(&self, branch: &str) -> Result<(), StoreError> {
        let path = self.locate_config();
        self.run_locked(|| {
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(err) => return Err(StoreError::wrap_io(&path)(err)),
            };
            write_atomic(&path, &Config::put_record_branch(&path, &text, branch)?)
        })
    }

    pub(crate) fn run_locked<T>(
        &self,
        work: impl FnOnce() -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        fs::create_dir_all(&self.root).map_err(StoreError::wrap_io(&self.root))?;
        let path = self.root.join(".lock");
        let file: File = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(StoreError::wrap_io(&path))?;
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::WouldBlock) => return Err(StoreError::Busy { path }),
                Err(TryLockError::Error(err)) => return Err(StoreError::wrap_io(&path)(err)),
            }
        }
        work()
    }

    pub fn init(&self, sharing: Sharing) -> Result<(), StoreError> {
        for dir in [
            self.locate_proposals(),
            self.locate_ontology().join("log"),
            self.locate_sessions(),
        ] {
            fs::create_dir_all(&dir).map_err(StoreError::wrap_io(&dir))?;
        }
        for file in [TERMS, ACTIONS, RULES, FACTS, FRAME] {
            let path = self.locate_ontology().join(file);
            if !path.exists() {
                fs::write(&path, vocab::HEADER).map_err(StoreError::wrap_io(&path))?;
            }
        }
        let config = self.locate_config();
        if !config.exists() {
            fs::write(&config, Config::default().render_toml()?)
                .map_err(StoreError::wrap_io(&config))?;
        }
        Self::write_ignore(&self.root.join(".gitignore"), sharing)?;
        Self::ensure_lines(&self.locate_ontology().join(".gitattributes"), &ATTRIBUTES)?;
        let format = self.format_path();
        if !format.exists() {
            fs::write(&format, format!("{}\n", Self::FORMAT))
                .map_err(StoreError::wrap_io(&format))?;
        }
        Ok(())
    }

    fn write_ignore(path: &Path, sharing: Sharing) -> Result<(), StoreError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(StoreError::wrap_io(path)(err)),
        };
        let mut lines: Vec<&str> = text.lines().filter(|line| line.trim() != "*").collect();
        if sharing == Sharing::Solo {
            lines.insert(0, "*");
        }
        for line in IGNORED {
            if !lines.iter().any(|have| have.trim() == line) {
                lines.push(line);
            }
        }
        let mut next = lines.join("\n");
        next.push('\n');
        if next != text {
            fs::write(path, next).map_err(StoreError::wrap_io(path))?;
        }
        Ok(())
    }

    pub(crate) fn ensure_lines(path: &Path, lines: &[&str]) -> Result<bool, StoreError> {
        let mut text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(StoreError::wrap_io(path)(err)),
        };
        let before = text.len();
        for line in lines {
            if !text.lines().any(|have| have.trim() == *line) {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(line);
                text.push('\n');
            }
        }
        let added = text.len() != before;
        if added {
            fs::write(path, text).map_err(StoreError::wrap_io(path))?;
        }
        Ok(added)
    }

    fn read_original(&self, file: &str) -> Result<String, StoreError> {
        let mut text = String::new();
        let dirs = [Some(self.locate_ontology()), self.personal.clone()];
        for dir in dirs.into_iter().flatten() {
            let path = dir.join(file);
            match fs::read_to_string(&path) {
                Ok(part) => {
                    text.push_str(&part);
                    text.push('\n');
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(StoreError::wrap_io(path)(err)),
            }
        }
        Ok(text)
    }

    pub fn load(&self) -> Result<Ontology, StoreError> {
        self.check_format()?;
        let inferred = match fs::read_to_string(self.locate_inferred()) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(StoreError::wrap_io(self.locate_inferred())(err)),
        };
        Ontology::parse_texts(Texts {
            terms: self.read_original(TERMS)?,
            actions: self.read_original(ACTIONS)?,
            rules: self.read_original(RULES)?,
            facts: self.read_original(FACTS)?,
            frame: self.read_original(FRAME)?,
            inferred,
        })
    }

    pub fn load_actions(&self) -> Result<Vec<Published<ActionDefinition>>, StoreError> {
        self.check_format()?;
        let only_actions = Ontology::parse_texts(Texts {
            actions: self.read_original(ACTIONS)?,
            ..Texts::default()
        })?;
        Ok(only_actions.actions)
    }

    pub fn read_rules_text(&self) -> Result<String, StoreError> {
        self.read_original(RULES)
    }

    fn check_format(&self) -> Result<(), StoreError> {
        if let Ok(text) = fs::read_to_string(self.format_path())
            && let Ok(found) = text.trim().parse::<u32>()
            && found > Self::FORMAT
        {
            return Err(StoreError::NewerFormat {
                path: self.locate_ontology(),
                found,
                supported: Self::FORMAT,
            });
        }
        Ok(())
    }

    fn read_project_text(&self, file: &str) -> Result<String, StoreError> {
        let path = self.locate_ontology().join(file);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(vocab::HEADER.to_owned()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    fn append_block(&self, file: &str, iri: &str, block: &str) -> Result<(), StoreError> {
        let mut text = self.read_project_text(file)?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        text.push_str(&make_begin_marker(iri));
        text.push_str(block);
        text.push_str(&make_end_marker(iri));
        write_atomic(&self.locate_ontology().join(file), &text)
    }

    fn remove_block(&self, file: &str, iri: &str) -> Result<bool, StoreError> {
        match cut_block(&self.read_project_text(file)?, iri) {
            Some(text) => write_atomic(&self.locate_ontology().join(file), &text).map(|()| true),
            None => Ok(false),
        }
    }

    fn put_block(&self, file: &str, iri: &str, block: &str) -> Result<(), StoreError> {
        self.remove_block(file, iri)?;
        self.append_block(file, iri, block)
    }

    pub fn publish_term(&self, term: &Published<Term>) -> Result<(), StoreError> {
        let term = term.get();
        self.run_locked(|| self.put_block(TERMS, &term.id.format_iri(), &turtle::write_term(term)))
    }

    pub fn remove_term(&self, id: &TermId) -> Result<bool, StoreError> {
        self.run_locked(|| self.remove_block(TERMS, &id.format_iri()))
    }

    pub fn publish_fact(&self, fact: &Published<Fact>) -> Result<(), StoreError> {
        let fact = fact.get();
        self.run_locked(|| self.put_block(FACTS, &fact.id.format_iri(), &turtle::write_fact(fact)))
    }

    pub fn remove_fact(&self, id: &FactId) -> Result<bool, StoreError> {
        self.run_locked(|| self.remove_block(FACTS, &id.format_iri()))
    }

    pub fn publish_kind(&self, kind: &Published<Kind>) -> Result<(), StoreError> {
        let kind = kind.get();
        self.run_locked(|| self.put_block(FRAME, &kind.id.format_iri(), &turtle::write_kind(kind)))
    }

    pub fn remove_kind(&self, id: &KindId) -> Result<bool, StoreError> {
        self.run_locked(|| self.remove_block(FRAME, &id.format_iri()))
    }

    pub fn publish_relation_definition(
        &self,
        definition: &Published<RelationDefinition>,
    ) -> Result<(), StoreError> {
        let definition = definition.get();
        self.run_locked(|| {
            self.put_block(
                FRAME,
                &definition.id.format_iri(),
                &turtle::write_relation_definition(definition),
            )
        })
    }

    pub fn remove_relation_definition(&self, id: &RelationId) -> Result<bool, StoreError> {
        self.run_locked(|| self.remove_block(FRAME, &id.format_iri()))
    }

    fn locate_held_folder(&self) -> PathBuf {
        self.locate_ontology().join("held")
    }

    fn locate_held_fact(&self, id: &FactId) -> PathBuf {
        self.locate_held_folder()
            .join(format!("{}.json", make_file_safe(id.read_text())))
    }

    pub fn hold_fact(&self, held: &HeldFact) -> Result<(), StoreError> {
        let path = self.locate_held_fact(&held.fact.id);
        let text = serde_json::to_string_pretty(held).map_err(StoreError::wrap_json(&path))?;
        self.run_locked(|| write_atomic(&path, &text))
    }

    pub fn release_held(&self, id: &FactId) -> Result<bool, StoreError> {
        let path = self.locate_held_fact(id);
        self.run_locked(|| match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(StoreError::wrap_io(&path)(err)),
        })
    }

    pub fn list_held_facts(&self) -> Result<Vec<HeldFact>, StoreError> {
        let mut out: Vec<HeldFact> = Self::list_json_files(&self.locate_held_folder())?;
        out.sort_by(|a, b| (a.held_at, &a.fact.id).cmp(&(b.held_at, &b.fact.id)));
        Ok(out)
    }

    fn list_json_files<T: DeserializeOwned>(dir: &Path) -> Result<Vec<T>, StoreError> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(StoreError::wrap_io(dir)(err)),
        };
        let mut out = Vec::new();
        for entry in entries {
            let path = entry.map_err(StoreError::wrap_io(dir))?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let text = match fs::read_to_string(&path) {
                    Ok(text) => text,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(err) => return Err(StoreError::wrap_io(&path)(err)),
                };
                out.push(serde_json::from_str(&text).map_err(StoreError::wrap_json(&path))?);
            }
        }
        Ok(out)
    }

    fn locate_judgment_log(&self) -> PathBuf {
        self.locate_ontology().join(JUDGMENTS)
    }

    pub fn record_judgment(&self, judgment: &Judgment) -> Result<(), StoreError> {
        self.append_json(&self.locate_judgment_log(), judgment)
    }

    pub fn read_judgments(&self) -> Result<Vec<Judgment>, StoreError> {
        Self::read_json_lines(&self.locate_judgment_log())
    }

    pub fn take_snapshot(&self) -> Result<Snapshot, StoreError> {
        let mut files = Vec::new();
        for file in [TERMS, FACTS, FRAME] {
            files.push((file.to_owned(), self.read_project_text(file)?));
        }
        Ok(Snapshot {
            files,
            held: self.list_held_facts()?,
            proposals: self.list_proposals()?,
        })
    }

    pub fn restore(&self, snapshot: &Snapshot) -> Result<(), StoreError> {
        for held in self.list_held_facts()? {
            self.release_held(&held.fact.id)?;
        }
        for held in &snapshot.held {
            self.hold_fact(held)?;
        }
        for proposal in self.list_proposals()? {
            self.take_proposal(&proposal.id)?;
        }
        for proposal in &snapshot.proposals {
            self.save_proposal(proposal)?;
        }
        self.run_locked(|| {
            for (file, text) in &snapshot.files {
                write_atomic(&self.locate_ontology().join(file), text)?;
            }
            Ok(())
        })
    }

    #[must_use]
    pub fn locate_cache_file(&self, name: &str) -> PathBuf {
        self.root.join("cache").join(name)
    }

    pub fn read_cache(&self, name: &str) -> Result<Option<String>, StoreError> {
        let path = self.locate_cache_file(name);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn write_cache(&self, name: &str, text: &str) -> Result<(), StoreError> {
        self.run_locked(|| write_atomic(&self.locate_cache_file(name), text))
    }

    pub fn read_vault_cache(&self) -> Result<VaultCache, StoreError> {
        match self.read_cache(VAULT_FILE)? {
            Some(text) => serde_json::from_str(&text)
                .map_err(StoreError::wrap_json(self.locate_cache_file(VAULT_FILE))),
            None => Ok(VaultCache::default()),
        }
    }

    pub fn read_vault_pages(&self) -> Result<Vec<VaultPage>, StoreError> {
        Ok(self.read_vault_cache()?.pages)
    }

    pub fn write_vault_cache(&self, cache: &VaultCache) -> Result<(), StoreError> {
        let text = serde_json::to_string(cache)
            .map_err(StoreError::wrap_json(self.locate_cache_file(VAULT_FILE)))?;
        self.write_cache(VAULT_FILE, &text)
    }

    pub fn read_local_config(&self) -> Result<LocalConfig, StoreError> {
        LocalConfig::load(&self.locate_local_config())
    }

    pub fn write_local_config(&self, config: &LocalConfig) -> Result<(), StoreError> {
        let path = self.locate_local_config();
        let text = config.render_toml()?;
        self.run_locked(|| write_atomic(&path, &text))
    }

    #[must_use]
    pub fn locate_local_config(&self) -> PathBuf {
        self.root.join("local.toml")
    }

    fn put_rule(&self, rule: &Rule, action: &ActionDefinition) -> Result<(), StoreError> {
        self.remove_block(RULES, &rule.id.format_iri())?;
        self.remove_block(ACTIONS, &action.id.format_iri())?;
        let known = self.load()?.actions.iter().any(|a| a.get().id == action.id);
        if !known {
            self.append_block(
                ACTIONS,
                &action.id.format_iri(),
                &turtle::write_action(action),
            )?;
        }
        self.append_block(RULES, &rule.id.format_iri(), &turtle::write_rule(rule))
    }

    pub fn publish_rule(
        &self,
        rule: &Published<Rule>,
        action: &Published<ActionDefinition>,
    ) -> Result<(), StoreError> {
        self.run_locked(|| self.put_rule(rule.get(), action.get()))
    }

    pub fn retire_rule(&self, id: &RuleId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let action = self
                .load()?
                .rules
                .get(id)
                .and_then(|info| info.action.clone());
            if !self.remove_block(RULES, &id.format_iri())? {
                return Ok(false);
            }
            if let Some(action) = action {
                let still_used = self
                    .load()?
                    .rules
                    .values()
                    .any(|info| info.action.as_ref() == Some(&action));
                if !still_used {
                    self.remove_block(ACTIONS, &action.format_iri())?;
                }
            }
            Ok(true)
        })
    }

    pub fn write_inferred(&self, text: &str) -> Result<(), StoreError> {
        self.run_locked(|| write_atomic(&self.locate_inferred(), text))
    }

    pub fn read_built_hashes(&self) -> Result<BTreeMap<String, String>, StoreError> {
        let path = self.locate_built_hashes();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(StoreError::wrap_json(&path)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn remember_built(&self, document: &str, hash: &str) -> Result<(), StoreError> {
        self.run_locked(|| {
            let mut hashes = self.read_built_hashes()?;
            hashes.insert(document.to_owned(), hash.to_owned());
            let path = self.locate_built_hashes();
            let text =
                serde_json::to_string_pretty(&hashes).map_err(StoreError::wrap_json(&path))?;
            write_atomic(&path, &text)
        })
    }

    fn locate_proposal(&self, id: &ProposalId) -> PathBuf {
        self.locate_proposals().join(format!("{id}.json"))
    }

    pub fn save_proposal(&self, proposal: &Proposal) -> Result<(), StoreError> {
        let path = self.locate_proposal(&proposal.id);
        let text = serde_json::to_string_pretty(proposal).map_err(StoreError::wrap_json(&path))?;
        self.run_locked(|| {
            if let Ok((stored, _)) = self.find_proposal(&proposal.id)
                && stored != path
            {
                fs::remove_file(&stored).map_err(StoreError::wrap_io(&stored))?;
            }
            write_atomic(&path, &text)
        })
    }

    fn find_proposal(&self, id: &ProposalId) -> Result<(PathBuf, Proposal), StoreError> {
        let named = self.locate_proposal(id);
        match fs::read_to_string(&named) {
            Ok(text) => {
                let proposal =
                    serde_json::from_str(&text).map_err(StoreError::wrap_json(&named))?;
                return Ok((named, proposal));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(StoreError::wrap_io(named)(err)),
        }
        let dir = self.locate_proposals();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::UnknownProposal(id.to_string()));
            }
            Err(err) => return Err(StoreError::wrap_io(dir)(err)),
        };
        for entry in entries {
            let path = entry.map_err(StoreError::wrap_io(&dir))?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(proposal) = serde_json::from_str::<Proposal>(&text)
                && proposal.id == *id
            {
                return Ok((path, proposal));
            }
        }
        Err(StoreError::UnknownProposal(id.to_string()))
    }

    pub fn read_proposal(&self, id: &ProposalId) -> Result<Proposal, StoreError> {
        self.find_proposal(id).map(|(_, proposal)| proposal)
    }

    pub fn list_proposals(&self) -> Result<Vec<Proposal>, StoreError> {
        let mut out: Vec<Proposal> = Self::list_json_files(&self.locate_proposals())?;
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(out)
    }

    pub fn take_proposal(&self, id: &ProposalId) -> Result<Proposal, StoreError> {
        self.run_locked(|| {
            let (path, proposal) = self.find_proposal(id)?;
            fs::remove_file(&path).map_err(StoreError::wrap_io(&path))?;
            Ok(proposal)
        })
    }

    fn append_json<T: Serialize>(&self, path: &Path, record: &T) -> Result<(), StoreError> {
        let mut line = serde_json::to_string(record).map_err(StoreError::wrap_json(path))?;
        line.push('\n');
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(StoreError::wrap_io(parent))?;
        }
        let mut handle = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .map_err(StoreError::wrap_io(path))?;
        if !has_complete_last_line(&handle) {
            line.insert(0, '\n');
        }
        handle
            .write_all(line.as_bytes())
            .map_err(StoreError::wrap_io(path))
    }

    fn read_json_lines<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, StoreError> {
        match fs::read(path) {
            Ok(bytes) => Ok(parse_records(&String::from_utf8_lossy(&bytes))),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    fn locate_verdict_log(&self) -> PathBuf {
        self.locate_ontology().join("log").join("verdicts.jsonl")
    }

    fn locate_change_log(&self) -> PathBuf {
        self.locate_ontology().join("log").join("changes.jsonl")
    }

    pub fn log_verdict(&self, record: &VerdictRecord) -> Result<(), StoreError> {
        let path = self.locate_verdict_log();
        if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
            let _ = fs::rename(&path, Self::set_aside(&path));
        }
        self.append_json(&path, record)
    }

    fn set_aside(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(".1");
        PathBuf::from(name)
    }

    pub fn read_recent_verdicts(&self, count: usize) -> Result<Vec<VerdictRecord>, StoreError> {
        let path = self.locate_verdict_log();
        let (text, whole) = read_tail_lines(&path, LOG_TAIL_BYTES)?;
        let mut found: Vec<VerdictRecord> = parse_records(&text);
        if whole && found.len() < count {
            let (text, _) = read_tail_lines(&Self::set_aside(&path), LOG_TAIL_BYTES)?;
            let mut older: Vec<VerdictRecord> = parse_records(&text);
            older.append(&mut found);
            found = older;
        }
        Ok(found.split_off(found.len().saturating_sub(count)))
    }

    pub fn read_verdicts(&self) -> Result<Vec<VerdictRecord>, StoreError> {
        Self::read_json_lines(&self.locate_verdict_log())
    }

    pub fn log_change(&self, record: &ChangeRecord) -> Result<(), StoreError> {
        self.append_json(&self.locate_change_log(), record)
    }

    pub fn read_changes(&self) -> Result<Vec<ChangeRecord>, StoreError> {
        Self::read_json_lines(&self.locate_change_log())
    }

    pub fn record_prompt(&self, record: &PromptRecord) -> Result<(), StoreError> {
        let name = make_file_safe(&record.session_id);
        self.append_json(
            &self.locate_sessions().join(format!("{name}.jsonl")),
            record,
        )
    }

    pub fn read_prompts(&self) -> Result<Vec<PromptRecord>, StoreError> {
        let dir = self.locate_sessions();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(StoreError::wrap_io(dir)(err)),
        };
        let mut out: Vec<PromptRecord> = Vec::new();
        for entry in entries {
            let path = entry.map_err(StoreError::wrap_io(&dir))?.path();
            if path.extension().is_some_and(|ext| ext == "jsonl") {
                out.extend(Self::read_json_lines::<PromptRecord>(&path)?);
            }
        }
        out.sort_by_key(|record| record.at);
        Ok(out)
    }

    pub fn read_latest_prompt(&self) -> Result<Option<PromptRecord>, StoreError> {
        Ok(self.read_prompts()?.pop())
    }

    pub fn has_latest_prompt_saying(&self, words: &str) -> Result<bool, StoreError> {
        let needle = normalize(words);
        if needle.chars().count() < 2 {
            return Ok(false);
        }
        Ok(self
            .read_latest_prompt()?
            .is_some_and(|record| normalize(&record.prompt).contains(&needle)))
    }

    pub fn verify_quote(&self, quote: &str) -> Result<Option<VerifiedQuote>, StoreError> {
        let needle = normalize(quote);
        if needle.chars().count() < Self::MIN_QUOTE_CHARS {
            return Ok(None);
        }
        Ok(self
            .read_prompts()?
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
        ActionId, Approval, Approver, Basis, CodeVerified, Constraint, Evidence, ProposalItem,
        RuleId, Source, TermId,
    };

    fn make_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();
        (dir, store)
    }

    fn read_ignore(store: &Store) -> String {
        fs::read_to_string(store.locate_root().join(".gitignore")).unwrap()
    }

    #[test]
    fn solo_init_ignores_the_whole_folder_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Solo).unwrap();
        let text = read_ignore(&store);
        assert_eq!(text.lines().next(), Some("*"));
        for line in IGNORED {
            assert!(text.lines().any(|have| have == line), "{line} is missing");
        }
        store.init(Sharing::Solo).unwrap();
        assert_eq!(read_ignore(&store), text);
    }

    #[test]
    fn team_init_writes_the_personal_lines_and_drops_the_star() {
        let (_dir, store) = make_store();
        assert_eq!(
            read_ignore(&store),
            "sessions/\ncache/\n.lock\nlocal.toml\nontology/log/\nontology/proposed/\nontology/held/\nontology/trace/\n"
        );
        store.init(Sharing::Solo).unwrap();
        fs::write(
            store.locate_root().join(".gitignore"),
            format!("{}notes/\n", read_ignore(&store)),
        )
        .unwrap();
        store.init(Sharing::Team).unwrap();
        let text = read_ignore(&store);
        assert!(!text.lines().any(|line| line.trim() == "*"), "{text}");
        assert!(text.lines().any(|line| line == "notes/"));
        assert_eq!(text.lines().next(), Some("sessions/"));
    }

    fn make_evidence() -> Evidence {
        Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: "main에는 \"force push\"를 하지 않는다".into(),
        }
    }

    fn make_rule_and_action() -> (Rule, ActionDefinition) {
        let action = ActionDefinition {
            id: ActionId::make("git force push").unwrap(),
            label: "git force push".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"git\s+push\s+--force\s+\S+\s+(?P<branch>\S+)".into(),
            anywhere: false,
            exceptions: Vec::new(),
        };
        let rule = Rule {
            id: RuleId::make("no force push to main").unwrap(),
            statement: "Never force push to main".into(),
            action: action.id.clone(),
            constraint: Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
            evidence: make_evidence(),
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
        let (_dir, store) = make_store();
        let term = Term {
            id: TermId::make("force push").unwrap(),
            label: "force push".into(),
            aliases: vec!["강제 푸시".into()],
            parent: None,
            kind: None,
            evidence: make_evidence(),
        };
        store
            .publish_term(&Published::wrap_verified(
                term,
                CodeVerified::make_by_filter(),
            ))
            .unwrap();
        let (rule, action) = make_rule_and_action();
        store
            .publish_rule(
                &Published::wrap_original(rule),
                &Published::wrap_original(action.clone()),
            )
            .unwrap();

        let ontology = store.load().unwrap();
        assert_eq!(ontology.terms.len(), 1);
        assert_eq!(ontology.terms[0].aliases, vec!["강제 푸시".to_owned()]);
        assert_eq!(ontology.actions.len(), 1);
        assert_eq!(ontology.actions[0].get(), &action);
        let info = ontology.rules.values().next().unwrap();
        assert_eq!(info.statement, "Never force push to main");
        assert_eq!(info.action.as_ref(), Some(&action.id));
        assert_eq!(info.evidence.as_ref().unwrap().quote, make_evidence().quote);
        assert_eq!(
            info.rule.as_ref().unwrap().blocked_example,
            "git push --force origin main"
        );
    }

    #[test]
    fn a_rule_is_replaced_on_republish_and_removed_with_its_action_on_retire() {
        let (_dir, store) = make_store();
        let (mut rule, mut action) = make_rule_and_action();
        let publish = |rule: &Rule, action: &ActionDefinition| {
            store
                .publish_rule(
                    &Published::wrap_original(rule.clone()),
                    &Published::wrap_original(action.clone()),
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
        let (_dir, store) = make_store();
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
                            id: vg_model::FactId::make(&format!("w{worker} {i}")).unwrap(),
                            statement: format!("fact {worker} {i}"),
                            evidence: make_evidence(),
                            triple: None,
                            valid_from: None,
                            supersedes: None,
                            confirmed: false,
                        };
                        store.publish_fact(&Published::wrap_original(fact)).unwrap();
                    }
                });
            }
        });
        assert_eq!(store.read_changes().unwrap().len(), 200);
        assert_eq!(store.load().unwrap().facts.len(), 200);
    }

    #[test]
    fn a_proposal_in_a_file_with_another_name_is_found_by_its_id() {
        let (_dir, store) = make_store();
        let (rule, action) = make_rule_and_action();
        let proposal = Proposal {
            id: ProposalId::make(rule.id.read_text()).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        };
        store.save_proposal(&proposal).unwrap();
        let named = store.locate_proposal(&proposal.id);
        let odd = named.with_file_name(format!("{}..json", proposal.id));
        let text = fs::read_to_string(&named).unwrap().replace(
            &format!("\"id\": \"{}\"", proposal.id),
            &format!("\"id\": \"{}.\"", proposal.id),
        );
        fs::write(&odd, text).unwrap();
        fs::remove_file(&named).unwrap();

        assert_eq!(store.read_proposal(&proposal.id).unwrap(), proposal);
        store.save_proposal(&proposal).unwrap();
        assert!(named.exists());
        assert!(!odd.exists());

        fs::rename(&named, &odd).unwrap();
        assert_eq!(store.take_proposal(&proposal.id).unwrap(), proposal);
        assert!(store.list_proposals().unwrap().is_empty());
    }

    #[test]
    fn a_proposal_is_not_part_of_the_loaded_ontology_until_taken_and_published() {
        let (_dir, store) = make_store();
        let (rule, action) = make_rule_and_action();
        let proposal = Proposal {
            id: ProposalId::make(rule.id.read_text()).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        };
        store.save_proposal(&proposal).unwrap();
        assert!(store.load().unwrap().rules.is_empty());
        assert_eq!(store.list_proposals().unwrap(), vec![proposal.clone()]);

        let taken = store.take_proposal(&proposal.id).unwrap();
        let approval = Approval {
            by: Approver::Terminal,
            at: 2,
        };
        let ProposalItem::Rule { action, rule } = taken.approve(&approval).take_inner() else {
            panic!("expected a rule");
        };
        store
            .publish_rule(
                &Published::wrap_original(rule),
                &Published::wrap_original(action),
            )
            .unwrap();
        assert_eq!(store.load().unwrap().rules.len(), 1);
        assert!(store.list_proposals().unwrap().is_empty());
        assert!(matches!(
            store.take_proposal(&proposal.id),
            Err(StoreError::UnknownProposal(_))
        ));
    }

    #[test]
    fn a_quote_is_verified_only_against_recorded_user_prompts() {
        let (_dir, store) = make_store();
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
        assert_eq!(store.read_latest_prompt().unwrap().unwrap().at, 10);
    }

    #[test]
    fn the_personal_ontology_is_read_together_with_the_project() {
        let (_dir, store) = make_store();
        let personal = tempfile::tempdir().unwrap();
        let other = Store {
            root: personal.path().to_owned(),
            personal: None,
        };
        let (rule, action) = make_rule_and_action();
        other
            .publish_rule(
                &Published::wrap_original(rule),
                &Published::wrap_original(action),
            )
            .unwrap();
        let merged = store.add_personal(Some(personal.path().join("ontology")));
        assert_eq!(merged.load().unwrap().rules.len(), 1);
    }

    fn make_verdict(at: u64, command: &str) -> VerdictRecord {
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
        let (_dir, store) = make_store();
        store.log_verdict(&make_verdict(1, "ls")).unwrap();
        let mut log = OpenOptions::new()
            .append(true)
            .open(store.locate_verdict_log())
            .unwrap();
        log.write_all(br#"{"at":2,"session_id":"s1","call":{"to"#)
            .unwrap();
        drop(log);
        store.log_verdict(&make_verdict(3, "pwd")).unwrap();
        let at: Vec<u64> = store
            .read_verdicts()
            .unwrap()
            .iter()
            .map(|v| v.at)
            .collect();
        assert_eq!(at, [1, 3]);
        let recent: Vec<u64> = store
            .read_recent_verdicts(1)
            .unwrap()
            .iter()
            .map(|v| v.at)
            .collect();
        assert_eq!(recent, [3]);
    }

    #[test]
    fn a_full_verdict_log_is_set_aside_and_recent_verdicts_still_finds_the_last_ones() {
        let (_dir, store) = make_store();
        let filler = vec![b'\n'; usize::try_from(MAX_LOG_BYTES).unwrap()];
        fs::create_dir_all(store.locate_verdict_log().parent().unwrap()).unwrap();
        fs::write(store.locate_verdict_log(), filler).unwrap();
        store.log_verdict(&make_verdict(1, "ls")).unwrap();
        store.log_verdict(&make_verdict(2, "pwd")).unwrap();
        assert!(Store::set_aside(&store.locate_verdict_log()).exists());
        assert_eq!(store.read_verdicts().unwrap().len(), 1);
        let recent: Vec<u64> = store
            .read_recent_verdicts(5)
            .unwrap()
            .iter()
            .map(|v| v.at)
            .collect();
        assert_eq!(recent, [1, 2]);
    }

    #[test]
    fn a_link_in_place_of_the_log_is_not_written_through() {
        let (dir, store) = make_store();
        let outside = dir.path().join("outside.txt");
        fs::write(&outside, "mine\n").unwrap();
        fs::create_dir_all(store.locate_verdict_log().parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, store.locate_verdict_log()).unwrap();
        assert!(store.log_verdict(&make_verdict(1, "ls")).is_err());
        assert_eq!(fs::read_to_string(&outside).unwrap(), "mine\n");
    }

    #[test]
    fn a_very_long_session_id_still_gets_its_own_files() {
        let (_dir, store) = make_store();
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
        let (_dir, store) = make_store();
        let holder = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(store.locate_root().join(".lock"))
            .unwrap();
        holder.lock().unwrap();
        let start = Instant::now();
        let result = store.allow_once("Bash", "ls");
        assert!(matches!(result, Err(StoreError::Busy { .. })), "{result:?}");
        assert!(start.elapsed() < LOCK_WAIT + Duration::from_secs(1));
        store.log_verdict(&make_verdict(1, "ls")).unwrap();
        drop(holder);
        store.allow_once("Bash", "ls").unwrap();
    }

    #[test]
    fn old_session_files_are_pruned_and_fresh_ones_stay() {
        let (_dir, store) = make_store();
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
                .open(store.locate_sessions().join(name))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
        let month = Duration::from_secs(30 * 24 * 60 * 60);
        assert_eq!(store.prune_sessions(month), 1);
        assert!(!store.locate_sessions().join("old.jsonl").exists());
        assert!(store.locate_sessions().join("new.jsonl").exists());
        assert!(store.locate_allowances().exists());
    }
}
