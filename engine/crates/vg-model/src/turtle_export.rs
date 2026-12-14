use std::collections::BTreeMap;

use crate::{
    ActionDefinition, Constraint, Entity, Evidence, Fact, Frame, InferredTriple, KindId,
    RelationSchema, Rule, RuleRecord, Source, normalize_predicate,
};

const TURTLE_HEADER: &str = "@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
@prefix vg: <urn:vg:ns:> .\n";

#[must_use]
pub fn format_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04X}", control as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn format_source_kind(source: &Source) -> &'static str {
    match source {
        Source::Document { .. } => "document",
        Source::UserPrompt { .. } => "user_prompt",
        Source::Intent { .. } => "intent",
    }
}

fn format_source_value(source: &Source) -> &str {
    match source {
        Source::Document { path } => path,
        Source::UserPrompt { session_id } => session_id,
        Source::Intent { spec_id } => spec_id,
    }
}

fn append_evidence(out: &mut String, evidence: &Evidence) {
    out.push_str(&format!(
        " ;\n    vg:sourceKind {} ;\n    vg:source {} ;\n    vg:quote {}",
        format_literal(format_source_kind(&evidence.source)),
        format_literal(format_source_value(&evidence.source)),
        format_literal(&evidence.quote)
    ));
}

fn append_kind(out: &mut String, kind: &crate::Kind) {
    out.push_str(&format!(
        "\n<{}> a vg:Kind ;\n    rdfs:label {}",
        kind.id.format_iri(),
        format_literal(&kind.label)
    ));
    if !kind.description.is_empty() {
        out.push_str(&format!(
            " ;\n    vg:description {}",
            format_literal(&kind.description)
        ));
    }
    if let Some(parent) = &kind.parent {
        out.push_str(&format!(
            " ;\n    rdfs:subClassOf <{}>",
            parent.format_iri()
        ));
    }
    out.push_str(" .\n");
}

fn append_relation_schema(out: &mut String, schema: &RelationSchema) {
    out.push_str(&format!(
        "\n<{}> a vg:RelationSchema ;\n    vg:predicate {} ;\n    vg:from <{}> ;\n    vg:to <{}>",
        schema.id.format_iri(),
        format_literal(&schema.predicate),
        schema.from.format_iri(),
        schema.to.format_iri()
    ));
    if let Some(inverse) = &schema.inverse {
        out.push_str(&format!(
            " ;\n    owl:inverseOf <urn:vg:rel:{}>",
            normalize_predicate(inverse)
        ));
    }
    if schema.forbidden {
        out.push_str(" ;\n    vg:forbidden true");
    }
    if !schema.description.is_empty() {
        out.push_str(&format!(
            " ;\n    vg:description {}",
            format_literal(&schema.description)
        ));
    }
    out.push_str(" .\n");
}

fn append_entity(
    out: &mut String,
    entity: &Entity,
    kind_ancestors: &BTreeMap<KindId, Vec<KindId>>,
) {
    out.push_str(&format!(
        "\n<{}> a vg:Entity ;\n    rdfs:label {}",
        entity.id.format_iri(),
        format_literal(&entity.label)
    ));
    for alias in &entity.aliases {
        out.push_str(&format!(" ;\n    vg:alias {}", format_literal(alias)));
    }
    let mut emitted_kinds = Vec::new();
    for kind in &entity.kinds {
        if !emitted_kinds.contains(kind) {
            emitted_kinds.push(kind.clone());
        }
        if let Some(ancestors) = kind_ancestors.get(kind) {
            for ancestor in ancestors {
                if !emitted_kinds.contains(ancestor) {
                    emitted_kinds.push(ancestor.clone());
                }
            }
        }
    }
    for kind in &emitted_kinds {
        out.push_str(&format!(" ;\n    vg:kind <{}>", kind.format_iri()));
    }
    for anchor in &entity.anchors {
        out.push_str(&format!(" ;\n    vg:anchor {}", format_literal(anchor)));
    }
    if let Some(target) = &entity.merged_into {
        out.push_str(&format!(
            " ;\n    vg:mergedInto <{}> ;\n    owl:sameAs <{}>",
            target.format_iri(),
            target.format_iri()
        ));
    }
    append_evidence(out, &entity.evidence);
    out.push_str(" .\n");
}

