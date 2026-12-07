use crate::{BuildError, Embedder, measure_cosine};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChunkOptions {
    pub max_chars: usize,
    pub min_chars: usize,
    pub threshold: f32,
    pub asks_for_missed: bool,
}

impl Default for ChunkOptions {
    fn default() -> Self {
        Self {
            max_chars: 4000,
            min_chars: 600,
            threshold: 0.45,
            asks_for_missed: false,
        }
    }
}

fn split_into_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        if line.trim().is_empty() && !in_fence {
            if !current.trim().is_empty() {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    if !current.trim().is_empty() {
        out.push(current);
    }
    out
}

fn split_oversized(block: String, max_chars: usize) -> Vec<String> {
    if block.chars().count() <= max_chars {
        return vec![block];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    for line in block.lines() {
        if !current.is_empty() && current.chars().count() + line.chars().count() > max_chars {
            out.push(std::mem::take(&mut current));
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn chunk(
    text: &str,
    embedder: &dyn Embedder,
    options: ChunkOptions,
) -> Result<Vec<String>, BuildError> {
    let blocks: Vec<String> = split_into_blocks(text)
        .into_iter()
        .flat_map(|block| split_oversized(block, options.max_chars))
        .collect();
    if blocks.len() < 2 {
        return Ok(blocks);
    }
    let vectors = embedder.embed(&blocks)?;
    if vectors.len() != blocks.len() {
        return Err(BuildError::BadModelOutput(format!(
            "asked for {} embeddings, got {}",
            blocks.len(),
            vectors.len()
        )));
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for (index, block) in blocks.iter().enumerate() {
        if !current.is_empty() {
            let size = current.chars().count();
            let too_big = size + block.chars().count() > options.max_chars;
            let shift = measure_cosine(&vectors[index - 1], &vectors[index]) < options.threshold;
            if too_big || (shift && size >= options.min_chars) {
                chunks.push(std::mem::take(&mut current));
            } else {
                current.push('\n');
            }
        }
        current.push_str(block);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    Ok(chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TopicEmbedder;
    impl Embedder for TopicEmbedder {
        fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
            Ok(texts
                .iter()
                .map(|t| {
                    if t.contains("git") {
                        vec![1.0, 0.0]
                    } else {
                        vec![0.0, 1.0]
                    }
                })
                .collect())
        }
    }

    #[test]
    fn cuts_where_the_topic_shifts_and_keeps_tables_and_code_whole() {
        let text = "git rule one\n\n```\ngit push\n\ngit pull\n```\n\n| a | b |\n| - | - |\n| deploy | friday |\n\ndeploy rule\n";
        let options = ChunkOptions {
            min_chars: 1,
            ..ChunkOptions::default()
        };
        let chunks = chunk(text, &TopicEmbedder, options).unwrap();
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].contains("git push\n\ngit pull"));
        assert!(chunks[1].starts_with("| a | b |"));
        assert!(chunks[1].contains("deploy rule"));
    }

    #[test]
    fn a_block_larger_than_the_limit_is_cut_at_line_ends() {
        let text = (0..50)
            .map(|i| format!("| git row {i} |"))
            .collect::<Vec<_>>()
            .join("\n");
        let options = ChunkOptions {
            max_chars: 200,
            ..ChunkOptions::default()
        };
        let chunks = chunk(&text, &TopicEmbedder, options).unwrap();
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= 200));
        assert_eq!(
            chunks
                .concat()
                .lines()
                .filter(|l| l.contains("git row"))
                .count(),
            50
        );
    }

    #[test]
    fn cuts_at_the_size_limit() {
        let text = "git a\n\ngit b\n\ngit c\n";
        let options = ChunkOptions {
            max_chars: 8,
            ..ChunkOptions::default()
        };
        assert_eq!(chunk(text, &TopicEmbedder, options).unwrap().len(), 3);
    }
}
