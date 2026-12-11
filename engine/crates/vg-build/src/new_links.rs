use std::collections::BTreeMap;

use vg_model::{Approver, Judgment, SettledLinks};
use vg_store::{Store, read_clock};

use crate::frame::list_judgments_in_force;
use crate::{BuildError, Recorded};

const DETAIL: &str = "new_link_detail";
const TO_SPEC: &str = "new_link_to_spec";
const ARROW: &str = " -> ";
const WORDS: &str = "words";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewLinkAnswer {
    Detail,
    ToSpec,
}

impl NewLinkAnswer {
    #[must_use]
    pub fn read_action(self) -> &'static str {
        match self {
            Self::Detail => DETAIL,
            Self::ToSpec => TO_SPEC,
        }
    }

    fn parse_action(action: &str) -> Option<Self> {
        match action {
            DETAIL => Some(Self::Detail),
            TO_SPEC => Some(Self::ToSpec),
            _ => None,
        }
    }
}

fn order_pair(left: &str, right: &str) -> (String, String) {
    if left <= right {
        (left.to_owned(), right.to_owned())
    } else {
        (right.to_owned(), left.to_owned())
    }
}

#[allow(clippy::too_many_arguments)]
pub fn settle_new_link(
    store: &Store,
    by: Approver,
    answer: NewLinkAnswer,
    from: &str,
    to: &str,
    file: &str,
    evidence: &str,
    words: &str,
) -> Result<Recorded, BuildError> {
    let mut details = BTreeMap::from([
        ("file".to_owned(), file.to_owned()),
        ("evidence".to_owned(), evidence.to_owned()),
    ]);
    let words = words.trim();
    if !words.is_empty() {
        details.insert(WORDS.to_owned(), words.to_owned());
    }
    let judgment = Judgment {
        at: read_clock(),
        by,
        action: answer.read_action().to_owned(),
        target: format!("{from}{ARROW}{to}"),
        details,
    };
    store.record_judgment(&judgment)?;
    Ok(Recorded {
        at: judgment.at,
        action: judgment.action,
        target: judgment.target,
    })
}

pub fn list_new_link_answers(
    store: &Store,
) -> Result<BTreeMap<(String, String), Vec<Judgment>>, BuildError> {
    let mut judgments = list_judgments_in_force(store)?;
    judgments.sort_by_key(|judgment| judgment.at);
    let mut answers: BTreeMap<(String, String), Vec<Judgment>> = BTreeMap::new();
    for judgment in judgments {
        if NewLinkAnswer::parse_action(&judgment.action).is_none() {
            continue;
        }
        let Some((from, to)) = judgment.target.split_once(ARROW) else {
            continue;
        };
        answers
            .entry(order_pair(from, to))
            .or_default()
            .push(judgment);
    }
    Ok(answers)
}

pub fn read_settled_links(store: &Store) -> Result<SettledLinks, BuildError> {
    let mut out = SettledLinks::default();
    for list in list_new_link_answers(store)?.values() {
        let Some(latest) = list.last() else {
            continue;
        };
        let Some((from, to)) = latest.target.split_once(ARROW) else {
            continue;
        };
        let pair = (from.to_owned(), to.to_owned());
        match NewLinkAnswer::parse_action(&latest.action) {
            Some(NewLinkAnswer::Detail) => out.detail.insert(pair),
            Some(NewLinkAnswer::ToSpec) => out.waiting.insert(pair),
            None => false,
        };
    }
    Ok(out)
}
