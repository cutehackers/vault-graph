use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use vg_model::{
    Basis, CodeVerified, Entity, EntityId, Evidence, Fact, Kind, KindId, Proposal, ProposalId,
    ProposalItem, ProposalSubmission, Published, RelationSchema, Source, Triple, fold_name,
    normalize_anchor,
};
use vg_store::{FrameVerdict, Ontology, Store, format_date, read_clock};

use crate::filter::{
    RuleTester, is_code_line, is_grounded, is_heading, test_rule_on_examples, validate_rule,
};
use crate::frame::{find_frame_problem, replay_rejections};
use crate::review::log;
use crate::{BuildError, Rejected};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProposalReport {
    pub queued: Vec<(ProposalId, String)>,
    pub auto_published: Vec<(String, String)>,
    pub rejected: Vec<Rejected>,
}

fn is_relative_inside_project(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

pub(crate) fn verify_source_quote(
    project_dir: &Path,
    source_path: &str,
    quote: &str,
    forbid_code_block: bool,
) -> Result<Evidence, String> {
    let clean_path = source_path.trim();
    if clean_path.is_empty() {
        return Err("source_path is empty".to_owned());
    }
    let relative = Path::new(clean_path);
    if !is_relative_inside_project(relative) {
        return Err(format!(
            "source_path `{clean_path}` must stay inside the project folder"
        ));
    }
    let clean_quote = quote.trim();
    if clean_quote.is_empty() {
        return Err("quote is empty".to_owned());
    }
    let root = project_dir
        .canonicalize()
        .map_err(|err| format!("cannot resolve project folder: {err}"))?;
    let full = project_dir
        .join(relative)
        .canonicalize()
        .map_err(|err| format!("cannot read source `{clean_path}`: {err}"))?;
    if !full.starts_with(&root) {
        return Err(format!(
            "source_path `{clean_path}` resolves outside the project folder"
        ));
    }
    let text = std::fs::read_to_string(&full)
        .map_err(|err| format!("cannot read source `{clean_path}`: {err}"))?;
    if !is_grounded(clean_quote, &text) {
        return Err(format!("the quote is not found in `{clean_path}`"));
    }
    if is_heading(clean_quote, &text) {
        return Err("the quote is a section heading, not a sentence".to_owned());
    }
    if forbid_code_block && is_code_line(clean_quote, &text) {
        return Err("the quote is inside a fenced code block".to_owned());
    }
    Ok(Evidence {
        source: Source::Document {
            path: clean_path.to_owned(),
        },
        quote: clean_quote.to_owned(),
    })
}

fn merge_entity_into_preview(ontology: &mut Ontology, incoming: &Entity) {
    let existing_id = ontology
        .find_entity(&incoming.id)
        .or_else(|| ontology.find_named_entity(&incoming.label))
        .or_else(|| {
            incoming
                .aliases
                .iter()
                .find_map(|alias| ontology.find_named_entity(alias))
        })
        .or_else(|| {
            incoming
                .anchors
                .iter()
                .find_map(|anchor| ontology.find_exact_anchored_entity(anchor))
        })
        .map(|entity| entity.id.clone());
    let Some(existing_id) = existing_id else {
        ontology.entities.push(incoming.clone());
        return;
    };
    if let Some(target) = ontology
        .entities
        .iter_mut()
        .find(|entity| entity.id == existing_id)
    {
        for name in incoming.list_names() {
            let folded = fold_name(name);
            let known = fold_name(&target.label) == folded
                || target
                    .aliases
                    .iter()
                    .any(|alias| fold_name(alias) == folded);
            if !known {
                target.aliases.push(name.to_owned());
            }
        }
        for kind in &incoming.kinds {
            if !target.kinds.contains(kind) {
                target.kinds.push(kind.clone());
            }
        }
        for anchor in &incoming.anchors {
            let clean = normalize_anchor(anchor);
            if !clean.is_empty() && !target.anchors.contains(&clean) {
                target.anchors.push(clean);
            }
        }
    }
}

fn resolve_entity_in_preview(ontology: &Ontology, reference: &str) -> Option<EntityId> {
    ontology
        .find_named_entity(reference)
        .or_else(|| ontology.find_anchored_entity(reference))
        .map(|entity| entity.id.clone())
}

fn has_kind_parent_cycle(start: &KindId, parents: &BTreeMap<KindId, Option<KindId>>) -> bool {
    let mut visited: BTreeSet<&KindId> = BTreeSet::new();
    visited.insert(start);
    let mut cursor = parents.get(start).and_then(Option::as_ref);
    while let Some(parent) = cursor {
        if !visited.insert(parent) {
            return true;
        }
        cursor = parents.get(parent).and_then(Option::as_ref);
    }
    false
}

pub fn propose(
    store: &Store,
    project_dir: &Path,
    submission: ProposalSubmission,
    tester: &dyn RuleTester,
) -> Result<ProposalReport, BuildError> {
    let ontology = store.load()?;
    let review_config = store.read_config()?.review;
    let rejected_history = replay_rejections(store)?;
    let mut report = ProposalReport::default();

    let published_kinds: BTreeSet<KindId> =
        ontology.kinds.iter().map(|kind| kind.id.clone()).collect();
    let mut published_ontology = ontology.clone();
    let mut auto_published_any = false;
    let mut known_kinds = published_kinds.clone();
    let mut parent_graph: BTreeMap<KindId, Option<KindId>> = ontology
        .kinds
        .iter()
        .map(|kind| (kind.id.clone(), kind.parent.clone()))
        .collect();
    let mut candidate_kinds: Vec<(KindId, Option<KindId>, vg_model::ProposedKind)> = Vec::new();
    for kind in submission.kinds {
        let what = format!("kind {}", kind.label);
        let Ok(id) = KindId::make(&kind.label) else {
            report.rejected.push(Rejected {
                what,
                reason: "kind label cannot form an identifier".to_owned(),
            });
            continue;
        };
        if rejected_history.kinds.contains(id.read_text()) {
            report.rejected.push(Rejected {
                what,
                reason: "a person rejected this kind before".to_owned(),
            });
            continue;
        }
        let parsed_parent = match kind
            .parent
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(parent_name) => match KindId::make(parent_name) {
                Ok(pid) if pid == id => {
                    report.rejected.push(Rejected {
                        what,
                        reason: "a kind cannot be its own parent".to_owned(),
                    });
                    continue;
                }
                Ok(pid) => Some(pid),
                Err(_) => {
                    report.rejected.push(Rejected {
                        what,
                        reason: format!("parent kind `{parent_name}` is unknown"),
                    });
                    continue;
                }
            },
            None => None,
        };
        parent_graph.insert(id.clone(), parsed_parent.clone());
        candidate_kinds.push((id, parsed_parent, kind));
    }

    let mut remaining_kinds = candidate_kinds;
    let mut accepted_kinds: Vec<(Kind, Vec<String>)> = Vec::new();
    loop {
        let mut next_remaining = Vec::new();
        let mut progressed = false;
        for (id, parsed_parent, kind) in remaining_kinds {
            let parent_known = parsed_parent
                .as_ref()
                .is_none_or(|pid| known_kinds.contains(pid));
            if parent_known && !has_kind_parent_cycle(&id, &parent_graph) {
                known_kinds.insert(id.clone());
                accepted_kinds.push((
                    Kind {
                        id,
                        label: kind.label.trim().to_owned(),
                        description: kind.description.trim().to_owned(),
                        parent: parsed_parent,
                    },
                    kind.members,
                ));
                progressed = true;
            } else {
                next_remaining.push((id, parsed_parent, kind));
            }
        }
        remaining_kinds = next_remaining;
        if !progressed {
            break;
        }
    }
    for (id, _, kind) in remaining_kinds {
        let what = format!("kind {}", kind.label);
        let parent_name = kind.parent.as_deref().unwrap_or_default().trim();
        let reason = if has_kind_parent_cycle(&id, &parent_graph) {
            format!("parent kind `{parent_name}` creates a hierarchy cycle")
        } else {
            format!("parent kind `{parent_name}` is unknown")
        };
        report.rejected.push(Rejected { what, reason });
    }

    let mut accepted_entities: Vec<Entity> = Vec::new();
    for entity in submission.entities {
        let what = format!("entity {}", entity.label);
        let evidence =
            match verify_source_quote(project_dir, &entity.source_path, &entity.quote, false) {
                Ok(evidence) => evidence,
                Err(reason) => {
                    report.rejected.push(Rejected { what, reason });
                    continue;
                }
            };
        let Ok(id) = EntityId::make(&entity.label) else {
            report.rejected.push(Rejected {
                what,
                reason: "entity label cannot form an identifier".to_owned(),
            });
            continue;
        };
        if rejected_history.entities.contains(id.read_text()) {
            report.rejected.push(Rejected {
                what,
                reason: "a person rejected this entity before".to_owned(),
            });
            continue;
        }
        let mut kinds = Vec::new();
        let mut invalid_kind = None;
        for kind_name in &entity.kinds {
            match KindId::make(kind_name) {
                Ok(kind_id) if known_kinds.contains(&kind_id) => {
                    if !kinds.contains(&kind_id) {
                        kinds.push(kind_id);
                    }
                }
                _ => {
                    invalid_kind = Some(kind_name.clone());
                    break;
                }
            }
        }
        if let Some(missing) = invalid_kind {
            report.rejected.push(Rejected {
                what,
                reason: format!("kind `{missing}` is not defined in frame.toml or this submission"),
            });
            continue;
        }
        let mut aliases = Vec::new();
        for alias in entity.aliases {
            let clean = alias.trim().to_owned();
            if !clean.is_empty() && clean != entity.label.trim() && !aliases.contains(&clean) {
                aliases.push(clean);
            }
        }
        let mut anchors = Vec::new();
        for anchor in entity.anchors {
            let clean = normalize_anchor(&anchor);
            if !clean.is_empty() && !anchors.contains(&clean) {
                anchors.push(clean);
            }
        }
        let built = Entity {
            id,
            label: entity.label.trim().to_owned(),
            aliases,
            kinds,
            anchors,
            evidence,
            merged_into: None,
        };
        accepted_entities.push(built);
    }

    let mut preview_ontology = ontology.clone();
    for entity in &accepted_entities {
        merge_entity_into_preview(&mut preview_ontology, entity);
    }
    for (proposed_kind, member_names) in accepted_kinds {
        preview_ontology
            .kinds
            .retain(|known| known.id != proposed_kind.id);
        preview_ontology.kinds.push(proposed_kind.clone());
        let mut members = Vec::new();
        let mut examples = Vec::new();
        for member_name in &member_names {
            if let Some(entity) = preview_ontology
                .find_named_entity(member_name)
                .or_else(|| preview_ontology.find_anchored_entity(member_name))
                && !members.contains(&entity.id)
            {
                members.push(entity.id.clone());
                examples.push(entity.label.clone());
            }
        }
        let proposal_id = ProposalId::make(&format!("kind {}", proposed_kind.id))?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::Kind {
                proposed: proposed_kind,
                members,
                examples,
            },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "kind",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    for relation in submission.relations {
        let what = format!(
            "relation {} ({} -> {})",
            relation.predicate, relation.from, relation.to
        );
        let (Ok(from), Ok(to)) = (KindId::make(&relation.from), KindId::make(&relation.to)) else {
            report.rejected.push(Rejected {
                what,
                reason: "invalid from/to kind name".to_owned(),
            });
            continue;
        };
        if !known_kinds.contains(&from) || !known_kinds.contains(&to) {
            report.rejected.push(Rejected {
                what,
                reason: format!("unknown kind in `{from}` -> `{to}`"),
            });
            continue;
        }
        let Ok(mut schema) = RelationSchema::make(relation.predicate.trim(), &from, &to) else {
            report.rejected.push(Rejected {
                what,
                reason: "relation predicate cannot form an identifier".to_owned(),
            });
            continue;
        };
        if rejected_history.relations.contains(schema.id.read_text()) {
            report.rejected.push(Rejected {
                what,
                reason: "a person rejected this relation schema before".to_owned(),
            });
            continue;
        }
        schema.inverse = relation
            .inverse
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        schema.forbidden = relation.forbidden;
        schema.description = relation.description.trim().to_owned();
        preview_ontology
            .relation_schemas
            .retain(|known| known.id != schema.id);
        preview_ontology.relation_schemas.push(schema.clone());
        let proposal_id = ProposalId::make(&format!("relation {}", schema.id))?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::RelationSchema {
                schema,
                examples: Vec::new(),
                seen: 1,
            },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "relation_schema",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    for entity in accepted_entities {
        let can_auto_publish = review_config.auto_publish_grounded_entities
            && entity
                .kinds
                .iter()
                .all(|kind| published_kinds.contains(kind));
        if can_auto_publish {
            store.publish_entity(&Published::wrap_verified(
                entity.clone(),
                CodeVerified::make_by_filter(),
            ))?;
            merge_entity_into_preview(&mut published_ontology, &entity);
            log(
                store,
                "auto_published",
                "entity",
                entity.id.read_text(),
                "review_policy",
            )?;
            report
                .auto_published
                .push((entity.id.to_string(), format!("entity: {}", entity.label)));
            auto_published_any = true;
            continue;
        }
        let proposal_id = ProposalId::make(&format!("entity {}", entity.id))?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::Entity { entity },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "entity",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    for fact_draft in submission.facts {
        let statement = fact_draft.statement.trim();
        let what = format!("fact {statement}");
        if statement.is_empty() {
            report.rejected.push(Rejected {
                what: "fact".to_owned(),
                reason: "fact statement is empty".to_owned(),
            });
            continue;
        }
        let has_triple = fact_draft.subject.is_some()
            || fact_draft.predicate.is_some()
            || fact_draft.object.is_some();
        let evidence = match verify_source_quote(
            project_dir,
            &fact_draft.source_path,
            &fact_draft.quote,
            true,
        ) {
            Ok(evidence) => evidence,
            Err(reason) => {
                report.rejected.push(Rejected { what, reason });
                continue;
            }
        };
        let fact = if has_triple {
            let (Some(sub_name), Some(pred), Some(obj_name)) = (
                fact_draft.subject.as_deref(),
                fact_draft.predicate.as_deref(),
                fact_draft.object.as_deref(),
            ) else {
                report.rejected.push(Rejected {
                    what,
                    reason: "a relation fact needs subject, predicate and object".to_owned(),
                });
                continue;
            };
            let clean_pred = pred.trim();
            if clean_pred.is_empty() {
                report.rejected.push(Rejected {
                    what,
                    reason: "relation predicate is empty".to_owned(),
                });
                continue;
            }
            let (Some(subject), Some(object)) = (
                resolve_entity_in_preview(&preview_ontology, sub_name),
                resolve_entity_in_preview(&preview_ontology, obj_name),
            ) else {
                report.rejected.push(Rejected {
                    what,
                    reason: format!("unknown entity in `{sub_name}` / `{obj_name}`"),
                });
                continue;
            };
            if subject == object {
                report.rejected.push(Rejected {
                    what,
                    reason: "subject and object must be different entities".to_owned(),
                });
                continue;
            }
            let triple = Triple {
                subject,
                predicate: clean_pred.to_owned(),
                object,
            };
            if let Some((reason, _)) = find_frame_problem(&preview_ontology, &triple) {
                report.rejected.push(Rejected { what, reason });
                continue;
            }
            match Fact::make_from_triple(triple, statement.to_owned(), evidence) {
                Ok(mut built) => {
                    built.valid_from = Some(format_date(read_clock()));
                    built
                }
                Err(err) => {
                    report.rejected.push(Rejected {
                        what,
                        reason: err.to_string(),
                    });
                    continue;
                }
            }
        } else {
            match Fact::wrap_stated(statement, evidence) {
                Ok(mut built) => {
                    built.valid_from = Some(format_date(read_clock()));
                    built
                }
                Err(err) => {
                    report.rejected.push(Rejected {
                        what,
                        reason: err.to_string(),
                    });
                    continue;
                }
            }
        };
        if rejected_history.facts.contains(fact.id.read_text()) {
            report.rejected.push(Rejected {
                what,
                reason: "a person rejected this fact before".to_owned(),
            });
            continue;
        }
        preview_ontology.facts.push(fact.clone());
        let can_auto_publish = review_config.auto_publish_fitting_facts
            && fact.triple.as_ref().is_some_and(|triple| {
                published_ontology.find_entity(&triple.subject).is_some()
                    && published_ontology.find_entity(&triple.object).is_some()
                    && published_ontology.check_against_frame(triple) == FrameVerdict::Fits
            });
        if can_auto_publish {
            store.publish_fact(&Published::wrap_verified(
                fact.clone(),
                CodeVerified::make_by_filter(),
            ))?;
            published_ontology.facts.push(fact.clone());
            log(
                store,
                "auto_published",
                "fact",
                fact.id.read_text(),
                "review_policy",
            )?;
            report
                .auto_published
                .push((fact.id.to_string(), format!("fact: {}", fact.statement)));
            auto_published_any = true;
            continue;
        }
        let proposal_id = ProposalId::make(&format!("fact {}", fact.id))?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::Fact { fact },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "fact",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    let preview_gate = if submission.rules.is_empty() {
        vg_model::GateSection::default()
    } else {
        vg_reason::Reasoner::compile(
            &vg_reason::GraphReasoner,
            &preview_ontology,
            &vg_store::IntentLayer::default(),
            &[],
            &[],
            0,
        )?
        .gate
    };

    for rule_draft in submission.rules {
        let what = format!("rule {}", rule_draft.statement);
        let evidence = match verify_source_quote(
            project_dir,
            &rule_draft.source_path,
            &rule_draft.quote,
            true,
        ) {
            Ok(evidence) => evidence,
            Err(reason) => {
                report.rejected.push(Rejected { what, reason });
                continue;
            }
        };
        let checked = rule_draft
            .take_items(evidence, Basis::AgentProposed)
            .map_err(BuildError::from)
            .and_then(|(action, rule)| validate_rule(&action, &rule).map(|()| (action, rule)))
            .and_then(|(action, rule)| {
                test_rule_on_examples(tester, &preview_gate, &action, &rule)
                    .map(|()| (action, rule))
            });
        let (action, rule) = match checked {
            Ok(pair) => pair,
            Err(err) => {
                report.rejected.push(Rejected {
                    what,
                    reason: err.to_string(),
                });
                continue;
            }
        };
        let proposal_id = ProposalId::make(rule.id.read_text())?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::Rule { action, rule },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "rule",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    for merge in submission.merges {
        let what = format!("merge {} -> {}", merge.source, merge.target);
        let (Some(source), Some(target)) = (
            ontology
                .find_named_entity(&merge.source)
                .or_else(|| ontology.find_anchored_entity(&merge.source)),
            ontology
                .find_named_entity(&merge.target)
                .or_else(|| ontology.find_anchored_entity(&merge.target)),
        ) else {
            report.rejected.push(Rejected {
                what,
                reason: "both source and target entities must already exist".to_owned(),
            });
            continue;
        };
        if source.id == target.id {
            report.rejected.push(Rejected {
                what,
                reason: "source and target already resolve to the same entity".to_owned(),
            });
            continue;
        }
        let proposal_id = ProposalId::make(&format!("merge {} into {}", source.id, target.id))?;
        let proposal = Proposal {
            id: proposal_id.clone(),
            created_at: read_clock(),
            announced: false,
            item: ProposalItem::Merge {
                source: source.id.clone(),
                target: target.id.clone(),
                reason: merge.reason.trim().to_owned(),
            },
        };
        let summary = proposal.summarize();
        store.save_proposal(&proposal)?;
        log(
            store,
            "proposed",
            "merge",
            proposal_id.read_text(),
            "agent_proposed",
        )?;
        report.queued.push((proposal_id, summary));
    }

    if auto_published_any {
        vg_reason::compile_store(store)?;
    }

    Ok(report)
}
