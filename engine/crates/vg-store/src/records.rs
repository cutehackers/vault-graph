use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vg_model::{ToolCall, Verdict};

#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRecord {
    pub at: u64,
    pub session_id: String,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerdictRecord {
    pub at: u64,
    pub session_id: Option<String>,
    pub call: ToolCall,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRecord {
    pub at: u64,
    pub event: String,
    pub kind: String,
    pub id: String,
    pub reason: String,
}
