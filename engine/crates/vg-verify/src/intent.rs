use vg_model::{BlockKind, Entity, EntityId, KindId, SpecBlock, SpecExport, Triple};
use vg_store::{FrameVerdict, Ontology};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    NoField(String),
    NoEntity(String),
    NoKind(String),
}

impl Unresolved {
    fn describe(&self) -> String {
        match self {
            Self::NoField(field) => format!("the block has no {field} field"),
            Self::NoEntity(name) => format!("no entity is named {name}"),
            Self::NoKind(name) => format!("the entity {name} has no kind"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationVerdict {
    Forbidden { from: KindId, to: KindId },
    Reversed { from: KindId, to: KindId },
    Undefined { from: KindId, to: KindId },
    NoDefinition,
    Unchecked(Vec<Unresolved>),
}

impl RelationVerdict {
    #[must_use]
    pub fn read_name(&self) -> &'static str {
        match self {
            Self::Forbidden { .. } => "forbidden",
            Self::Reversed { .. } => "reversed",
            Self::Undefined { .. } => "undefined between kinds",
            Self::NoDefinition => "no relation schema",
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
            RelationVerdict::Forbidden { from, to } => {
                format!("the frame forbids {predicate} from {from} to {to}")
            }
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

pub(crate) fn find_entity<'a>(ontology: &'a Ontology, name: &str) -> Option<&'a Entity> {
    ontology.find_named_entity(name)
}

fn resolve_entity<'a>(
    ontology: &'a Ontology,
    field: &str,
    name: &str,
    reasons: &mut Vec<Unresolved>,
) -> Option<&'a EntityId> {
    if name.is_empty() {
        reasons.push(Unresolved::NoField(field.to_owned()));
        return None;
    }
    let Some(entity) = find_entity(ontology, name) else {
        reasons.push(Unresolved::NoEntity(name.to_owned()));
        return None;
    };
    if entity.kinds.is_empty() {
        reasons.push(Unresolved::NoKind(name.to_owned()));
        return None;
    }
    Some(&entity.id)
}

fn judge(ontology: &Ontology, from: &str, rel: &str, to: &str) -> Option<RelationVerdict> {
    let mut reasons = Vec::new();
    let subject = resolve_entity(ontology, "from", from, &mut reasons);
    if rel.is_empty() {
        reasons.push(Unresolved::NoField(String::from("rel")));
    }
    let object = resolve_entity(ontology, "to", to, &mut reasons);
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
        FrameVerdict::Forbidden { schema } => Some(RelationVerdict::Forbidden {
            from: schema.from,
            to: schema.to,
        }),
        FrameVerdict::Reversed { schema } => Some(RelationVerdict::Reversed {
            from: schema.from,
            to: schema.to,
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
