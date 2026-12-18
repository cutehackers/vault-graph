use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::StoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopMode {
    Block,
    #[default]
    Digest,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HooksConfig {
    pub remind_to_record: bool,
    pub stop_mode: StopMode,
}

impl Default for HooksConfig {
    fn default() -> Self {
        Self {
            remind_to_record: true,
            stop_mode: StopMode::Digest,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReviewConfig {
    pub auto_publish_grounded_entities: bool,
    pub auto_publish_fitting_facts: bool,
}

impl ReviewConfig {
    #[must_use]
    pub fn is_default(&self) -> bool {
        !self.auto_publish_grounded_entities && !self.auto_publish_fitting_facts
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewLinksConfig {
    pub auto_detail_inside_frame: bool,
    pub auto_detail_low_priority: bool,
}

impl Default for NewLinksConfig {
    fn default() -> Self {
        Self {
            auto_detail_inside_frame: false,
            auto_detail_low_priority: true,
        }
    }
}

impl NewLinksConfig {
    #[must_use]
    pub fn is_default(&self) -> bool {
        !self.auto_detail_inside_frame && self.auto_detail_low_priority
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

fn is_false(value: &bool) -> bool {
    !*value
}

pub const DEFAULT_MAX_CALLEE_HOPS: usize = 3;
pub const MIN_CALLEE_HOPS: usize = 1;
pub const MAX_CALLEE_HOPS: usize = 8;
pub const DEFAULT_TIER1_MAX_HOPS: usize = 2;
pub const MIN_TIER1_MAX_HOPS: usize = 1;
pub const MAX_TIER1_MAX_HOPS: usize = 4;

fn read_default_max_callee_hops() -> usize {
    DEFAULT_MAX_CALLEE_HOPS
}

fn read_default_tier1_max_hops() -> usize {
    DEFAULT_TIER1_MAX_HOPS
}

fn is_default_max_callee_hops(value: &usize) -> bool {
    *value == DEFAULT_MAX_CALLEE_HOPS
}

fn is_default_tier1_max_hops(value: &usize) -> bool {
    *value == DEFAULT_TIER1_MAX_HOPS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofFloor {
    #[default]
    Heuristic,
    Structural,
    Semantic,
    Runtime,
}

impl ProofFloor {
    #[must_use]
    pub fn parse_level(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "heuristic" => Some(Self::Heuristic),
            "structural" => Some(Self::Structural),
            "semantic" => Some(Self::Semantic),
            "runtime" => Some(Self::Runtime),
            _ => None,
        }
    }

    #[must_use]
    pub fn read_name(self) -> &'static str {
        match self {
            Self::Heuristic => "heuristic",
            Self::Structural => "structural",
            Self::Semantic => "semantic",
            Self::Runtime => "runtime",
        }
    }

    #[must_use]
    pub fn is_default(self) -> bool {
        self == Self::Heuristic
    }
}

fn is_default_proof_floor(value: &ProofFloor) -> bool {
    value.is_default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VerifyConfig {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_assertions: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub fail_on_stale_report: bool,
    #[serde(skip_serializing_if = "is_default_proof_floor")]
    pub min_proof: ProofFloor,
    #[serde(
        default = "read_default_max_callee_hops",
        skip_serializing_if = "is_default_max_callee_hops"
    )]
    pub max_callee_hops: usize,
    #[serde(
        default = "read_default_tier1_max_hops",
        skip_serializing_if = "is_default_tier1_max_hops"
    )]
    pub tier1_max_hops: usize,
    #[serde(skip_serializing_if = "is_false")]
    pub topology: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub topology_ignore: Vec<String>,
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self {
            extra_assertions: Vec::new(),
            fail_on_stale_report: false,
            min_proof: ProofFloor::Heuristic,
            max_callee_hops: DEFAULT_MAX_CALLEE_HOPS,
            tier1_max_hops: DEFAULT_TIER1_MAX_HOPS,
            topology: false,
            topology_ignore: Vec::new(),
        }
    }
}

impl VerifyConfig {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.extra_assertions.is_empty()
            && !self.fail_on_stale_report
            && self.min_proof.is_default()
            && self.max_callee_hops == DEFAULT_MAX_CALLEE_HOPS
            && self.tier1_max_hops == DEFAULT_TIER1_MAX_HOPS
            && !self.topology
            && self.topology_ignore.is_empty()
    }

    #[must_use]
    pub fn read_max_callee_hops(&self) -> usize {
        self.max_callee_hops.clamp(MIN_CALLEE_HOPS, MAX_CALLEE_HOPS)
    }

    #[must_use]
    pub fn read_tier1_max_hops(&self) -> usize {
        self.tier1_max_hops
            .clamp(MIN_TIER1_MAX_HOPS, MAX_TIER1_MAX_HOPS)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub hooks: HooksConfig,
    #[serde(skip_serializing_if = "ReviewConfig::is_default")]
    pub review: ReviewConfig,
    #[serde(skip_serializing_if = "NewLinksConfig::is_default")]
    pub new_links: NewLinksConfig,
    #[serde(skip_serializing_if = "TraceConfig::is_unset")]
    pub trace: TraceConfig,
    #[serde(skip_serializing_if = "VerifyConfig::is_default")]
    pub verify: VerifyConfig,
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
