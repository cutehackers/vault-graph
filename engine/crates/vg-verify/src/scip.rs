use std::collections::{BTreeMap, BTreeSet};

use thiserror::Error;

use crate::code_graph::{Arrow, EdgeOrigin, FileArrows};
use crate::intent_check::is_outside_project;
use crate::query::normalize_place;

const DEFINITION_ROLE: i32 = 1;
const WIRE_VARINT: u8 = 0;
const WIRE_FIXED64: u8 = 1;
const WIRE_LENGTH_DELIMITED: u8 = 2;
const WIRE_FIXED32: u8 = 5;
const MAX_VARINT_BYTES: usize = 10;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ScipError {
    #[error("SCIP index is truncated")]
    Truncated,
    #[error("SCIP varint overflows 64 bits")]
    VarintOverflow,
    #[error("SCIP field {field} has unsupported wire type {wire_type}")]
    InvalidWireType { field: u32, wire_type: u8 },
    #[error("SCIP string field is not valid UTF-8")]
    InvalidUtf8,
    #[error("SCIP field tag 0 is invalid")]
    ZeroFieldTag,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScipArrow {
    pub to: String,
    pub line: usize,
    pub symbol: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScipImplementation {
    pub file: String,
    pub symbol: String,
    pub target_symbol: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScipIndex {
    documents: BTreeSet<String>,
    arrows_by_file: BTreeMap<String, Vec<ScipArrow>>,
    references_by_file: BTreeMap<String, Vec<ScipArrow>>,
    implementations_by_target: BTreeMap<String, Vec<ScipImplementation>>,
}

struct WireCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> WireCursor<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn is_empty(&self) -> bool {
        self.offset >= self.bytes.len()
    }

    fn read_varint(&mut self) -> Result<u64, ScipError> {
        let mut result = 0u64;
        let mut shift = 0u32;
        for step in 0..MAX_VARINT_BYTES {
            let byte = *self.bytes.get(self.offset).ok_or(ScipError::Truncated)?;
            self.offset += 1;
            let low = u64::from(byte & 0x7f);
            if step == MAX_VARINT_BYTES - 1 && low > 1 {
                return Err(ScipError::VarintOverflow);
            }
            result |= low << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(ScipError::VarintOverflow)
    }

    fn read_tag(&mut self) -> Result<(u32, u8), ScipError> {
        let raw = self.read_varint()?;
        let wire_type = (raw & 0x07) as u8;
        let field = u32::try_from(raw >> 3).map_err(|_| ScipError::VarintOverflow)?;
        if field == 0 {
            return Err(ScipError::ZeroFieldTag);
        }
        Ok((field, wire_type))
    }

    fn read_bytes(&mut self) -> Result<&'a [u8], ScipError> {
        let len = usize::try_from(self.read_varint()?).map_err(|_| ScipError::Truncated)?;
        let end = self.offset.checked_add(len).ok_or(ScipError::Truncated)?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(ScipError::Truncated)?;
        self.offset = end;
        Ok(slice)
    }

    fn read_string(&mut self) -> Result<String, ScipError> {
        let slice = self.read_bytes()?;
        let text = std::str::from_utf8(slice).map_err(|_| ScipError::InvalidUtf8)?;
        Ok(text.to_owned())
    }

    fn skip_fixed(&mut self, width: usize) -> Result<(), ScipError> {
        let end = self.offset.checked_add(width).ok_or(ScipError::Truncated)?;
        if end > self.bytes.len() {
            return Err(ScipError::Truncated);
        }
        self.offset = end;
        Ok(())
    }

    fn skip_field(&mut self, field: u32, wire_type: u8) -> Result<(), ScipError> {
        match wire_type {
            WIRE_VARINT => {
                let _ = self.read_varint()?;
                Ok(())
            }
            WIRE_FIXED64 => self.skip_fixed(8),
            WIRE_LENGTH_DELIMITED => {
                let _ = self.read_bytes()?;
                Ok(())
            }
            WIRE_FIXED32 => self.skip_fixed(4),
            _ => Err(ScipError::InvalidWireType { field, wire_type }),
        }
    }
}

#[derive(Default)]
struct RawRelationship {
    symbol: String,
    is_reference: bool,
    is_implementation: bool,
    is_type_definition: bool,
}

#[derive(Default)]
struct RawSymbol {
    symbol: String,
    relationships: Vec<RawRelationship>,
}

#[derive(Default)]
struct RawOccurrence {
    start_line: Option<usize>,
    symbol: String,
    symbol_roles: i32,
}

#[derive(Default)]
struct RawDocument {
    relative_path: String,
    occurrences: Vec<RawOccurrence>,
    symbols: Vec<RawSymbol>,
}

fn decode_packed_first_line(bytes: &[u8]) -> Result<Option<usize>, ScipError> {
    let mut cursor = WireCursor::open(bytes);
    let mut first = None;
    while !cursor.is_empty() {
        let value = cursor.read_varint()?;
        if first.is_none() {
            first = usize::try_from(value as i64).ok();
        }
    }
    Ok(first)
}

fn decode_occurrence(bytes: &[u8]) -> Result<RawOccurrence, ScipError> {
    let mut cursor = WireCursor::open(bytes);
    let mut occurrence = RawOccurrence::default();
    while !cursor.is_empty() {
        let (field, wire_type) = cursor.read_tag()?;
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => {
                let packed = cursor.read_bytes()?;
                if occurrence.start_line.is_none() {
                    occurrence.start_line = decode_packed_first_line(packed)?;
                }
            }
            (1, WIRE_VARINT) => {
                let value = cursor.read_varint()?;
                if occurrence.start_line.is_none() {
                    occurrence.start_line = usize::try_from(value as i64).ok();
                }
            }
            (2, WIRE_LENGTH_DELIMITED) => {
                occurrence.symbol = cursor.read_string()?;
            }
            (3, WIRE_VARINT) => {
                occurrence.symbol_roles = cursor.read_varint()? as i32;
            }
            _ => cursor.skip_field(field, wire_type)?,
        }
    }
    Ok(occurrence)
}

fn decode_relationship(bytes: &[u8]) -> Result<RawRelationship, ScipError> {
    let mut cursor = WireCursor::open(bytes);
    let mut relationship = RawRelationship::default();
    while !cursor.is_empty() {
        let (field, wire_type) = cursor.read_tag()?;
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => {
                relationship.symbol = cursor.read_string()?;
            }
            (2, WIRE_VARINT) => {
                relationship.is_reference = cursor.read_varint()? != 0;
            }
            (3, WIRE_VARINT) => {
                relationship.is_implementation = cursor.read_varint()? != 0;
            }
            (4, WIRE_VARINT) => {
                relationship.is_type_definition = cursor.read_varint()? != 0;
            }
            _ => cursor.skip_field(field, wire_type)?,
        }
    }
    Ok(relationship)
}

