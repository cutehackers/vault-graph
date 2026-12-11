use serde::{Deserialize, Serialize};

use vg_model::{
    Approver, Evidence, Fact, FactId, HeldFact, Kind, KindId, ProposalId, ProposalItem, Published,
    RelationDefinition, Source, Term, TermId, Triple, normalize_predicate,
};
use vg_store::{Ontology, Store, StoredTerm, format_date, read_clock};

use crate::BuildError;
use crate::frame::settle_facts;
use crate::review::{log, write_judgment};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedTriple {
    pub subject: String,
    pub predicate: String,
    pub object: String,
}

impl NamedTriple {
    #[must_use]
    pub fn format_text(&self) -> String {
        format!("{} {} {}", self.subject, self.predicate, self.object)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedDefinition {
    pub predicate: String,
    pub from: String,
    pub to: String,
}

impl NamedDefinition {
    #[must_use]
    pub fn format_text(&self) -> String {
        format!("{} from {} to {}", self.predicate, self.from, self.to)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub document: String,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConceptTarget {
    Term(String),
    NewTerm(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Correction {
    SetKind {
        term: String,
        value: String,
    },
    ProposeKind {
        term: String,
        value: String,
        #[serde(default)]
        description: String,
    },
    RenameTerm {
        term: String,
        value: String,
    },
    MergeTerms {
        term: String,
        into: String,
    },
    RejectTerm {
        term: String,
    },
    ConfirmFact {
        fact: NamedTriple,
    },
    RejectFact {
        fact: NamedTriple,
    },
    ChangeFact {
        fact: NamedTriple,
        to: NamedTriple,
    },
    AddFact {
        fact: NamedTriple,
        #[serde(default)]
        quote: Option<Quote>,
    },
    ReplaceFact {
        fact: NamedTriple,
        replaces: NamedTriple,
    },
    RenameKind {
        kind: String,
        value: String,
    },
    DescribeKind {
        kind: String,
        value: String,
    },
    RemoveKind {
        kind: String,
    },
    RenameRelation {
        relation: NamedDefinition,
        value: String,
    },
    DescribeRelation {
        relation: NamedDefinition,
        value: String,
    },
    RemoveRelation {
        relation: NamedDefinition,
    },
    BindConcept {
        concept: String,
        to: ConceptTarget,
        #[serde(default)]
        words: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recorded {
    pub at: u64,
    pub action: String,
    pub target: String,
}

struct Work<'a> {
    store: &'a Store,
    ontology: Ontology,
    held: Vec<HeldFact>,
    by: Approver,
    recorded: Vec<Recorded>,
    quiet: bool,
}

fn refuse(text: String) -> BuildError {
    BuildError::Invalid(text)
}

fn is_same(a: &Triple, b: &Triple) -> bool {
    a.subject == b.subject
        && a.object == b.object
        && normalize_predicate(&a.predicate) == normalize_predicate(&b.predicate)
}

impl Work<'_> {
    fn record(
        &mut self,
        action: &str,
        target: &str,
        details: &[(&str, String)],
    ) -> Result<(), BuildError> {
        if !self.quiet {
            write_judgment(self.store, self.by, action, target, details)?;
            log(
                self.store,
                action,
                "correction",
                target,
                self.by.read_text(),
            )?;
        }
        self.recorded.push(Recorded {
            at: read_clock(),
            action: action.to_owned(),
            target: target.to_owned(),
        });
        Ok(())
    }

    fn find_term(&self, name: &str) -> Result<&StoredTerm, BuildError> {
        let wanted = name.trim().to_lowercase();
        let terms = &self.ontology.terms;
        terms
            .iter()
            .find(|term| term.label.to_lowercase() == wanted)
            .or_else(|| terms.iter().find(|term| term.id.read_text() == name))
            .ok_or_else(|| refuse(format!("there is no term named `{name}`")))
    }

    fn resolve_triple(&self, named: &NamedTriple) -> Result<Triple, BuildError> {
        let predicate = named.predicate.trim();
        if predicate.is_empty() {
            return Err(refuse("the relation has no name".into()));
        }
        let subject = self.find_term(&named.subject)?.id.clone();
        let object = self.find_term(&named.object)?.id.clone();
        if subject == object {
            return Err(refuse("a fact needs two different terms".into()));
        }
        Ok(Triple {
            subject,
            predicate: predicate.to_owned(),
            object,
        })
    }

    fn format_statement(&self, triple: &Triple) -> String {
        format!(
            "{} {} {}",
            self.ontology.label_of(&triple.subject),
            triple.predicate,
            self.ontology.label_of(&triple.object)
        )
    }

    fn find_fact(&self, named: &NamedTriple) -> Result<(Fact, bool), BuildError> {
        let triple = self.resolve_triple(named)?;
        let is = |fact: &&Fact| {
            fact.triple
                .as_ref()
                .is_some_and(|own| is_same(own, &triple))
        };
        if let Some(fact) = self.ontology.facts.iter().find(is) {
            return Ok((fact.clone(), false));
        }
        self.held
            .iter()
            .map(|held| &held.fact)
            .find(is)
            .map(|fact| (fact.clone(), true))
            .ok_or_else(|| refuse(format!("there is no fact `{}`", named.format_text())))
    }

    fn has_fact(&self, triple: &Triple) -> bool {
        self.ontology
            .facts
            .iter()
            .chain(self.held.iter().map(|held| &held.fact))
            .any(|fact| fact.triple.as_ref().is_some_and(|own| is_same(own, triple)))
    }

    fn put_term(&self, term: Term) -> Result<(), BuildError> {
        self.store.publish_term(&Published::wrap_original(term))?;
        Ok(())
    }

    fn put_fact(&self, fact: Fact) -> Result<(), BuildError> {
        self.store.publish_fact(&Published::wrap_original(fact))?;
        Ok(())
    }

    fn drop_fact(&self, id: &FactId) -> Result<(), BuildError> {
        self.store.remove_fact(id)?;
        self.store.release_held(id)?;
        Ok(())
    }

    fn drop_waiting_choice(&self, id: &TermId) {
        if let Ok(proposal) = ProposalId::make(&format!("kind of {id}")) {
            let _ = self.store.take_proposal(&proposal);
        }
    }

    fn set_kind(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let mut term = self.find_term(name)?.make_term();
        let wanted = value.trim().to_lowercase();
        let kind = if wanted.is_empty() {
            None
        } else {
            Some(self.find_kind(value)?.id.clone())
        };
        let name_kind = |kind: &Option<vg_model::KindId>| {
            kind.as_ref()
                .map_or_else(|| "none".to_owned(), ToString::to_string)
        };
        let details = [("from", name_kind(&term.kind)), ("to", name_kind(&kind))];
        term.kind = kind;
        let id = term.id.clone();
        self.put_term(term)?;
        self.drop_waiting_choice(&id);
        self.record("set_kind", id.read_text(), &details)
    }

    fn find_kind(&self, name: &str) -> Result<&Kind, BuildError> {
        let wanted = name.trim().to_lowercase();
        self.ontology
            .kinds
            .iter()
            .find(|kind| kind.label.to_lowercase() == wanted || kind.id.read_text() == wanted)
            .ok_or_else(|| refuse(format!("there is no kind named `{name}`")))
    }

    fn find_definition(&self, named: &NamedDefinition) -> Result<&RelationDefinition, BuildError> {
        let from = self.find_kind(&named.from)?.id.clone();
        let to = self.find_kind(&named.to)?.id.clone();
        let key = normalize_predicate(&named.predicate);
        self.ontology
            .relation_definitions
            .iter()
            .find(|definition| {
                definition.from == from
                    && definition.to == to
                    && normalize_predicate(&definition.predicate) == key
            })
            .ok_or_else(|| {
                refuse(format!(
                    "there is no relation definition `{}`",
                    named.format_text()
                ))
            })
    }

    fn put_definition(&self, definition: RelationDefinition) -> Result<(), BuildError> {
        self.store
            .publish_relation_definition(&Published::wrap_original(definition))?;
        Ok(())
    }

    fn move_kind_in_proposals(&self, old: &KindId, new: Option<&Kind>) -> Result<(), BuildError> {
        for mut waiting in self.store.list_proposals()? {
            let listed = waiting.id.clone();
            let stays = match &mut waiting.item {
                ProposalItem::Kind { proposed, .. } if &proposed.id == old => match new {
                    Some(new) => {
                        proposed.id = new.id.clone();
                        proposed.label = new.label.clone();
                        waiting.id = ProposalId::make(&format!("kind {}", new.id))?;
                        true
                    }
                    None => false,
                },
                ProposalItem::RelationDefinition { definition, .. }
                    if &definition.from == old || &definition.to == old =>
                {
                    match new {
                        Some(new) => {
                            *definition = swap_kind(definition, old, &new.id)?;
                            waiting.id = ProposalId::make(&format!("relation {}", definition.id))?;
                            true
                        }
                        None => false,
                    }
                }
                ProposalItem::KindChoice {
                    by_embedding,
                    by_model,
                    ..
                } if by_embedding.as_ref() == Some(old) || by_model.as_ref() == Some(old) => {
                    for side in [&mut *by_embedding, &mut *by_model] {
                        if side.as_ref() == Some(old) {
                            *side = new.map(|new| new.id.clone());
                        }
                    }
                    by_embedding != by_model
                }
                _ => continue,
            };
            self.store.take_proposal(&listed)?;
            if stays {
                self.store.save_proposal(&waiting)?;
            }
        }
        Ok(())
    }

    fn move_kind(&self, old: &KindId, new: Option<&Kind>) -> Result<usize, BuildError> {
        let mut moved = 0;
        for term in &self.ontology.terms {
            if term.kind.as_ref() == Some(old) {
                let mut changed = term.make_term();
                changed.kind = new.map(|new| new.id.clone());
                self.put_term(changed)?;
                moved += 1;
            }
        }
        for definition in &self.ontology.relation_definitions {
            if &definition.from != old && &definition.to != old {
                continue;
            }
            self.store.remove_relation_definition(&definition.id)?;
            if let Some(new) = new {
                self.put_definition(swap_kind(definition, old, &new.id)?)?;
            }
        }
        self.move_kind_in_proposals(old, new)?;
        Ok(moved)
    }

    fn rename_kind(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(refuse("the new name is empty".into()));
        }
        let old = self.find_kind(name)?.clone();
        if old.label == value {
            return Err(refuse("the kind has this name already".into()));
        }
        let new = Kind {
            id: KindId::make(value)?,
            label: value.to_owned(),
            description: old.description.clone(),
        };
        let wanted = value.to_lowercase();
        let taken = self.ontology.kinds.iter().find(|other| {
            other.id != old.id && (other.id == new.id || other.label.to_lowercase() == wanted)
        });
        if let Some(other) = taken {
            return Err(refuse(format!(
                "`{value}` already names the kind `{}`. Give the terms that kind instead",
                other.label
            )));
        }
        self.store
            .publish_kind(&Published::wrap_original(new.clone()))?;
        if new.id != old.id {
            self.move_kind(&old.id, Some(&new))?;
            self.store.remove_kind(&old.id)?;
        }
        self.record(
            "rename_kind",
            old.id.read_text(),
            &[
                ("from", old.label),
                ("to", new.label),
                ("id", new.id.to_string()),
            ],
        )
    }

    fn describe_kind(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let mut kind = self.find_kind(name)?.clone();
        let value = value.trim();
        if kind.description == value {
            return Err(refuse("the kind has this description already".into()));
        }
        let old = std::mem::replace(&mut kind.description, value.to_owned());
        let id = kind.id.clone();
        self.store.publish_kind(&Published::wrap_original(kind))?;
        self.record(
            "describe_kind",
            id.read_text(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn remove_kind(&mut self, name: &str) -> Result<(), BuildError> {
        let old = self.find_kind(name)?.clone();
        let terms = self.move_kind(&old.id, None)?;
        self.store.remove_kind(&old.id)?;
        self.record(
            "remove_kind",
            old.id.read_text(),
            &[("label", old.label), ("terms", terms.to_string())],
        )
    }

    fn rename_predicate_in_facts(
        &self,
        old: &RelationDefinition,
        value: &str,
    ) -> Result<usize, BuildError> {
        let key = normalize_predicate(&old.predicate);
        let rename = |fact: &Fact| -> Result<Option<Fact>, BuildError> {
            let Some(triple) = fact.triple.as_ref() else {
                return Ok(None);
            };
            let ends = (
                self.ontology.find_kind_of(&triple.subject),
                self.ontology.find_kind_of(&triple.object),
            );
            let fits = ends == (Some(&old.from), Some(&old.to))
                || ends == (Some(&old.to), Some(&old.from));
            if !fits || normalize_predicate(&triple.predicate) != key {
                return Ok(None);
            }
            let new = Triple {
                predicate: value.to_owned(),
                ..triple.clone()
            };
            Ok(Some(Fact {
                id: FactId::make_for_triple(&new)?,
                statement: self.format_statement(&new),
                triple: Some(new),
                ..fact.clone()
            }))
        };
        let mut kept: Vec<FactId> = Vec::new();
        let mut renamed: Vec<(Fact, Option<HeldFact>, Fact)> = Vec::new();
        for fact in &self.ontology.facts {
            match rename(fact)? {
                Some(new) => renamed.push((fact.clone(), None, new)),
                None => kept.push(fact.id.clone()),
            }
        }
        for held in &self.held {
            match rename(&held.fact)? {
                Some(new) => renamed.push((held.fact.clone(), Some(held.clone()), new)),
                None => kept.push(held.fact.id.clone()),
            }
        }
        for (old_fact, held, new) in &renamed {
            self.drop_fact(&old_fact.id)?;
            if kept.contains(&new.id) {
                continue;
            }
            kept.push(new.id.clone());
            match held {
                Some(held) => self.store.hold_fact(&HeldFact {
                    fact: new.clone(),
                    ..held.clone()
                })?,
                None => self.put_fact(new.clone())?,
            }
        }
        for fact in self.store.load()?.facts {
            let moved = renamed
                .iter()
                .find(|(old_fact, _, new)| {
                    fact.supersedes.as_ref() == Some(&old_fact.id) && new.id != old_fact.id
                })
                .map(|(_, _, new)| new.id.clone());
            if let Some(new_id) = moved {
                self.put_fact(Fact {
                    supersedes: Some(new_id),
                    ..fact
                })?;
            }
        }
        Ok(renamed.len())
    }

    fn rename_relation(&mut self, named: &NamedDefinition, value: &str) -> Result<(), BuildError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(refuse("the new name is empty".into()));
        }
        let old = self.find_definition(named)?.clone();
        if old.predicate == value {
            return Err(refuse("the relation has this name already".into()));
        }
        let new = RelationDefinition {
            description: old.description.clone(),
            ..RelationDefinition::make(value, &old.from, &old.to)?
        };
        let taken = self
            .ontology
            .relation_definitions
            .iter()
            .any(|other| other.id != old.id && other.id == new.id);
        if taken {
            return Err(refuse(format!(
                "`{value}` is already defined from {} to {}",
                old.from, old.to
            )));
        }
        self.store.remove_relation_definition(&old.id)?;
        self.put_definition(new.clone())?;
        let facts = self.rename_predicate_in_facts(&old, value)?;
        self.record(
            "rename_relation",
            old.id.read_text(),
            &[
                ("from", old.predicate),
                ("to", new.predicate),
                ("id", new.id.to_string()),
                ("facts", facts.to_string()),
            ],
        )
    }

    fn describe_relation(
        &mut self,
        named: &NamedDefinition,
        value: &str,
    ) -> Result<(), BuildError> {
        let mut definition = self.find_definition(named)?.clone();
        let value = value.trim();
        if definition.description == value {
            return Err(refuse("the relation has this description already".into()));
        }
        let old = std::mem::replace(&mut definition.description, value.to_owned());
        let id = definition.id.clone();
        self.put_definition(definition)?;
        self.record(
            "describe_relation",
            id.read_text(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn remove_relation(&mut self, named: &NamedDefinition) -> Result<(), BuildError> {
        let old = self.find_definition(named)?.clone();
        self.store.remove_relation_definition(&old.id)?;
        if let Ok(waiting) = ProposalId::make(&format!("relation {}", old.id)) {
            let _ = self.store.take_proposal(&waiting);
        }
        self.record(
            "remove_relation",
            old.id.read_text(),
            &[("predicate", old.predicate)],
        )
    }

    fn find_published(&self, text: &str) -> Result<Fact, BuildError> {
        let wanted = text.trim().trim_end_matches('.').to_lowercase();
        self.ontology
            .facts
            .iter()
            .find(|fact| {
                fact.id.read_text() == wanted
                    || fact.statement.trim_end_matches('.').to_lowercase() == wanted
            })
            .cloned()
            .ok_or_else(|| {
                refuse(format!(
                    "no published fact is `{}`. Run `vg facts` and give its id or its sentence",
                    text.trim()
                ))
            })
    }

    fn mark_replaced(&mut self, mut new: Fact, old: &Fact) -> Result<(), BuildError> {
        if new.id == old.id {
            return Err(refuse("a fact cannot replace itself".into()));
        }
        if new.supersedes.as_ref() == Some(&old.id) {
            return Err(refuse(format!(
                "`{}` is already recorded as replacing `{}`",
                new.statement, old.statement
            )));
        }
        if let Some(other) = &new.supersedes {
            return Err(refuse(format!(
                "`{}` already replaces {other}, and a fact replaces one fact. Retire the other one with `vg facts retire {}`",
                new.statement, old.id
            )));
        }
        let mut earlier = old.supersedes.clone();
        for _ in 0..self.ontology.facts.len() {
            let Some(id) = earlier else {
                break;
            };
            if id == new.id {
                return Err(refuse(format!(
                    "`{}` is recorded as replacing `{}`. Take that back first",
                    old.statement, new.statement
                )));
            }
            earlier = self
                .ontology
                .facts
                .iter()
                .find(|fact| fact.id == id)
                .and_then(|fact| fact.supersedes.clone());
        }
        new.supersedes = Some(old.id.clone());
        if new.valid_from.is_none() {
            new.valid_from = Some(format_date(read_clock()));
        }
        let id = new.id.clone();
        let statement = new.statement.clone();
        self.put_fact(new)?;
        self.record(
            "replace_fact",
            id.read_text(),
            &[
                ("statement", statement),
                ("replaces", old.id.to_string()),
                ("replaced_statement", old.statement.clone()),
            ],
        )
    }

    fn replace_fact(
        &mut self,
        named: &NamedTriple,
        replaces: &NamedTriple,
    ) -> Result<(), BuildError> {
        let (new, new_is_held) = self.find_fact(named)?;
        let (old, old_is_held) = self.find_fact(replaces)?;
        if new_is_held || old_is_held {
            return Err(refuse(
                "a fact that is held back replaces nothing and is not replaced. Confirm it first"
                    .into(),
            ));
        }
        self.mark_replaced(new, &old)
    }

    fn propose_kind(
        &mut self,
        name: &str,
        value: &str,
        description: &str,
    ) -> Result<(), BuildError> {
        let term = self.find_term(name)?.id.clone();
        crate::frame::withdraw_term_from_proposed_kinds(self.store, &term)?;
        crate::frame::propose_stated_kind(
            self.store,
            value,
            description,
            &[term.to_string()],
            self.by,
        )?;
        self.recorded.push(Recorded {
            at: read_clock(),
            action: "propose_kind".into(),
            target: term.to_string(),
        });
        Ok(())
    }

    fn rename_term(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(refuse("the new name is empty".into()));
        }
        let mut term = self.find_term(name)?.make_term();
        let wanted = value.to_lowercase();
        let taken = self.ontology.terms.iter().find(|other| {
            other.id != term.id && other.list_names().any(|name| name.to_lowercase() == wanted)
        });
        if let Some(other) = taken {
            return Err(refuse(format!(
                "`{value}` already names the term `{}`. Merge the two instead",
                other.label
            )));
        }
        let old = std::mem::replace(&mut term.label, value.to_owned());
        term.aliases.retain(|alias| alias.to_lowercase() != wanted);
        if old != value && !term.aliases.contains(&old) {
            term.aliases.push(old.clone());
        }
        let id = term.id.clone();
        self.put_term(term)?;
        self.record(
            "rename_term",
            id.read_text(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn move_fact(&self, fact: &Fact, from: &TermId, to: &TermId) -> Option<Option<Fact>> {
        let triple = fact.triple.as_ref()?;
        if &triple.subject != from && &triple.object != from {
            return None;
        }
        let swap = |id: &TermId| if id == from { to.clone() } else { id.clone() };
        let new = Triple {
            subject: swap(&triple.subject),
            predicate: triple.predicate.clone(),
            object: swap(&triple.object),
        };
        if new.subject == new.object {
            return Some(None);
        }
        let id = FactId::make_for_triple(&new).ok()?;
        Some(Some(Fact {
            id,
            statement: self.format_statement(&new),
            triple: Some(new),
            ..fact.clone()
        }))
    }

    fn merge_terms(&mut self, name: &str, into: &str) -> Result<(), BuildError> {
        let gone = self.find_term(name)?.clone();
        let mut kept = self.find_term(into)?.make_term();
        if gone.id == kept.id {
            return Err(refuse("a term cannot be merged into itself".into()));
        }
        for name in gone.list_names() {
            let known = name.to_lowercase() == kept.label.to_lowercase()
                || kept.aliases.iter().any(|alias| alias == name);
            if !known {
                kept.aliases.push(name.clone());
            }
        }
        if kept.parent.as_ref() == Some(&gone.id) {
            kept.parent = gone.parent.clone().filter(|parent| parent != &kept.id);
        }
        let kept_id = kept.id.clone();
        self.put_term(kept)?;
        for other in &self.ontology.terms {
            if other.id != kept_id && other.id != gone.id && other.parent.as_ref() == Some(&gone.id)
            {
                let mut child = other.make_term();
                child.parent = Some(kept_id.clone());
                self.put_term(child)?;
            }
        }
        self.store.remove_term(&gone.id)?;
        self.drop_waiting_choice(&gone.id);
        self.ontology = self.store.load()?;
        let mut seen: Vec<FactId> = Vec::new();
        for fact in self.ontology.facts.clone() {
            match self.move_fact(&fact, &gone.id, &kept_id) {
                None => seen.push(fact.id),
                Some(new) => {
                    self.store.remove_fact(&fact.id)?;
                    if let Some(new) = new.filter(|new| !seen.contains(&new.id)) {
                        seen.push(new.id.clone());
                        self.put_fact(new)?;
                    }
                }
            }
        }
        for held in self.held.clone() {
            if let Some(new) = self.move_fact(&held.fact, &gone.id, &kept_id) {
                self.store.release_held(&held.fact.id)?;
                if let Some(new) = new.filter(|new| !seen.contains(&new.id)) {
                    seen.push(new.id.clone());
                    self.store.hold_fact(&HeldFact { fact: new, ..held })?;
                }
            }
        }
        self.record(
            "merge_terms",
            gone.id.read_text(),
            &[("into", kept_id.to_string()), ("label", gone.label.clone())],
        )
    }

    fn reject_term(&mut self, name: &str) -> Result<(), BuildError> {
        let gone = self.find_term(name)?.clone();
        let touches = |fact: &Fact| {
            fact.triple
                .as_ref()
                .is_some_and(|triple| triple.subject == gone.id || triple.object == gone.id)
        };
        for fact in self.ontology.facts.iter().filter(|fact| touches(fact)) {
            self.store.remove_fact(&fact.id)?;
        }
        for held in self.held.iter().filter(|held| touches(&held.fact)) {
            self.store.release_held(&held.fact.id)?;
        }
        for other in &self.ontology.terms {
            if other.parent.as_ref() == Some(&gone.id) {
                let mut child = other.make_term();
                child.parent = None;
                self.put_term(child)?;
            }
        }
        self.store.remove_term(&gone.id)?;
        self.drop_waiting_choice(&gone.id);
        self.record(
            "reject_term",
            gone.id.read_text(),
            &[("label", gone.label.clone())],
        )
    }

    fn confirm_fact(&mut self, named: &NamedTriple) -> Result<(), BuildError> {
        let (mut fact, held) = self.find_fact(named)?;
        fact.confirmed = true;
        let id = fact.id.clone();
        let statement = fact.statement.clone();
        self.put_fact(fact)?;
        if held {
            self.store.release_held(&id)?;
        }
        self.record("confirm_fact", id.read_text(), &[("statement", statement)])
    }

    fn reject_fact(&mut self, named: &NamedTriple) -> Result<(), BuildError> {
        let (fact, _) = self.find_fact(named)?;
        self.drop_fact(&fact.id)?;
        self.record(
            "reject_fact",
            fact.id.read_text(),
            &[("statement", fact.statement)],
        )
    }

    fn change_fact(&mut self, named: &NamedTriple, to: &NamedTriple) -> Result<(), BuildError> {
        let (old, _) = self.find_fact(named)?;
        let triple = self.resolve_triple(to)?;
        if self.has_fact(&triple) {
            return Err(refuse(format!(
                "the fact `{}` is already there",
                to.format_text()
            )));
        }
        let new = Fact {
            id: FactId::make_for_triple(&triple)?,
            statement: self.format_statement(&triple),
            triple: Some(triple),
            confirmed: true,
            supersedes: None,
            ..old.clone()
        };
        self.drop_fact(&old.id)?;
        let new_id = new.id.clone();
        let statement = new.statement.clone();
        self.put_fact(new)?;
        self.record(
            "reject_fact",
            old.id.read_text(),
            &[
                ("statement", old.statement),
                ("changed_to", new_id.to_string()),
            ],
        )?;
        self.record(
            "add_fact",
            new_id.read_text(),
            &[
                ("statement", statement),
                ("changed_from", old.id.to_string()),
            ],
        )
    }

    fn find_unbound_concept(&self, concept: &str) -> Result<String, BuildError> {
        let concept = concept.trim();
        let map = self.store.read_concept_map()?;
        if !map.lines.iter().any(|line| line.concept == concept) {
            return Err(refuse(format!(
                "the concept map has no concept `{concept}`"
            )));
        }
        if let Some(term) = self.ontology.find_named_term(concept) {
            return Err(refuse(format!(
                "the concept `{concept}` already matches the term `{}`",
                term.label
            )));
        }
        Ok(concept.to_owned())
    }

    fn make_stated_evidence(&self, words: &str) -> Result<Evidence, BuildError> {
        let session_id = self
            .store
            .verify_quote(words)?
            .map_or_else(|| "unverified".to_owned(), |proof| proof.session_id);
        Ok(Evidence {
            source: Source::UserPrompt { session_id },
            quote: words.trim().to_owned(),
        })
    }

    fn bind_concept(
        &mut self,
        concept: &str,
        to: &ConceptTarget,
        words: &str,
    ) -> Result<(), BuildError> {
        let concept = self.find_unbound_concept(concept)?;
        match to {
            ConceptTarget::Term(name) => {
                let mut term = self
                    .ontology
                    .find_named_term(name)
                    .ok_or_else(|| refuse(format!("there is no term named `{}`", name.trim())))?
                    .make_term();
                term.aliases.push(concept.clone());
                let id = term.id.clone();
                self.put_term(term)?;
                self.record(
                    "bind_concept",
                    &concept,
                    &[
                        ("concept", concept.clone()),
                        ("term", id.to_string()),
                        ("created", "false".to_owned()),
                        ("words", words.trim().to_owned()),
                    ],
                )
            }
            ConceptTarget::NewTerm(kind_name) => {
                let kind_name = kind_name.trim();
                if kind_name.is_empty() {
                    return Err(refuse("name the kind of the new term".into()));
                }
                let id = TermId::make(&concept)?;
                if let Some(other) = self.ontology.find_term(&id) {
                    return Err(refuse(format!(
                        "the new term `{concept}` would have the id `{id}`, and the term `{}` has it already",
                        other.label
                    )));
                }
                let kind = self.find_kind(kind_name).ok().map(|kind| kind.id.clone());
                let known = kind.is_some();
                self.put_term(Term {
                    id: id.clone(),
                    label: concept.clone(),
                    aliases: Vec::new(),
                    parent: None,
                    kind,
                    evidence: self.make_stated_evidence(words)?,
                })?;
                if !known {
                    crate::frame::propose_stated_kind(
                        self.store,
                        kind_name,
                        "",
                        &[id.to_string()],
                        self.by,
                    )?;
                }
                self.record(
                    "bind_concept",
                    &concept,
                    &[
                        ("concept", concept.clone()),
                        ("term", id.to_string()),
                        ("kind", kind_name.to_owned()),
                        ("created", "true".to_owned()),
                        ("words", words.trim().to_owned()),
                    ],
                )
            }
        }
    }

    fn add_fact(&mut self, named: &NamedTriple, quote: Option<&Quote>) -> Result<(), BuildError> {
        let triple = self.resolve_triple(named)?;
        if self.has_fact(&triple) {
            return Err(refuse(format!(
                "the fact `{}` is already there",
                named.format_text()
            )));
        }
        let quote = quote
            .filter(|quote| !quote.quote.trim().is_empty())
            .ok_or_else(|| {
                refuse("a fact needs a sentence from a document as its evidence".into())
            })?;
        let mut fact = Fact::make_from_triple(
            triple.clone(),
            self.format_statement(&triple),
            Evidence {
                source: Source::Document {
                    path: quote.document.clone(),
                },
                quote: quote.quote.clone(),
            },
        )?;
        fact.confirmed = true;
        fact.valid_from = Some(format_date(read_clock()));
        let id = fact.id.clone();
        let statement = fact.statement.clone();
        self.put_fact(fact)?;
        self.record("add_fact", id.read_text(), &[("statement", statement)])
    }
}

fn swap_kind(
    definition: &RelationDefinition,
    old: &KindId,
    new: &KindId,
) -> Result<RelationDefinition, BuildError> {
    let swap = |id: &KindId| if id == old { new.clone() } else { id.clone() };
    Ok(RelationDefinition {
        description: definition.description.clone(),
        ..RelationDefinition::make(
            &definition.predicate,
            &swap(&definition.from),
            &swap(&definition.to),
        )?
    })
}

fn open_work(store: &Store, by: Approver, quiet: bool) -> Result<Work<'_>, BuildError> {
    Ok(Work {
        store,
        ontology: store.load()?,
        held: store.list_held_facts()?,
        by,
        recorded: Vec::new(),
        quiet,
    })
}

pub fn replace_fact(
    store: &Store,
    new: &str,
    old: &str,
    by: Approver,
) -> Result<(Fact, Fact), BuildError> {
    let mut work = open_work(store, by, false)?;
    let new = work.find_published(new)?;
    let old = work.find_published(old)?;
    work.mark_replaced(new.clone(), &old)?;
    Ok((new, old))
}

pub fn correct(
    store: &Store,
    correction: &Correction,
    by: Approver,
) -> Result<Vec<Recorded>, BuildError> {
    apply(store, correction, by, false)
}

pub fn replay(store: &Store, correction: &Correction, by: Approver) -> Result<(), BuildError> {
    apply(store, correction, by, true).map(|_| ())
}

fn apply(
    store: &Store,
    correction: &Correction,
    by: Approver,
    quiet: bool,
) -> Result<Vec<Recorded>, BuildError> {
    let mut work = open_work(store, by, quiet)?;
    match correction {
        Correction::SetKind { term, value } => work.set_kind(term, value)?,
        Correction::ProposeKind {
            term,
            value,
            description,
        } => work.propose_kind(term, value, description)?,
        Correction::RenameTerm { term, value } => work.rename_term(term, value)?,
        Correction::MergeTerms { term, into } => work.merge_terms(term, into)?,
        Correction::RejectTerm { term } => work.reject_term(term)?,
        Correction::ConfirmFact { fact } => work.confirm_fact(fact)?,
        Correction::RejectFact { fact } => work.reject_fact(fact)?,
        Correction::ChangeFact { fact, to } => work.change_fact(fact, to)?,
        Correction::AddFact { fact, quote } => work.add_fact(fact, quote.as_ref())?,
        Correction::ReplaceFact { fact, replaces } => work.replace_fact(fact, replaces)?,
        Correction::RenameKind { kind, value } => work.rename_kind(kind, value)?,
        Correction::DescribeKind { kind, value } => work.describe_kind(kind, value)?,
        Correction::RemoveKind { kind } => work.remove_kind(kind)?,
        Correction::RenameRelation { relation, value } => work.rename_relation(relation, value)?,
        Correction::DescribeRelation { relation, value } => {
            work.describe_relation(relation, value)?;
        }
        Correction::RemoveRelation { relation } => work.remove_relation(relation)?,
        Correction::BindConcept { concept, to, words } => work.bind_concept(concept, to, words)?,
    }
    settle_facts(store)?;
    Ok(work.recorded)
}

pub fn undo(store: &Store, recorded: &[Recorded], by: Approver) -> Result<(), BuildError> {
    for made in recorded {
        if made.action == "propose_kind"
            && let Ok(term) = TermId::make(&made.target)
        {
            crate::frame::withdraw_term_from_proposed_kinds(store, &term)?;
        }
        write_judgment(
            store,
            by,
            "undo",
            &made.target,
            &[
                ("undoes", made.action.clone()),
                ("undoes_at", made.at.to_string()),
            ],
        )?;
        log(store, "undo", "correction", &made.target, &made.action)?;
    }
    settle_facts(store)?;
    Ok(())
}

pub fn unbind(store: &Store, concept: &str, by: Approver) -> Result<Recorded, BuildError> {
    let concept = concept.trim();
    let bound = crate::frame::list_judgments_in_force(store)?
        .into_iter()
        .rfind(|judgment| judgment.action == "bind_concept" && judgment.target == concept)
        .ok_or_else(|| refuse(format!("the concept `{concept}` is not bound to a term")))?;
    let term = bound
        .details
        .get("term")
        .map(|text| TermId::make(text))
        .transpose()?;
    if let Some(term) = term {
        if bound
            .details
            .get("created")
            .is_some_and(|text| text == "true")
        {
            crate::frame::withdraw_term_from_proposed_kinds(store, &term)?;
            store.remove_term(&term)?;
        } else if let Some(stored) = store.load()?.find_term(&term) {
            let wanted = Ontology::fold_name(concept);
            let mut changed = stored.make_term();
            changed
                .aliases
                .retain(|alias| Ontology::fold_name(alias.trim()) != wanted);
            store.publish_term(&Published::wrap_original(changed))?;
        }
    }
    let made = Recorded {
        at: bound.at,
        action: bound.action,
        target: bound.target,
    };
    undo(store, std::slice::from_ref(&made), by)?;
    Ok(made)
}
