use crate::{BuildError, Embedder, cosine};

/// Limits of the chunking stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChunkOptions {
    /// A chunk is cut before it grows beyond this many characters.
    pub max_chars: usize,
    /// A chunk shorter than this is never cut on meaning alone.
    pub min_chars: usize,
    /// Neighbouring blocks less similar than this start a new chunk.
    pub threshold: f32,
}

impl Default for ChunkOptions {
    fn default() -> Self {
        Self {
            max_chars: 4000,
            min_chars: 600,
            threshold: 0.45,
        }
    }
}

/// Splits text into blocks at blank lines. A fenced code block stays whole,
/// and a table is one block because it has no blank line inside.
fn blocks(text: &str) -> Vec<String> {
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

/// A block larger than the limit cannot be sent whole, so it is cut at line
/// ends. This is the only case where a table or code block is cut.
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

/// Stage 1: cuts a document where the meaning shifts.
///
/// Blocks are embedded and a new chunk starts where two neighbours are less
/// similar than the threshold, or where the size limit is reached. Tables
/// and code blocks are cut only when one alone is larger than the limit. A document with one block needs no embedding.
///
/// # Errors
/// Fails when the embedder fails.
pub fn chunk(
    text: &str,
    embedder: &dyn Embedder,
    options: ChunkOptions,
) -> Result<Vec<String>, BuildError> {
    let blocks: Vec<String> = blocks(text)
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
            let shift = cosine(&vectors[index - 1], &vectors[index]) < options.threshold;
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

    /// Embeds a block as (1,0) when it mentions git and (0,1) otherwise.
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
