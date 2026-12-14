use std::collections::HashSet;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::{ModelError, Slug};

pub const SPEC_EXPORT_FORMAT: u64 = 1;

const MAX_SPEC_ID_CHARS: usize = Slug::MAX_CHARS - 12;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpecExportError {
    #[error("not JSON: {0}")]
    Syntax(String),
    #[error("format: found {found}, this vg knows up to {known}. Install a newer vg.")]
    NewerFormat { found: u64, known: u64 },
    #[error("{path}: {problem}")]
    Field { path: String, problem: String },
}

fn report(path: impl Into<String>, problem: impl Into<String>) -> SpecExportError {
    SpecExportError::Field {
        path: path.into(),
        problem: problem.into(),
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[schemars(
    description = "The kind of a spec block: decision, invariant, acceptance, failure, risk, fact, question or design relation."
)]
pub enum BlockKind {
    D,
    I,
    A,
    F,
    R,
    X,
    O,
    M,
}

impl BlockKind {
    pub const ALL: [Self; 8] = [
        Self::D,
        Self::I,
        Self::A,
        Self::F,
        Self::R,
        Self::X,
        Self::O,
        Self::M,
    ];

    #[must_use]
    pub fn read_letter(self) -> char {
        match self {
            Self::D => 'D',
            Self::I => 'I',
            Self::A => 'A',
            Self::F => 'F',
            Self::R => 'R',
            Self::X => 'X',
            Self::O => 'O',
            Self::M => 'M',
        }
    }

    #[must_use]
    pub fn find(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| text.len() == 1 && text.starts_with(kind.read_letter()))
    }
}

impl fmt::Display for BlockKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.read_letter())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "One field line of a spec block, as bake read it.")]
pub struct SpecField {
    #[schemars(description = "Field name, for example `by`, `basis` or `at`.")]
    pub name: String,
    #[schemars(description = "Field value as written.")]
    pub value: String,
    #[schemars(description = "Line of the field in the file of its block, from 1.")]
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "One block of a spec, as bake read it.")]
pub struct SpecBlock {
    #[schemars(description = "Block ID: the kind letter and a number, for example `M12`.")]
    pub id: String,
    #[schemars(description = "Kind letter of the block.")]
    pub kind: BlockKind,
    #[schemars(description = "Title of the block.")]
    pub title: String,
    #[schemars(description = "Body of the block as plain text.")]
    pub text: String,
    #[schemars(
        description = "Path in the repository of the file that holds the block: the spec file, or a research file of the spec."
    )]
    pub file: String,
    #[schemars(description = "Line of the block title in its file, from 1.")]
    pub line: u32,
    #[schemars(description = "Block hash from the bake spec index.")]
    pub hash: String,
    #[schemars(description = "Field lines of the block in written order.")]
    pub fields: Vec<SpecField>,
}

impl SpecBlock {
    #[must_use]
    pub fn read_number(&self) -> u32 {
        self.id
            .get(1..)
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "One piece of work: the blocks it implements and the files it changes. A tool such as bake fills it from its tasks."
)]
pub struct WorkRecord {
    #[schemars(description = "Block IDs of this spec that the work implements.")]
    pub items: Vec<String>,
    #[schemars(description = "Paths in the repository of the files the work changes.")]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "The blocks of one spec that bake sends to vg.")]
pub struct SpecExport {
    #[schemars(
        description = "Contract format number. vg refuses a number above the one it knows."
    )]
    pub format: u64,
    #[schemars(description = "Spec id: a date and a slug, for example `2026-12-09-refund`.")]
    pub spec: String,
    #[schemars(description = "Path of the spec file in the repository.")]
    pub file: String,
    #[schemars(
        description = "Blocks of the spec file in file order, then the blocks of its research files."
    )]
    pub blocks: Vec<SpecBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        description = "Optional. Pieces of work in written order. vg links their blocks to the files they changed once the work reaches the default branch."
    )]
    pub work: Vec<WorkRecord>,
}

impl SpecExport {
    pub fn make_item_id(&self, block: &SpecBlock) -> Result<IntentId, ModelError> {
        IntentId::make(&self.spec, &block.id)
    }

