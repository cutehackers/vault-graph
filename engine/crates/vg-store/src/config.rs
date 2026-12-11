use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::StoreError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfig {
    pub base_url: String,
    pub chat_model: String,
    pub embed_model: String,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelsConfig {
    pub dir: String,
    pub server_command: String,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    pub chunk_max_chars: usize,
    pub chunk_min_chars: usize,
    pub chunk_threshold: f32,
    pub merge_threshold: f32,
    pub ask_for_missed: bool,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            chunk_max_chars: 1500,
            chunk_min_chars: 300,
            chunk_threshold: 0.45,
            merge_threshold: 0.86,
            ask_for_missed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameConfig {
    pub cluster_threshold: f32,
    pub min_terms: usize,
    pub candidates: usize,
    pub attach_threshold: f32,
    pub definition_min_count: usize,
    pub untyped_notice: usize,
    pub small_set: usize,
}

impl Default for FrameConfig {
    fn default() -> Self {
        Self {
            cluster_threshold: 0.2,
            min_terms: 2,
            candidates: 3,
            attach_threshold: 0.45,
            definition_min_count: 2,
            untyped_notice: 10,
            small_set: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultPagesConfig {
    pub describe_threshold: f32,
}

impl Default for VaultPagesConfig {
    fn default() -> Self {
        Self {
            describe_threshold: 0.22,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HooksConfig {
    pub remind_to_record: bool,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            remind_to_record: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TraceConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

impl TraceConfig {
    #[must_use]
    pub fn is_unset(&self) -> bool {
        self.branch.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub model: ModelConfig,
    pub models: ModelsConfig,
    pub build: BuildConfig,
    pub frame: FrameConfig,
    pub vault_pages: VaultPagesConfig,
    pub hooks: HooksConfig,
    #[serde(skip_serializing_if = "TraceConfig::is_unset")]
    pub trace: TraceConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultRef {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalConfig {
    pub vault: Vec<VaultRef>,
}

impl LocalConfig {
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|err| StoreError::Config {
                path: path.to_owned(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn render_toml(&self) -> Result<String, StoreError> {
        toml::to_string_pretty(self).map_err(|err| StoreError::Config {
            path: "local.toml".into(),
            message: err.to_string(),
        })
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|err| StoreError::Config {
                path: path.to_owned(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn render_toml(&self) -> Result<String, StoreError> {
        toml::to_string_pretty(self).map_err(|err| StoreError::Config {
            path: "config.toml".into(),
            message: err.to_string(),
        })
    }

    pub fn put_record_branch(path: &Path, text: &str, branch: &str) -> Result<String, StoreError> {
        let wrap = |message: String| StoreError::Config {
            path: path.to_owned(),
            message,
        };
        let mut table: toml::Table = toml::from_str(text).map_err(|err| wrap(err.to_string()))?;
        let section = table
            .entry("trace")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        let toml::Value::Table(section) = section else {
            return Err(wrap("trace must be a table".into()));
        };
        section.insert("branch".into(), toml::Value::String(branch.to_owned()));
        let next = toml::to_string_pretty(&table).map_err(|err| wrap(err.to_string()))?;
        toml::from_str::<Self>(&next).map_err(|err| wrap(err.to_string()))?;
        Ok(next)
    }
}
