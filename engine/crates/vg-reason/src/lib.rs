//! Layer 3: reasoning.
//!
//! This crate expands hidden subclass relations from the published concepts
//! and reports contradictions. It runs at build time only and never changes
//! the original files.

use std::collections::BTreeSet;

use oxrdf::{NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;
use thiserror::Error;
use vg_model::vocab;

/// Errors of the reason layer.
#[derive(Debug, Error)]
pub enum ReasonError {
    /// The input is not valid Turtle.
    #[error("cannot read the terms as Turtle: {0}")]
    Turtle(String),
}

/// What the reasoner derived.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inference {
    /// Derived triples that were not in the input, as Turtle text.
    pub triples_ttl: String,
    /// Number of derived triples.
    pub derived: usize,
    /// Contradictions the reasoner reported.
    pub problems: Vec<String>,
}

/// Expands the facts hidden in a graph.
pub trait Reasoner {
    /// Derives subclass and type triples from `turtle`.
    ///
    /// # Errors
    /// Fails when the input cannot be read.
    fn expand(&self, turtle: &str) -> Result<Inference, ReasonError>;
}

/// The default reasoner: reasonable, an OWL 2 RL reasoner.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwlRlReasoner;

fn is_vg(iri: &str) -> bool {
    iri.starts_with("urn:vg:")
}

fn line(triple: &Triple) -> Option<String> {
    let predicate = triple.predicate.as_str();
    if predicate != vocab::RDFS_SUBCLASS_OF && predicate != vocab::RDF_TYPE {
        return None;
    }
    let NamedOrBlankNode::NamedNode(subject) = &triple.subject else {
        return None;
    };
    let Term::NamedNode(object) = &triple.object else {
        return None;
    };
    if !is_vg(subject.as_str()) || !is_vg(object.as_str()) || subject == object {
        return None;
    }
    Some(format!(
        "<{}> <{predicate}> <{}> .",
        subject.as_str(),
        object.as_str()
    ))
}

impl Reasoner for OwlRlReasoner {
    fn expand(&self, turtle: &str) -> Result<Inference, ReasonError> {
        let mut input = Vec::new();
        for triple in TurtleParser::new().for_reader(turtle.as_bytes()) {
            input.push(triple.map_err(|err| ReasonError::Turtle(err.to_string()))?);
        }
        let known: BTreeSet<String> = input.iter().filter_map(line).collect();

        let mut reasoner = reasonable::reasoner::Reasoner::new();
        reasoner.load_triples(input);
        reasoner.reason();

        let derived: BTreeSet<String> = reasoner
            .get_triples()
            .iter()
            .filter_map(line)
            .filter(|l| !known.contains(l))
            .collect();
        let problems = reasoner.errors().iter().map(ToString::to_string).collect();
        let mut triples_ttl = String::new();
        for l in &derived {
            triples_ttl.push_str(l);
            triples_ttl.push('\n');
        }
        Ok(Inference {
            triples_ttl,
            derived: derived.len(),
            problems,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subclass_chains_are_expanded_and_input_triples_are_not_repeated() {
        let turtle = "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
            <urn:vg:concept:force-push> rdfs:subClassOf <urn:vg:concept:push> .\n\
            <urn:vg:concept:push> rdfs:subClassOf <urn:vg:concept:git-command> .\n";
        let inference = OwlRlReasoner.expand(turtle).unwrap();
        assert_eq!(
            inference.triples_ttl,
            "<urn:vg:concept:force-push> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <urn:vg:concept:git-command> .\n"
        );
        assert_eq!(inference.derived, 1);
        assert!(inference.problems.is_empty());
    }

    #[test]
    fn invalid_turtle_is_an_error() {
        assert!(matches!(
            OwlRlReasoner.expand("<a> <b>"),
            Err(ReasonError::Turtle(_))
        ));
    }
}