    pub fn make_work_id(&self, ordinal: usize) -> Result<IntentId, ModelError> {
        IntentId::make(&self.spec, &format!("work{}", ordinal + 1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IntentId(Slug);

impl IntentId {
    pub const NAMESPACE: &'static str = "urn:vg:intent:";

    pub fn make(spec: &str, block: &str) -> Result<Self, ModelError> {
        Slug::make(&format!("{spec}:{block}")).map(Self)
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
        let tail = iri.strip_prefix(Self::NAMESPACE)?;
        Slug::make(tail)
            .ok()
            .filter(|slug| slug.read_text() == tail)
            .map(Self)
    }
}

impl fmt::Display for IntentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[must_use]
pub fn make_spec_export_schema() -> Value {
    Value::from(schemars::schema_for!(SpecExport))
}

#[must_use]
pub fn is_spec_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    let has_date = bytes.len() > 11
        && bytes.iter().take(10).enumerate().all(|(at, byte)| {
            if at == 4 || at == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
        && bytes[10] == b'-';
    let slug = text.get(11..).unwrap_or("");
    has_date
        && text.len() <= MAX_SPEC_ID_CHARS
        && slug
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && slug
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

fn take<'a>(object: &'a Map<String, Value>, path: &str) -> Result<&'a Value, SpecExportError> {
    let name = path.rsplit('.').next().unwrap_or(path);
    object.get(name).ok_or_else(|| report(path, "missing"))
}

fn read_text(object: &Map<String, Value>, path: &str) -> Result<String, SpecExportError> {
    take(object, path)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| report(path, "expected text"))
}

fn read_line(object: &Map<String, Value>, path: &str) -> Result<u32, SpecExportError> {
    take(object, path)?
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .ok_or_else(|| report(path, "expected a whole number"))
}

fn read_list<'a>(
    object: &'a Map<String, Value>,
    path: &str,
) -> Result<&'a Vec<Value>, SpecExportError> {
    take(object, path)?
        .as_array()
        .ok_or_else(|| report(path, "expected a list"))
}

fn read_object<'a>(
    value: &'a Value,
    path: &str,
) -> Result<&'a Map<String, Value>, SpecExportError> {
    value
        .as_object()
        .ok_or_else(|| report(path, "expected an object"))
}

fn read_format(root: &Map<String, Value>) -> Result<u64, SpecExportError> {
    let format = take(root, "format")?
        .as_u64()
        .ok_or_else(|| report("format", "expected a whole number"))?;
    if format > SPEC_EXPORT_FORMAT {
        return Err(SpecExportError::NewerFormat {
            found: format,
            known: SPEC_EXPORT_FORMAT,
        });
    }
    if format == 0 {
        return Err(report("format", "0 is not a format number"));
    }
    Ok(format)
}

fn read_field(value: &Value, path: &str) -> Result<SpecField, SpecExportError> {
    let object = read_object(value, path)?;
    Ok(SpecField {
        name: read_text(object, &format!("{path}.name"))?,
        value: read_text(object, &format!("{path}.value"))?,
        line: read_line(object, &format!("{path}.line"))?,
    })
}

fn read_block(value: &Value, path: &str) -> Result<SpecBlock, SpecExportError> {
    let object = read_object(value, path)?;
    let id = read_text(object, &format!("{path}.id"))?;
    let kind_path = format!("{path}.kind");
    let kind_text = read_text(object, &kind_path)?;
    let kind = BlockKind::find(&kind_text)
        .ok_or_else(|| report(&kind_path, format!("unknown kind {kind_text:?}")))?;
    let digits = id.strip_prefix(kind.read_letter()).unwrap_or("");
    if digits.is_empty()
        || !digits.chars().all(|ch| ch.is_ascii_digit())
        || digits.parse::<u32>().is_err()
    {
        return Err(report(
            format!("{path}.id"),
            format!("{id:?} is not the kind letter {kind} and a number"),
        ));
    }
    let fields_path = format!("{path}.fields");
    let fields = read_list(object, &fields_path)?
        .iter()
        .enumerate()
        .map(|(at, field)| read_field(field, &format!("{fields_path}[{at}]")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SpecBlock {
        id,
        kind,
        title: read_text(object, &format!("{path}.title"))?,
        text: read_text(object, &format!("{path}.text"))?,
        file: read_text(object, &format!("{path}.file"))?,
        line: read_line(object, &format!("{path}.line"))?,
        hash: read_text(object, &format!("{path}.hash"))?,
        fields,
    })
}

pub fn read_spec_export(text: &str) -> Result<SpecExport, SpecExportError> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| SpecExportError::Syntax(error.to_string()))?;
    let root = value
        .as_object()
        .ok_or_else(|| report(".", "expected an object"))?;
    let format = read_format(root)?;
    let spec = read_text(root, "spec")?;
    if !is_spec_id(&spec) {
        return Err(report(
            "spec",
            format!(
                "{spec:?} is not a spec id: a date, a dash and lowercase letters, digits and dashes, at most {MAX_SPEC_ID_CHARS} characters"
            ),
        ));
    }
    let file = read_text(root, "file")?;
    let blocks = read_list(root, "blocks")?
        .iter()
        .enumerate()
        .map(|(at, block)| read_block(block, &format!("blocks[{at}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = HashSet::new();
    for (at, block) in blocks.iter().enumerate() {
        if !seen.insert(block.id.as_str()) {
            return Err(report(
                format!("blocks[{at}].id"),
                format!("{:?} appears twice", block.id),
            ));
        }
    }
    let work = match root.get("work") {
        None => Vec::new(),
        Some(_) => read_list(root, "work")?
            .iter()
            .enumerate()
            .map(|(at, record)| read_work_record(record, &format!("work[{at}]"), &seen))
            .collect::<Result<Vec<_>, _>>()?,
    };
    Ok(SpecExport {
        format,
        spec,
        file,
        blocks,
        work,
    })
}

fn read_texts(object: &Map<String, Value>, path: &str) -> Result<Vec<String>, SpecExportError> {
    read_list(object, path)?
        .iter()
        .enumerate()
        .map(|(at, value)| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| report(format!("{path}[{at}]"), "expected text"))
        })
        .collect()
}

