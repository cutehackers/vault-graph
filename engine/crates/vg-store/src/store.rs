use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::fs::{FileExt as _, MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vg_model::{
    ActionDefinition, Entity, EntityId, Fact, FactId, Frame, GRAPH_INDEX_LAYOUT, HeldFact,
    Judgment, Kind, KindId, Proposal, ProposalId, Published, RelationId, RelationSchema, Rule,
    RuleId, RuleRecord, VaultCache, VaultPage, VerifiedQuote,
};

use crate::{
    BinaryGraphIndex, ChangeRecord, Config, GRAPH_INDEX_FILE, LocalConfig, Ontology, PromptRecord,
    StoreError, Texts, VerdictRecord,
};

pub const FRAME_FILE: &str = "frame.toml";
pub const ENTITIES_FILE: &str = "entities.jsonl";
pub const FACTS_FILE: &str = "facts.jsonl";
pub const RULES_FILE: &str = "rules.jsonl";
pub const JUDGMENTS_FILE: &str = "judgments.jsonl";
pub const CODE_FACTS_CACHE_FILE: &str = "code-facts.idx";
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

const ATTRIBUTES: [&str; 1] = ["*.jsonl merge=union"];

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

pub(crate) fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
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
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(StoreError::wrap_io(path))
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), StoreError> {
    write_atomic_bytes(path, text.as_bytes())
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

fn parse_strict_jsonl<T: DeserializeOwned>(file: &str, text: &str) -> Result<Vec<T>, StoreError> {
    let mut items = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let item = serde_json::from_str(trimmed).map_err(|err| StoreError::JsonLine {
            file: file.to_owned(),
            line: index + 1,
            message: err.to_string(),
        })?;
        items.push(item);
    }
    Ok(items)
}

