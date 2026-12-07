use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::StoreError;

/// Settings of the model server the build layer calls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfig {
    /// Base address of the OpenAI-compatible server, without `/v1`.
    pub base_url: String,
    /// Name of the generative model.
    pub chat_model: String,
    /// Name of the embedding model.
    pub embed_model: String,
    /// Seconds to wait for one model response.
    pub timeout_secs: u64,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:10240".into(),
            chat_model: "mlx-community/Qwen2.5-14B-Instruct-4bit".into(),
            embed_model: "mlx-community/bge-m3-mlx-fp16".into(),
            timeout_secs: 600,
        }
    }
}

/// Where models live and how the model server is started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelsConfig {
    /// Folder with the Hugging Face cache layout. `~` is expanded.
    pub dir: String,
    /// Program that serves the models.
    pub server_command: String,
    /// Arguments of that program.
    pub server_args: Vec<String>,
}

impl Default for ModelsConfig {
    fn default() -> Self {
        Self {
            dir: "~/llm/models".into(),
            server_command: "mlx-omni-server".into(),
            server_args: vec!["--port".into(), "10240".into()],
        }
    }
}

/// Limits of the chunk and filter stages. The defaults are not tuned for any model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    /// A chunk is cut before it grows beyond this many characters.
    pub chunk_max_chars: usize,
    /// A chunk shorter than this is never cut on meaning alone.
    pub chunk_min_chars: usize,
    /// Neighbouring blocks less similar than this start a new chunk.
    pub chunk_threshold: f32,
    /// Terms whose name embeddings are at least this similar are merged.
    pub merge_threshold: f32,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            chunk_max_chars: 4000,
            chunk_min_chars: 600,
            chunk_threshold: 0.45,
            merge_threshold: 0.86,
        }
    }
}

/// The content of `.vg/config.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Model server settings.
    pub model: ModelConfig,
    /// Model folder and server start command.
    pub models: ModelsConfig,
    /// Limits of the build stages.
    pub build: BuildConfig,
}

impl Config {
    /// Reads the configuration, or returns the defaults when the file is missing.
    ///
    /// # Errors
    /// Fails when the file exists but cannot be read or parsed.
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|err| StoreError::Config {
                path: path.to_owned(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(StoreError::io(path)(err)),
        }
    }

    /// The configuration as TOML text.
    ///
    /// # Errors
    /// Fails when serialization fails.
    pub fn to_toml(&self) -> Result<String, StoreError> {
        toml::to_string_pretty(self).map_err(|err| StoreError::Config {
            path: "config.toml".into(),
            message: err.to_string(),
        })
    }
}
