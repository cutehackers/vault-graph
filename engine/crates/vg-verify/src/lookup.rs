use std::collections::BTreeSet;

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

#[must_use]
pub fn look_up(ontology: &Ontology, pages: &[VaultPage], text: &str) -> Lookup {
    let haystack = text.to_lowercase();
    let mut found_names: Vec<String> = Vec::new();
    let mut terms = Vec::new();
    let mut named: BTreeSet<&TermId> = BTreeSet::new();
    for term in &ontology.terms {
        let names: Vec<String> = term.list_names().map(|name| name.to_lowercase()).collect();
        if names.iter().any(|name| has_mention(&haystack, name)) {
            found_names.extend(names);
            named.insert(&term.id);
            terms.push(term.clone());
        }
    }
    if named.is_empty() {
        return Lookup::default();
    }
    let about_a_term = |statement: &str| {
        let statement = statement.to_lowercase();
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
        page.mentions.iter().filter(|id| among.contains(id)).count()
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
