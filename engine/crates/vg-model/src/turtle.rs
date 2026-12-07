use std::fmt::Write as _;

use crate::vocab::{CURRENT_CALL, PARAM, REL};
use crate::{
    ActionDef, ActionId, Concept, Constraint, Evidence, Fact, Kind, RelationDef, Rule, Slug,
    Source, predicate_key,
};

#[must_use]
pub fn literal(text: &str) -> String {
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

fn evidence_lines(out: &mut String, evidence: &Evidence) {
    let (kind, origin) = match &evidence.source {
        Source::Document { path } => ("document", path),
        Source::UserPrompt { session_id } => ("user_prompt", session_id),
    };
    let _ = write!(
        out,
        " ;\n    vg:sourceKind {} ;\n    vg:source {} ;\n    vg:quote {}",
        literal(kind),
        literal(origin),
        literal(&evidence.quote)
    );
}

fn param_iri(param: &str) -> String {
    let tail =
        Slug::new(param).map_or_else(|_| "unnamed".to_owned(), |slug| slug.as_str().to_owned());
    format!("<{PARAM}{tail}>")
}

fn value_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| literal(value)).collect();
    format!("( {} )", items.join(" "))
}

#[must_use]
pub fn concept(concept: &Concept) -> String {
    let mut out = format!(
        "<{}> a vg:Concept ;\n    rdfs:label {}",
        concept.id.iri(),
        literal(&concept.label)
    );
    for alias in &concept.aliases {
        let _ = write!(out, " ;\n    vg:alias {}", literal(alias));
    }
    if let Some(parent) = &concept.parent {
        let _ = write!(out, " ;\n    rdfs:subClassOf <{}>", parent.iri());
    }
    if let Some(kind) = &concept.kind {
        let _ = write!(out, " ;\n    vg:kind <{}>", kind.iri());
    }
    evidence_lines(&mut out, &concept.evidence);
    out.push_str(" .\n");
    out
}

#[must_use]
pub fn kind(kind: &Kind) -> String {
    format!(
        "<{}> a vg:Kind ;\n    rdfs:label {} ;\n    vg:description {} .\n",
        kind.id.iri(),
        literal(&kind.label),
        literal(&kind.description)
    )
}

#[must_use]
pub fn relation_def(definition: &RelationDef) -> String {
    format!(
        "<{}> a vg:RelationDef ;\n    vg:predicate {} ;\n    vg:from <{}> ;\n    vg:to <{}> .\n",
        definition.id.iri(),
        literal(&definition.predicate),
        definition.from.iri(),
        definition.to.iri()
    )
}

#[must_use]
pub fn fact(fact: &Fact) -> String {
    let mut out = String::new();
    if let Some(triple) = &fact.triple {
        let _ = writeln!(
            out,
            "<{}> <{REL}{}> <{}> .",
            triple.subject.iri(),
            predicate_key(&triple.predicate),
            triple.object.iri()
        );
    }
    let _ = write!(
        out,
        "<{}> a vg:Fact ;\n    vg:statement {}",
        fact.id.iri(),
        literal(&fact.statement)
    );
    if let Some(triple) = &fact.triple {
        let _ = write!(
            out,
            " ;\n    vg:subject <{}> ;\n    vg:predicate {} ;\n    vg:object <{}>",
            triple.subject.iri(),
            literal(&triple.predicate),
            triple.object.iri()
        );
    }
    if let Some(date) = &fact.valid_from {
        let _ = write!(out, " ;\n    vg:validFrom {}", literal(date));
    }
    if let Some(old) = &fact.supersedes {
        let _ = write!(out, " ;\n    vg:supersedes <{}>", old.iri());
    }
    if fact.confirmed {
        out.push_str(" ;\n    vg:confirmed \"true\"");
    }
    evidence_lines(&mut out, &fact.evidence);
    out.push_str(" .\n");
    out
}

#[must_use]
pub fn action(action: &ActionDef) -> String {
    format!(
        "<{}> a vg:Action ;\n    rdfs:label {} ;\n    vg:tool {} ;\n    vg:field {} ;\n    vg:pattern {}{} .\n",
        action.id.iri(),
        literal(&action.label),
        literal(&action.tool),
        literal(&action.field),
        literal(&action.pattern),
        if action.anywhere {
            " ;\n    vg:anywhere \"true\""
        } else {
            ""
        },
    )
}

#[must_use]
pub fn rule(rule: &Rule) -> String {
    let target = rule.action.iri();
    let body = match &rule.constraint {
        Constraint::Never => format!("sh:not [ sh:class <{target}> ]"),
        Constraint::ParamNotIn { param, values } => format!(
            "sh:not [ sh:property [ sh:path {} ; sh:minCount 1 ; sh:in {} ] ]",
            param_iri(param),
            value_list(values)
        ),
        Constraint::ParamIn { param, values } => format!(
            "sh:node [ sh:property [ sh:path {} ; sh:in {} ] ]",
            param_iri(param),
            value_list(values)
        ),
    };
    let mut out = format!(
        "<{}> a sh:NodeShape, vg:Rule ;\n    vg:statement {} ;\n    vg:basis {}",
        rule.id.iri(),
        literal(&rule.statement),
        literal(rule.basis.as_str()),
    );
    evidence_lines(&mut out, &rule.evidence);
    if !rule.blocked_example.is_empty() {
        let _ = write!(
            out,
            " ;\n    vg:blockedExample {}",
            literal(&rule.blocked_example)
        );
    }
    if !rule.allowed_example.is_empty() {
        let _ = write!(
            out,
            " ;\n    vg:allowedExample {}",
            literal(&rule.allowed_example)
        );
    }
    if !rule.alternative.is_empty() {
        let _ = write!(out, " ;\n    vg:alternative {}", literal(&rule.alternative));
    }
    let definition = serde_json::to_string(rule).unwrap_or_default();
    let _ = write!(out, " ;\n    vg:definition {}", literal(&definition));
    let _ = write!(
        out,
        " ;\n    sh:targetClass <{target}> ;\n    sh:message {} ;\n    {body} .\n",
        literal(&rule.statement)
    );
    out
}

#[must_use]
pub fn call(actions: &[ActionId], params: &[(String, String)]) -> String {
    let mut out = String::new();
    for action in actions {
        let _ = writeln!(out, "<{CURRENT_CALL}> a <{}> .", action.iri());
    }
    for (name, value) in params {
        let _ = writeln!(
            out,
            "<{CURRENT_CALL}> {} {} .",
            param_iri(name),
            literal(value)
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
        assert_eq!(literal("a \"b\"\n\\"), "\"a \\\"b\\\"\\n\\\\\"");
    }

    #[test]
    fn rule_names_its_target_and_constraint() {
        let rule = Rule {
            id: RuleId::new("no force push to main").unwrap(),
            statement: "Never force push to main".into(),
            action: ActionId::new("git force push").unwrap(),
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
        let text = super::rule(&rule);
        assert!(text.contains("sh:targetClass <urn:vg:action:git-force-push>"));
        assert!(text.contains("sh:path <urn:vg:param:branch>"));
        assert!(text.contains("sh:in ( \"main\" )"));
    }
}