fn append_fact(out: &mut String, fact: &Fact) {
    if let Some(triple) = &fact.triple {
        out.push_str(&format!(
            "\n<{}> <urn:vg:rel:{}> <{}> .\n",
            triple.subject.format_iri(),
            normalize_predicate(&triple.predicate),
            triple.object.format_iri()
        ));
    } else {
        out.push('\n');
    }
    out.push_str(&format!(
        "<{}> a vg:Fact ;\n    vg:statement {}",
        fact.id.format_iri(),
        format_literal(&fact.statement)
    ));
    if let Some(triple) = &fact.triple {
        out.push_str(&format!(
            " ;\n    vg:subject <{}> ;\n    vg:predicate {} ;\n    vg:object <{}>",
            triple.subject.format_iri(),
            format_literal(&triple.predicate),
            triple.object.format_iri()
        ));
    }
    if let Some(valid_from) = &fact.valid_from {
        out.push_str(&format!(
            " ;\n    vg:validFrom {}",
            format_literal(valid_from)
        ));
    }
    if let Some(supersedes) = &fact.supersedes {
        out.push_str(&format!(
            " ;\n    vg:supersedes <{}>",
            supersedes.format_iri()
        ));
    }
    if fact.confirmed {
        out.push_str(" ;\n    vg:confirmed true");
    }
    append_evidence(out, &fact.evidence);
    out.push_str(" .\n");
}

fn append_action(out: &mut String, action: &ActionDefinition) {
    out.push_str(&format!(
        "\n<{}> a vg:Action ;\n    rdfs:label {} ;\n    vg:tool {} ;\n    vg:field {} ;\n    vg:pattern {}",
        action.id.format_iri(),
        format_literal(&action.label),
        format_literal(&action.tool),
        format_literal(&action.field),
        format_literal(&action.pattern)
    ));
    if action.anywhere {
        out.push_str(" ;\n    vg:anywhere true");
    }
    for exception in &action.exceptions {
        out.push_str(&format!(
            " ;\n    vg:exception {}",
            format_literal(exception)
        ));
    }
    out.push_str(" .\n");
}

fn append_rule(out: &mut String, rule: &Rule) {
    out.push_str(&format!(
        "\n<{}> a vg:Rule ;\n    vg:statement {} ;\n    vg:targetAction <{}> ;\n    vg:basis {}",
        rule.id.format_iri(),
        format_literal(&rule.statement),
        rule.action.format_iri(),
        format_literal(rule.basis.read_text())
    ));
    match &rule.constraint {
        Constraint::Never => {
            out.push_str(" ;\n    vg:constraint \"never\"");
        }
        Constraint::ParamNotIn { param, values } => {
            out.push_str(&format!(
                " ;\n    vg:constraint \"param_not_in\" ;\n    vg:param {}",
                format_literal(param)
            ));
            for value in values {
                out.push_str(&format!(" ;\n    vg:value {}", format_literal(value)));
            }
        }
        Constraint::ParamIn { param, values } => {
            out.push_str(&format!(
                " ;\n    vg:constraint \"param_in\" ;\n    vg:param {}",
                format_literal(param)
            ));
            for value in values {
                out.push_str(&format!(" ;\n    vg:value {}", format_literal(value)));
            }
        }
        Constraint::ParamIsKind { param, kinds } => {
            out.push_str(&format!(
                " ;\n    vg:constraint \"param_is_kind\" ;\n    vg:param {}",
                format_literal(param)
            ));
            for kind in kinds {
                out.push_str(&format!(" ;\n    vg:kind <{}>", kind.format_iri()));
            }
        }
        Constraint::ParamHasRelation {
            param,
            predicate,
            target,
        } => {
            out.push_str(&format!(
                " ;\n    vg:constraint \"param_has_relation\" ;\n    vg:param {} ;\n    vg:predicate {} ;\n    vg:target <{}>",
                format_literal(param),
                format_literal(predicate),
                target.format_iri()
            ));
        }
    }
    if !rule.alternative.is_empty() {
        out.push_str(&format!(
            " ;\n    vg:alternative {}",
            format_literal(&rule.alternative)
        ));
    }
    append_evidence(out, &rule.evidence);
    out.push_str(" .\n");
}

