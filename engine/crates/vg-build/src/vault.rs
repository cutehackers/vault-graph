use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use aho_corasick::{AhoCorasick, MatchKind};
use vg_model::{TermId, VaultCache, VaultPage, shorten_hash};
use vg_store::{Ontology, Store};

use crate::{BuildError, Embedder, measure_cosine};

const SUMMARY_CHARS: usize = 240;
const COMPARED_CHARS: usize = 1200;
const DESCRIBED_PER_PAGE: usize = 2;
const DESCRIBED_METHOD: &str = "without-the-shared-part";
const MIN_NAME_CHARS: usize = 2;
const SKIPPED_PAGES: [&str; 3] = ["index.md", "log.md", "inbox.md"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VaultReport {
    pub vaults: usize,
    pub pages: usize,
    pub read_again: usize,
    pub linked: usize,
    pub described: usize,
    pub problems: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct Describing<'a> {
    pub embedder: &'a dyn Embedder,
    pub threshold: f32,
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
        described: Vec::new(),
        described_with: String::new(),
        modified: meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_secs()),
        size: meta.len(),
        title,
    })
}

fn read_text_to_compare(page: &VaultPage, file: &Path) -> String {
    let body = std::fs::read_to_string(file)
        .map(|text| parse(&text).body)
        .unwrap_or_default();
    let start: String = body.chars().take(COMPARED_CHARS).collect();
    format!("{}\n{}\n{start}", page.title, page.summary)
}

fn average_vectors(vectors: &[Vec<f32>]) -> Vec<f32> {
    let Some(width) = vectors.first().map(Vec::len) else {
        return Vec::new();
    };
    #[allow(clippy::cast_precision_loss)]
    let count = vectors.len() as f32;
    (0..width)
        .map(|at| vectors.iter().map(|vector| vector[at]).sum::<f32>() / count)
        .collect()
}

fn describe_pages(
    pages: &mut [VaultPage],
    files: &[PathBuf],
    ontology: &Ontology,
    terms_hash: &str,
    describing: Describing<'_>,
    report: &mut VaultReport,
) {
    let mark = format!("{terms_hash}:{}:{DESCRIBED_METHOD}", describing.threshold);
    let stale: Vec<usize> = (0..pages.len())
        .filter(|index| pages[*index].described_with != mark)
        .collect();
    if stale.is_empty() || ontology.terms.is_empty() {
        return;
    }
    let mut texts: Vec<String> = ontology
        .terms
        .iter()
        .map(|term| {
            let quote = term
                .evidence
                .as_ref()
                .map(|evidence| evidence.quote.as_str())
                .unwrap_or_default();
            format!("{}: {quote}", term.label)
        })
        .collect();
    texts.extend(
        stale
            .iter()
            .map(|index| read_text_to_compare(&pages[*index], &files[*index])),
    );
    let vectors = match describing.embedder.embed(&texts) {
        Ok(vectors) if vectors.len() == texts.len() => vectors,
        Ok(vectors) => {
            report.problems.push(format!(
                "pages that describe a term without naming it were not looked for: asked for {} embeddings, got {}",
                texts.len(),
                vectors.len()
            ));
            return;
        }
        Err(err) => {
            report.problems.push(format!(
                "pages that describe a term without naming it were not looked for: {err}"
            ));
            return;
        }
    };
    let (term_vectors, page_vectors) = vectors.split_at(ontology.terms.len());
    let shared = average_vectors(term_vectors);
    let term_vectors = crate::frame::remove_the_shared_part(term_vectors);
    for (index, vector) in stale.iter().zip(page_vectors) {
        let page = &mut pages[*index];
        let vector: Vec<f32> = vector.iter().zip(&shared).map(|(a, b)| a - b).collect();
        let vector = &vector;
        let mut scored: Vec<(f32, &TermId)> = ontology
            .terms
            .iter()
            .zip(&term_vectors)
            .filter(|(term, _)| !page.mentions.contains(&term.id))
            .map(|(term, term_vector)| (measure_cosine(vector, term_vector), &term.id))
            .filter(|(score, _)| *score >= describing.threshold)
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        page.described = scored
            .into_iter()
            .take(DESCRIBED_PER_PAGE)
            .map(|(_, id)| id.clone())
            .collect();
        page.described_with.clone_from(&mark);
    }
}

pub fn sync(store: &Store, describing: Option<Describing<'_>>) -> Result<VaultReport, BuildError> {
    let config = store.read_local_config()?;
    let mut report = VaultReport::default();
    let old = store.read_vault_cache()?;
    if config.vault.is_empty() {
        if !old.pages.is_empty() {
            store.write_vault_cache(&VaultCache::default())?;
        }
        return Ok(report);
    }
    let ontology = store.load()?;
    let terms = index_terms(&ontology);
    let same_terms = old.terms == terms.hash;
    let known: BTreeMap<String, &VaultPage> = old
        .pages
        .iter()
        .map(|page| (page.make_key(), page))
        .collect();
    let mut pages: Vec<VaultPage> = Vec::new();
    let mut read_from: Vec<PathBuf> = Vec::new();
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
            let same_file = known.get(&format!("{name}:{relative}")).filter(|have| {
                std::fs::metadata(&file).is_ok_and(|meta| {
                    meta.len() == have.size
                        && meta
                            .modified()
                            .ok()
                            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                            .is_some_and(|elapsed| elapsed.as_secs() == have.modified)
                })
            });
            match same_file.filter(|_| same_terms) {
                Some(have) => {
                    pages.push((*have).clone());
                    read_from.push(file);
                }
                None => match read_page(&name, &root, &file, &terms) {
                    Ok(mut page) => {
                        if let Some(have) = same_file {
                            page.described = have
                                .described
                                .iter()
                                .filter(|id| {
                                    ontology.find_term(id).is_some() && !page.mentions.contains(id)
                                })
                                .cloned()
                                .collect();
                            page.described_with.clone_from(&have.described_with);
                        }
                        report.read_again += 1;
                        pages.push(page);
                        read_from.push(file);
                    }
                    Err(err) => report
                        .problems
                        .push(format!("cannot read {}: {err}", file.display())),
                },
            }
        }
    }
    if let Some(describing) = describing {
        describe_pages(
            &mut pages,
            &read_from,
            &ontology,
            &terms.hash,
            describing,
            &mut report,
        );
    }
    report.pages = pages.len();
    report.linked = pages.iter().filter(|page| page.is_linked()).count();
    report.described = pages
        .iter()
        .filter(|page| !page.described.is_empty())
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
