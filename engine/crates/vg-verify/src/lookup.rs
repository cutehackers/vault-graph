use std::collections::{BTreeMap, BTreeSet};

use vg_model::{Fact, TermId, VaultPage};
use vg_store::{Ontology, StoredRule, StoredTerm};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lookup {
    pub terms: Vec<StoredTerm>,
    pub rules: Vec<StoredRule>,
    pub facts: Vec<Fact>,
    pub pages: Vec<VaultPage>,
}

impl Lookup {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.rules.is_empty()
            && self.facts.is_empty()
            && self.pages.is_empty()
    }

    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.rules.is_empty() && self.facts.is_empty() && self.pages.is_empty()
    }
}

const MIN_NAME_CHARS: usize = 2;

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

#[must_use]
pub fn has_mention(haystack: &str, name: &str) -> bool {
    if name.chars().count() < MIN_NAME_CHARS {
        return false;
    }
    let guard_start = name.chars().next().is_some_and(is_ascii_word);
    let guard_end = name.chars().next_back().is_some_and(is_ascii_word);
    let mut from = 0;
    while let Some(offset) = haystack[from..].find(name) {
        let start = from + offset;
        let end = start + name.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        let cut_before = guard_start && before.is_some_and(is_ascii_word);
        let cut_after = guard_end && after.is_some_and(is_ascii_word);
        if !cut_before && !cut_after {
            return true;
        }
        from = start + haystack[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

pub(crate) fn fold_text(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if matches!(c, '-' | '_') { ' ' } else { c })
        .collect()
}

fn cover_mentions(haystack: &str, name: &str) -> String {
    haystack.replace(name, &"\u{1}".repeat(name.len()))
}

pub(crate) fn sort_names<K: Ord>(names: &mut [(String, K)]) {
    names.sort_by(|a, b| (b.0.chars().count(), &a.0, &a.1).cmp(&(a.0.chars().count(), &b.0, &b.1)));
}

pub(crate) fn find_named<'a, K: Ord + Copy>(
    sorted_names: impl IntoIterator<Item = (&'a str, K)>,
    text: &str,
) -> BTreeMap<K, usize> {
    let mut haystack = fold_text(text);
    let mut weight: BTreeMap<K, usize> = BTreeMap::new();
    for (name, key) in sorted_names {
        if has_mention(&haystack, name) {
            let length = name.chars().count();
            let longest = weight.entry(key).or_insert(0);
            *longest = (*longest).max(length);
            haystack = cover_mentions(&haystack, name);
        }
    }
    weight
}

#[must_use]
pub fn look_up(ontology: &Ontology, pages: &[VaultPage], text: &str) -> Lookup {
    let mut every_name: Vec<(String, &TermId)> = ontology
        .terms
        .iter()
        .flat_map(|term| {
            term.list_names()
                .map(move |name| (fold_text(name), &term.id))
        })
        .collect();
    sort_names(&mut every_name);
    let weight = find_named(
        every_name.iter().map(|(name, id)| (name.as_str(), *id)),
        text,
    );
    let named: BTreeSet<&TermId> = weight.keys().copied().collect();
    let terms: Vec<StoredTerm> = ontology
        .terms
        .iter()
        .filter(|term| named.contains(&term.id))
        .cloned()
        .collect();
    let found_names: Vec<String> = terms
        .iter()
        .flat_map(|term| term.list_names().map(|name| fold_text(name)))
        .collect();
    if named.is_empty() {
        return Lookup::default();
    }
    let about_a_term = |statement: &str| {
        let statement = fold_text(statement);
        found_names.iter().any(|name| has_mention(&statement, name))
    };

    let superseded = ontology.list_superseded();
    let current: Vec<&Fact> = ontology
        .facts
        .iter()
        .filter(|fact| !superseded.contains(&fact.id))
        .collect();
    let mut facts: Vec<Fact> = Vec::new();
    let mut near: BTreeSet<&TermId> = BTreeSet::new();
    for fact in &current {
        match &fact.triple {
            Some(triple) => {
                let from = named.contains(&triple.subject);
                let to = named.contains(&triple.object);
                if from || to {
                    facts.push((*fact).clone());
                    near.insert(if from {
                        &triple.object
                    } else {
                        &triple.subject
                    });
                }
            }
            None => {
                if about_a_term(&fact.statement) {
                    facts.push((*fact).clone());
                }
            }
        }
    }
    let weigh = |fact: &Fact| {
        fact.triple.as_ref().map_or(0, |triple| {
            weight.get(&triple.subject).copied().unwrap_or(0)
                + weight.get(&triple.object).copied().unwrap_or(0)
        })
    };
    facts.sort_by_key(|fact| std::cmp::Reverse(weigh(fact)));
    for fact in &current {
        let Some(triple) = &fact.triple else {
            continue;
        };
        let direct = named.contains(&triple.subject) || named.contains(&triple.object);
        if !direct && (near.contains(&triple.subject) || near.contains(&triple.object)) {
            facts.push((*fact).clone());
        }
    }

    let score = |page: &VaultPage, among: &BTreeSet<&TermId>| {
        page.list_linked().filter(|id| among.contains(id)).count()
    };
    let mut found: Vec<(usize, &VaultPage)> = pages
        .iter()
        .map(|page| (score(page, &named), page))
        .filter(|(hits, _)| *hits > 0)
        .collect();
    found.sort_by(|a, b| (b.0, &b.1.date, &a.1.path).cmp(&(a.0, &a.1.date, &b.1.path)));

    Lookup {
        rules: ontology
            .rules
            .values()
            .filter(|rule| about_a_term(&rule.statement))
            .cloned()
            .collect(),
        facts,
        pages: found.into_iter().map(|(_, page)| page.clone()).collect(),
        terms,
    }
}

pub(crate) fn is_one_plain_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase())
}

fn is_named_clearly(found: &Lookup, text: &str) -> bool {
    if found.terms.len() >= 2 {
        return true;
    }
    let haystack = fold_text(text);
    found.terms.iter().any(|term| {
        term.list_names()
            .filter(|name| has_mention(&haystack, &fold_text(name)))
            .any(|name| !is_one_plain_word(name))
    })
}

#[must_use]
pub fn look_up_for_a_prompt(ontology: &Ontology, pages: &[VaultPage], text: &str) -> Lookup {
    let mut found = look_up(ontology, pages, text);
    if !is_named_clearly(&found, text) {
        found.facts.clear();
        found.pages.clear();
    }
    found
}

pub(crate) fn is_a_name_of_its_own(haystack: &str, folded_name: &str, is_plain: bool) -> bool {
    !is_plain && has_mention(haystack, folded_name)
}

#[must_use]
pub fn look_up_for_a_path(ontology: &Ontology, pages: &[VaultPage], path: &str) -> Lookup {
    let found = look_up(ontology, pages, path);
    let haystack = fold_text(path);
    let has_a_name_of_its_own = found.terms.iter().any(|term| {
        term.list_names()
            .any(|name| is_a_name_of_its_own(&haystack, &fold_text(name), is_one_plain_word(name)))
    });
    if has_a_name_of_its_own {
        found
    } else {
        Lookup::default()
    }
}

#[cfg(test)]
mod tests {
    use super::has_mention;

    #[test]
    fn an_english_name_matches_whole_words_and_a_korean_name_matches_with_a_particle() {
        assert!(has_mention("restart the api now", "api"));
        assert!(!has_mention("a rapid change", "api"));
        assert!(has_mention("billing-api를 고친다", "billing-api"));
        assert!(has_mention("결제팀이 담당한다", "결제팀"));
        assert!(!has_mention("x", "x"));
    }
}