#[must_use]
pub fn export_turtle(
    frame: &Frame,
    entities: &[Entity],
    facts: &[Fact],
    rules: &[RuleRecord],
    inferred_triples: &[InferredTriple],
    kind_ancestors: &BTreeMap<KindId, Vec<KindId>>,
) -> String {
    let mut out = String::from(TURTLE_HEADER);
    for kind in &frame.kinds {
        append_kind(&mut out, kind);
    }
    for schema in &frame.relations {
        append_relation_schema(&mut out, schema);
    }
    for entity in entities {
        append_entity(&mut out, entity, kind_ancestors);
    }
    for fact in facts {
        append_fact(&mut out, fact);
    }
    let mut emitted_actions = Vec::new();
    for record in rules {
        if !emitted_actions.contains(&record.action.id) {
            emitted_actions.push(record.action.id.clone());
            append_action(&mut out, &record.action);
        }
        append_rule(&mut out, &record.rule);
    }
    for triple in inferred_triples {
        out.push_str(&format!(
            "\n<{}> <urn:vg:rel:{}> <{}> .\n",
            triple.subject.format_iri(),
            normalize_predicate(&triple.predicate),
            triple.object.format_iri()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityId, FactId, Kind, Triple};

    #[test]
    fn exports_kinds_entities_facts_and_inferred_triples_as_turtle() {
        let db = KindId::make("database").unwrap();
        let prod_db = KindId::make("production-database").unwrap();
        let frame = Frame {
            kinds: vec![
                Kind {
                    id: db.clone(),
                    label: "database".into(),
                    description: "A data store".into(),
                    parent: None,
                },
                Kind {
                    id: prod_db.clone(),
                    label: "production database".into(),
                    description: "A live database".into(),
                    parent: Some(db.clone()),
                },
            ],
            relations: Vec::new(),
        };
        let billing_db = EntityId::make("billing-db").unwrap();
        let old_db = EntityId::make("legacy-billing-db").unwrap();
        let entity = Entity {
            id: billing_db.clone(),
            label: "billing-db".into(),
            aliases: vec!["결제 DB".into()],
            kinds: vec![prod_db.clone()],
            anchors: vec!["src/db.rs#BillingDb".into()],
            evidence: Evidence {
                source: Source::Document {
                    path: "docs/arch.md".into(),
                },
                quote: "billing-db is a production database.".into(),
            },
            merged_into: None,
        };
        let tombstone = Entity {
            id: old_db.clone(),
            label: "legacy-billing-db".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: entity.evidence.clone(),
            merged_into: Some(billing_db.clone()),
        };
        let mut ancestors = BTreeMap::new();
        ancestors.insert(prod_db, vec![db]);
        let inferred = vec![InferredTriple {
            subject: billing_db.clone(),
            predicate: "used_by".into(),
            object: old_db,
            derived_from: FactId::make("f1").unwrap(),
            via_inverse: true,
        }];
        let fact = Fact {
            id: FactId::make("f1").unwrap(),
            statement: "legacy-billing-db uses billing-db".into(),
            evidence: entity.evidence.clone(),
            triple: Some(Triple {
                subject: EntityId::make("legacy-billing-db").unwrap(),
                predicate: "uses".into(),
                object: billing_db,
            }),
            valid_from: None,
            supersedes: None,
            confirmed: false,
        };
        let turtle = export_turtle(
            &frame,
            &[entity, tombstone],
            &[fact],
            &[],
            &inferred,
            &ancestors,
        );
        assert!(turtle.contains("@prefix vg: <urn:vg:ns:> ."));
        assert!(turtle.contains("rdfs:subClassOf <urn:vg:kind:database>"));
        assert!(turtle.contains("vg:kind <urn:vg:kind:database>"));
        assert!(turtle.contains("vg:anchor \"src/db.rs#BillingDb\""));
        assert!(turtle.contains("vg:mergedInto <urn:vg:entity:billing-db>"));
        assert!(turtle.contains(
            "<urn:vg:entity:billing-db> <urn:vg:rel:used-by> <urn:vg:entity:legacy-billing-db> ."
        ));
        assert_eq!(format_literal("a\u{0008}\u{000c}b"), "\"a\\u0008\\u000Cb\"");
    }
}
