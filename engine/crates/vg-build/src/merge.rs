use vg_model::ExtractedConcept;

use crate::BuildError;

pub trait Embedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError>;
}

pub trait TermMerger {
    fn merge(&self, concepts: Vec<ExtractedConcept>) -> Result<Vec<ExtractedConcept>, BuildError>;
}

#[must_use]
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let denominator = norm(a) * norm(b);
    if denominator == 0.0 {
        0.0
    } else {
        dot / denominator
    }
}

pub struct EmbeddingMerger<'a> {
    embedder: &'a dyn Embedder,
    threshold: f32,
}

impl<'a> EmbeddingMerger<'a> {
    pub const DEFAULT_THRESHOLD: f32 = 0.86;

    #[must_use]
    pub fn new(embedder: &'a dyn Embedder) -> Self {
        Self {
            embedder,
            threshold: Self::DEFAULT_THRESHOLD,
        }
    }

    #[must_use]
    pub fn with_threshold(mut self, threshold: f32) -> Self {
        self.threshold = threshold;
        self
    }
}

fn fold(into: &mut ExtractedConcept, other: ExtractedConcept) {
    for name in std::iter::once(other.name).chain(other.aliases) {
        if name != into.name && !into.aliases.contains(&name) {
            into.aliases.push(name);
        }
    }
    if into.parent.is_empty() {
        into.parent = other.parent;
    }
}

impl TermMerger for EmbeddingMerger<'_> {
    fn merge(&self, concepts: Vec<ExtractedConcept>) -> Result<Vec<ExtractedConcept>, BuildError> {
        if concepts.len() < 2 {
            return Ok(concepts);
        }
        let names: Vec<String> = concepts.iter().map(|c| c.name.clone()).collect();
        let vectors = self.embedder.embed(&names)?;
        if vectors.len() != names.len() {
            return Err(BuildError::BadModelOutput(format!(
                "asked for {} embeddings, got {}",
                names.len(),
                vectors.len()
            )));
        }
        let mut kept: Vec<(ExtractedConcept, Vec<f32>)> = Vec::new();
        for (concept, vector) in concepts.into_iter().zip(vectors) {
            let same = kept.iter_mut().find(|(other, other_vector)| {
                other.name.to_lowercase() == concept.name.to_lowercase()
                    || other
                        .aliases
                        .iter()
                        .any(|alias| alias.to_lowercase() == concept.name.to_lowercase())
                    || cosine(other_vector, &vector) >= self.threshold
            });
            match same {
                Some((other, _)) => fold(other, concept),
                None => kept.push((concept, vector)),
            }
        }
        Ok(kept.into_iter().map(|(concept, _)| concept).collect())
    }
}
