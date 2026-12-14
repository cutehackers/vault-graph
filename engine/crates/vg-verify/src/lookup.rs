use std::collections::{BTreeMap, BTreeSet};

use vg_model::{Entity, EntityId, Fact, VaultPage};
use vg_store::{Ontology, StoredRule};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lookup {
    pub entities: Vec<Entity>,
    pub rules: Vec<StoredRule>,
    pub facts: Vec<Fact>,
    pub pages: Vec<VaultPage>,
}

impl Lookup {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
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
    Ontology::fold_name(text)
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

fn list_names_of_group<'a>(
    ontology: &'a Ontology,
    redirects: &BTreeMap<EntityId, EntityId>,
    named: &BTreeSet<EntityId>,
) -> Vec<&'a str> {
    ontology
        .entities
        .iter()
        .filter(|entity| named.contains(redirects.get(&entity.id).unwrap_or(&entity.id)))
        .flat_map(Entity::list_names)
        .collect()
}

fn resolve_with<'a>(redirects: &'a BTreeMap<EntityId, EntityId>, id: &'a EntityId) -> &'a EntityId {
    redirects.get(id).unwrap_or(id)
}

#[must_use]
pub fn look_up(ontology: &Ontology, pages: &[VaultPage], text: &str) -> Lookup {
    let redirects = ontology.build_redirect_map();
    let mut every_name: Vec<(String, EntityId)> = Vec::new();
    for entity in &ontology.entities {
        let canonical = resolve_with(&redirects, &entity.id);
        for name in entity.list_names() {
            every_name.push((fold_text(name), canonical.clone()));
        }
    }
    sort_names(&mut every_name);
    let weight = find_named(
        every_name.iter().map(|(name, id)| (name.as_str(), id)),
        text,
    );
    let named: BTreeSet<EntityId> = weight.keys().map(|id| (*id).clone()).collect();
    if named.is_empty() {
        return Lookup::default();
    }
    let entities: Vec<Entity> = ontology
        .list_active_entities()
        .filter(|entity| named.contains(&entity.id))
        .cloned()
        .collect();
    let found_names: Vec<String> = list_names_of_group(ontology, &redirects, &named)
        .into_iter()
        .map(fold_text)
        .collect();
    let about_an_entity = |statement: &str| {
        let statement = fold_text(statement);
        found_names.iter().any(|name| has_mention(&statement, name))
    };

    let superseded: BTreeSet<vg_model::FactId> = ontology.list_superseded().into_iter().collect();
    let current: Vec<&Fact> = ontology
        .facts
        .iter()
        .filter(|fact| !superseded.contains(&fact.id))
        .collect();
    let mut facts: Vec<Fact> = Vec::new();
    let mut near: BTreeSet<EntityId> = BTreeSet::new();
    for fact in &current {
        match &fact.triple {
            Some(triple) => {
                let subject = resolve_with(&redirects, &triple.subject);
                let object = resolve_with(&redirects, &triple.object);
                let from = named.contains(subject);
                let to = named.contains(object);
                if from || to {
                    facts.push((*fact).clone());
                    near.insert(if from {
                        object.clone()
                    } else {
                        subject.clone()
                    });
                }
            }
            None => {
                if about_an_entity(&fact.statement) {
                    facts.push((*fact).clone());
                }
            }
        }
    }
    let weigh = |fact: &Fact| {
        fact.triple.as_ref().map_or(0, |triple| {
            let subject = resolve_with(&redirects, &triple.subject);
            let object = resolve_with(&redirects, &triple.object);
            weight.get(subject).copied().unwrap_or(0) + weight.get(object).copied().unwrap_or(0)
        })
    };
    facts.sort_by_key(|fact| std::cmp::Reverse(weigh(fact)));
    for fact in &current {
        let Some(triple) = &fact.triple else {
            continue;
        };
        let subject = resolve_with(&redirects, &triple.subject);
        let object = resolve_with(&redirects, &triple.object);
        let direct = named.contains(subject) || named.contains(object);
        if !direct && (near.contains(subject) || near.contains(object)) {
            facts.push((*fact).clone());
        }
    }

    let score = |page: &VaultPage, among: &BTreeSet<EntityId>| {
        page.list_linked()
            .filter(|id| among.contains(resolve_with(&redirects, id)))
            .count()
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
            .filter(|rule| about_an_entity(&rule.statement))
            .cloned()
            .collect(),
        facts,
        pages: found.into_iter().map(|(_, page)| page.clone()).collect(),
        entities,
    }
}

