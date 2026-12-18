use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::digest::compute_sha256;
use super::{CodeReadError, CodeReader, FileFacts, LanguageSupport};

const CODE_FACTS_MAGIC: [u8; 4] = *b"VGCF";
const CODE_FACTS_VERSION: u32 = 2;
const PACKAGE_INIT_FILE: &str = "__init__.py";
const MAX_SNAPSHOT_ENTRIES: usize = 32_768;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CachedFileEntry {
    language: String,
    is_package_init: bool,
    sha256: [u8; 32],
    facts: FileFacts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeFactsSnapshot {
    engine_version: String,
    entries: BTreeMap<String, CachedFileEntry>,
}

impl Default for CodeFactsSnapshot {
    fn default() -> Self {
        Self {
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            entries: BTreeMap::new(),
        }
    }
}

impl CodeFactsSnapshot {
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let header = bytes.get(..8)?;
        if header[..4] != CODE_FACTS_MAGIC {
            return None;
        }
        let version = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        if version != CODE_FACTS_VERSION {
            return None;
        }
        let snapshot: Self = postcard::from_bytes(&bytes[8..]).ok()?;
        (snapshot.engine_version == env!("CARGO_PKG_VERSION")).then_some(snapshot)
    }

    #[must_use]
    pub fn encode(&self) -> Option<Vec<u8>> {
        let payload = postcard::to_allocvec(self).ok()?;
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&CODE_FACTS_MAGIC);
        out.extend_from_slice(&CODE_FACTS_VERSION.to_le_bytes());
        out.extend_from_slice(&payload);
        Some(out)
    }

    #[must_use]
    pub fn count_entries(&self) -> usize {
        self.entries.len()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: usize,
    pub misses: usize,
    pub entries: usize,
}

struct SnapshotState {
    recorded: BTreeMap<String, CachedFileEntry>,
    hits: usize,
    misses: usize,
    dirty: bool,
}

pub struct SnapshotCodeReader<R> {
    inner: R,
    loaded: CodeFactsSnapshot,
    state: RefCell<SnapshotState>,
}

fn normalize_cache_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    raw.strip_prefix("./").unwrap_or(&raw).to_owned()
}

fn is_package_init_path(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some(PACKAGE_INIT_FILE)
}

impl<R> SnapshotCodeReader<R> {
    #[must_use]
    pub fn load_or_empty(inner: R, bytes: Option<&[u8]>) -> Self {
        let loaded = bytes
            .and_then(CodeFactsSnapshot::decode)
            .unwrap_or_default();
        Self {
            inner,
            loaded,
            state: RefCell::new(SnapshotState {
                recorded: BTreeMap::new(),
                hits: 0,
                misses: 0,
                dirty: false,
            }),
        }
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.state.borrow().dirty
    }

    #[must_use]
    pub fn read_stats(&self) -> CacheStats {
        let state = self.state.borrow();
        let mut keys: BTreeSet<&str> = self.loaded.entries.keys().map(String::as_str).collect();
        keys.extend(state.recorded.keys().map(String::as_str));
        CacheStats {
            hits: state.hits,
            misses: state.misses,
            entries: keys.len(),
        }
    }

    #[must_use]
    pub fn build_snapshot(&self, retain_paths: Option<&[String]>) -> CodeFactsSnapshot {
        let state = self.state.borrow();
        let mut merged = self.loaded.entries.clone();
        for (path, entry) in &state.recorded {
            merged.insert(path.clone(), entry.clone());
        }
        if let Some(retained) = retain_paths {
            let live: BTreeSet<String> = retained
                .iter()
                .map(|path| normalize_cache_path(Path::new(path)))
                .collect();
            merged.retain(|path, _| live.contains(path.as_str()));
        }
        while merged.len() > MAX_SNAPSHOT_ENTRIES {
            let Some(first) = merged.keys().next().cloned() else {
                break;
            };
            merged.remove(&first);
        }
        CodeFactsSnapshot {
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            entries: merged,
        }
    }

    #[must_use]
    pub fn encode_if_dirty(&self, retain_paths: Option<&[String]>) -> Option<Vec<u8>> {
        if !self.is_dirty() {
            return None;
        }
        self.build_snapshot(retain_paths).encode()
    }
}

impl<R: CodeReader> CodeReader for SnapshotCodeReader<R> {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        self.inner.find_language(path)
    }

    fn read_snippet_facts(&self, path: &Path, snippet: &str) -> Result<FileFacts, CodeReadError> {
        self.inner.read_snippet_facts(path, snippet)
    }

    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError> {
        let LanguageSupport::Compiled(language) = self.inner.find_language(path) else {
            return self.inner.read_facts(path, source);
        };
        let key = normalize_cache_path(path);
        let is_package_init = is_package_init_path(path);
        let sha256 = compute_sha256(source.as_bytes());

        {
            let mut state = self.state.borrow_mut();
            if let Some(facts) = state
                .recorded
                .get(&key)
                .filter(|entry| {
                    entry.language == language
                        && entry.is_package_init == is_package_init
                        && entry.sha256 == sha256
                })
                .map(|entry| entry.facts.clone())
            {
                state.hits += 1;
                return Ok(facts);
            }
            if let Some(entry) = self.loaded.entries.get(&key)
                && entry.language == language
                && entry.is_package_init == is_package_init
                && entry.sha256 == sha256
            {
                state.hits += 1;
                return Ok(entry.facts.clone());
            }
        }

        let facts = self.inner.read_facts(path, source)?;
        let mut state = self.state.borrow_mut();
        state.misses += 1;
        state.dirty = true;
        state.recorded.insert(
            key,
            CachedFileEntry {
                language: language.to_owned(),
                is_package_init,
                sha256,
                facts: facts.clone(),
            },
        );
        Ok(facts)
    }
}
