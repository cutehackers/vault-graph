use serde::{Deserialize, Serialize};

use crate::{Evidence, RuleId};

/// A tool call Claude Code is about to make.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Tool name, for example `Bash`.
    pub tool: String,
    /// Tool input as Claude Code passes it.
    pub input: serde_json::Value,
}

/// One violated rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    /// The rule, when the violated shape is a rule the engine knows.
    pub rule: Option<RuleId>,
    /// The rule as one sentence.
    pub statement: String,
    /// Where the rule comes from.
    pub evidence: Option<Evidence>,
}

/// The decision about one tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// No rule is violated.
    Allow,
    /// At least one rule is violated.
    Deny {
        /// The violated rules.
        violations: Vec<Violation>,
    },
}

impl Verdict {
    /// True when the call may proceed.
    #[must_use]
    pub fn is_allow(&self) -> bool {
        matches!(self, Self::Allow)
    }

    /// The refusal text shown to Claude, or `None` for an allowed call.
    #[must_use]
    pub fn reason(&self) -> Option<String> {
        let Self::Deny { violations } = self else {
            return None;
        };
        let mut text =
            String::from("vg blocked this tool call because it violates a project rule.");
        for violation in violations {
            text.push_str("\n- Rule: ");
            text.push_str(&violation.statement);
            if let Some(evidence) = &violation.evidence {
                text.push_str(&format!(
                    "\n  Evidence: \"{}\" ({})",
                    evidence.quote,
                    evidence.source.label()
                ));
            }
        }
        Some(text)
    }
}