pub(crate) fn is_one_plain_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase())
}

fn is_named_clearly(ontology: &Ontology, found: &Lookup, text: &str) -> bool {
    if found.entities.len() >= 2 {
        return true;
    }
    let redirects = ontology.build_redirect_map();
    let named: BTreeSet<EntityId> = found
        .entities
        .iter()
        .map(|entity| entity.id.clone())
        .collect();
    let haystack = fold_text(text);
    list_names_of_group(ontology, &redirects, &named)
        .into_iter()
        .filter(|name| has_mention(&haystack, &fold_text(name)))
        .any(|name| !is_one_plain_word(name))
}

#[must_use]
pub fn look_up_for_a_prompt(ontology: &Ontology, pages: &[VaultPage], text: &str) -> Lookup {
    let mut found = look_up(ontology, pages, text);
    if !is_named_clearly(ontology, &found, text) {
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
    if found.entities.is_empty() {
        return Lookup::default();
    }
    let redirects = ontology.build_redirect_map();
    let named: BTreeSet<EntityId> = found
        .entities
        .iter()
        .map(|entity| entity.id.clone())
        .collect();
    let haystack = fold_text(path);
    let has_a_name_of_its_own = list_names_of_group(ontology, &redirects, &named)
        .into_iter()
        .any(|name| is_a_name_of_its_own(&haystack, &fold_text(name), is_one_plain_word(name)));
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

    #[test]
    fn prompt_and_path_lookup_respect_merged_tombstone_names() {
        use super::{look_up_for_a_path, look_up_for_a_prompt};
        use vg_model::{Entity, EntityId, Evidence, Fact, Source, Triple};
        use vg_store::Ontology;

        let old_id = EntityId::make("legacy-pay").unwrap();
        let new_id = EntityId::make("billing-api").unwrap();
        let db_id = EntityId::make("billing-db").unwrap();
        let evidence = Evidence {
            source: Source::Document {
                path: "docs/a.md".into(),
            },
            quote: "legacy-pay uses billing-db".into(),
        };
        let ontology = Ontology {
            entities: vec![
                Entity {
                    id: old_id.clone(),
                    label: "LegacyPay".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: evidence.clone(),
                    merged_into: Some(new_id.clone()),
                },
                Entity {
                    id: new_id,
                    label: "billing-api".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: evidence.clone(),
                    merged_into: None,
                },
                Entity {
                    id: db_id.clone(),
                    label: "billing-db".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: evidence.clone(),
                    merged_into: None,
                },
            ],
            facts: vec![
                Fact::make_from_triple(
                    Triple {
                        subject: old_id,
                        predicate: "uses".into(),
                        object: db_id,
                    },
                    "LegacyPay uses billing-db".into(),
                    evidence,
                )
                .unwrap(),
            ],
            ..Ontology::default()
        };
        let prompt_found = look_up_for_a_prompt(&ontology, &[], "Check LegacyPay now");
        assert_eq!(prompt_found.entities.len(), 1);
        assert_eq!(prompt_found.facts.len(), 1);
        let path_found = look_up_for_a_path(&ontology, &[], "services/LegacyPay/mod.rs");
        assert_eq!(path_found.entities.len(), 1);
        assert_eq!(path_found.facts.len(), 1);
    }
}
