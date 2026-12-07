use vg_model::ExtractedConcept;

use crate::BuildError;

/// Turns texts into vectors.
pub trait Embedder {
    /// Returns one vector per text, in order.
    ///
    /// # Errors
    /// Fails when the embedding server fails.
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError>;
}

/// Merges terms that mean the same thing. This is the slot of the decision
/// model in the third build stage.
pub trait TermMerger {
    /// Returns the concepts with duplicates folded into aliases.
    ///
    /// # Errors
    /// Fails when the underlying model fails.
    fn merge(&self, concepts: Vec<ExtractedConcept>) -> Result<Vec<ExtractedConcept>, BuildError>;
}

/// Cosine similarity of two vectors. Zero when either has no length.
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

/// Merges concepts whose names are the same after normalization or whose
/// name embeddings are closer than a threshold.
pub struct EmbeddingMerger<'a> {
    embedder: &'a dyn Embedder,
    threshold: f32,
}

impl<'a> EmbeddingMerger<'a> {
    /// Similarity above which two names count as the same term.
    pub const DEFAULT_THRESHOLD: f32 = 0.86;

    /// Makes a merger with the default threshold.
    #[must_use]
    pub fn new(embedder: &'a dyn Embedder) -> Self {
        Self {
            embedder,
            threshold: Self::DEFAULT_THRESHOLD,
        }
    }

    /// Sets the similarity threshold.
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
