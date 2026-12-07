use serde::{Deserialize, Serialize};

use vg_model::{
    Approver, Evidence, Fact, FactId, HeldFact, ProposalId, Published, Source, Term, TermId,
    Triple, normalize_predicate,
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
pub struct Quote {
    pub document: String,
    pub quote: String,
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
        write_judgment(self.store, self.by, action, target, details)?;
        log(
            self.store,
            action,
            "correction",
            target,
            self.by.read_text(),
        )?;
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
            Some(
                self.ontology
                    .kinds
                    .iter()
                    .find(|kind| {
                        kind.label.to_lowercase() == wanted || kind.id.read_text() == wanted
                    })
                    .map(|kind| kind.id.clone())
                    .ok_or_else(|| refuse(format!("there is no kind named `{value}`")))?,
            )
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

pub fn correct(
    store: &Store,
    correction: &Correction,
    by: Approver,
) -> Result<Vec<Recorded>, BuildError> {
    let mut work = Work {
        store,
        ontology: store.load()?,
        held: store.list_held_facts()?,
        by,
        recorded: Vec::new(),
    };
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