fn render_jsonl<T: Serialize>(path: &Path, items: &[T]) -> Result<String, StoreError> {
    let mut out = String::new();
    for item in items {
        let line = serde_json::to_string(item).map_err(StoreError::wrap_json(path))?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}

fn render_frame_toml(frame: &Frame) -> Result<String, StoreError> {
    let mut sorted = frame.clone();
    sorted.kinds.sort_by(|a, b| a.id.cmp(&b.id));
    sorted.relations.sort_by(|a, b| a.id.cmp(&b.id));
    toml::to_string_pretty(&sorted).map_err(|err| StoreError::Toml {
        file: FRAME_FILE.to_owned(),
        message: err.to_string(),
    })
}

fn find_git_common_dir(project: &Path) -> Option<PathBuf> {
    let (base, dot_git) = project.ancestors().find_map(|dir| {
        let dot_git = dir.join(".git");
        dot_git.exists().then(|| (dir.to_owned(), dot_git))
    })?;
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        let text = fs::read_to_string(&dot_git).ok()?;
        let named = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
        if named.is_absolute() {
            named
        } else {
            base.join(named)
        }
    };
    match fs::read_to_string(git_dir.join("commondir")) {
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

fn mix_hash(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn mix_file_meta(mut hash: u64, path: &Path) -> u64 {
    hash = mix_hash(hash, path.to_string_lossy().as_bytes());
    if let Ok(meta) = fs::metadata(path) {
        hash = mix_hash(hash, &meta.len().to_le_bytes());
        hash = mix_hash(hash, &meta.ino().to_le_bytes());
        hash = mix_hash(hash, &meta.ctime().to_le_bytes());
        hash = mix_hash(hash, &meta.ctime_nsec().to_le_bytes());
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0u128, |elapsed| elapsed.as_nanos());
        hash = mix_hash(hash, &modified.to_le_bytes());
    } else {
        hash = mix_hash(hash, b"missing");
    }
    hash
}

fn extract_jsonl_id(file: &str, line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let raw = if file == RULES_FILE {
        value.get("rule")?.get("id")?.as_str()?
    } else {
        value.get("id")?.as_str()?
    };
    Some(
        vg_model::Slug::make(raw)
            .map_or_else(|_| raw.to_owned(), |slug| slug.read_text().to_owned()),
    )
}

impl Store {
    pub const MIN_QUOTE_CHARS: usize = 4;

    pub const FORMAT: u32 = 2;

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

    #[must_use]
    pub fn has_rules(&self) -> bool {
        let dirs = [Some(self.locate_ontology()), self.personal.clone()];
        dirs.into_iter()
            .flatten()
            .any(|dir| fs::metadata(dir.join(RULES_FILE)).is_ok_and(|meta| meta.len() > 0))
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

    #[must_use]
    pub fn open_graph_index(&self) -> BinaryGraphIndex {
        BinaryGraphIndex::make(self.locate_cache_file(GRAPH_INDEX_FILE))
    }

    pub fn compute_graph_fingerprint(&self) -> Result<u64, StoreError> {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        hash = mix_hash(hash, &Self::FORMAT.to_le_bytes());
        hash = mix_hash(hash, &GRAPH_INDEX_LAYOUT.to_le_bytes());
        let dirs = [Some(self.locate_ontology()), self.personal.clone()];
        for dir in dirs.into_iter().flatten() {
            for file in [
                FRAME_FILE,
                ENTITIES_FILE,
                FACTS_FILE,
                RULES_FILE,
                JUDGMENTS_FILE,
            ] {
                let path = dir.join(file);
                hash = mix_file_meta(hash, &path);
            }
        }
        for path in self.list_intent_files()? {
            hash = mix_file_meta(hash, &path);
        }
        for path in self.list_trace_files()? {
            hash = mix_file_meta(hash, &path);
        }
        hash = mix_file_meta(hash, &self.locate_cache_file(VAULT_FILE));
        hash = mix_file_meta(hash, &self.locate_cache_file("intent-links"));
        hash = mix_file_meta(hash, &self.locate_config());
        if let Some(project) = self.root.parent()
            && let Some(git_dir) = find_git_common_dir(project)
        {
            for name in [
                "packed-refs",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
                "refs/remotes/origin/master",
                "refs/heads/main",
                "refs/heads/master",
            ] {
                hash = mix_file_meta(hash, &git_dir.join(name));
            }
            if let Ok(config) = self.read_config()
                && let Some(branch) = config.trace.branch
            {
                hash = mix_file_meta(hash, &git_dir.join("refs/heads").join(&branch));
                hash = mix_file_meta(hash, &git_dir.join("refs/remotes").join(&branch));
                if let Some(full) = branch.strip_prefix("refs/") {
                    hash = mix_file_meta(hash, &git_dir.join("refs").join(full));
                }
            }
        }
        Ok(hash)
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
        for file in [
            FRAME_FILE,
            ENTITIES_FILE,
            FACTS_FILE,
            RULES_FILE,
            JUDGMENTS_FILE,
        ] {
            let text = self.read_project_text(file)?;
            let mut seen: BTreeSet<String> = BTreeSet::new();
            let mut has_conflict = false;
            let mut in_conflict = false;
            let mut conflicted: Vec<String> = Vec::new();
            for line in text.lines() {
                if line.starts_with("<<<<<<< ") {
                    in_conflict = true;
                    has_conflict = true;
                    continue;
                }
                if line.starts_with("=======") && in_conflict {
                    continue;
                }
                if line.starts_with(">>>>>>> ") {
                    in_conflict = false;
                    continue;
                }
                if file != FRAME_FILE
                    && file != JUDGMENTS_FILE
                    && let Some(id) = extract_jsonl_id(file, line)
                {
                    if in_conflict && !conflicted.contains(&id) {
                        conflicted.push(id.clone());
                    }
                    if !seen.insert(id.clone()) {
                        let problem = OriginalProblem::Duplicate {
                            file: file.to_owned(),
                            item: id,
                        };
                        if !out.contains(&problem) {
                            out.push(problem);
                        }
                    }
                }
            }
            if has_conflict {
                out.push(OriginalProblem::Conflict {
                    file: file.to_owned(),
                    items: conflicted,
                });
            } else if file == FRAME_FILE
                && !text.trim().is_empty()
                && let Ok(frame) = toml::from_str::<Frame>(&text)
            {
                let mut seen_kinds: BTreeSet<KindId> = BTreeSet::new();
                for kind in frame.kinds {
                    if !seen_kinds.insert(kind.id.clone()) {
                        let problem = OriginalProblem::Duplicate {
                            file: FRAME_FILE.to_owned(),
                            item: kind.id.to_string(),
                        };
                        if !out.contains(&problem) {
                            out.push(problem);
                        }
                    }
                }
                let mut seen_relations: BTreeSet<RelationId> = BTreeSet::new();
                for relation in frame.relations {
                    if !seen_relations.insert(relation.id.clone()) {
                        let problem = OriginalProblem::Duplicate {
                            file: FRAME_FILE.to_owned(),
                            item: relation.id.to_string(),
                        };
                        if !out.contains(&problem) {
                            out.push(problem);
                        }
                    }
                }
            }
        }
        Ok(out)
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

    pub fn run_locked<T, E: From<StoreError>>(
        &self,
        work: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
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
                Err(TryLockError::WouldBlock) => return Err(StoreError::Busy { path }.into()),
                Err(TryLockError::Error(err)) => return Err(StoreError::wrap_io(&path)(err).into()),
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
        let frame_path = self.locate_ontology().join(FRAME_FILE);
        if !frame_path.exists() {
            fs::write(&frame_path, render_frame_toml(&Frame::default())?)
                .map_err(StoreError::wrap_io(&frame_path))?;
        }
        for file in [ENTITIES_FILE, FACTS_FILE, RULES_FILE] {
            let path = self.locate_ontology().join(file);
            if !path.exists() {
                fs::write(&path, "").map_err(StoreError::wrap_io(&path))?;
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

    fn read_original_jsonl(&self, file: &str) -> Result<String, StoreError> {
        let mut text = String::new();
        let dirs = [Some(self.locate_ontology()), self.personal.clone()];
        for dir in dirs.into_iter().flatten() {
            let path = dir.join(file);
            match fs::read_to_string(&path) {
                Ok(part) => {
                    text.push_str(&part);
                    if !part.ends_with('\n') {
                        text.push('\n');
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(StoreError::wrap_io(path)(err)),
            }
        }
        Ok(text)
    }

    fn read_merged_frame_toml(&self) -> Result<String, StoreError> {
        let mut merged = Frame::default();
        let dirs = [Some(self.locate_ontology()), self.personal.clone()];
        for dir in dirs.into_iter().flatten() {
            let path = dir.join(FRAME_FILE);
            match fs::read_to_string(&path) {
                Ok(part) if !part.trim().is_empty() => {
                    let frame: Frame = toml::from_str(&part).map_err(|err| StoreError::Toml {
                        file: path.display().to_string(),
                        message: err.to_string(),
                    })?;
                    merged.kinds.extend(frame.kinds);
                    merged.relations.extend(frame.relations);
                }
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(StoreError::wrap_io(path)(err)),
            }
        }
        render_frame_toml(&merged)
    }

    pub fn load(&self) -> Result<Ontology, StoreError> {
        self.check_format()?;
        Ontology::parse_texts(Texts {
            frame: self.read_merged_frame_toml()?,
            entities: self.read_original_jsonl(ENTITIES_FILE)?,
            facts: self.read_original_jsonl(FACTS_FILE)?,
            rules: self.read_original_jsonl(RULES_FILE)?,
        })
    }

    pub fn load_rules(&self) -> Result<Ontology, StoreError> {
        self.check_format()?;
        Ontology::parse_rules_only(&self.read_original_jsonl(RULES_FILE)?)
    }

    pub fn load_actions(&self) -> Result<Vec<Published<ActionDefinition>>, StoreError> {
        Ok(self.load_rules()?.actions)
    }

    pub fn read_format_number(&self) -> Option<u32> {
        fs::read_to_string(self.format_path())
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
    }

    pub fn check_format(&self) -> Result<(), StoreError> {
        let path = self.format_path();
        match fs::read_to_string(&path) {
            Ok(text) => {
                let found = text
                    .trim()
                    .parse::<u32>()
                    .map_err(|err| StoreError::Config {
                        path: path.clone(),
                        message: format!("invalid format number: {err}"),
                    })?;
                if found != Self::FORMAT {
                    return Err(StoreError::UnsupportedFormat {
                        path: self.locate_ontology(),
                        found,
                        supported: Self::FORMAT,
                    });
                }
                Ok(())
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    fn read_project_text(&self, file: &str) -> Result<String, StoreError> {
        let path = self.locate_ontology().join(file);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    fn read_project_frame(&self) -> Result<Frame, StoreError> {
        let text = self.read_project_text(FRAME_FILE)?;
        if text.trim().is_empty() {
            return Ok(Frame::default());
        }
        toml::from_str(&text).map_err(|err| StoreError::Toml {
            file: FRAME_FILE.to_owned(),
            message: err.to_string(),
        })
    }

    fn write_project_frame(&self, frame: &Frame) -> Result<(), StoreError> {
        let path = self.locate_ontology().join(FRAME_FILE);
        write_atomic(&path, &render_frame_toml(frame)?)
    }

    pub(crate) fn read_personal_entities(&self) -> Result<Vec<Entity>, StoreError> {
        let Some(dir) = &self.personal else {
            return Ok(Vec::new());
        };
        let path = dir.join(ENTITIES_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => parse_strict_jsonl::<Entity>(ENTITIES_FILE, &text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(StoreError::wrap_io(&path)(err)),
        }
    }

    pub(crate) fn read_project_entities(&self) -> Result<BTreeMap<EntityId, Entity>, StoreError> {
        let mut map = BTreeMap::new();
        for entity in
            parse_strict_jsonl::<Entity>(ENTITIES_FILE, &self.read_project_text(ENTITIES_FILE)?)?
        {
            map.insert(entity.id.clone(), entity);
        }
        Ok(map)
    }

    pub(crate) fn write_project_entities(
        &self,
        map: &BTreeMap<EntityId, Entity>,
    ) -> Result<(), StoreError> {
        let path = self.locate_ontology().join(ENTITIES_FILE);
        let items: Vec<&Entity> = map.values().collect();
        write_atomic(&path, &render_jsonl(&path, &items)?)
    }

    fn read_project_facts(&self) -> Result<BTreeMap<FactId, Fact>, StoreError> {
        let mut map = BTreeMap::new();
        for fact in parse_strict_jsonl::<Fact>(FACTS_FILE, &self.read_project_text(FACTS_FILE)?)? {
            map.insert(fact.id.clone(), fact);
        }
        Ok(map)
    }

    fn write_project_facts(&self, map: &BTreeMap<FactId, Fact>) -> Result<(), StoreError> {
        let path = self.locate_ontology().join(FACTS_FILE);
        let items: Vec<&Fact> = map.values().collect();
        write_atomic(&path, &render_jsonl(&path, &items)?)
    }

    fn read_project_rules(&self) -> Result<BTreeMap<RuleId, RuleRecord>, StoreError> {
        let mut map = BTreeMap::new();
        for record in
            parse_strict_jsonl::<RuleRecord>(RULES_FILE, &self.read_project_text(RULES_FILE)?)?
        {
            map.insert(record.rule.id.clone(), record);
        }
        Ok(map)
    }

    fn write_project_rules(&self, map: &BTreeMap<RuleId, RuleRecord>) -> Result<(), StoreError> {
        let path = self.locate_ontology().join(RULES_FILE);
        let items: Vec<&RuleRecord> = map.values().collect();
        write_atomic(&path, &render_jsonl(&path, &items)?)
    }

    pub fn publish_entity(&self, entity: &Published<Entity>) -> Result<(), StoreError> {
        let entity = entity.get().clone();
        self.run_locked(|| {
            let mut map = self.read_project_entities()?;
            map.insert(entity.id.clone(), entity);
            self.write_project_entities(&map)
        })
    }

    pub fn remove_entity(&self, id: &EntityId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let mut map = self.read_project_entities()?;
            let removed = map.remove(id).is_some();
            if removed {
                self.write_project_entities(&map)?;
            }
            Ok(removed)
        })
    }

    pub fn publish_fact(&self, fact: &Published<Fact>) -> Result<(), StoreError> {
        let fact = fact.get().clone();
        self.run_locked(|| {
            let mut map = self.read_project_facts()?;
            map.insert(fact.id.clone(), fact);
            self.write_project_facts(&map)
        })
    }

    pub fn remove_fact(&self, id: &FactId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let mut map = self.read_project_facts()?;
            let removed = map.remove(id).is_some();
            if removed {
                self.write_project_facts(&map)?;
            }
            Ok(removed)
        })
    }

    pub fn publish_kind(&self, kind: &Published<Kind>) -> Result<(), StoreError> {
        let kind = kind.get().clone();
        self.run_locked(|| {
            let mut frame = self.read_project_frame()?;
            frame.kinds.retain(|known| known.id != kind.id);
            frame.kinds.push(kind);
            self.write_project_frame(&frame)
        })
    }

    pub fn remove_kind(&self, id: &KindId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let mut frame = self.read_project_frame()?;
            let before = frame.kinds.len();
            frame.kinds.retain(|known| &known.id != id);
            let removed = frame.kinds.len() != before;
            if removed {
                self.write_project_frame(&frame)?;
            }
            Ok(removed)
        })
    }

    pub fn publish_relation_schema(
        &self,
        schema: &Published<RelationSchema>,
    ) -> Result<(), StoreError> {
        let schema = schema.get().clone();
        self.run_locked(|| {
            let mut frame = self.read_project_frame()?;
            frame.relations.retain(|known| known.id != schema.id);
            frame.relations.push(schema);
            self.write_project_frame(&frame)
        })
    }

    pub fn remove_relation_schema(&self, id: &RelationId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let mut frame = self.read_project_frame()?;
            let before = frame.relations.len();
            frame.relations.retain(|known| &known.id != id);
            let removed = frame.relations.len() != before;
            if removed {
                self.write_project_frame(&frame)?;
            }
            Ok(removed)
        })
    }

    pub fn publish_rule(
        &self,
        rule: &Published<Rule>,
        action: &Published<ActionDefinition>,
    ) -> Result<(), StoreError> {
        let record = RuleRecord {
            action: action.get().clone(),
            rule: rule.get().clone(),
        };
        self.run_locked(|| {
            let mut map = self.read_project_rules()?;
            for existing in map.values_mut() {
                if existing.action.id == record.action.id {
                    existing.action = record.action.clone();
                }
            }
            map.insert(record.rule.id.clone(), record);
            self.write_project_rules(&map)
        })
    }

    pub fn retire_rule(&self, id: &RuleId) -> Result<bool, StoreError> {
        self.run_locked(|| {
            let mut map = self.read_project_rules()?;
            let removed = map.remove(id).is_some();
            if removed {
                self.write_project_rules(&map)?;
            }
            Ok(removed)
        })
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
        self.locate_ontology().join(JUDGMENTS_FILE)
    }

    pub fn record_judgment(&self, judgment: &Judgment) -> Result<(), StoreError> {
        self.append_json(&self.locate_judgment_log(), judgment)
    }

    pub fn read_judgments(&self) -> Result<Vec<Judgment>, StoreError> {
        Self::read_json_lines(&self.locate_judgment_log())
    }

    pub fn take_snapshot(&self) -> Result<Snapshot, StoreError> {
        let mut files = Vec::new();
        for file in [FRAME_FILE, ENTITIES_FILE, FACTS_FILE, RULES_FILE] {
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

    pub fn read_cache_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let path = self.locate_cache_file(name);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn write_cache_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), StoreError> {
        self.run_locked(|| write_atomic_bytes(&self.locate_cache_file(name), bytes))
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
    use vg_model::{ActionId, Basis, CodeVerified, Constraint, Evidence, Source};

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
    fn team_init_writes_format_two_and_union_merge_attributes() {
        let (_dir, store) = make_store();
        assert_eq!(
            fs::read_to_string(store.locate_root().join("ontology/format")).unwrap(),
            "2\n"
        );
        assert_eq!(
            fs::read_to_string(store.locate_root().join("ontology/.gitattributes")).unwrap(),
            "*.jsonl merge=union\n"
        );
        assert_eq!(
            read_ignore(&store),
            "sessions/\ncache/\n.lock\nlocal.toml\nontology/log/\nontology/proposed/\nontology/held/\nontology/trace/\n"
        );
    }

    #[test]
    fn format_one_is_rejected_with_unsupported_format() {
        let (_dir, store) = make_store();
        fs::write(store.locate_root().join("ontology/format"), "1\n").unwrap();
        let err = store.load().unwrap_err();
        assert!(matches!(
            err,
            StoreError::UnsupportedFormat {
                found: 1,
                supported: 2,
                ..
            }
        ));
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
            basis: Basis::AgentProposed,
            blocked_example: "git push --force origin main".into(),
            allowed_example: String::new(),
            also_allowed: Vec::new(),
            alternative: String::new(),
        };
        (rule, action)
    }

    #[test]
    fn published_entities_rules_and_redirects_round_trip() {
        let (_dir, store) = make_store();
        let target = Entity {
            id: EntityId::make("billing-db").unwrap(),
            label: "billing-db".into(),
            aliases: vec!["결제 DB".into()],
            kinds: vec![KindId::make("database").unwrap()],
            anchors: vec!["src/db.rs#BillingDb".into()],
            evidence: make_evidence(),
            merged_into: None,
        };
        let tombstone = Entity {
            id: EntityId::make("legacy-db").unwrap(),
            label: "legacy-db".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: make_evidence(),
            merged_into: Some(target.id.clone()),
        };
        store
            .publish_entity(&Published::wrap_verified(
                target.clone(),
                CodeVerified::make_by_filter(),
            ))
            .unwrap();
        store
            .publish_entity(&Published::wrap_verified(
                tombstone.clone(),
                CodeVerified::make_by_filter(),
            ))
            .unwrap();
        let (rule, action) = make_rule_and_action();
        store
            .publish_rule(
                &Published::wrap_original(rule.clone()),
                &Published::wrap_original(action),
            )
            .unwrap();

        let ontology = store.load().unwrap();
        assert_eq!(ontology.resolve_entity_id(&tombstone.id), target.id);
        assert_eq!(
            ontology.find_named_entity("legacy-db").unwrap().id,
            target.id
        );
        assert_eq!(
            ontology
                .find_anchored_entity("./src/db.rs#BillingDb")
                .unwrap()
                .id,
            target.id
        );
        assert_eq!(ontology.rules.len(), 1);
        assert!(ontology.rules.contains_key(&rule.id));
        assert!(store.retire_rule(&rule.id).unwrap());
        assert!(store.load().unwrap().rules.is_empty());
    }

    #[test]
    fn duplicate_ids_in_jsonl_and_frame_are_reported_as_original_problems() {
        let (_dir, store) = make_store();
        let entity_a = serde_json::json!({
            "id": "billing-db",
            "label": "billing-db",
            "evidence": { "source": { "kind": "document", "path": "docs/a.md" }, "quote": "a" }
        });
        let entity_b = serde_json::json!({
            "id": "Billing_DB",
            "label": "Billing DB",
            "evidence": { "source": { "kind": "document", "path": "docs/b.md" }, "quote": "b" }
        });
        fs::write(
            store.locate_root().join("ontology").join(ENTITIES_FILE),
            format!("{entity_a}\n{entity_b}\n"),
        )
        .unwrap();
        fs::write(
            store.locate_root().join("ontology").join(FRAME_FILE),
            "[[kinds]]\nid = \"database\"\nlabel = \"database\"\n\n[[kinds]]\nid = \"database\"\nlabel = \"Database\"\n",
        )
        .unwrap();
        let problems = store.find_original_problems().unwrap();
        assert!(problems.contains(&OriginalProblem::Duplicate {
            file: ENTITIES_FILE.to_owned(),
            item: "billing-db".to_owned(),
        }));
        assert!(problems.contains(&OriginalProblem::Duplicate {
            file: FRAME_FILE.to_owned(),
            item: "database".to_owned(),
        }));
    }
}