fn decode_symbol(bytes: &[u8]) -> Result<RawSymbol, ScipError> {
    let mut cursor = WireCursor::open(bytes);
    let mut symbol = RawSymbol::default();
    while !cursor.is_empty() {
        let (field, wire_type) = cursor.read_tag()?;
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => {
                symbol.symbol = cursor.read_string()?;
            }
            (4, WIRE_LENGTH_DELIMITED) => {
                let slice = cursor.read_bytes()?;
                symbol.relationships.push(decode_relationship(slice)?);
            }
            _ => cursor.skip_field(field, wire_type)?,
        }
    }
    Ok(symbol)
}

fn decode_document(bytes: &[u8]) -> Result<RawDocument, ScipError> {
    let mut cursor = WireCursor::open(bytes);
    let mut document = RawDocument::default();
    while !cursor.is_empty() {
        let (field, wire_type) = cursor.read_tag()?;
        match (field, wire_type) {
            (1, WIRE_LENGTH_DELIMITED) => {
                document.relative_path = cursor.read_string()?;
            }
            (2, WIRE_LENGTH_DELIMITED) => {
                let slice = cursor.read_bytes()?;
                document.occurrences.push(decode_occurrence(slice)?);
            }
            (3, WIRE_LENGTH_DELIMITED) => {
                let slice = cursor.read_bytes()?;
                document.symbols.push(decode_symbol(slice)?);
            }
            _ => cursor.skip_field(field, wire_type)?,
        }
    }
    Ok(document)
}

fn is_local_symbol(symbol: &str) -> bool {
    symbol.is_empty() || symbol.starts_with("local ")
}

fn is_definition_role(roles: i32) -> bool {
    (roles & DEFINITION_ROLE) != 0
}

fn normalize_scip_path(raw: &str) -> Option<String> {
    let replaced = raw.trim().replace('\\', "/");
    if is_outside_project(&replaced) {
        return None;
    }
    normalize_place(&replaced)
}

