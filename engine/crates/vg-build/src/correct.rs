use serde::{Deserialize, Serialize};

use vg_model::{
    Approver, Entity, EntityId, Evidence, Fact, FactId, HeldFact, Kind, KindId, ProposalId,
    ProposalItem, Published, RelationSchema, Source, Triple, normalize_anchor, normalize_predicate,
};
use vg_store::{Ontology, Store, format_date, read_clock};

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
    #[serde(alias = "term")]
    Entity(String),
    #[serde(alias = "new_term")]
    NewEntity(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Correction {
    SetKind {
        #[serde(alias = "term")]
        entity: String,
        value: String,
    },
    ProposeKind {
        #[serde(alias = "term")]
        entity: String,
        value: String,
        #[serde(default)]
        description: String,
    },
    #[serde(alias = "rename_term")]
    RenameEntity {
        #[serde(alias = "term")]
        entity: String,
        value: String,
    },
    #[serde(alias = "merge_terms")]
    MergeEntities {
        #[serde(alias = "term")]
        entity: String,
        into: String,
    },
    #[serde(alias = "reject_term")]
    RejectEntity {
        #[serde(alias = "term")]
        entity: String,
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

pub fn merge_entities(
    store: &Store,
    source_id: &EntityId,
    target_id: &EntityId,
    by: Approver,
    reason: &str,
) -> Result<EntityId, BuildError> {
    let ontology = store.load()?;
    let canonical_source = ontology.resolve_entity_id(source_id);
    let canonical_target = ontology.resolve_entity_id(target_id);
    if canonical_source == canonical_target {
        return Err(refuse("an entity cannot be merged into itself".into()));
    }
    let mut gone = ontology
        .find_raw_entity(&canonical_source)
        .ok_or_else(|| refuse(format!("there is no entity `{source_id}`")))?
        .clone();
    let mut kept = ontology
        .find_raw_entity(&canonical_target)
        .ok_or_else(|| refuse(format!("there is no entity `{target_id}`")))?
        .clone();

    for name in gone.list_names() {
        let folded = Ontology::fold_name(name);
        let known = Ontology::fold_name(&kept.label) == folded
            || kept
                .aliases
                .iter()
                .any(|alias| Ontology::fold_name(alias) == folded);
        if !known {
            kept.aliases.push(name.to_owned());
        }
    }
    for kind in &gone.kinds {
        if !kept.kinds.contains(kind) {
            kept.kinds.push(kind.clone());
        }
    }
    for anchor in &gone.anchors {
        let clean = normalize_anchor(anchor);
        if !clean.is_empty() && !kept.anchors.contains(&clean) {
            kept.anchors.push(clean);
        }
    }
    gone.merged_into = Some(kept.id.clone());

    let kept_id = kept.id.clone();
    store.publish_entity(&Published::wrap_original(kept))?;
    store.publish_entity(&Published::wrap_original(gone.clone()))?;

    let mut details = vec![("into", kept_id.to_string()), ("label", gone.label.clone())];
    if !reason.trim().is_empty() {
        details.push(("reason", reason.trim().to_owned()));
    }
    write_judgment(store, by, "merge_entities", gone.id.read_text(), &details)?;
    log(
        store,
        "merge_entities",
        "entity",
        gone.id.read_text(),
        by.read_text(),
    )?;
    Ok(kept_id)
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

    fn find_entity(&self, name: &str) -> Result<&Entity, BuildError> {
        self.ontology
            .find_named_entity(name)
            .or_else(|| self.ontology.find_anchored_entity(name))
            .ok_or_else(|| refuse(format!("there is no entity named `{name}`")))
    }

    fn resolve_triple(&self, named: &NamedTriple) -> Result<Triple, BuildError> {
        let predicate = named.predicate.trim();
        if predicate.is_empty() {
            return Err(refuse("the relation has no name".into()));
        }
        let subject = self.find_entity(&named.subject)?.id.clone();
        let object = self.find_entity(&named.object)?.id.clone();
        if subject == object {
            return Err(refuse("a fact needs two different entities".into()));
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
            fact.triple.as_ref().is_some_and(|own| {
                let normalized = Triple {
                    subject: self.ontology.resolve_entity_id(&own.subject),
                    predicate: own.predicate.clone(),
                    object: self.ontology.resolve_entity_id(&own.object),
                };
                is_same(&normalized, &triple)
            })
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
        let wanted = Triple {
            subject: self.ontology.resolve_entity_id(&triple.subject),
            predicate: triple.predicate.clone(),
            object: self.ontology.resolve_entity_id(&triple.object),
        };
        self.ontology
            .facts
            .iter()
            .chain(self.held.iter().map(|held| &held.fact))
            .any(|fact| {
                fact.triple.as_ref().is_some_and(|own| {
                    let normalized = Triple {
                        subject: self.ontology.resolve_entity_id(&own.subject),
                        predicate: own.predicate.clone(),
                        object: self.ontology.resolve_entity_id(&own.object),
                    };
                    is_same(&normalized, &wanted)
                })
            })
    }

    fn put_entity(&self, entity: Entity) -> Result<(), BuildError> {
        self.store
            .publish_entity(&Published::wrap_original(entity))?;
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

    fn set_kind(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let mut entity = self.find_entity(name)?.clone();
        let wanted = value.trim().to_lowercase();
        let next_kinds = if wanted.is_empty() {
            Vec::new()
        } else {
            vec![self.find_kind(value)?.id.clone()]
        };
        let format_kinds = |kinds: &[KindId]| {
            if kinds.is_empty() {
                "none".to_owned()
            } else {
                kinds
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        let details = [
            ("from", format_kinds(&entity.kinds)),
            ("to", format_kinds(&next_kinds)),
        ];
        entity.kinds = next_kinds;
        let id = entity.id.clone();
        self.put_entity(entity)?;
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

    fn find_schema(&self, named: &NamedDefinition) -> Result<&RelationSchema, BuildError> {
        let from = self.find_kind(&named.from)?.id.clone();
        let to = self.find_kind(&named.to)?.id.clone();
        let key = normalize_predicate(&named.predicate);
        self.ontology
            .relation_schemas
            .iter()
            .find(|schema| {
                schema.from == from
                    && schema.to == to
                    && normalize_predicate(&schema.predicate) == key
            })
            .ok_or_else(|| {
                refuse(format!(
                    "there is no relation schema `{}`",
                    named.format_text()
                ))
            })
    }

    fn put_schema(&self, schema: RelationSchema) -> Result<(), BuildError> {
        self.store
            .publish_relation_schema(&Published::wrap_original(schema))?;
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
                ProposalItem::RelationSchema { schema, .. }
                    if &schema.from == old || &schema.to == old =>
                {
                    match new {
                        Some(new) => {
                            *schema = swap_kind(schema, old, &new.id)?;
                            waiting.id = ProposalId::make(&format!("relation {}", schema.id))?;
                            true
                        }
                        None => false,
                    }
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
        for entity in &self.ontology.entities {
            if entity.kinds.contains(old) {
                let mut changed = entity.clone();
                changed.kinds.retain(|kind| kind != old);
                if let Some(new) = new
                    && !changed.kinds.contains(&new.id)
                {
                    changed.kinds.push(new.id.clone());
                }
                self.put_entity(changed)?;
                moved += 1;
            }
        }
        for kind in &self.ontology.kinds {
            if kind.parent.as_ref() == Some(old) {
                let mut changed = kind.clone();
                changed.parent = new.map(|new| new.id.clone());
                self.store
                    .publish_kind(&Published::wrap_original(changed))?;
            }
        }
        for schema in &self.ontology.relation_schemas {
            if &schema.from != old && &schema.to != old {
                continue;
            }
            self.store.remove_relation_schema(&schema.id)?;
            if let Some(new) = new {
                self.put_schema(swap_kind(schema, old, &new.id)?)?;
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
            parent: old.parent.clone(),
        };
        let wanted = value.to_lowercase();
        let taken = self.ontology.kinds.iter().find(|other| {
            other.id != old.id && (other.id == new.id || other.label.to_lowercase() == wanted)
        });
        if let Some(other) = taken {
            return Err(refuse(format!(
                "`{value}` already names the kind `{}`. Give the entities that kind instead",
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
        let entities = self.move_kind(&old.id, None)?;
        self.store.remove_kind(&old.id)?;
        self.record(
            "remove_kind",
            old.id.read_text(),
            &[("label", old.label), ("entities", entities.to_string())],
        )
    }

    fn rename_predicate_in_facts(
        &self,
        old: &RelationSchema,
        value: &str,
    ) -> Result<usize, BuildError> {
        let key = normalize_predicate(&old.predicate);
        let rename = |fact: &Fact| -> Result<Option<Fact>, BuildError> {
            let Some(triple) = fact.triple.as_ref() else {
                return Ok(None);
            };
            let from_kinds = self.ontology.list_expanded_kinds_of(&triple.subject);
            let to_kinds = self.ontology.list_expanded_kinds_of(&triple.object);
            let fits = (from_kinds.contains(&old.from) && to_kinds.contains(&old.to))
                || (to_kinds.contains(&old.from) && from_kinds.contains(&old.to));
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
        let old = self.find_schema(named)?.clone();
        if old.predicate == value {
            return Err(refuse("the relation has this name already".into()));
        }
        let new = RelationSchema {
            description: old.description.clone(),
            inverse: old.inverse.clone(),
            forbidden: old.forbidden,
            ..RelationSchema::make(value, &old.from, &old.to)?
        };
        let taken = self
            .ontology
            .relation_schemas
            .iter()
            .any(|other| other.id != old.id && other.id == new.id);
        if taken {
            return Err(refuse(format!(
                "`{value}` is already defined from {} to {}",
                old.from, old.to
            )));
        }
        self.store.remove_relation_schema(&old.id)?;
        self.put_schema(new.clone())?;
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
        let mut schema = self.find_schema(named)?.clone();
        let value = value.trim();
        if schema.description == value {
            return Err(refuse("the relation has this description already".into()));
        }
        let old = std::mem::replace(&mut schema.description, value.to_owned());
        let id = schema.id.clone();
        self.put_schema(schema)?;
        self.record(
            "describe_relation",
            id.read_text(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn remove_relation(&mut self, named: &NamedDefinition) -> Result<(), BuildError> {
        let old = self.find_schema(named)?.clone();
        self.store.remove_relation_schema(&old.id)?;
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
        let entity = self.find_entity(name)?.id.clone();
        crate::frame::withdraw_entity_from_proposed_kinds(self.store, &entity)?;
        crate::frame::propose_stated_kind(
            self.store,
            value,
            description,
            None,
            &[entity.to_string()],
            self.by,
        )?;
        self.recorded.push(Recorded {
            at: read_clock(),
            action: "propose_kind".into(),
            target: entity.to_string(),
        });
        Ok(())
    }

    fn rename_entity(&mut self, name: &str, value: &str) -> Result<(), BuildError> {
        let value = value.trim();
        if value.is_empty() {
            return Err(refuse("the new name is empty".into()));
        }
        let mut entity = self.find_entity(name)?.clone();
        let wanted = Ontology::fold_name(value);
        let taken = self.ontology.list_active_entities().find(|other| {
            other.id != entity.id
                && other
                    .list_names()
                    .any(|known| Ontology::fold_name(known) == wanted)
        });
        if let Some(other) = taken {
            return Err(refuse(format!(
                "`{value}` already names the entity `{}`. Merge the two instead",
                other.label
            )));
        }
        let old = std::mem::replace(&mut entity.label, value.to_owned());
        entity
            .aliases
            .retain(|alias| Ontology::fold_name(alias) != wanted);
        if old != value && !entity.aliases.contains(&old) {
            entity.aliases.push(old.clone());
        }
        let id = entity.id.clone();
        self.put_entity(entity)?;
        self.record(
            "rename_entity",
            id.read_text(),
            &[("from", old), ("to", value.to_owned())],
        )
    }

    fn merge_entity_names(&mut self, name: &str, into: &str) -> Result<(), BuildError> {
        let gone = self.find_entity(name)?.id.clone();
        let kept = self.find_entity(into)?.id.clone();
        if gone == kept {
            return Err(refuse("an entity cannot be merged into itself".into()));
        }
        if self.quiet {
            let mut source = self
                .ontology
                .find_raw_entity(&gone)
                .cloned()
                .ok_or_else(|| refuse(format!("there is no entity `{gone}`")))?;
            let mut target = self
                .ontology
                .find_raw_entity(&kept)
                .cloned()
                .ok_or_else(|| refuse(format!("there is no entity `{kept}`")))?;
            for alias in source.list_names() {
                let folded = Ontology::fold_name(alias);
                let known = Ontology::fold_name(&target.label) == folded
                    || target
                        .aliases
                        .iter()
                        .any(|known| Ontology::fold_name(known) == folded);
                if !known {
                    target.aliases.push(alias.to_owned());
                }
            }
            for kind in &source.kinds {
                if !target.kinds.contains(kind) {
                    target.kinds.push(kind.clone());
                }
            }
            for anchor in &source.anchors {
                let clean = normalize_anchor(anchor);
                if !clean.is_empty() && !target.anchors.contains(&clean) {
                    target.anchors.push(clean);
                }
            }
            source.merged_into = Some(target.id.clone());
            self.put_entity(target)?;
            self.put_entity(source)?;
        } else {
            merge_entities(self.store, &gone, &kept, self.by, "")?;
        }
        self.recorded.push(Recorded {
            at: read_clock(),
            action: "merge_entities".into(),
            target: gone.to_string(),
        });
        Ok(())
    }

    fn reject_entity(&mut self, name: &str) -> Result<(), BuildError> {
        let gone = self.find_entity(name)?.clone();
        let touches = |fact: &Fact| {
            fact.triple.as_ref().is_some_and(|triple| {
                self.ontology.resolve_entity_id(&triple.subject) == gone.id
                    || self.ontology.resolve_entity_id(&triple.object) == gone.id
            })
        };
        for fact in self.ontology.facts.iter().filter(|fact| touches(fact)) {
            self.store.remove_fact(&fact.id)?;
        }
        for held in self.held.iter().filter(|held| touches(&held.fact)) {
            self.store.release_held(&held.fact.id)?;
        }
        self.store.remove_entity(&gone.id)?;
        self.record(
            "reject_entity",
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
        if let Some(entity) = self.ontology.find_named_entity(concept) {
            return Err(refuse(format!(
                "the concept `{concept}` already matches the entity `{}`",
                entity.label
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
            ConceptTarget::Entity(name) => {
                let mut entity = self
                    .ontology
                    .find_named_entity(name)
                    .ok_or_else(|| refuse(format!("there is no entity named `{}`", name.trim())))?
                    .clone();
                entity.aliases.push(concept.clone());
                let id = entity.id.clone();
                self.put_entity(entity)?;
                self.record(
                    "bind_concept",
                    &concept,
                    &[
                        ("concept", concept.clone()),
                        ("entity", id.to_string()),
                        ("created", "false".to_owned()),
                        ("words", words.trim().to_owned()),
                    ],
                )
            }
            ConceptTarget::NewEntity(kind_name) => {
                let kind_name = kind_name.trim();
                if kind_name.is_empty() {
                    return Err(refuse("name the kind of the new entity".into()));
                }
                let id = EntityId::make(&concept)?;
                if let Some(other) = self.ontology.find_raw_entity(&id) {
                    return Err(refuse(format!(
                        "the new entity `{concept}` would have the id `{id}`, and `{}` has it already",
                        other.label
                    )));
                }
                let kind = self.find_kind(kind_name).ok().map(|kind| kind.id.clone());
                let known = kind.is_some();
                self.put_entity(Entity {
                    id: id.clone(),
                    label: concept.clone(),
                    aliases: Vec::new(),
                    kinds: kind.into_iter().collect(),
                    anchors: Vec::new(),
                    evidence: self.make_stated_evidence(words)?,
                    merged_into: None,
                })?;
                if !known {
                    crate::frame::propose_stated_kind(
                        self.store,
                        kind_name,
                        "",
                        None,
                        &[id.to_string()],
                        self.by,
                    )?;
                }
                self.record(
                    "bind_concept",
                    &concept,
                    &[
                        ("concept", concept.clone()),
                        ("entity", id.to_string()),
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
    schema: &RelationSchema,
    old: &KindId,
    new: &KindId,
) -> Result<RelationSchema, BuildError> {
    let swap = |id: &KindId| if id == old { new.clone() } else { id.clone() };
    Ok(RelationSchema {
        description: schema.description.clone(),
        inverse: schema.inverse.clone(),
        forbidden: schema.forbidden,
        ..RelationSchema::make(&schema.predicate, &swap(&schema.from), &swap(&schema.to))?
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
    vg_reason::compile_store(store)?;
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
        Correction::SetKind { entity, value } => work.set_kind(entity, value)?,
        Correction::ProposeKind {
            entity,
            value,
            description,
        } => work.propose_kind(entity, value, description)?,
        Correction::RenameEntity { entity, value } => work.rename_entity(entity, value)?,
        Correction::MergeEntities { entity, into } => work.merge_entity_names(entity, into)?,
        Correction::RejectEntity { entity } => work.reject_entity(entity)?,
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
    vg_reason::compile_store(store)?;
    Ok(work.recorded)
}

pub fn undo(store: &Store, recorded: &[Recorded], by: Approver) -> Result<(), BuildError> {
    for made in recorded {
        if made.action == "propose_kind"
            && let Ok(entity) = EntityId::make(&made.target)
        {
            crate::frame::withdraw_entity_from_proposed_kinds(store, &entity)?;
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
    vg_reason::compile_store(store)?;
    Ok(())
}

pub fn unbind(store: &Store, concept: &str, by: Approver) -> Result<Recorded, BuildError> {
    let concept = concept.trim();
    let bound = crate::frame::list_judgments_in_force(store)?
        .into_iter()
        .rfind(|judgment| judgment.action == "bind_concept" && judgment.target == concept)
        .ok_or_else(|| refuse(format!("the concept `{concept}` is not bound to an entity")))?;
    let entity = bound
        .details
        .get("entity")
        .or_else(|| bound.details.get("term"))
        .map(|text| EntityId::make(text))
        .transpose()?;
    if let Some(entity) = entity {
        if bound
            .details
            .get("created")
            .is_some_and(|text| text == "true")
        {
            crate::frame::withdraw_entity_from_proposed_kinds(store, &entity)?;
            store.remove_entity(&entity)?;
        } else if let Some(stored) = store.load()?.find_entity(&entity) {
            let wanted = Ontology::fold_name(concept);
            let mut changed = stored.clone();
            changed
                .aliases
                .retain(|alias| Ontology::fold_name(alias.trim()) != wanted);
            store.publish_entity(&Published::wrap_original(changed))?;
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
