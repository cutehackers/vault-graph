use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use aho_corasick::{AhoCorasick, MatchKind};
use vg_model::{TermId, VaultCache, VaultPage, shorten_hash};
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

struct Terms {
    matcher: Option<AhoCorasick>,
    owners: Vec<TermId>,
    names: Vec<String>,
    hash: String,
}

fn index_terms(ontology: &Ontology) -> Terms {
    let mut names = Vec::new();
    let mut owners = Vec::new();
    for term in &ontology.terms {
        for name in term.list_names() {
            let name = name.to_lowercase();
            if name.chars().count() >= MIN_NAME_CHARS {
                names.push(name);
                owners.push(term.id.clone());
            }
        }
    }
    let hash = shorten_hash(&names.join("\n"));
    let matcher = AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .build(&names)
        .ok();
    Terms {
        matcher,
        owners,
        names,
        hash,
    }
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn find_mentioned(terms: &Terms, text: &str) -> Vec<TermId> {
    let Some(matcher) = &terms.matcher else {
        return Vec::new();
    };
    let haystack = text.to_lowercase();
    let mut out: Vec<TermId> = Vec::new();
    for found in matcher.find_iter(&haystack) {
        let index = found.pattern().as_usize();
        let name = &terms.names[index];
        let before = haystack[..found.start()].chars().next_back();
        let after = haystack[found.end()..].chars().next();
        let cut_before =
            name.chars().next().is_some_and(is_ascii_word) && before.is_some_and(is_ascii_word);
        let cut_after =
            name.chars().next_back().is_some_and(is_ascii_word) && after.is_some_and(is_ascii_word);
        let owner = &terms.owners[index];
        if !cut_before && !cut_after && !out.contains(owner) {
            out.push(owner.clone());
        }
    }
    out
}

fn read_page(vault: &str, root: &Path, file: &Path, terms: &Terms) -> std::io::Result<VaultPage> {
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
        mentions: find_mentioned(terms, &searched),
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
    let config = store.read_local_config()?;
    let mut report = VaultReport::default();
    let old = store.read_vault_cache()?;
    if config.vault.is_empty() {
        if !old.pages.is_empty() {
            store.write_vault_cache(&VaultCache::default())?;
        }
        return Ok(report);
    }
    let terms = index_terms(&store.load()?);
    let same_terms = old.terms == terms.hash;
    let known: BTreeMap<String, &VaultPage> = old
        .pages
        .iter()
        .map(|page| (page.make_key(), page))
        .collect();
    let mut pages: Vec<VaultPage> = Vec::new();
    for vault in &config.vault {
        let root = expand_home(&vault.path);
        let name = root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("vault")
            .to_owned();
        let wiki = root.join("wiki");
        let pages_root = if wiki.is_dir() { wiki } else { root.clone() };
        let mut files = Vec::new();
        if let Err(err) = list_pages_under(&pages_root, &mut files) {
            report
                .problems
                .push(format!("cannot read {}: {err}", pages_root.display()));
            continue;
        }
        report.vaults += 1;
        for file in files {
            let relative = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .display()
                .to_string();
            let unchanged = known
                .get(&format!("{name}:{relative}"))
                .filter(|_| same_terms)
                .filter(|have| {
                    std::fs::metadata(&file).is_ok_and(|meta| {
                        meta.len() == have.size
                            && meta
                                .modified()
                                .ok()
                                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                                .is_some_and(|elapsed| elapsed.as_secs() == have.modified)
                    })
                });
            match unchanged {
                Some(have) => pages.push((*have).clone()),
                None => match read_page(&name, &root, &file, &terms) {
                    Ok(page) => {
                        report.read_again += 1;
                        pages.push(page);
                    }
                    Err(err) => report
                        .problems
                        .push(format!("cannot read {}: {err}", file.display())),
                },
            }
        }
    }
    report.pages = pages.len();
    report.linked = pages
        .iter()
        .filter(|page| !page.mentions.is_empty())
        .count();
    let cache = VaultCache {
        terms: terms.hash,
        pages,
    };
    if cache != old {
        store.write_vault_cache(&cache)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_matter_gives_title_kind_and_aliases() {
        let page = parse(
            "---\ntitle: \"Use Postgres\"\ntype: decision\nstatus: active\ntags: []\naliases:\n  - pg choice\nquality:\n  links: unchecked\n---\n\n# Use Postgres\n\nWe chose Postgres.\n",
        );
        assert_eq!(page.fields["title"], "Use Postgres");
        assert_eq!(page.fields["type"], "decision");
        assert_eq!(page.aliases, vec!["pg choice"]);
        assert_eq!(take_first_paragraph(&page.body), "We chose Postgres.");
        assert!(!page.fields.contains_key("links"));
    }
}
