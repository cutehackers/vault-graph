use std::collections::BTreeMap;

use oxrdf::{NamedOrBlankNode, Term};
use oxttl::TurtleParser;
use vg_model::{
    ActionDef, ActionId, ConceptId, Evidence, FactId, Published, Rule, RuleId, Source, vocab,
};

use crate::StoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConceptInfo {
    pub id: ConceptId,
    pub label: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleInfo {
    pub id: RuleId,
    pub statement: String,
    pub action: Option<ActionId>,
    pub evidence: Option<Evidence>,
    pub alternative: Option<String>,
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactInfo {
    pub id: FactId,
    pub statement: String,
}

#[derive(Debug, Clone, Default)]
pub struct Ontology {
    pub terms_ttl: String,
    pub actions_ttl: String,
    pub rules_ttl: String,
    pub facts_ttl: String,
    pub inferred_ttl: String,
    pub concepts: Vec<ConceptInfo>,
    pub actions: Vec<Published<ActionDef>>,
    pub rules: BTreeMap<RuleId, RuleInfo>,
    pub facts: Vec<FactInfo>,
}

type Properties = BTreeMap<String, BTreeMap<String, Vec<String>>>;

fn properties(file: &str, text: &str) -> Result<Properties, StoreError> {
    let mut out = Properties::new();
    for triple in TurtleParser::new().for_reader(text.as_bytes()) {
        let triple = triple.map_err(|err| StoreError::Turtle {
            file: file.to_owned(),
            message: err.to_string(),
        })?;
        let NamedOrBlankNode::NamedNode(subject) = &triple.subject else {
            continue;
        };
        let value = match &triple.object {
            Term::NamedNode(node) => node.as_str().to_owned(),
            Term::Literal(literal) => literal.value().to_owned(),
            _ => continue,
        };
        out.entry(subject.as_str().to_owned())
            .or_default()
            .entry(triple.predicate.as_str().to_owned())
            .or_default()
            .push(value);
    }
    Ok(out)
}

fn first(props: &BTreeMap<String, Vec<String>>, predicate: &str) -> Option<String> {
    props
        .get(predicate)
        .and_then(|values| values.first())
        .cloned()
}

fn is_a(props: &BTreeMap<String, Vec<String>>, class: &str) -> bool {
    props
        .get(vocab::RDF_TYPE)
        .is_some_and(|types| types.iter().any(|t| t == class))
}

impl Ontology {
    pub fn from_texts(
        terms_ttl: String,
        actions_ttl: String,
        rules_ttl: String,
        facts_ttl: String,
        inferred_ttl: String,
    ) -> Result<Self, StoreError> {
        let mut concepts = Vec::new();
        for (subject, props) in properties("terms.ttl", &terms_ttl)? {
            if !is_a(&props, vocab::CONCEPT) {
                continue;
            }
            let Some(id) = ConceptId::from_iri(&subject) else {
                continue;
            };
            concepts.push(ConceptInfo {
                label: first(&props, vocab::RDFS_LABEL).unwrap_or_else(|| id.as_str().to_owned()),
                aliases: props.get(vocab::ALIAS).cloned().unwrap_or_default(),
                id,
            });
        }

        let mut actions = Vec::new();
        for (subject, props) in properties("actions.ttl", &actions_ttl)? {
            if !is_a(&props, vocab::ACTION) {
                continue;
            }
            let (Some(id), Some(tool), Some(field), Some(pattern)) = (
                ActionId::from_iri(&subject),
                first(&props, vocab::TOOL),
                first(&props, vocab::FIELD),
                first(&props, vocab::PATTERN),
            ) else {
                continue;
            };
            actions.push(Published::from_original(ActionDef {
                label: first(&props, vocab::RDFS_LABEL).unwrap_or_else(|| id.as_str().to_owned()),
                id,
                tool,
                field,
                pattern,
                anywhere: first(&props, vocab::ANYWHERE).is_some_and(|value| value == "true"),
            }));
        }

        let mut rules = BTreeMap::new();
        for (subject, props) in properties("rules.ttl", &rules_ttl)? {
            if !is_a(&props, vocab::RULE) {
                continue;
            }
            let Some(id) = RuleId::from_iri(&subject) else {
                continue;
            };
            let evidence = first(&props, vocab::QUOTE).map(|quote| Evidence {
                source: Source::Document {
                    path: first(&props, vocab::SOURCE).unwrap_or_default(),
                },
                quote,
            });
            let info = RuleInfo {
                id: id.clone(),
                statement: first(&props, vocab::STATEMENT)
                    .unwrap_or_else(|| id.as_str().to_owned()),
                action: first(&props, vocab::SH_TARGET_CLASS)
                    .and_then(|iri| ActionId::from_iri(&iri)),
                evidence,
                alternative: first(&props, vocab::ALTERNATIVE).filter(|text| !text.is_empty()),
                rule: first(&props, vocab::DEFINITION)
                    .and_then(|json| serde_json::from_str(&json).ok()),
            };
            rules.insert(id, info);
        }

        let mut facts = Vec::new();
        for (subject, props) in properties("facts.ttl", &facts_ttl)? {
            if !is_a(&props, vocab::FACT) {
                continue;
            }
            let (Some(id), Some(statement)) =
                (FactId::from_iri(&subject), first(&props, vocab::STATEMENT))
            else {
                continue;
            };
            facts.push(FactInfo { id, statement });
        }

        Ok(Self {
            terms_ttl,
            actions_ttl,
            rules_ttl,
            facts_ttl,
            inferred_ttl,
            concepts,
            actions,
            rules,
            facts,
        })
    }
}
