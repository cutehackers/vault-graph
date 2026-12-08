use std::fmt::Write as _;

use crate::vocab::{CURRENT_CALL, PARAM, REL};
use crate::{
    ActionDefinition, ActionId, Constraint, Evidence, Fact, Kind, RelationDefinition, Rule, Slug,
    Source, Term, normalize_predicate,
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
