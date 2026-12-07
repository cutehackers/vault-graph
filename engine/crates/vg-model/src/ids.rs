use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::ModelError;

/// A string that is safe as an identifier and as the tail of an IRI.
///
/// Whitespace becomes `-`. Characters that cannot appear in an IRI are
/// dropped, and so are full stops at the end. ASCII letters are lowercased.
/// Other letters, Korean included, are kept.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Slug(String);

impl Slug {
    /// Longest identifier, in characters.
    pub const MAX_CHARS: usize = 96;

    /// Makes a slug from free text.
    ///
    /// # Errors
    /// Returns [`ModelError::EmptySlug`] when nothing usable is left.
    pub fn new(text: &str) -> Result<Self, ModelError> {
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
        // A sentence used as a name ends with a full stop, which is awkward to type.
        let kept = out.trim_end_matches('.').len();
        out.truncate(kept);
        if out.is_empty() {
            return Err(ModelError::EmptySlug(text.to_owned()));
        }
        Ok(Self(out))
    }

    /// The identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Slug {
    type Error = ModelError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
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
            /// The IRI namespace of this kind of item.
            pub const NAMESPACE: &'static str = $prefix;

            /// Makes an identifier from free text.
            ///
            /// # Errors
            /// Returns [`ModelError::EmptySlug`] when nothing usable is left.
            pub fn new(text: &str) -> Result<Self, ModelError> {
                Slug::new(text).map(Self)
            }

            /// The identifier text without the namespace.
            #[must_use]
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }

            /// The full IRI.
            #[must_use]
            pub fn iri(&self) -> String {
                format!("{}{}", Self::NAMESPACE, self.0)
            }

            /// Reads an identifier back from a full IRI of this namespace.
            #[must_use]
            pub fn from_iri(iri: &str) -> Option<Self> {
                iri.strip_prefix(Self::NAMESPACE).and_then(|tail| Self::new(tail).ok())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_type!(
    /// Identifies a concept.
    ConceptId,
    "urn:vg:concept:"
);
id_type!(
    /// Identifies a rule.
    RuleId,
    "urn:vg:rule:"
);
id_type!(
    /// Identifies a fact.
    FactId,
    "urn:vg:fact:"
);
id_type!(
    /// Identifies an action definition.
    ActionId,
    "urn:vg:action:"
);
id_type!(
    /// Identifies a pending proposal.
    ProposalId,
    "urn:vg:proposal:"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_korean_and_drops_iri_breaking_characters() {
        let slug = Slug::new("  Force Push <main> 금지\t규칙 ").unwrap();
        assert_eq!(slug.as_str(), "force-push-main-금지-규칙");
    }

    #[test]
    fn slug_rejects_text_without_usable_characters() {
        assert!(matches!(Slug::new(" <> "), Err(ModelError::EmptySlug(_))));
    }

    #[test]
    fn id_round_trips_through_its_iri() {
        let id = RuleId::new("no force push").unwrap();
        assert_eq!(id.iri(), "urn:vg:rule:no-force-push");
        assert_eq!(RuleId::from_iri(&id.iri()), Some(id));
        assert_eq!(RuleId::from_iri("urn:vg:action:x"), None);
    }
}
