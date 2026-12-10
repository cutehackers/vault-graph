use std::fmt::Write as _;

use crate::vocab::{CURRENT_CALL, PARAM, REL};
use crate::{
    ActionDefinition, ActionId, Constraint, Evidence, Fact, IntentId, Kind, RelationDefinition,
    Rule, Slug, Source, SpecBlock, SpecExport, Term, normalize_predicate,
};

#[must_use]
pub fn write_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn write_evidence_lines(out: &mut String, evidence: &Evidence) {
    let (kind, origin) = match &evidence.source {
        Source::Document { path } => ("document", path),
        Source::UserPrompt { session_id } => ("user_prompt", session_id),
    };
    let _ = write!(
        out,
        " ;\n    vg:sourceKind {} ;\n    vg:source {} ;\n    vg:quote {}",
        write_literal(kind),
        write_literal(origin),
        write_literal(&evidence.quote)
    );
}

fn make_param_iri(param: &str) -> String {
    let tail =
        Slug::make(param).map_or_else(|_| "unnamed".to_owned(), |slug| slug.read_text().to_owned());
    format!("<{PARAM}{tail}>")
}

fn format_value_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| write_literal(value)).collect();
    format!("( {} )", items.join(" "))
}

#[must_use]
pub fn write_term(term: &Term) -> String {
    let mut out = format!(
        "<{}> a vg:Term ;\n    rdfs:label {}",
        term.id.format_iri(),
        write_literal(&term.label)
    );
    for alias in &term.aliases {
        let _ = write!(out, " ;\n    vg:alias {}", write_literal(alias));
    }
    if let Some(parent) = &term.parent {
        let _ = write!(out, " ;\n    rdfs:subClassOf <{}>", parent.format_iri());
    }
    if let Some(kind) = &term.kind {
        let _ = write!(out, " ;\n    vg:kind <{}>", kind.format_iri());
    }
    write_evidence_lines(&mut out, &term.evidence);
    out.push_str(" .\n");
    out
}

#[must_use]
pub fn write_kind(kind: &Kind) -> String {
    format!(
        "<{}> a vg:Kind ;\n    rdfs:label {} ;\n    vg:description {} .\n",
        kind.id.format_iri(),
        write_literal(&kind.label),
        write_literal(&kind.description)
    )
}

#[must_use]
pub fn write_relation_definition(definition: &RelationDefinition) -> String {
    let description = if definition.description.is_empty() {
        String::new()
    } else {
        format!(
            " ;\n    vg:description {}",
            write_literal(&definition.description)
        )
    };
    format!(
        "<{}> a vg:RelationDefinition ;\n    vg:predicate {} ;\n    vg:from <{}> ;\n    vg:to <{}>{description} .\n",
        definition.id.format_iri(),
        write_literal(&definition.predicate),
        definition.from.format_iri(),
        definition.to.format_iri()
    )
}

#[must_use]
pub fn write_fact(fact: &Fact) -> String {
    let mut out = String::new();
    if let Some(triple) = &fact.triple {
        let _ = writeln!(
            out,
            "<{}> <{REL}{}> <{}> .",
            triple.subject.format_iri(),
            normalize_predicate(&triple.predicate),
            triple.object.format_iri()
        );
    }
    let _ = write!(
        out,
        "<{}> a vg:Fact ;\n    vg:statement {}",
        fact.id.format_iri(),
        write_literal(&fact.statement)
    );
    if let Some(triple) = &fact.triple {
        let _ = write!(
            out,
            " ;\n    vg:subject <{}> ;\n    vg:predicate {} ;\n    vg:object <{}>",
            triple.subject.format_iri(),
            write_literal(&triple.predicate),
            triple.object.format_iri()
        );
    }
    if let Some(date) = &fact.valid_from {
        let _ = write!(out, " ;\n    vg:validFrom {}", write_literal(date));
    }
    if let Some(old) = &fact.supersedes {
        let _ = write!(out, " ;\n    vg:supersedes <{}>", old.format_iri());
    }
    if fact.confirmed {
        out.push_str(" ;\n    vg:confirmed \"true\"");
    }
    write_evidence_lines(&mut out, &fact.evidence);
    out.push_str(" .\n");
    out
}

#[must_use]
pub fn write_action(action: &ActionDefinition) -> String {
    let mut exceptions = String::new();
    for exception in &action.exceptions {
        exceptions.push_str(&format!(
            " ;\n    vg:exception {}",
            write_literal(exception)
        ));
    }
    format!(
        "<{}> a vg:Action ;\n    rdfs:label {} ;\n    vg:tool {} ;\n    vg:field {} ;\n    vg:pattern {}{}{exceptions} .\n",
        action.id.format_iri(),
        write_literal(&action.label),
        write_literal(&action.tool),
        write_literal(&action.field),
        write_literal(&action.pattern),
        if action.anywhere {
            " ;\n    vg:anywhere \"true\""
        } else {
            ""
        },
    )
}

