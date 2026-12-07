use serde::{Deserialize, Serialize};

use vg_model::{
    Approver, Concept, ConceptId, Evidence, Fact, FactId, HeldFact, ProposalId, Published, Source,
    Triple, predicate_key,
};
use vg_store::{ConceptInfo, Ontology, Store, date, now};

use crate::BuildError;
use crate::frame::settle_facts;
use crate::review::{judged, log};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub source: String,
    pub predicate: String,
    pub target: String,
}

impl Edge {
    #[must_use]
    pub fn text(&self) -> String {
        format!("{} {} {}", self.source, self.predicate, self.target)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub document: String,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Correction {
    SetKind {
        entity: String,
        value: String,
    },
    Rename {
        entity: String,
        value: String,
    },
    Merge {
        entity: String,
        value: String,
    },
    RejectEntity {
        entity: String,
    },
    ConfirmRelation {
        relation: Edge,
    },
    RejectRelation {
        relation: Edge,
    },
    ChangeRelation {
        relation: Edge,
        to: Edge,
    },
    AddRelation {
        relation: Edge,
        #[serde(default)]
        quote: Option<Quote>,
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
}

fn refused(text: String) -> BuildError {
    BuildError::Invalid(text)
}

fn same(a: &Triple, b: &Triple) -> bool {
    a.subject == b.subject
        && a.object == b.object
        && predicate_key(&a.predicate) == predicate_key(&b.predicate)
}

impl Work<'_> {
    fn record(
        &mut self,
        action: &str,
        target: &str,
        details: &[(&str, String)],
    ) -> Result<(), BuildError> {
        judged(self.store, self.by, action, target, details)?;
        log(self.store, action, "correction", target, self.by.as_str())?;
        self.recorded.push(Recorded {
            at: now(),
            action: action.to_owned(),
            target: target.to_owned(),
        });
        Ok(())
    }

    fn term(&self, name: &str) -> Result<&ConceptInfo, BuildError> {
        let wanted = name.trim().to_lowercase();
        let concepts = &self.ontology.concepts;
        concepts
            .iter()
            .find(|concept| concept.label.to_lowercase() == wanted)
            .or_else(|| concepts.iter().find(|concept| concept.id.as_str() == name))
            .ok_or_else(|| refused(format!("there is no term named `{name}`")))
    }

    fn triple(&self, edge: &Edge) -> Result<Triple, BuildError> {
        let predicate = edge.predicate.trim();
        if predicate.is_empty() {
            return Err(refused("the relation has no name".into()));
        }
        let subject = self.term(&edge.source)?.id.clone();
        let object = self.term(&edge.target)?.id.clone();
        if subject == object {
            return Err(refused("a fact needs two different terms".into()));
        }
        Ok(Triple {
            subject,
            predicate: predicate.to_owned(),
            object,
        })
    }

    fn statement(&self, triple: &Triple) -> String {
        format!(
            "{} {} {}",
            self.ontology.label_of(&triple.subject),
            triple.predicate,
            self.ontology.label_of(&triple.object)
        )
    }

    fn fact(&self, edge: &Edge) -> Result<(Fact, bool), BuildError> {
        let triple = self.triple(edge)?;
        let is = |fact: &&Fact| fact.triple.as_ref().is_some_and(|own| same(own, &triple));
        if let Some(fact) = self.ontology.facts.iter().find(is) {
            return Ok((fact.clone(), false));
        }
        self.held
            .iter()
            .map(|held| &held.fact)
            .find(is)
            .map(|fact| (fact.clone(), true))
            .ok_or_else(|| refused(format!("there is no fact `{}`", edge.text())))
    }

    fn exists(&self, triple: &Triple) -> bool {
        self.ontology
            .facts
            .iter()
            .chain(self.held.iter().map(|held| &held.fact))
            .any(|fact| fact.triple.as_ref().is_some_and(|own| same(own, triple)))
    }

    fn put_term(&self, concept: Concept) -> Result<(), BuildError> {
        self.store
            .publish_concept(&Published::from_original(concept))?;
        Ok(())
    }

    fn put_fact(&self, fact: Fact) -> Result<(), BuildError> {
        self.store.publish_fact(&Published::from_original(fact))?;
        Ok(())
    }

    fn drop_fact(&self, id: &FactId) -> Result<(), BuildError> {
        self.store.remove_fact(id)?;
        self.store.release_held(id)?;
        Ok(())
    }

    fn drop_waiting_choice(&self, id: &ConceptId) {
        if let Ok(proposal) = ProposalId::new(&format!("kind of {id}")) {
            let _ = self.store.take_proposal(&proposal);
        }
    }

    fn set_kind(&mut self, entity: &str, value: &str) -> Result<(), BuildError> {
        let mut concept = self.term(entity)?.to_concept();
        let wanted = value.trim().to_lowercase();
        let kind = if wanted.is_empty() {
            None
        } else {
            Some(
                self.ontology
                    .kinds
                    .iter()
                    .find(|kind| kind.label.to_lowercase() == wanted || kind.id.as_str() == wanted)
                    .map(|kind| kind.id.clone())
                    .ok_or_else(|| refused(format!("there is no kind named `{value}`")))?,
            )
        };
        let name = |kind: &Option<vg_model::KindId>| {
            kind.as_ref()
                .map_or_else(|| "none".to_owned(), ToString::to_string)
        };
        let details = [("from", name(&concept.kind)), ("to", name(&kind))];
        concept.kind = kind;
        let id = concept.id.clone();
        self.put_term(concept)?;
        self.drop_waiting_choice(&id);
        self.record("set_kind", id.as_str(), &details)
    }

    fn rename(&mut self, entity: &str, value: &str) -> Result<(), BuildError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(refused("the new name is empty".into()));
        }
        let mut concept = self.term(entity)?.to_concept();
        let wanted = value.to_lowercase();
        let taken = self.ontology.concepts.iter().find(|other| {
            other.id != concept.id && other.names().any(|name| name.to_lowercase() == wanted)
        });
        if let Some(other) = taken {
            return Err(refused(format!(
                "`{value}` already names the term `{}`. Merge the two instead",
                other.label
            )));
        }
        let old = std::mem::replace(&mut concept.label, value.to_owned());
        concept
            .aliases
            .retain(|alias| alias.to_lowercase() != wanted);
        if old != value && !concept.aliases.contains(&old) {
            concept.aliases.push(old.clone());
        }
        let id = concept.id.clone();
        self.put_term(concept)?;
        self.record(
            "rename",
            id.as_str(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn moved(&self, fact: &Fact, from: &ConceptId, to: &ConceptId) -> Option<Option<Fact>> {
        let triple = fact.triple.as_ref()?;
        if &triple.subject != from && &triple.object != from {
            return None;
        }
        let swap = |id: &ConceptId| if id == from { to.clone() } else { id.clone() };
        let new = Triple {
            subject: swap(&triple.subject),
            predicate: triple.predicate.clone(),
            object: swap(&triple.object),
        };
        if new.subject == new.object {
            return Some(None);
        }
        let id = FactId::for_triple(&new).ok()?;
        Some(Some(Fact {
            id,
            statement: self.statement(&new),
            triple: Some(new),
            ..fact.clone()
        }))
    }

    fn merge(&mut self, entity: &str, into: &str) -> Result<(), BuildError> {
        let gone = self.term(entity)?.clone();
        let mut kept = self.term(into)?.to_concept();
        if gone.id == kept.id {
            return Err(refused("a term cannot be merged into itself".into()));
        }
        for name in gone.names() {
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
        for other in &self.ontology.concepts {
            if other.id != kept_id && other.id != gone.id && other.parent.as_ref() == Some(&gone.id)
            {
                let mut child = other.to_concept();
                child.parent = Some(kept_id.clone());
                self.put_term(child)?;
            }
        }
        self.store.remove_concept(&gone.id)?;
        self.drop_waiting_choice(&gone.id);
        self.ontology = self.store.load()?;
        let mut seen: Vec<FactId> = Vec::new();
        for fact in self.ontology.facts.clone() {
            match self.moved(&fact, &gone.id, &kept_id) {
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
            if let Some(new) = self.moved(&held.fact, &gone.id, &kept_id) {
                self.store.release_held(&held.fact.id)?;
                if let Some(new) = new.filter(|new| !seen.contains(&new.id)) {
                    seen.push(new.id.clone());
                    self.store.hold_fact(&HeldFact { fact: new, ..held })?;
                }
            }
        }
        self.record(
            "merge",
            gone.id.as_str(),
            &[("into", kept_id.to_string()), ("label", gone.label.clone())],
        )
    }

    fn reject_entity(&mut self, entity: &str) -> Result<(), BuildError> {
        let gone = self.term(entity)?.clone();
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
        for other in &self.ontology.concepts {
            if other.parent.as_ref() == Some(&gone.id) {
                let mut child = other.to_concept();
                child.parent = None;
                self.put_term(child)?;
            }
        }
        self.store.remove_concept(&gone.id)?;
        self.drop_waiting_choice(&gone.id);
        self.record(
            "reject_entity",
            gone.id.as_str(),
            &[("label", gone.label.clone())],
        )
    }

    fn confirm(&mut self, edge: &Edge) -> Result<(), BuildError> {
        let (mut fact, held) = self.fact(edge)?;
        fact.confirmed = true;
        let id = fact.id.clone();
        let statement = fact.statement.clone();
        self.put_fact(fact)?;
        if held {
            self.store.release_held(&id)?;
        }
        self.record("confirm_fact", id.as_str(), &[("statement", statement)])
    }

    fn reject_fact(&mut self, edge: &Edge) -> Result<(), BuildError> {
        let (fact, _) = self.fact(edge)?;
        self.drop_fact(&fact.id)?;
        self.record(
            "reject_fact",
            fact.id.as_str(),
            &[("statement", fact.statement)],
        )
    }

    fn change(&mut self, edge: &Edge, to: &Edge) -> Result<(), BuildError> {
        let (old, _) = self.fact(edge)?;
        let triple = self.triple(to)?;
        if self.exists(&triple) {
            return Err(refused(format!(
                "the fact `{}` is already there",
                to.text()
            )));
        }
        let new = Fact {
            id: FactId::for_triple(&triple)?,
            statement: self.statement(&triple),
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
            old.id.as_str(),
            &[
                ("statement", old.statement),
                ("changed_to", new_id.to_string()),
            ],
        )?;
        self.record(
            "add_fact",
            new_id.as_str(),
            &[
                ("statement", statement),
                ("changed_from", old.id.to_string()),
            ],
        )
    }

    fn add(&mut self, edge: &Edge, quote: Option<&Quote>) -> Result<(), BuildError> {
        let triple = self.triple(edge)?;
        if self.exists(&triple) {
            return Err(refused(format!(
                "the fact `{}` is already there",
                edge.text()
            )));
        }
        let quote = quote
            .filter(|quote| !quote.quote.trim().is_empty())
            .ok_or_else(|| {
                refused("a fact needs a sentence from a document as its evidence".into())
            })?;
        let mut fact = Fact::of_triple(
            triple.clone(),
            self.statement(&triple),
            Evidence {
                source: Source::Document {
                    path: quote.document.clone(),
                },
                quote: quote.quote.clone(),
            },
        )?;
        fact.confirmed = true;
        fact.valid_from = Some(date(now()));
        let id = fact.id.clone();
        let statement = fact.statement.clone();
        self.put_fact(fact)?;
        self.record("add_fact", id.as_str(), &[("statement", statement)])
    }
}

pub fn correct(
    store: &Store,
    correction: &Correction,
    by: Approver,
) -> Result<Vec<Recorded>, BuildError> {
    let mut work = Work {
        store,
        ontology: store.load()?,
        held: store.held_facts()?,
        by,
        recorded: Vec::new(),
    };
    match correction {
        Correction::SetKind { entity, value } => work.set_kind(entity, value)?,
        Correction::Rename { entity, value } => work.rename(entity, value)?,
        Correction::Merge { entity, value } => work.merge(entity, value)?,
        Correction::RejectEntity { entity } => work.reject_entity(entity)?,
        Correction::ConfirmRelation { relation } => work.confirm(relation)?,
        Correction::RejectRelation { relation } => work.reject_fact(relation)?,
        Correction::ChangeRelation { relation, to } => work.change(relation, to)?,
        Correction::AddRelation { relation, quote } => work.add(relation, quote.as_ref())?,
    }
    settle_facts(store)?;
    Ok(work.recorded)
}

pub fn undo(store: &Store, recorded: &[Recorded], by: Approver) -> Result<(), BuildError> {
    for made in recorded {
        judged(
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
