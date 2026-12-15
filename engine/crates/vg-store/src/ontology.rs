use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vg_model::{
    ActionDefinition, ActionId, Entity, EntityId, Evidence, Fact, FactId, Frame, Kind, KindId,
    Published, RelationSchema, Rule, RuleId, RuleRecord, Triple, fold_name, normalize_anchor,
    normalize_predicate, split_anchor_file,
};

use crate::StoreError;

#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub frame: String,
    pub entities: String,
    pub facts: String,
    pub rules: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameVerdict {
    Unchecked,
    Fits,
    Forbidden { schema: RelationSchema },
    Reversed { schema: RelationSchema },
    Undefined { from: KindId, to: KindId },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRule {
    pub id: RuleId,
    pub statement: String,
    pub action: ActionId,
    pub evidence: Evidence,
    pub alternative: Option<String>,
    pub rule: Rule,
}

impl From<&Rule> for StoredRule {
    fn from(rule: &Rule) -> Self {
        Self {
            id: rule.id.clone(),
            statement: rule.statement.clone(),
            action: rule.action.clone(),
            evidence: rule.evidence.clone(),
            alternative: (!rule.alternative.is_empty()).then(|| rule.alternative.clone()),
            rule: rule.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ontology {
    pub kinds: Vec<Kind>,
    pub relation_schemas: Vec<RelationSchema>,
    pub entities: Vec<Entity>,
    pub actions: Vec<Published<ActionDefinition>>,
    pub rules: BTreeMap<RuleId, StoredRule>,
    pub facts: Vec<Fact>,
}

fn parse_jsonl<T: DeserializeOwned>(file: &str, text: &str) -> Result<Vec<T>, StoreError> {
    let mut items = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let item = serde_json::from_str(trimmed).map_err(|err| StoreError::JsonLine {
            file: file.to_owned(),
            line: index + 1,
            message: err.to_string(),
        })?;
        items.push(item);
    }
    Ok(items)
}

fn parse_frame(file: &str, text: &str) -> Result<Frame, StoreError> {
    if text.trim().is_empty() {
        return Ok(Frame::default());
    }
    toml::from_str(text).map_err(|err| StoreError::Toml {
        file: file.to_owned(),
        message: err.to_string(),
    })
}

impl Ontology {
    #[must_use]
    pub fn fold_name(text: &str) -> String {
        fold_name(text)
    }

    #[must_use]
    pub fn build_redirect_map(&self) -> BTreeMap<EntityId, EntityId> {
        let mut merged: BTreeMap<&EntityId, &EntityId> = BTreeMap::new();
        for entity in &self.entities {
            if let Some(target) = &entity.merged_into {
                merged.insert(&entity.id, target);
            }
        }
        if merged.is_empty() {
            return BTreeMap::new();
        }
        let mut resolved = BTreeMap::new();
        for (&source, &first_target) in &merged {
            let mut current = first_target;
            let mut visited: BTreeSet<&EntityId> = BTreeSet::new();
            visited.insert(source);
            let mut has_cycle = false;
            while let Some(&next) = merged.get(current) {
                if !visited.insert(current) {
                    has_cycle = true;
                    break;
                }
                current = next;
            }
            if !has_cycle {
                resolved.insert(source.clone(), current.clone());
            }
        }
        resolved
    }

    #[must_use]
    pub fn resolve_entity_id(&self, id: &EntityId) -> EntityId {
        let mut current = id;
        let mut visited: BTreeSet<&EntityId> = BTreeSet::new();
        while visited.insert(current) {
            let Some(entity) = self.find_raw_entity(current) else {
                return current.clone();
            };
            match &entity.merged_into {
                Some(target) => current = target,
                None => return current.clone(),
            }
        }
        id.clone()
    }

    #[must_use]
    pub fn find_raw_entity(&self, id: &EntityId) -> Option<&Entity> {
        self.entities.iter().find(|entity| &entity.id == id)
    }

    #[must_use]
    pub fn find_entity(&self, id: &EntityId) -> Option<&Entity> {
        let canonical = self.resolve_entity_id(id);
        self.find_raw_entity(&canonical)
    }

    #[must_use]
    pub fn find_named_entity(&self, name: &str) -> Option<&Entity> {
        let wanted = Self::fold_name(name);
        if wanted.is_empty() {
            return None;
        }
        let matches_name = |entity: &&Entity| {
            Self::fold_name(entity.id.read_text()) == wanted
                || entity
                    .list_names()
                    .any(|known| Self::fold_name(known) == wanted)
        };
        let matched = self
            .list_active_entities()
            .find(matches_name)
            .or_else(|| self.entities.iter().find(matches_name))?;
        self.find_entity(&matched.id)
    }

    #[must_use]
    pub fn find_exact_anchored_entity(&self, anchor: &str) -> Option<&Entity> {
        let wanted = normalize_anchor(anchor);
        if wanted.is_empty() {
            return None;
        }
        let matches_exact = |entity: &&Entity| {
            entity
                .anchors
                .iter()
                .any(|known| normalize_anchor(known) == wanted)
        };
        let matched = self
            .list_active_entities()
            .find(matches_exact)
            .or_else(|| self.entities.iter().find(matches_exact))?;
        self.find_entity(&matched.id)
    }

    #[must_use]
    pub fn find_anchored_entity(&self, anchor: &str) -> Option<&Entity> {
        let wanted = normalize_anchor(anchor);
        if wanted.is_empty() {
            return None;
        }
        let matches_exact = |entity: &&Entity| {
            entity
                .anchors
                .iter()
                .any(|known| normalize_anchor(known) == wanted)
        };
        let matched = self
            .list_active_entities()
            .find(matches_exact)
            .or_else(|| self.entities.iter().find(matches_exact))
            .or_else(|| {
                (split_anchor_file(&wanted) == wanted).then(|| {
                    let matches_file = |entity: &&Entity| {
                        entity
                            .anchors
                            .iter()
                            .any(|known| normalize_anchor(&split_anchor_file(known)) == wanted)
                    };
                    self.list_active_entities()
                        .find(matches_file)
                        .or_else(|| self.entities.iter().find(matches_file))
                })?
            })?;
        self.find_entity(&matched.id)
    }

    pub fn list_active_entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.iter().filter(|entity| !entity.is_merged())
    }

    #[must_use]
    pub fn list_kinds_of(&self, id: &EntityId) -> Vec<KindId> {
        self.find_entity(id)
            .map(|entity| entity.kinds.clone())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn find_kind_of(&self, id: &EntityId) -> Option<&KindId> {
        self.find_entity(id).and_then(|entity| entity.kinds.first())
    }

    #[must_use]
    pub fn list_expanded_kinds_of(&self, id: &EntityId) -> Vec<KindId> {
        let mut expanded = Vec::new();
        let mut queue: VecDeque<KindId> = self.list_kinds_of(id).into();
        while let Some(kind_id) = queue.pop_front() {
            if expanded.contains(&kind_id) {
                continue;
            }
            if let Some(kind) = self.kinds.iter().find(|k| k.id == kind_id)
                && let Some(parent) = &kind.parent
                && !expanded.contains(parent)
            {
                queue.push_back(parent.clone());
            }
            expanded.push(kind_id);
        }
        expanded
    }

    #[must_use]
    pub fn label_of(&self, id: &EntityId) -> String {
        self.find_entity(id)
            .map_or_else(|| id.to_string(), |entity| entity.label.clone())
    }

    #[must_use]
    pub fn list_superseded(&self) -> Vec<FactId> {
        self.facts
            .iter()
            .filter_map(|fact| fact.supersedes.clone())
            .collect()
    }

    #[must_use]
    pub fn make_frame(&self) -> Frame {
        Frame {
            kinds: self.kinds.clone(),
            relations: self.relation_schemas.clone(),
        }
    }

    #[must_use]
    pub fn list_rule_records(&self) -> Vec<RuleRecord> {
        let mut records = Vec::new();
        for stored in self.rules.values() {
            if let Some(action) = self
                .actions
                .iter()
                .map(Published::get)
                .find(|action| action.id == stored.action)
            {
                records.push(RuleRecord {
                    action: action.clone(),
                    rule: stored.rule.clone(),
                });
            }
        }
        records
    }

    #[must_use]
    pub fn check_against_frame(&self, triple: &Triple) -> FrameVerdict {
        let from_kinds = self.list_expanded_kinds_of(&triple.subject);
        let to_kinds = self.list_expanded_kinds_of(&triple.object);
        let (Some(primary_from), Some(primary_to)) = (from_kinds.first(), to_kinds.first()) else {
            return FrameVerdict::Unchecked;
        };
        let key = normalize_predicate(&triple.predicate);
        let same: Vec<&RelationSchema> = self
            .relation_schemas
            .iter()
            .filter(|schema| normalize_predicate(&schema.predicate) == key)
            .collect();
        if same.is_empty() {
            return FrameVerdict::Unchecked;
        }
        if let Some(schema) = same.iter().find(|schema| {
            schema.forbidden && from_kinds.contains(&schema.from) && to_kinds.contains(&schema.to)
        }) {
            return FrameVerdict::Forbidden {
                schema: (*schema).clone(),
            };
        }
        let allowed: Vec<&RelationSchema> = same
            .into_iter()
            .filter(|schema| !schema.forbidden)
            .collect();
        if allowed.is_empty() {
            return FrameVerdict::Unchecked;
        }
        if allowed
            .iter()
            .any(|schema| from_kinds.contains(&schema.from) && to_kinds.contains(&schema.to))
        {
            return FrameVerdict::Fits;
        }
        if let Some(schema) = allowed
            .iter()
            .find(|schema| to_kinds.contains(&schema.from) && from_kinds.contains(&schema.to))
        {
            return FrameVerdict::Reversed {
                schema: (*schema).clone(),
            };
        }
        FrameVerdict::Undefined {
            from: primary_from.clone(),
            to: primary_to.clone(),
        }
    }

    pub fn parse_texts(texts: Texts) -> Result<Self, StoreError> {
        let frame = parse_frame("frame.toml", &texts.frame)?;
        let mut kind_map: BTreeMap<KindId, Kind> = BTreeMap::new();
        for kind in frame.kinds {
            kind_map.insert(kind.id.clone(), kind);
        }
        let mut relation_map: BTreeMap<vg_model::RelationId, RelationSchema> = BTreeMap::new();
        for schema in frame.relations {
            relation_map.insert(schema.id.clone(), schema);
        }

        let mut entity_map: BTreeMap<EntityId, Entity> = BTreeMap::new();
        for entity in parse_jsonl::<Entity>("entities.jsonl", &texts.entities)? {
            entity_map.insert(entity.id.clone(), entity);
        }

        let mut fact_map: BTreeMap<FactId, Fact> = BTreeMap::new();
        for fact in parse_jsonl::<Fact>("facts.jsonl", &texts.facts)? {
            fact_map.insert(fact.id.clone(), fact);
        }

        let mut action_map: BTreeMap<ActionId, ActionDefinition> = BTreeMap::new();
        let mut rules: BTreeMap<RuleId, StoredRule> = BTreeMap::new();
        for record in parse_jsonl::<RuleRecord>("rules.jsonl", &texts.rules)? {
            action_map.insert(record.action.id.clone(), record.action);
            rules.insert(record.rule.id.clone(), StoredRule::from(&record.rule));
        }

        Ok(Self {
            kinds: kind_map.into_values().collect(),
            relation_schemas: relation_map.into_values().collect(),
            entities: entity_map.into_values().collect(),
            actions: action_map
                .into_values()
                .map(Published::wrap_original)
                .collect(),
            rules,
            facts: fact_map.into_values().collect(),
        })
    }

    pub fn parse_rules_only(rules_text: &str) -> Result<Self, StoreError> {
        Self::parse_texts(Texts {
            rules: rules_text.to_owned(),
            ..Texts::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vg_model::Source;

    fn make_evidence() -> Evidence {
        Evidence {
            source: Source::Document {
                path: "docs/a.md".into(),
            },
            quote: "test".into(),
        }
    }

    #[test]
    fn expanded_kinds_keep_primary_kind_first_and_active_entities_win_name_lookup() {
        let base = KindId::make("datastore").unwrap();
        let db = KindId::make("database").unwrap();
        let prod = KindId::make("production-database").unwrap();
        let cache = KindId::make("cache").unwrap();
        let primary = EntityId::make("primary-db").unwrap();
        let active_named = EntityId::make("active-alias").unwrap();
        let tombstone = EntityId::make("shared-name").unwrap();

        let ontology = Ontology {
            kinds: vec![
                Kind {
                    id: base.clone(),
                    label: "datastore".into(),
                    description: String::new(),
                    parent: None,
                },
                Kind {
                    id: db.clone(),
                    label: "database".into(),
                    description: String::new(),
                    parent: Some(base.clone()),
                },
                Kind {
                    id: prod.clone(),
                    label: "production-database".into(),
                    description: String::new(),
                    parent: Some(db.clone()),
                },
                Kind {
                    id: cache.clone(),
                    label: "cache".into(),
                    description: String::new(),
                    parent: None,
                },
            ],
            entities: vec![
                Entity {
                    id: tombstone,
                    label: "Shared Name".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: vec!["src/shared.rs#Item".into()],
                    evidence: make_evidence(),
                    merged_into: Some(primary.clone()),
                },
                Entity {
                    id: primary.clone(),
                    label: "Primary DB".into(),
                    aliases: Vec::new(),
                    kinds: vec![prod.clone(), cache.clone()],
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: None,
                },
                Entity {
                    id: active_named.clone(),
                    label: "Active Alias".into(),
                    aliases: vec!["Shared Name".into()],
                    kinds: Vec::new(),
                    anchors: vec!["src/shared.rs#Item".into()],
                    evidence: make_evidence(),
                    merged_into: None,
                },
            ],
            ..Ontology::default()
        };

        assert_eq!(
            ontology.list_expanded_kinds_of(&primary),
            vec![prod, cache, db, base]
        );
        assert_eq!(
            ontology.find_named_entity("Shared Name").unwrap().id,
            active_named
        );
        assert_eq!(
            ontology
                .find_anchored_entity("src/shared.rs#Item")
                .unwrap()
                .id,
            active_named
        );
    }

    #[test]
    fn lasso_merge_cycle_resolves_consistently_with_redirect_map() {
        let entry = EntityId::make("entry").unwrap();
        let loop_a = EntityId::make("loop-a").unwrap();
        let loop_b = EntityId::make("loop-b").unwrap();
        let ontology = Ontology {
            entities: vec![
                Entity {
                    id: entry.clone(),
                    label: "entry".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: Some(loop_a.clone()),
                },
                Entity {
                    id: loop_a.clone(),
                    label: "loop-a".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: Some(loop_b.clone()),
                },
                Entity {
                    id: loop_b.clone(),
                    label: "loop-b".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: Some(loop_a.clone()),
                },
            ],
            ..Ontology::default()
        };
        let redirects = ontology.build_redirect_map();
        assert!(redirects.is_empty());
        assert_eq!(ontology.resolve_entity_id(&entry), entry);
        assert_eq!(ontology.resolve_entity_id(&loop_a), loop_a);
        assert_eq!(ontology.resolve_entity_id(&loop_b), loop_b);
    }

    #[test]
    fn find_anchored_entity_falls_back_to_file_part_only_for_bare_file_targets() {
        let target = EntityId::make("ledger").unwrap();
        let exact = EntityId::make("ledger-file").unwrap();
        let merged = EntityId::make("old-ledger").unwrap();
        let ontology = Ontology {
            entities: vec![
                Entity {
                    id: merged.clone(),
                    label: "Old Ledger".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: vec!["src/legacy.ts#OldLedger".into()],
                    evidence: make_evidence(),
                    merged_into: Some(target.clone()),
                },
                Entity {
                    id: target.clone(),
                    label: "Ledger".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: vec!["src/ledger.ts#Ledger".into()],
                    evidence: make_evidence(),
                    merged_into: None,
                },
                Entity {
                    id: exact.clone(),
                    label: "Ledger File".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: vec!["src/only_exact.ts".into(), "src/ledger.ts".into()],
                    evidence: make_evidence(),
                    merged_into: None,
                },
            ],
            ..Ontology::default()
        };
        assert_eq!(
            ontology.find_anchored_entity("./src/ledger.ts").unwrap().id,
            exact
        );
        assert_eq!(
            ontology
                .find_anchored_entity("src/ledger.ts#Ledger")
                .unwrap()
                .id,
            target
        );
        assert!(
            ontology
                .find_anchored_entity("src/ledger.ts#Other")
                .is_none()
        );
        assert_eq!(
            ontology.find_anchored_entity("src/legacy.ts").unwrap().id,
            target
        );
        let without_exact = Ontology {
            entities: vec![ontology.entities[1].clone()],
            ..Ontology::default()
        };
        assert_eq!(
            without_exact
                .find_anchored_entity("./src/ledger.ts")
                .unwrap()
                .id,
            target
        );
    }

    #[test]
    fn forbidden_only_predicate_returns_unchecked_when_kinds_do_not_match() {
        let ui = KindId::make("ui").unwrap();
        let service = KindId::make("service").unwrap();
        let db = KindId::make("db").unwrap();
        let mut forbidden = RelationSchema::make("calls", &ui, &db).unwrap();
        forbidden.forbidden = true;
        let ui_entity = EntityId::make("web-ui").unwrap();
        let service_entity = EntityId::make("api-svc").unwrap();
        let db_entity = EntityId::make("main-db").unwrap();
        let ontology = Ontology {
            kinds: vec![
                Kind {
                    id: ui.clone(),
                    label: "ui".into(),
                    description: String::new(),
                    parent: None,
                },
                Kind {
                    id: service.clone(),
                    label: "service".into(),
                    description: String::new(),
                    parent: None,
                },
                Kind {
                    id: db.clone(),
                    label: "db".into(),
                    description: String::new(),
                    parent: None,
                },
            ],
            relation_schemas: vec![forbidden.clone()],
            entities: vec![
                Entity {
                    id: ui_entity.clone(),
                    label: "web-ui".into(),
                    aliases: Vec::new(),
                    kinds: vec![ui],
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: None,
                },
                Entity {
                    id: service_entity.clone(),
                    label: "api-svc".into(),
                    aliases: Vec::new(),
                    kinds: vec![service],
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: None,
                },
                Entity {
                    id: db_entity.clone(),
                    label: "main-db".into(),
                    aliases: Vec::new(),
                    kinds: vec![db],
                    anchors: Vec::new(),
                    evidence: make_evidence(),
                    merged_into: None,
                },
            ],
            ..Ontology::default()
        };
        assert_eq!(
            ontology.check_against_frame(&Triple {
                subject: ui_entity,
                predicate: "calls".into(),
                object: db_entity.clone(),
            }),
            FrameVerdict::Forbidden { schema: forbidden }
        );
        assert_eq!(
            ontology.check_against_frame(&Triple {
                subject: service_entity,
                predicate: "calls".into(),
                object: db_entity,
            }),
            FrameVerdict::Unchecked
        );
    }
}