fn read_work_record(
    value: &Value,
    path: &str,
    blocks: &HashSet<&str>,
) -> Result<WorkRecord, SpecExportError> {
    let object = read_object(value, path)?;
    let items_path = format!("{path}.items");
    let items = read_texts(object, &items_path)?;
    for (at, item) in items.iter().enumerate() {
        if !blocks.contains(item.as_str()) {
            return Err(report(
                format!("{items_path}[{at}]"),
                format!("{item:?} is not a block of this spec"),
            ));
        }
    }
    let files = read_texts(object, &format!("{path}.files"))?;
    Ok(WorkRecord { items, files })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn make_block(id: &str, kind: &str) -> Value {
        json!({
            "id": id,
            "kind": kind,
            "title": format!("block {id}"),
            "text": "body",
            "file": "docs/specs/2026-12-09-refund/spec.html",
            "line": 10,
            "hash": "0a1b2c3d",
            "fields": [{ "name": "by", "value": "사람", "line": 11 }],
        })
    }

    fn make_export() -> Value {
        let blocks: Vec<Value> = ["D", "I", "A", "F", "R", "X", "O", "M"]
            .iter()
            .enumerate()
            .map(|(at, kind)| make_block(&format!("{kind}{}", at + 1), kind))
            .collect();
        json!({
            "format": 1,
            "spec": "2026-12-09-refund",
            "file": "docs/specs/2026-12-09-refund/spec.html",
            "blocks": blocks,
        })
    }

    fn read_error(value: &Value) -> String {
        match read_spec_export(&value.to_string()) {
            Ok(_) => String::from("read without error"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn reads_all_eight_kinds() {
        let export = read_spec_export(&make_export().to_string()).unwrap();
        let kinds: Vec<BlockKind> = export.blocks.iter().map(|block| block.kind).collect();
        assert_eq!(kinds, BlockKind::ALL);
        assert_eq!(export.spec, "2026-12-09-refund");
        assert_eq!(export.blocks[0].fields[0].value, "사람");
        assert_eq!(export.blocks[7].read_number(), 8);
    }

    #[test]
    fn keeps_at_on_any_kind() {
        let mut value = make_export();
        value["blocks"][1]["fields"] = json!([
            { "name": "at", "value": "src/refund.rs#refund, missing/file.rs", "line": 12 }
        ]);
        let export = read_spec_export(&value.to_string()).unwrap();
        assert_eq!(export.blocks[1].kind, BlockKind::I);
        assert_eq!(export.blocks[1].fields[0].name, "at");
        assert_eq!(
            export.blocks[1].fields[0].value,
            "src/refund.rs#refund, missing/file.rs"
        );
    }

    #[test]
    fn names_a_missing_block_file() {
        let mut value = make_export();
        if let Some(block) = value["blocks"][5].as_object_mut() {
            block.remove("file");
        }
        assert_eq!(read_error(&value), "blocks[5].file: missing");
    }

    #[test]
    fn rejects_broken_json() {
        let error = read_spec_export("{ \"format\": 1,").unwrap_err();
        assert!(matches!(error, SpecExportError::Syntax(_)));
    }

    #[test]
    fn names_the_field_of_an_unknown_kind() {
        let mut value = make_export();
        value["blocks"][3]["kind"] = json!("Z");
        assert_eq!(read_error(&value), r#"blocks[3].kind: unknown kind "Z""#);
    }

    #[test]
    fn names_a_missing_field() {
        let mut value = make_export();
        if let Some(block) = value["blocks"][2].as_object_mut() {
            block.remove("kind");
        }
        assert_eq!(read_error(&value), "blocks[2].kind: missing");
        let mut value = make_export();
        if let Some(root) = value.as_object_mut() {
            root.remove("blocks");
        }
        assert_eq!(read_error(&value), "blocks: missing");
        let mut value = make_export();
        value["blocks"][0]["fields"][0]["line"] = json!("eleven");
        assert_eq!(
            read_error(&value),
            "blocks[0].fields[0].line: expected a whole number"
        );
    }

    #[test]
    fn refuses_a_newer_format() {
        let mut value = make_export();
        value["format"] = json!(2);
        let error = read_spec_export(&value.to_string()).unwrap_err();
        assert_eq!(
            error,
            SpecExportError::NewerFormat {
                found: 2,
                known: SPEC_EXPORT_FORMAT
            }
        );
        assert!(error.to_string().starts_with("format: "));
        assert!(error.to_string().contains("newer vg"));
    }

    #[test]
    fn rejects_the_same_block_id_twice() {
        let mut value = make_export();
        value["blocks"][4] = make_block("D1", "D");
        assert_eq!(read_error(&value), r#"blocks[4].id: "D1" appears twice"#);
    }

    #[test]
    fn rejects_a_block_id_that_does_not_match_its_kind() {
        let mut value = make_export();
        value["blocks"][0]["id"] = json!("I1");
        assert!(read_error(&value).starts_with("blocks[0].id: "));
        value["blocks"][0]["id"] = json!("D");
        assert!(read_error(&value).starts_with("blocks[0].id: "));
    }

    #[test]
    fn rejects_spec_ids_that_could_leave_the_intent_folder() {
        for spec in [
            "../x",
            "2026-12-09-a/b",
            "2026-12-09-..",
            "refund",
            "2026-12-09-Refund",
            "",
        ] {
            let mut value = make_export();
            value["spec"] = json!(spec);
            assert!(
                read_error(&value).starts_with("spec: "),
                "{spec:?} was not rejected"
            );
        }
    }

    #[test]
    fn makes_the_item_iri_from_spec_id_and_block_id() {
        let id = IntentId::make("2026-12-09-refund", "M12").unwrap();
        assert_eq!(id.format_iri(), "urn:vg:intent:2026-12-09-refund-m12");
        let block = read_spec_export(&make_export().to_string()).unwrap();
        assert_eq!(
            block.make_item_id(&block.blocks[7]).unwrap().format_iri(),
            "urn:vg:intent:2026-12-09-refund-m8"
        );
    }

    fn list_properties(schema: &Value) -> Vec<String> {
        schema["properties"]
            .as_object()
            .map(|properties| properties.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_schema_has_no_time_field() {
        let schema = make_spec_export_schema();
        assert_eq!(
            list_properties(&schema),
            ["format", "spec", "file", "blocks", "work"]
        );
        assert_eq!(
            list_properties(&schema["$defs"]["SpecBlock"]),
            [
                "id", "kind", "title", "text", "file", "line", "hash", "fields"
            ]
        );
        assert_eq!(
            list_properties(&schema["$defs"]["SpecField"]),
            ["name", "value", "line"]
        );
    }
    #[test]
    fn reads_an_export_without_work_as_before() {
        let export = read_spec_export(&make_export().to_string()).unwrap();
        assert!(export.work.is_empty());
    }

    #[test]
    fn reads_work_records_in_written_order() {
        let mut value = make_export();
        value["work"] = json!([
            { "items": ["I2", "D1"], "files": ["src/refund.rs", "src/unused.rs"] },
            { "items": ["M8"], "files": [] },
        ]);
        let export = read_spec_export(&value.to_string()).unwrap();
        assert_eq!(
            export.work,
            [
                WorkRecord {
                    items: vec!["I2".into(), "D1".into()],
                    files: vec!["src/refund.rs".into(), "src/unused.rs".into()],
                },
                WorkRecord {
                    items: vec!["M8".into()],
                    files: Vec::new(),
                },
            ]
        );
    }

    #[test]
    fn names_a_work_item_that_is_not_a_block_of_the_spec() {
        let mut value = make_export();
        value["work"] = json!([{ "items": ["I2", "I99"], "files": ["src/a.rs"] }]);
        assert_eq!(
            read_error(&value),
            r#"work[0].items[1]: "I99" is not a block of this spec"#
        );
    }

    #[test]
    fn names_a_work_record_without_files() {
        let mut value = make_export();
        value["work"] = json!([{ "items": ["I2"] }]);
        assert_eq!(read_error(&value), "work[0].files: missing");
    }

    #[test]
    fn the_schema_shows_the_work_field() {
        let schema = make_spec_export_schema().to_string();
        assert!(schema.contains("\"work\""));
        assert!(schema.contains("WorkRecord"));
    }
}