#[must_use]
pub fn write_rule(rule: &Rule) -> String {
    let target = rule.action.format_iri();
    let body = match &rule.constraint {
        Constraint::Never => format!("sh:not [ sh:class <{target}> ]"),
        Constraint::ParamNotIn { param, values } => format!(
            "sh:not [ sh:property [ sh:path {} ; sh:minCount 1 ; sh:in {} ] ]",
            make_param_iri(param),
            format_value_list(values)
        ),
        Constraint::ParamIn { param, values } => format!(
            "sh:node [ sh:property [ sh:path {} ; sh:in {} ] ]",
            make_param_iri(param),
            format_value_list(values)
        ),
    };
    let mut out = format!(
        "<{}> a sh:NodeShape, vg:Rule ;\n    vg:statement {} ;\n    vg:basis {}",
        rule.id.format_iri(),
        write_literal(&rule.statement),
        write_literal(rule.basis.read_text()),
    );
    write_evidence_lines(&mut out, &rule.evidence);
    if !rule.blocked_example.is_empty() {
        let _ = write!(
            out,
            " ;\n    vg:blockedExample {}",
            write_literal(&rule.blocked_example)
        );
    }
    if !rule.allowed_example.is_empty() {
        let _ = write!(
            out,
            " ;\n    vg:allowedExample {}",
            write_literal(&rule.allowed_example)
        );
    }
    if !rule.alternative.is_empty() {
        let _ = write!(
            out,
            " ;\n    vg:alternative {}",
            write_literal(&rule.alternative)
        );
    }
    let definition = serde_json::to_string(rule).unwrap_or_default();
    let _ = write!(out, " ;\n    vg:definition {}", write_literal(&definition));
    let _ = write!(
        out,
        " ;\n    sh:targetClass <{target}> ;\n    sh:message {} ;\n    {body} .\n",
        write_literal(&rule.statement)
    );
    out
}

#[must_use]
pub fn resolve_intent_reference(spec: &str, reference: &str) -> Option<IntentId> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    let (owner, block) = reference
        .split_once(':')
        .map_or((spec, reference), |(owner, block)| {
            (owner.trim(), block.trim())
        });
    if owner.is_empty() || block.is_empty() {
        return None;
    }
    IntentId::make(owner, block).ok()
}

#[must_use]
pub fn split_intent_references(spec: &str, value: &str) -> Vec<IntentId> {
    value
        .split(',')
        .filter_map(|reference| resolve_intent_reference(spec, reference))
        .collect()
}

fn find_intent_link(name: &str) -> Option<&'static str> {
    match name {
        "basis" => Some("vg:basedOn"),
        "depends" => Some("vg:dependsOn"),
        "covers" => Some("vg:covers"),
        "decides" => Some("vg:decides"),
        "replaces" => Some("vg:supersedes"),
        _ => None,
    }
}

#[must_use]
pub fn write_intent_item(export: &SpecExport, block: &SpecBlock) -> Option<String> {
    let id = IntentId::make(&export.spec, &block.id).ok()?;
    let mut out = format!(
        "<{}> a vg:IntentItem ;\n    vg:spec {} ;\n    vg:blockId {} ;\n    vg:blockKind {} ;\n    rdfs:label {} ;\n    vg:sourceFile {} ;\n    vg:line {} ;\n    vg:hash {} ;\n    vg:text {}",
        id.format_iri(),
        write_literal(&export.spec),
        write_literal(&block.id),
        write_literal(&block.kind.to_string()),
        write_literal(&block.title),
        write_literal(&block.file),
        block.line,
        write_literal(&block.hash),
        write_literal(&block.text)
    );
    let mut rest = Vec::new();
    for field in &block.fields {
        if let Some(predicate) = find_intent_link(&field.name) {
            for target in split_intent_references(&export.spec, &field.value) {
                let _ = write!(out, " ;\n    {predicate} <{}>", target.format_iri());
            }
        } else if field.name == "at" {
            for place in field.value.split(',').map(str::trim) {
                if !place.is_empty() {
                    let _ = write!(out, " ;\n    vg:at {}", write_literal(place));
                }
            }
        } else {
            rest.push(format!(
                "\n        [ vg:name {} ; vg:value {} ]",
                write_literal(&field.name),
                write_literal(&field.value)
            ));
        }
    }
    if !rest.is_empty() {
        let _ = write!(out, " ;\n    vg:fields ({}\n    )", rest.concat());
    }
    out.push_str(" .\n");
    Some(out)
}

#[must_use]
pub fn write_work_record(export: &SpecExport, ordinal: usize) -> Option<String> {
    let record = export.work.get(ordinal)?;
    let id = export.make_work_id(ordinal).ok()?;
    let mut out = format!(
        "<{}> a vg:WorkRecord ;\n    vg:spec {}",
        id.format_iri(),
        write_literal(&export.spec)
    );
    for item in &record.items {
        if let Ok(target) = IntentId::make(&export.spec, item) {
            let _ = write!(out, " ;\n    vg:implements <{}>", target.format_iri());
        }
    }
    for file in &record.files {
        let _ = write!(out, " ;\n    vg:changesFile {}", write_literal(file));
    }
    out.push_str(" .\n");
    Some(out)
}