fn extract_symbol_name(symbol: &str) -> String {
    let descriptor = symbol.rsplit(' ').next().unwrap_or(symbol);
    let trimmed = descriptor.trim_end_matches(['.', '#', '/', ':', '!']);
    let without_parens = trimmed.strip_suffix("()").unwrap_or(trimmed);
    let without_suffix = without_parens
        .rsplit_once('(')
        .filter(|(_, tail)| tail.ends_with(')'))
        .map_or(without_parens, |(head, _)| head);
    let segment = without_suffix
        .rsplit(['/', '#', '.', ':'])
        .find(|part| !part.is_empty())
        .unwrap_or(without_suffix);
    segment.trim_matches('`').to_owned()
}

fn has_link_relationship(relationship: &RawRelationship) -> bool {
    relationship.is_implementation || relationship.is_type_definition || relationship.is_reference
}

impl ScipIndex {
    pub fn decode(bytes: &[u8]) -> Result<Self, ScipError> {
        let mut cursor = WireCursor::open(bytes);
        let mut raw_documents = Vec::new();
        while !cursor.is_empty() {
            let (field, wire_type) = cursor.read_tag()?;
            match (field, wire_type) {
                (2, WIRE_LENGTH_DELIMITED) => {
                    let slice = cursor.read_bytes()?;
                    raw_documents.push(decode_document(slice)?);
                }
                _ => cursor.skip_field(field, wire_type)?,
            }
        }

        let mut documents = BTreeSet::new();
        let mut definitions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut definition_lines: BTreeMap<(String, String), usize> = BTreeMap::new();
        let mut normalized_docs = Vec::with_capacity(raw_documents.len());

        for document in raw_documents {
            let Some(path) = normalize_scip_path(&document.relative_path) else {
                continue;
            };
            documents.insert(path.clone());
            for occurrence in &document.occurrences {
                if is_local_symbol(&occurrence.symbol)
                    || !is_definition_role(occurrence.symbol_roles)
                {
                    continue;
                }
                definitions
                    .entry(occurrence.symbol.clone())
                    .or_default()
                    .insert(path.clone());
                let line = occurrence.start_line.unwrap_or(0);
                definition_lines
                    .entry((path.clone(), occurrence.symbol.clone()))
                    .and_modify(|existing| {
                        if line < *existing {
                            *existing = line;
                        }
                    })
                    .or_insert(line);
            }
            normalized_docs.push((path, document));
        }

        let mut arrows_by_file: BTreeMap<String, Vec<ScipArrow>> = BTreeMap::new();
        let mut references_by_file: BTreeMap<String, Vec<ScipArrow>> = BTreeMap::new();
        let mut raw_implementations: BTreeMap<String, BTreeSet<(String, String, String)>> =
            BTreeMap::new();
        for (path, document) in normalized_docs {
            let mut found = BTreeSet::new();
            let mut occurrence_refs = BTreeSet::new();
            for occurrence in &document.occurrences {
                if is_local_symbol(&occurrence.symbol)
                    || is_definition_role(occurrence.symbol_roles)
                {
                    continue;
                }
                let Some(targets) = definitions.get(&occurrence.symbol) else {
                    continue;
                };
                let line = occurrence.start_line.unwrap_or(0);
                for target_file in targets {
                    if target_file == &path {
                        continue;
                    }
                    found.insert((line, target_file.clone(), occurrence.symbol.clone()));
                    occurrence_refs.insert((line, target_file.clone(), occurrence.symbol.clone()));
                }
            }
            for symbol in &document.symbols {
                if is_local_symbol(&symbol.symbol) {
                    continue;
                }
                let line = definition_lines
                    .get(&(path.clone(), symbol.symbol.clone()))
                    .copied()
                    .unwrap_or(0);
                for relationship in &symbol.relationships {
                    if is_local_symbol(&relationship.symbol) || !has_link_relationship(relationship)
                    {
                        continue;
                    }
                    let Some(targets) = definitions.get(&relationship.symbol) else {
                        continue;
                    };
                    for target_file in targets {
                        if relationship.is_implementation {
                            raw_implementations
                                .entry(target_file.clone())
                                .or_default()
                                .insert((
                                    path.clone(),
                                    symbol.symbol.clone(),
                                    relationship.symbol.clone(),
                                ));
                        }
                        if target_file == &path {
                            continue;
                        }
                        found.insert((line, target_file.clone(), relationship.symbol.clone()));
                    }
                }
            }
            if !occurrence_refs.is_empty() {
                let refs = occurrence_refs
                    .into_iter()
                    .map(|(line, to, symbol)| ScipArrow { to, line, symbol })
                    .collect();
                references_by_file.insert(path.clone(), refs);
            }
            if !found.is_empty() {
                let arrows = found
                    .into_iter()
                    .map(|(line, to, symbol)| ScipArrow { to, line, symbol })
                    .collect();
                arrows_by_file.insert(path, arrows);
            }
        }
        let implementations_by_target = raw_implementations
            .into_iter()
            .map(|(target_file, entries)| {
                let list = entries
                    .into_iter()
                    .map(|(file, symbol, target_symbol)| ScipImplementation {
                        file,
                        symbol,
                        target_symbol,
                    })
                    .collect();
                (target_file, list)
            })
            .collect();

        Ok(Self {
            documents,
            arrows_by_file,
            references_by_file,
            implementations_by_target,
        })
    }

