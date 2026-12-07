//! Pure functions that render items as Turtle and SHACL text.
//!
//! Every block assumes the prefixes of [`crate::vocab::HEADER`].

use std::fmt::Write as _;

use crate::vocab::{CURRENT_CALL, PARAM, REL};
use crate::{ActionDef, ActionId, Concept, Constraint, Evidence, Fact, Relation, Rule, Slug};

/// Writes a string as a Turtle literal with escapes.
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
    let _ = write!(
        out,
        " ;\n    vg:source {} ;\n    vg:quote {}",
        literal(&evidence.source.label()),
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

/// Renders a concept.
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
    evidence_lines(&mut out, &concept.evidence);
    out.push_str(" .\n");
    out
}

/// Renders a relation as a direct triple plus a node that carries the evidence.
#[must_use]
pub fn relation(relation: &Relation) -> String {
    let predicate = Slug::new(&relation.predicate)
        .map_or_else(|_| "related".to_owned(), |slug| slug.as_str().to_owned());
    let mut out = format!(
        "<{s}> <{REL}{predicate}> <{o}> .\n[] a vg:Relation ;\n    vg:subject <{s}> ;\n    vg:predicate {p} ;\n    vg:object <{o}>",
        s = relation.subject.iri(),
        o = relation.object.iri(),
        p = literal(&relation.predicate),
    );
    evidence_lines(&mut out, &relation.evidence);
    out.push_str(" .\n");
    out
}

/// Renders a fact.
#[must_use]
pub fn fact(fact: &Fact) -> String {
    let mut out = format!(
        "<{}> a vg:Fact ;\n    vg:statement {}",
        fact.id.iri(),
        literal(&fact.statement)
    );
    evidence_lines(&mut out, &fact.evidence);
    out.push_str(" .\n");
    out
}

/// Renders an action definition.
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

/// Renders a rule as a SHACL node shape with vg annotations.
///
/// Every constraint is expressed at the node level, so a violation always
/// reports the rule itself as its source shape.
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
    // The JSON form lets the engine read the rule back for editing.
    let definition = serde_json::to_string(rule).unwrap_or_default();
    let _ = write!(out, " ;\n    vg:definition {}", literal(&definition));
    let _ = write!(
        out,
        " ;\n    sh:targetClass <{target}> ;\n    sh:message {} ;\n    {body} .\n",
        literal(&rule.statement)
    );
    out
}

/// Renders the node that stands for the tool call being checked.
///
/// `actions` are the action definitions the call matched. `params` are the
/// named groups that took part in a match, with their values.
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
