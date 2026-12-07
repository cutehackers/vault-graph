use vg_store::{ConceptInfo, FactInfo, Ontology, RuleInfo};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lookup {
    pub concepts: Vec<ConceptInfo>,
    pub rules: Vec<RuleInfo>,
    pub facts: Vec<FactInfo>,
}

impl Lookup {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.concepts.is_empty() && self.rules.is_empty() && self.facts.is_empty()
    }
}

#[must_use]
pub fn lookup(ontology: &Ontology, text: &str) -> Lookup {
    let haystack = text.to_lowercase();
    let mut terms: Vec<String> = Vec::new();
    let mut concepts = Vec::new();
    for concept in &ontology.concepts {
        let names: Vec<String> = std::iter::once(&concept.label)
            .chain(&concept.aliases)
            .map(|name| name.to_lowercase())
            .filter(|name| name.chars().count() >= 2)
            .collect();
        if names.iter().any(|name| haystack.contains(name)) {
            terms.extend(names);
            concepts.push(concept.clone());
        }
    }
    let mentions = |statement: &str| {
        let statement = statement.to_lowercase();
        terms.iter().any(|term| statement.contains(term))
    };
    Lookup {
        rules: ontology
            .rules
            .values()
            .filter(|rule| mentions(&rule.statement))
            .cloned()
            .collect(),
        facts: ontology
            .facts
            .iter()
            .filter(|fact| mentions(&fact.statement))
            .cloned()
            .collect(),
        concepts,
    }
}
