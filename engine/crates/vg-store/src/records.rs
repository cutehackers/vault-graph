use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vg_model::{ToolCall, Verdict};

/// Current Unix time in seconds.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// One user prompt as the engine recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRecord {
    /// Unix time in seconds.
    pub at: u64,
    /// The session of the prompt.
    pub session_id: String,
    /// What the user wrote.
    pub prompt: String,
}

/// One line of `log/verdicts.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerdictRecord {
    /// Unix time in seconds.
    pub at: u64,
    /// The session that made the call, when known.
    pub session_id: Option<String>,
    /// The tool call that was checked.
    pub call: ToolCall,
    /// The decision.
    pub verdict: Verdict,
}

/// One line of `log/changes.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRecord {
    /// Unix time in seconds.
    pub at: u64,
    /// What happened: `published`, `proposed`, `approved` or `rejected`.
    pub event: String,
    /// Kind of item: `concept`, `relation`, `fact` or `rule`.
    pub kind: String,
    /// Identifier of the item.
    pub id: String,
    /// Why: `user_stated`, `code_verified`, `terminal`, `conversation` or `model_extracted`.
    pub reason: String,
}
