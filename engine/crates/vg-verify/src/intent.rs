use vg_model::{BlockKind, KindId, SpecBlock, SpecExport, TermId, Triple};
use vg_store::{FrameVerdict, Ontology, StoredTerm};

use crate::lookup::fold_text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    NoField(String),
    NoTerm(String),
    NoKind(String),
}

impl Unresolved {
    fn describe(&self) -> String {
        match self {
            Self::NoField(field) => format!("the block has no {field} field"),
            Self::NoTerm(name) => format!("no term is named {name}"),
            Self::NoKind(name) => format!("the term {name} has no kind"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationVerdict {
    Reversed { from: KindId, to: KindId },
    Undefined { from: KindId, to: KindId },
    NoDefinition,
    Unchecked(Vec<Unresolved>),
}

impl RelationVerdict {
    #[must_use]
    pub fn read_name(&self) -> &'static str {
        match self {
            Self::Reversed { .. } => "reversed",
            Self::Undefined { .. } => "undefined between kinds",
            Self::NoDefinition => "no relation definition",
            Self::Unchecked(_) => "unchecked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationFinding {
    pub block: String,
    pub from: String,
    pub rel: String,
    pub to: String,
    pub verdict: RelationVerdict,
}

impl RelationFinding {
    #[must_use]
    pub fn format_line(&self) -> String {
        let show = |text: &str| {
            if text.is_empty() {
                String::from("?")
            } else {
                text.to_owned()
            }
        };
        let predicate = split_relation_name(&self.rel);
        let detail = match &self.verdict {
            RelationVerdict::Reversed { from, to } => {
                format!("the frame has {predicate} from {from} to {to}")
            }
            RelationVerdict::Undefined { from, to } => {
                format!("the frame has {predicate}, but not from {from} to {to}")
            }
            RelationVerdict::NoDefinition => {
                format!("the frame has no relation named {predicate}")
            }
            RelationVerdict::Unchecked(reasons) => reasons
                .iter()
                .map(Unresolved::describe)
                .collect::<Vec<_>>()
                .join("; "),
        };
        format!(
            "{}: {} {} {} {}: {detail}",
            self.verdict.read_name(),
            self.block,
            show(&self.from),
            show(&self.rel),
            show(&self.to),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntentReport {
    pub fitting: usize,
    pub findings: Vec<RelationFinding>,
}

impl IntentReport {
    #[must_use]
    pub fn format_lines(&self) -> Vec<String> {
        self.findings
            .iter()
            .map(RelationFinding::format_line)
            .chain(std::iter::once(format!("fits: {}", self.fitting)))
            .collect()
    }
}

#[must_use]
pub fn split_relation_name(rel: &str) -> String {
    let chars: Vec<char> = rel.trim().chars().collect();
    let mut out = String::new();
    for (at, ch) in chars.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|index| chars.get(index));
        let after = chars.get(at + 1);
        let starts_word = ch.is_uppercase()
            && before.is_some_and(|prev| {
                prev.is_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_uppercase() && after.is_some_and(|next| next.is_lowercase()))
            });
        if starts_word {
            out.push(' ');
        }
        out.extend(ch.to_lowercase());
    }
    out
}

fn read_field<'a>(block: &'a SpecBlock, name: &str) -> &'a str {
    block
        .fields
        .iter()
        .find(|field| field.name == name)
        .map_or("", |field| field.value.trim())
}

pub(crate) fn find_term<'a>(ontology: &'a Ontology, name: &str) -> Option<&'a StoredTerm> {
    let wanted = fold_text(name.trim());
    ontology.terms.iter().find(|term| {
        term.list_names()
            .any(|known| fold_text(known.trim()) == wanted)
    })
}

fn resolve_term<'a>(
    ontology: &'a Ontology,
    field: &str,
    name: &str,
    reasons: &mut Vec<Unresolved>,
) -> Option<&'a TermId> {
    if name.is_empty() {
        reasons.push(Unresolved::NoField(field.to_owned()));
        return None;
    }
    let Some(term) = find_term(ontology, name) else {
        reasons.push(Unresolved::NoTerm(name.to_owned()));
        return None;
    };
    if term.kind.is_none() {
        reasons.push(Unresolved::NoKind(name.to_owned()));
        return None;
    }
    Some(&term.id)
}

fn judge(ontology: &Ontology, from: &str, rel: &str, to: &str) -> Option<RelationVerdict> {
    let mut reasons = Vec::new();
    let subject = resolve_term(ontology, "from", from, &mut reasons);
    if rel.is_empty() {
        reasons.push(Unresolved::NoField(String::from("rel")));
    }
    let object = resolve_term(ontology, "to", to, &mut reasons);
    let (Some(subject), Some(object), true) = (subject, object, reasons.is_empty()) else {
        return Some(RelationVerdict::Unchecked(reasons));
    };
    let triple = Triple {
        subject: subject.clone(),
        predicate: split_relation_name(rel),
        object: object.clone(),
    };
    match ontology.check_against_frame(&triple) {
        FrameVerdict::Fits => None,
        FrameVerdict::Reversed { definition } => Some(RelationVerdict::Reversed {
            from: definition.from,
            to: definition.to,
        }),
        FrameVerdict::Undefined { from, to } => Some(RelationVerdict::Undefined { from, to }),
        FrameVerdict::Unchecked => Some(RelationVerdict::NoDefinition),
    }
}

#[must_use]
pub fn check_relations(ontology: &Ontology, export: &SpecExport) -> IntentReport {
    let mut report = IntentReport::default();
    for block in export
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::M)
    {
        let from = read_field(block, "from");
        let rel = read_field(block, "rel");
        let to = read_field(block, "to");
        match judge(ontology, from, rel, to) {
            None => report.fitting += 1,
            Some(verdict) => report.findings.push(RelationFinding {
                block: block.id.clone(),
                from: from.to_owned(),
                rel: rel.to_owned(),
                to: to.to_owned(),
                verdict,
            }),
        }
    }
    report
}
