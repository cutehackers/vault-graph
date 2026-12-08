use serde::{Deserialize, Serialize};

use crate::{Evidence, RuleId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub tool: String,
    pub input: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    pub rule: Option<RuleId>,
    pub statement: String,
    pub evidence: Option<Evidence>,
    #[serde(default)]
    pub alternative: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Allow,
    Deny { violations: Vec<Violation> },
}

impl Verdict {
    #[must_use]
    pub fn is_allow(&self) -> bool {
        matches!(self, Self::Allow)
    }

    #[must_use]
    pub fn format_reason(&self) -> Option<String> {
        let Self::Deny { violations } = self else {
            return None;
        };
        let mut text = String::from(
            "vg blocked this tool call because it violates a project rule. Do not run it again in another form.",
        );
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
            if let Some(alternative) = &violation.alternative {
                text.push_str("\n  Instead: ");
                text.push_str(alternative);
            }
        }
        text.push_str(
            "\nGo on with the task another way and tell the user in one line what was blocked and why. \
Only the user can change this: if the user says the rule blocked this by mistake, fix the rule with the vg_rule tool (action fix, with a short `exception` for what must pass). If the user says to allow this one call once, call vg_rule with action allow_once and the exact blocked text, then run the same call again.",
        );
        Some(text)
    }
}
