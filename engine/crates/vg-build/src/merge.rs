use vg_model::ExtractedTerm;

use crate::BuildError;

pub trait Embedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError>;
}

pub trait TermMerger {
    fn merge(&self, terms: Vec<ExtractedTerm>) -> Result<Vec<ExtractedTerm>, BuildError>;
}

#[must_use]
pub fn measure_cosine(a: &[f32], b: &[f32]) -> f32 {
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
    pub fn make(embedder: &'a dyn Embedder) -> Self {
        Self {
            embedder,
            threshold: Self::DEFAULT_THRESHOLD,
        }
    }

    #[must_use]
    pub fn make_with_threshold(mut self, threshold: f32) -> Self {
        self.threshold = threshold;
        self
    }
}

fn is_written_as_code(name: &str) -> bool {
    name.chars()
        .any(|c| c.is_ascii_digit() || matches!(c, '/' | '.' | '_' | '-' | '*' | '\\' | ':'))
}

fn is_path_ending_with(path: &str, name: &str) -> bool {
    path.strip_suffix(name)
        .is_some_and(|folder| folder.ends_with('/'))
}

fn split_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_a_proper_name(name: &str) -> bool {
    name.split_whitespace()
        .all(|word| word.chars().next().is_some_and(char::is_uppercase))
}

fn is_named_with_more_words(longer: &str, shorter: &str) -> bool {
    if is_a_proper_name(longer) {
        return false;
    }
    let longer = split_words(longer);
    let shorter = split_words(shorter);
    !shorter.is_empty()
        && longer.len() > shorter.len()
        && shorter.iter().all(|word| longer.contains(word))
}

fn is_differing_in_one_word(a: &str, b: &str) -> bool {
    let a = split_words(a);
    let b = split_words(b);
    if a.len() < 2 || a.len() != b.len() {
        return false;
    }
    let differing: Vec<(&String, &String)> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
    match differing.as_slice() {
        [(x, y)] => !x.starts_with(y.as_str()) && !y.starts_with(x.as_str()),
        _ => false,
    }
}

fn is_near(a: &ExtractedTerm, b: &ExtractedTerm, cosine: f32, threshold: f32) -> bool {
    if is_named_with_more_words(&a.name, &b.name) || is_named_with_more_words(&b.name, &a.name) {
        return is_path_ending_with(&a.name, &b.name) || is_path_ending_with(&b.name, &a.name);
    }
    if is_differing_in_one_word(&a.name, &b.name) {
        return false;
    }
    if is_written_as_code(&a.name) && is_written_as_code(&b.name) {
        return is_path_ending_with(&a.name, &b.name) || is_path_ending_with(&b.name, &a.name);
    }
    cosine >= threshold
}

fn fold(into: &mut ExtractedTerm, other: ExtractedTerm) {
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
    fn merge(&self, terms: Vec<ExtractedTerm>) -> Result<Vec<ExtractedTerm>, BuildError> {
        if terms.len() < 2 {
            return Ok(terms);
        }
        let names: Vec<String> = terms.iter().map(|c| c.name.clone()).collect();
        let vectors = self.embedder.embed(&names)?;
        if vectors.len() != names.len() {
            return Err(BuildError::BadModelOutput(format!(
                "asked for {} embeddings, got {}",
                names.len(),
                vectors.len()
            )));
        }
        let mut kept: Vec<(ExtractedTerm, Vec<f32>)> = Vec::new();
        for (term, vector) in terms.into_iter().zip(vectors) {
            let same = kept.iter_mut().find(|(other, other_vector)| {
                other.name.to_lowercase() == term.name.to_lowercase()
                    || other
                        .aliases
                        .iter()
                        .any(|alias| alias.to_lowercase() == term.name.to_lowercase())
                    || is_near(
                        other,
                        &term,
                        measure_cosine(other_vector, &vector),
                        self.threshold,
                    )
            });
            match same {
                Some((other, _)) => fold(other, term),
                None => kept.push((term, vector)),
            }
        }
        Ok(kept.into_iter().map(|(term, _)| term).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SameForAll;
    impl Embedder for SameForAll {
        fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
            Ok(texts.iter().map(|_| vec![1.0, 0.0]).collect())
        }
    }

    fn make_term(name: &str) -> ExtractedTerm {
        ExtractedTerm {
            name: name.into(),
            aliases: vec![],
            parent: String::new(),
            quote: String::new(),
        }
    }

    fn merge_names(names: &[&str]) -> Vec<(String, Vec<String>)> {
        EmbeddingMerger::make(&SameForAll)
            .merge(names.iter().map(|name| make_term(name)).collect())
            .unwrap_or_default()
            .into_iter()
            .map(|term| (term.name, term.aliases))
            .collect()
    }

    #[test]
    fn two_file_paths_with_near_embeddings_stay_two_terms() {
        let merged = merge_names(&[".vg/ontology/.gitattributes", ".vg/ontology/format"]);
        assert_eq!(merged.len(), 2, "{merged:?}");
        let file = merge_names(&[".vg/ontology/.gitattributes", ".gitattributes"]);
        assert_eq!(file.len(), 1, "{file:?}");
        let services = merge_names(&["billing-api", "ledger-api"]);
        assert_eq!(services.len(), 2, "{services:?}");
    }

    #[test]
    fn a_name_that_adds_a_word_to_another_name_is_another_term() {
        let commands = merge_names(&["vg", "vg verify", "vg build"]);
        assert_eq!(commands.len(), 3, "{commands:?}");
        let engines = merge_names(&["engine", "older engine"]);
        assert_eq!(engines.len(), 2, "{engines:?}");
        let forms = merge_names(&["rule", "rules"]);
        assert_eq!(forms.len(), 1, "{forms:?}");
        let short = merge_names(&["Claude Code", "Claude"]);
        assert_eq!(short.len(), 1, "{short:?}");
        let teams = merge_names(&["payments team", "payment team"]);
        assert_eq!(teams.len(), 1, "{teams:?}");
        let siblings = merge_names(&["vg rules edit", "vg rules retire"]);
        assert_eq!(siblings.len(), 2, "{siblings:?}");
    }

    #[test]
    fn a_name_in_words_still_joins_a_name_written_as_code() {
        let merged = merge_names(&["billing-api", "결제 서비스"]);
        assert_eq!(
            merged,
            [("billing-api".to_owned(), vec!["결제 서비스".to_owned()])]
        );
        let words = merge_names(&["payments team", "결제팀"]);
        assert_eq!(words.len(), 1, "{words:?}");
    }
}
