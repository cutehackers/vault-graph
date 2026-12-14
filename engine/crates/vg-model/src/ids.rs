use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::ModelError;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Slug(String);

impl Slug {
    pub const MAX_CHARS: usize = 96;

    pub fn make(text: &str) -> Result<Self, ModelError> {
        let mut out = String::new();
        let mut pending_dash = false;
        for ch in text.trim().chars() {
            if ch.is_whitespace() || ch == '-' || ch == '_' || ch == '/' || ch == ':' {
                pending_dash = !out.is_empty();
                continue;
            }
            if !(ch.is_alphanumeric() || ch == '.') {
                continue;
            }
            if pending_dash {
                out.push('-');
                pending_dash = false;
            }
            out.extend(ch.to_lowercase());
            if out.chars().count() >= Self::MAX_CHARS {
                break;
            }
        }
        let kept = out.trim_end_matches('.').len();
        out.truncate(kept);
        if out.is_empty() {
            return Err(ModelError::EmptySlug(text.to_owned()));
        }
        Ok(Self(out))
    }

    #[must_use]
    pub fn read_text(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Slug {
    type Error = ModelError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::make(&value)
    }
}

impl From<Slug> for String {
    fn from(value: Slug) -> Self {
        value.0
    }
}

impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl JsonSchema for Slug {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "Slug".into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident, $prefix:expr) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
        )]
        #[serde(transparent)]
        pub struct $name(Slug);

        impl $name {
            pub const NAMESPACE: &'static str = $prefix;

            pub fn make(text: &str) -> Result<Self, ModelError> {
                Slug::make(text).map(Self)
            }

            #[must_use]
            pub fn read_text(&self) -> &str {
                self.0.read_text()
            }

            #[must_use]
            pub fn format_iri(&self) -> String {
                format!("{}{}", Self::NAMESPACE, self.0)
            }

            #[must_use]
            pub fn parse_iri(iri: &str) -> Option<Self> {
                iri.strip_prefix(Self::NAMESPACE).and_then(|tail| Self::make(tail).ok())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_type!(EntityId, "urn:vg:entity:");
id_type!(RuleId, "urn:vg:rule:");
id_type!(FactId, "urn:vg:fact:");
id_type!(ActionId, "urn:vg:action:");
id_type!(ProposalId, "urn:vg:proposal:");
id_type!(KindId, "urn:vg:kind:");
id_type!(RelationId, "urn:vg:relation:");

const LONG_ID_CHARS: usize = 72;

#[must_use]
pub fn shorten_hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{:08x}", hash & 0xffff_ffff)
}

impl FactId {
    pub fn make_for_triple(triple: &crate::Triple) -> Result<Self, ModelError> {
        let text = format!(
            "{} {} {}",
            triple.subject,
            crate::normalize_predicate(&triple.predicate),
            triple.object
        );
        if text.chars().count() <= LONG_ID_CHARS {
            return Self::make(&text);
        }
        let head: String = text.chars().take(LONG_ID_CHARS - 9).collect();
        Self::make(&format!("{head} {}", shorten_hash(&text)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_korean_and_drops_iri_breaking_characters() {
        let slug = Slug::make("  Force Push <main> 금지\t규칙 ").unwrap();
        assert_eq!(slug.read_text(), "force-push-main-금지-규칙");
    }

    #[test]
    fn slug_rejects_text_without_usable_characters() {
        assert!(matches!(Slug::make(" <> "), Err(ModelError::EmptySlug(_))));
    }

    #[test]
    fn id_round_trips_through_its_iri() {
        let id = EntityId::make("billing api").unwrap();
        assert_eq!(id.format_iri(), "urn:vg:entity:billing-api");
        assert_eq!(EntityId::parse_iri(&id.format_iri()), Some(id));
        assert_eq!(EntityId::parse_iri("urn:vg:action:x"), None);
    }
}