#[must_use]
pub fn call(actions: &[ActionId], params: &[(String, String)]) -> String {
    let mut out = String::new();
    for action in actions {
        let _ = writeln!(out, "<{CURRENT_CALL}> a <{}> .", action.format_iri());
    }
    for (name, value) in params {
        let _ = writeln!(
            out,
            "<{CURRENT_CALL}> {} {} .",
            make_param_iri(name),
            write_literal(value)
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Basis, RuleId, Source};

    fn make_intent_export() -> SpecExport {
        SpecExport {
            format: 1,
            spec: "2026-12-09-refund".into(),
            file: "docs/specs/2026-12-09-refund/spec.html".into(),
            work: Vec::new(),
            blocks: vec![SpecBlock {
                id: "M12".into(),
                kind: crate::BlockKind::M,
                title: "Refund runs on \"queue\"".into(),
                text: "line one\nline two".into(),
                file: "docs/specs/2026-12-09-refund/research/today.md".into(),
                line: 40,
                hash: "0a1b2c3d".into(),
                fields: [
                    ("from", "Refund"),
                    ("basis", "D1, 2026-12-01-old:D3"),
                    ("rel", "runsOn"),
                    ("replaces", "M2"),
                    ("at", "src/refund.rs#refund, missing/file.rs:3-9@abc"),
                    ("to", "Queue"),
                ]
                .into_iter()
                .enumerate()
                .map(|(at, (name, value))| crate::SpecField {
                    name: name.into(),
                    value: value.into(),
                    line: 41 + u32::try_from(at).unwrap(),
                })
                .collect(),
            }],
        }
    }

    #[test]
    fn intent_item_keeps_the_source_place_and_links() {
        let export = make_intent_export();
        let text = write_intent_item(&export, &export.blocks[0]).unwrap();
        assert!(text.starts_with("<urn:vg:intent:2026-12-09-refund-m12> a vg:IntentItem ;\n"));
        assert!(text.contains("vg:spec \"2026-12-09-refund\""));
        assert!(text.contains("vg:blockId \"M12\""));
        assert!(text.contains("vg:blockKind \"M\""));
        assert!(text.contains("rdfs:label \"Refund runs on \\\"queue\\\"\""));
        assert!(text.contains("vg:sourceFile \"docs/specs/2026-12-09-refund/research/today.md\""));
        assert!(text.contains("vg:line 40 ;"));
        assert!(text.contains("vg:hash \"0a1b2c3d\""));
        assert!(text.contains("vg:text \"line one\\nline two\""));
        assert!(text.contains("vg:basedOn <urn:vg:intent:2026-12-09-refund-d1>"));
        assert!(text.contains("vg:basedOn <urn:vg:intent:2026-12-01-old-d3>"));
        assert!(text.contains("vg:supersedes <urn:vg:intent:2026-12-09-refund-m2>"));
        assert!(text.contains("vg:at \"src/refund.rs#refund\""));
        assert!(text.contains("vg:at \"missing/file.rs:3-9@abc\""));
        let from = text.find("vg:name \"from\"").unwrap();
        let rel = text.find("vg:name \"rel\"").unwrap();
        let to = text.find("vg:name \"to\"").unwrap();
        assert!(from < rel && rel < to);
        assert!(!text.contains("vg:name \"basis\""));
        assert!(!text.contains("vg:name \"at\""));
        assert!(text.ends_with(" .\n"));
    }

    #[test]
    fn intent_reference_resolves_in_its_own_spec_or_the_named_one() {
        let own = resolve_intent_reference("2026-12-09-refund", " D4 ").unwrap();
        assert_eq!(own.format_iri(), "urn:vg:intent:2026-12-09-refund-d4");
        let other = resolve_intent_reference("2026-12-09-refund", "2026-12-01-old:D3").unwrap();
        assert_eq!(other.format_iri(), "urn:vg:intent:2026-12-01-old-d3");
        assert_eq!(resolve_intent_reference("2026-12-09-refund", " "), None);
        assert_eq!(
            split_intent_references("2026-12-09-refund", "D1, ,I2").len(),
            2
        );
    }

    #[test]
    fn literal_escapes_quotes_and_newlines() {
        assert_eq!(write_literal("a \"b\"\n\\"), "\"a \\\"b\\\"\\n\\\\\"");
    }

    #[test]
    fn rule_names_its_target_and_constraint() {
        let rule = Rule {
            id: RuleId::make("no force push to main").unwrap(),
            statement: "Never force push to main".into(),
            action: ActionId::make("git force push").unwrap(),
            constraint: Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
            evidence: Evidence {
                source: Source::Document {
                    path: "a.md".into(),
                },
                quote: "q".into(),
            },
            basis: Basis::ModelExtracted,
            blocked_example: String::new(),
            allowed_example: String::new(),
            also_allowed: Vec::new(),
            alternative: String::new(),
        };
        let text = super::write_rule(&rule);
        assert!(text.contains("sh:targetClass <urn:vg:action:git-force-push>"));
        assert!(text.contains("sh:path <urn:vg:param:branch>"));
        assert!(text.contains("sh:in ( \"main\" )"));
    }
}
