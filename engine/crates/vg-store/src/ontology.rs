use std::collections::BTreeMap;

use oxrdf::{NamedOrBlankNode, Term as RdfValue};
use oxttl::TurtleParser;
use serde::{Deserialize, Serialize};
use vg_model::{
    ActionDefinition, ActionId, Evidence, Fact, FactId, Kind, KindId, Published,
    RelationDefinition, RelationId, Rule, RuleId, Source, Term, TermId, Triple,
    normalize_predicate, vocab,
};

use crate::StoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTerm {
    pub id: TermId,
    pub label: String,
    pub aliases: Vec<String>,
    pub parent: Option<TermId>,
    pub kind: Option<KindId>,
    pub evidence: Option<Evidence>,
}

impl StoredTerm {
    #[must_use]
    pub fn make_term(&self) -> Term {
        Term {
            id: self.id.clone(),
            label: self.label.clone(),
            aliases: self.aliases.clone(),
            parent: self.parent.clone(),
            kind: self.kind.clone(),
            evidence: self.evidence.clone().unwrap_or_else(make_empty_evidence),
        }
    }

    pub fn list_names(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.label).chain(&self.aliases)
    }
}

fn make_empty_evidence() -> Evidence {
    Evidence {
        source: Source::Document {
            path: String::new(),
        },
        quote: String::new(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub terms: String,
    pub actions: String,
    pub rules: String,
    pub facts: String,
    pub frame: String,
    pub inferred: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameVerdict {
    Unchecked,
    Fits,
    Reversed { definition: RelationDefinition },
    Undefined { from: KindId, to: KindId },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRule {
    pub id: RuleId,
    pub statement: String,
    pub action: Option<ActionId>,
    pub evidence: Option<Evidence>,
    pub alternative: Option<String>,
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, Default)]
pub struct Ontology {
    pub terms_ttl: String,
    pub actions_ttl: String,
    pub rules_ttl: String,
    pub facts_ttl: String,
    pub frame_ttl: String,
    pub inferred_ttl: String,
    pub kinds: Vec<Kind>,
    pub relation_definitions: Vec<RelationDefinition>,
    pub terms: Vec<StoredTerm>,
    pub actions: Vec<Published<ActionDefinition>>,
    pub rules: BTreeMap<RuleId, StoredRule>,
    pub facts: Vec<Fact>,
}

type Properties = BTreeMap<String, BTreeMap<String, Vec<String>>>;

fn read_properties(file: &str, text: &str) -> Result<Properties, StoreError> {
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
            RdfValue::NamedNode(node) => node.as_str().to_owned(),
            RdfValue::Literal(literal) => literal.value().to_owned(),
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

fn take_first(props: &BTreeMap<String, Vec<String>>, predicate: &str) -> Option<String> {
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

fn read_evidence(props: &BTreeMap<String, Vec<String>>) -> Option<Evidence> {
    let quote = take_first(props, vocab::QUOTE)?;
    let origin = take_first(props, vocab::SOURCE).unwrap_or_default();
    let source = if take_first(props, vocab::SOURCE_KIND).as_deref() == Some("user_prompt") {
        Source::UserPrompt { session_id: origin }
    } else {
        Source::Document { path: origin }
    };
    Some(Evidence { source, quote })
}

impl Ontology {
    #[must_use]
    pub fn find_term(&self, id: &TermId) -> Option<&StoredTerm> {
        self.terms.iter().find(|term| &term.id == id)
    }

    #[must_use]
    pub fn fold_name(text: &str) -> String {
        text.to_lowercase()
            .chars()
            .map(|c| if matches!(c, '-' | '_') { ' ' } else { c })
            .collect()
    }

    #[must_use]
    pub fn find_named_term(&self, name: &str) -> Option<&StoredTerm> {
        let wanted = Self::fold_name(name.trim());
        self.terms.iter().find(|term| {
            term.list_names()
                .any(|known| Self::fold_name(known.trim()) == wanted)
        })
    }

    #[must_use]
    pub fn find_kind_of(&self, id: &TermId) -> Option<&KindId> {
        self.find_term(id).and_then(|term| term.kind.as_ref())
    }

    #[must_use]
    pub fn label_of(&self, id: &TermId) -> String {
        self.find_term(id)
            .map_or_else(|| id.to_string(), |term| term.label.clone())
    }

    #[must_use]
    pub fn list_superseded(&self) -> Vec<FactId> {
        self.facts
            .iter()
            .filter_map(|fact| fact.supersedes.clone())
            .collect()
    }

    #[must_use]
    pub fn check_against_frame(&self, triple: &Triple) -> FrameVerdict {
        let (Some(from), Some(to)) = (
            self.find_kind_of(&triple.subject),
            self.find_kind_of(&triple.object),
        ) else {
            return FrameVerdict::Unchecked;
        };
        let key = normalize_predicate(&triple.predicate);
        let same: Vec<&RelationDefinition> = self
            .relation_definitions
            .iter()
            .filter(|definition| normalize_predicate(&definition.predicate) == key)
            .collect();
        if same.is_empty() {
            return FrameVerdict::Unchecked;
        }
        if same
            .iter()
            .any(|definition| &definition.from == from && &definition.to == to)
        {
            return FrameVerdict::Fits;
        }
        if let Some(definition) = same
            .iter()
            .find(|definition| &definition.from == to && &definition.to == from)
        {
            return FrameVerdict::Reversed {
                definition: (*definition).clone(),
            };
        }
        FrameVerdict::Undefined {
            from: from.clone(),
            to: to.clone(),
        }
    }

    pub fn parse_texts(texts: Texts) -> Result<Self, StoreError> {
        let Texts {
            terms: terms_ttl,
            actions: actions_ttl,
            rules: rules_ttl,
            facts: facts_ttl,
            frame: frame_ttl,
            inferred: inferred_ttl,
        } = texts;
        let mut kinds = Vec::new();
        let mut relation_definitions = Vec::new();
        for (subject, props) in read_properties("frame.ttl", &frame_ttl)? {
            if is_a(&props, vocab::KIND_CLASS) {
                let Some(id) = KindId::parse_iri(&subject) else {
                    continue;
                };
                kinds.push(Kind {
                    label: take_first(&props, vocab::RDFS_LABEL)
                        .unwrap_or_else(|| id.read_text().to_owned()),
                    description: take_first(&props, vocab::DESCRIPTION).unwrap_or_default(),
                    id,
                });
            } else if is_a(&props, vocab::RELATION_DEFINITION) {
                let (Some(id), Some(predicate), Some(from), Some(to)) = (
                    RelationId::parse_iri(&subject),
                    take_first(&props, vocab::PREDICATE),
                    take_first(&props, vocab::FROM).and_then(|iri| KindId::parse_iri(&iri)),
                    take_first(&props, vocab::TO).and_then(|iri| KindId::parse_iri(&iri)),
                ) else {
                    continue;
                };
                relation_definitions.push(RelationDefinition {
                    id,
                    predicate,
                    from,
                    to,
                    description: take_first(&props, vocab::DESCRIPTION).unwrap_or_default(),
                });
            }
        }

        let mut terms = Vec::new();
        for (subject, props) in read_properties("terms.ttl", &terms_ttl)? {
            if !is_a(&props, vocab::TERM) {
                continue;
            }
            let Some(id) = TermId::parse_iri(&subject) else {
                continue;
            };
            terms.push(StoredTerm {
                label: take_first(&props, vocab::RDFS_LABEL)
                    .unwrap_or_else(|| id.read_text().to_owned()),
                aliases: props.get(vocab::ALIAS).cloned().unwrap_or_default(),
                parent: take_first(&props, vocab::RDFS_SUBCLASS_OF)
                    .and_then(|iri| TermId::parse_iri(&iri)),
                kind: take_first(&props, vocab::KIND).and_then(|iri| KindId::parse_iri(&iri)),
                evidence: read_evidence(&props),
                id,
            });
        }

        let mut actions = Vec::new();
        for (subject, props) in read_properties("actions.ttl", &actions_ttl)? {
            if !is_a(&props, vocab::ACTION) {
                continue;
            }
            let (Some(id), Some(tool), Some(field), Some(pattern)) = (
                ActionId::parse_iri(&subject),
                take_first(&props, vocab::TOOL),
                take_first(&props, vocab::FIELD),
                take_first(&props, vocab::PATTERN),
            ) else {
                continue;
            };
            actions.push(Published::wrap_original(ActionDefinition {
                label: take_first(&props, vocab::RDFS_LABEL)
                    .unwrap_or_else(|| id.read_text().to_owned()),
                id,
                tool,
                field,
                pattern,
                anywhere: take_first(&props, vocab::ANYWHERE).is_some_and(|value| value == "true"),
                exceptions: {
                    let mut exceptions = props.get(vocab::EXCEPTION).cloned().unwrap_or_default();
                    exceptions.sort();
                    exceptions
                },
            }));
        }

        let mut rules = BTreeMap::new();
        for (subject, props) in read_properties("rules.ttl", &rules_ttl)? {
            if !is_a(&props, vocab::RULE) {
                continue;
            }
            let Some(id) = RuleId::parse_iri(&subject) else {
                continue;
            };
            let evidence = read_evidence(&props);
            let info = StoredRule {
                id: id.clone(),
                statement: take_first(&props, vocab::STATEMENT)
                    .unwrap_or_else(|| id.read_text().to_owned()),
                action: take_first(&props, vocab::SH_TARGET_CLASS)
                    .and_then(|iri| ActionId::parse_iri(&iri)),
                evidence,
                alternative: take_first(&props, vocab::ALTERNATIVE).filter(|text| !text.is_empty()),
                rule: take_first(&props, vocab::DEFINITION)
                    .and_then(|json| serde_json::from_str(&json).ok()),
            };
            rules.insert(id, info);
        }

        let mut facts = Vec::new();
        for (subject, props) in read_properties("facts.ttl", &facts_ttl)? {
            if !is_a(&props, vocab::FACT) {
                continue;
            }
            let (Some(id), Some(statement)) = (
                FactId::parse_iri(&subject),
                take_first(&props, vocab::STATEMENT),
            ) else {
                continue;
            };
            let triple = match (
                take_first(&props, vocab::SUBJECT).and_then(|iri| TermId::parse_iri(&iri)),
                take_first(&props, vocab::PREDICATE),
                take_first(&props, vocab::OBJECT).and_then(|iri| TermId::parse_iri(&iri)),
            ) {
                (Some(subject), Some(predicate), Some(object)) => Some(Triple {
                    subject,
                    predicate,
                    object,
                }),
                _ => None,
            };
            facts.push(Fact {
                id,
                statement,
                evidence: read_evidence(&props).unwrap_or_else(make_empty_evidence),
                triple,
                valid_from: take_first(&props, vocab::VALID_FROM),
                supersedes: take_first(&props, vocab::SUPERSEDES)
                    .and_then(|iri| FactId::parse_iri(&iri)),
                confirmed: take_first(&props, vocab::CONFIRMED)
                    .is_some_and(|value| value == "true"),
            });
        }

        Ok(Self {
            terms_ttl,
            actions_ttl,
            rules_ttl,
            facts_ttl,
            frame_ttl,
            inferred_ttl,
            kinds,
            relation_definitions,
            terms,
            actions,
            rules,
            facts,
        })
    }
}