    #[must_use]
    pub fn has_document(&self, path: &str) -> bool {
        normalize_scip_path(path).is_some_and(|clean| self.documents.contains(&clean))
    }

    #[must_use]
    pub fn count_documents(&self) -> usize {
        self.documents.len()
    }

    #[must_use]
    pub fn count_arrows(&self) -> usize {
        self.arrows_by_file.values().map(Vec::len).sum()
    }

    #[must_use]
    pub fn list_arrows(&self, path: &str) -> &[ScipArrow] {
        normalize_scip_path(path)
            .and_then(|clean| self.arrows_by_file.get(&clean))
            .map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn list_references_in_range(
        &self,
        from_file: &str,
        start_line: usize,
        end_line: usize,
    ) -> Vec<(String, String)> {
        let Some(clean) = normalize_scip_path(from_file) else {
            return Vec::new();
        };
        let Some(arrows) = self.references_by_file.get(&clean) else {
            return Vec::new();
        };
        let mut refs = BTreeSet::new();
        for arrow in arrows {
            if arrow.line >= start_line && arrow.line <= end_line {
                let name = extract_symbol_name(&arrow.symbol);
                if !name.is_empty() {
                    refs.insert((arrow.to.clone(), name));
                }
            }
        }
        refs.into_iter().collect()
    }

    #[must_use]
    pub fn list_implementations(
        &self,
        target_file: &str,
        target_symbol: &str,
    ) -> Vec<(String, String)> {
        let Some(clean) = normalize_scip_path(target_file) else {
            return Vec::new();
        };
        let wanted = crate::intent_check::read_last_segment(target_symbol);
        if wanted.is_empty() {
            return Vec::new();
        }
        let Some(entries) = self.implementations_by_target.get(&clean) else {
            return Vec::new();
        };
        let mut found = BTreeSet::new();
        for entry in entries {
            if extract_symbol_name(&entry.target_symbol) == wanted {
                let name = extract_symbol_name(&entry.symbol);
                if !name.is_empty() {
                    found.insert((entry.file.clone(), name));
                }
            }
        }
        found.into_iter().collect()
    }

    #[must_use]
    pub fn has_reference_in_range(
        &self,
        from_file: &str,
        start_line: usize,
        end_line: usize,
        target_file: &str,
        target_symbol: Option<&str>,
    ) -> bool {
        let Some(target) = normalize_scip_path(target_file) else {
            return false;
        };
        let expected_symbol = target_symbol
            .map(crate::intent_check::read_last_segment)
            .filter(|symbol| !symbol.is_empty());
        self.list_arrows(from_file).iter().any(|arrow| {
            arrow.line >= start_line
                && arrow.line <= end_line
                && arrow.to == target
                && expected_symbol.is_none_or(|symbol| extract_symbol_name(&arrow.symbol) == symbol)
        })
    }

    pub(crate) fn augment_arrows(&self, path: &str, source: &str, drawn: &mut FileArrows) {
        let arrows = self.list_arrows(path);
        if arrows.is_empty() {
            return;
        }
        let lines: Vec<&str> = source.lines().map(str::trim).collect();
        let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
        for (index, arrow) in drawn.arrows.iter().enumerate() {
            seen.entry((arrow.to.clone(), arrow.evidence.clone()))
                .or_insert(index);
        }
        for arrow in arrows {
            let target = extract_symbol_name(&arrow.symbol);
            let evidence = lines
                .get(arrow.line)
                .copied()
                .filter(|line| !line.is_empty())
                .map_or_else(|| target.clone(), str::to_owned);
            let key = (arrow.to.clone(), evidence.clone());
            if let Some(&existing_index) = seen.get(&key) {
                drawn.arrows[existing_index].origin = drawn.arrows[existing_index]
                    .origin
                    .max(EdgeOrigin::ScipReference);
            } else {
                seen.insert(key, drawn.arrows.len());
                drawn.arrows.push(Arrow {
                    to: arrow.to.clone(),
                    evidence,
                    target,
                    origin: EdgeOrigin::ScipReference,
                });
            }
        }
    }
}
