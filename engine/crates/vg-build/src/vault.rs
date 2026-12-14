use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use aho_corasick::{AhoCorasick, MatchKind};
use vg_model::{EntityId, VaultCache, VaultPage, shorten_hash};
use vg_store::{Ontology, Store};

use crate::BuildError;

const SUMMARY_CHARS: usize = 240;
const MIN_NAME_CHARS: usize = 2;
const SKIPPED_PAGES: [&str; 3] = ["index.md", "log.md", "inbox.md"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VaultReport {
    pub vaults: usize,
    pub pages: usize,
    pub read_again: usize,
    pub linked: usize,
    pub problems: Vec<String>,
}

#[must_use]
pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

fn list_pages_under(folder: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for entry in entries {
        let name = entry
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if entry.is_dir() {
            list_pages_under(&entry, out)?;
        } else if name.ends_with(".md") && !SKIPPED_PAGES.contains(&name) {
            out.push(entry);
        }
    }
    Ok(())
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let inner = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        });
    inner.unwrap_or(value).replace("\\\"", "\"")
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Page {
    fields: BTreeMap<String, String>,
    aliases: Vec<String>,
    body: String,
}

fn parse(text: &str) -> Page {
    let mut page = Page::default();
    let Some(rest) = text.strip_prefix("---\n") else {
        page.body = text.to_owned();
        return page;
    };
    let Some(end) = rest.find("\n---") else {
        page.body = text.to_owned();
        return page;
    };
    let mut list: Option<String> = None;
    for line in rest[..end].lines() {
        if let Some(item) = line.trim_start().strip_prefix("- ") {
            if list.as_deref() == Some("aliases") && line.starts_with(' ') {
                page.aliases.push(unquote(item));
            }
            continue;
        }
        if line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            if value.is_empty() {
                list = Some(key.trim().to_owned());
            } else {
                list = None;
                page.fields.insert(key.trim().to_owned(), unquote(value));
            }
        }
    }
    page.body = rest[end..]
        .trim_start_matches("\n---")
        .trim_start_matches('\n')
        .to_owned();
    page
}

fn take_first_paragraph(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or_default();
    line.chars().take(SUMMARY_CHARS).collect()
}

struct EntityNames {
    matcher: Option<AhoCorasick>,
    owners: Vec<EntityId>,
    names: Vec<String>,
    hash: String,
}

fn index_entities(ontology: &Ontology) -> EntityNames {
    let redirects = ontology.build_redirect_map();
    let mut names = Vec::new();
    let mut owners = Vec::new();
    for entity in &ontology.entities {
        let canonical = redirects.get(&entity.id).unwrap_or(&entity.id);
        for name in entity.list_names() {
            let name = name.to_lowercase();
            if name.chars().count() >= MIN_NAME_CHARS {
                names.push(name);
                owners.push(canonical.clone());
            }
        }
    }
    let hash = shorten_hash(&names.join("\n"));
    let matcher = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .build(&names)
        .ok();
    EntityNames {
        matcher,
        owners,
        names,
        hash,
    }
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn find_mentioned(entities: &EntityNames, text: &str) -> Vec<EntityId> {
    let Some(matcher) = &entities.matcher else {
        return Vec::new();
    };
    let haystack = text.to_lowercase();
    let mut out: Vec<EntityId> = Vec::new();
    for found in matcher.find_iter(&haystack) {
        let index = found.pattern().as_usize();
        let name = &entities.names[index];
        let before = haystack[..found.start()].chars().next_back();
        let after = haystack[found.end()..].chars().next();
        let cut_before =
            name.chars().next().is_some_and(is_ascii_word) && before.is_some_and(is_ascii_word);
        let cut_after =
            name.chars().next_back().is_some_and(is_ascii_word) && after.is_some_and(is_ascii_word);
        let owner = &entities.owners[index];
        if !cut_before && !cut_after && !out.contains(owner) {
            out.push(owner.clone());
        }
    }
    out
}

fn read_page(
    vault: &str,
    root: &Path,
    file: &Path,
    entities: &EntityNames,
) -> std::io::Result<VaultPage> {
    let meta = std::fs::metadata(file)?;
    let text = std::fs::read_to_string(file)?;
    let page = parse(&text);
    let field = |key: &str| {
        page.fields
            .get(key)
            .filter(|value| !value.is_empty())
            .cloned()
    };
    let relative = file
        .strip_prefix(root)
        .unwrap_or(file)
        .display()
        .to_string();
    let title = field("title").unwrap_or_else(|| {
        file.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned()
    });
    let searched = format!("{title}\n{}\n{}", page.aliases.join("\n"), page.body);
    Ok(VaultPage {
        vault: vault.to_owned(),
        path: relative,
        kind: field("type").unwrap_or_default(),
        date: field("updated").or_else(|| field("created")),
        status: field("status"),
        summary: field("summary").unwrap_or_else(|| take_first_paragraph(&page.body)),
        mentions: find_mentioned(entities, &searched),
        modified: meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_secs()),
        size: meta.len(),
        title,
    })
}

pub fn sync(store: &Store) -> Result<VaultReport, BuildError> {
    let local = store.read_local_config()?;
    let mut report = VaultReport {
        vaults: local.vault.len(),
        ..VaultReport::default()
    };
    if local.vault.is_empty() {
        return Ok(report);
    }
    let ontology = store.load()?;
    let entities = index_entities(&ontology);
    let cache = store.read_vault_cache().unwrap_or_default();
    let entities_changed = cache.entities != entities.hash;
    let previous: BTreeMap<String, VaultPage> = cache
        .pages
        .into_iter()
        .map(|page| (page.make_key(), page))
        .collect();
    let mut kept = Vec::new();
    for vault_ref in &local.vault {
        let root = expand_home(&vault_ref.path);
        if !root.is_dir() {
            report
                .problems
                .push(format!("{} is not a folder", root.display()));
            continue;
        }
        let mut files = Vec::new();
        if let Err(err) = list_pages_under(&root, &mut files) {
            report
                .problems
                .push(format!("cannot read {}: {err}", root.display()));
            continue;
        }
        for file in files {
            let relative = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .display()
                .to_string();
            let key = format!("{}:{relative}", vault_ref.path);
            let meta = match std::fs::metadata(&file) {
                Ok(meta) => meta,
                Err(err) => {
                    report
                        .problems
                        .push(format!("cannot read {}: {err}", file.display()));
                    continue;
                }
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_secs());
            let size = meta.len();
            if !entities_changed
                && let Some(cached) = previous.get(&key)
                && cached.modified == modified
                && cached.size == size
            {
                kept.push(cached.clone());
                continue;
            }
            match read_page(&vault_ref.path, &root, &file, &entities) {
                Ok(page) => {
                    report.read_again += 1;
                    kept.push(page);
                }
                Err(err) => report
                    .problems
                    .push(format!("cannot read {}: {err}", file.display())),
            }
        }
    }
    report.pages = kept.len();
    report.linked = kept.iter().filter(|page| page.is_linked()).count();
    store.write_vault_cache(&VaultCache {
        entities: entities.hash,
        pages: kept,
    })?;
    vg_reason::compile_store(store)?;
    Ok(report)
}
