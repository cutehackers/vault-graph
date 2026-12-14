use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vg_model::{
    CompactGate, CompiledGraph, EntityBundle, FileIntentBundle, GateSection, MemorySection,
    RouteSection,
};

use crate::StoreError;

pub const GRAPH_INDEX_FILE: &str = "graph.idx";
pub const GRAPH_INDEX_MAGIC: [u8; 4] = *b"VGX2";
pub const GRAPH_INDEX_VERSION: u32 = 2;
pub const HEADER_BYTES: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub fingerprint: u64,
    pub gate_offset: u64,
    pub gate_len: u64,
    pub route_offset: u64,
    pub route_len: u64,
    pub bundles_offset: u64,
    pub bundles_len: u64,
    pub memory_offset: u64,
    pub memory_len: u64,
}

impl IndexHeader {
    #[must_use]
    pub fn encode(&self) -> [u8; HEADER_BYTES] {
        let mut out = [0u8; HEADER_BYTES];
        out[0..4].copy_from_slice(&self.magic);
        out[4..8].copy_from_slice(&self.version.to_le_bytes());
        out[8..16].copy_from_slice(&self.fingerprint.to_le_bytes());
        out[16..24].copy_from_slice(&self.gate_offset.to_le_bytes());
        out[24..32].copy_from_slice(&self.gate_len.to_le_bytes());
        out[32..40].copy_from_slice(&self.route_offset.to_le_bytes());
        out[40..48].copy_from_slice(&self.route_len.to_le_bytes());
        out[48..56].copy_from_slice(&self.bundles_offset.to_le_bytes());
        out[56..64].copy_from_slice(&self.bundles_len.to_le_bytes());
        out[64..72].copy_from_slice(&self.memory_offset.to_le_bytes());
        out[72..80].copy_from_slice(&self.memory_len.to_le_bytes());
        out
    }

    #[must_use]
    pub fn decode(bytes: &[u8; HEADER_BYTES]) -> Option<Self> {
        let magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if magic != GRAPH_INDEX_MAGIC {
            return None;
        }
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if version != GRAPH_INDEX_VERSION {
            return None;
        }
        let read_u64 = |start: usize| -> u64 {
            u64::from_le_bytes([
                bytes[start],
                bytes[start + 1],
                bytes[start + 2],
                bytes[start + 3],
                bytes[start + 4],
                bytes[start + 5],
                bytes[start + 6],
                bytes[start + 7],
            ])
        };
        Some(Self {
            magic,
            version,
            fingerprint: read_u64(8),
            gate_offset: read_u64(16),
            gate_len: read_u64(24),
            route_offset: read_u64(32),
            route_len: read_u64(40),
            bundles_offset: read_u64(48),
            bundles_len: read_u64(56),
            memory_offset: read_u64(64),
            memory_len: read_u64(72),
        })
    }
}

pub trait GraphIndex {
    fn read_header(&self) -> Result<Option<IndexHeader>, StoreError>;
    fn read_gate(&self) -> Result<Option<GateSection>, StoreError>;
    fn read_gate_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<GateSection>, StoreError> {
        if self.is_current(expected_fingerprint)? {
            self.read_gate()
        } else {
            Ok(None)
        }
    }
    fn read_route(&self) -> Result<Option<RouteSection>, StoreError>;
    fn read_memory(&self) -> Result<Option<MemorySection>, StoreError>;
    fn read_memory_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<MemorySection>, StoreError> {
        if self.is_current(expected_fingerprint)? {
            self.read_memory()
        } else {
            Ok(None)
        }
    }
    fn write_compiled(&self, compiled: &CompiledGraph) -> Result<(), StoreError>;
    fn is_current(&self, expected_fingerprint: u64) -> Result<bool, StoreError>;
}

#[derive(Debug, Clone)]
pub struct BinaryGraphIndex {
    path: PathBuf,
}

pub struct BundleReader {
    file: File,
    path: PathBuf,
    header: IndexHeader,
}

impl BundleReader {
    fn read_slice(&mut self, offset: u64, len: u64) -> Result<Option<Vec<u8>>, StoreError> {
        let Ok(size) = usize::try_from(len) else {
            return Ok(None);
        };
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(StoreError::wrap_io(&self.path))?;
        let mut buffer = vec![0u8; size];
        if self.file.read_exact(&mut buffer).is_err() {
            return Ok(None);
        }
        Ok(Some(buffer))
    }

    pub fn read_route(&mut self) -> Result<Option<RouteSection>, StoreError> {
        let Some(bytes) = self.read_slice(self.header.route_offset, self.header.route_len)? else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    pub fn read_entity_bundle(
        &mut self,
        relative_offset: u64,
        len: u32,
    ) -> Result<Option<EntityBundle>, StoreError> {
        let len_u64 = u64::from(len);
        let Some(end) = relative_offset.checked_add(len_u64) else {
            return Ok(None);
        };
        if end > self.header.bundles_len {
            return Ok(None);
        }
        let Some(offset) = self.header.bundles_offset.checked_add(relative_offset) else {
            return Ok(None);
        };
        let Some(bytes) = self.read_slice(offset, len_u64)? else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    pub fn read_file_intent_bundle(
        &mut self,
        relative_offset: u64,
        len: u32,
    ) -> Result<Option<FileIntentBundle>, StoreError> {
        let len_u64 = u64::from(len);
        let Some(end) = relative_offset.checked_add(len_u64) else {
            return Ok(None);
        };
        if end > self.header.bundles_len {
            return Ok(None);
        }
        let Some(offset) = self.header.bundles_offset.checked_add(relative_offset) else {
            return Ok(None);
        };
        let Some(bytes) = self.read_slice(offset, len_u64)? else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }
}

fn is_within(offset: u64, len: u64, total: u64) -> bool {
    offset.checked_add(len).is_some_and(|end| end <= total)
}

fn has_valid_bounds(header: &IndexHeader, total: u64) -> bool {
    is_within(header.gate_offset, header.gate_len, total)
        && is_within(header.route_offset, header.route_len, total)
        && is_within(header.bundles_offset, header.bundles_len, total)
        && is_within(header.memory_offset, header.memory_len, total)
}

impl BinaryGraphIndex {
    #[must_use]
    pub fn make(path: PathBuf) -> Self {
        Self { path }
    }

    #[must_use]
    pub fn locate_path(&self) -> &Path {
        &self.path
    }

    fn open_with_header(&self) -> Result<Option<(File, IndexHeader)>, StoreError> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(StoreError::wrap_io(&self.path)(err)),
        };
        let total = file
            .metadata()
            .map_err(StoreError::wrap_io(&self.path))?
            .len();
        let mut bytes = [0u8; HEADER_BYTES];
        if file.read_exact(&mut bytes).is_err() {
            return Ok(None);
        }
        let Some(header) = IndexHeader::decode(&bytes) else {
            return Ok(None);
        };
        if !has_valid_bounds(&header, total) {
            return Ok(None);
        }
        Ok(Some((file, header)))
    }

    pub fn open_bundle_reader_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<BundleReader>, StoreError> {
        let Some((file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        if header.fingerprint != expected_fingerprint {
            return Ok(None);
        }
        Ok(Some(BundleReader {
            file,
            path: self.path.clone(),
            header,
        }))
    }

    pub fn read_compact_gate_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<CompactGate>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        if header.fingerprint != expected_fingerprint {
            return Ok(None);
        }
        let Some(bytes) =
            self.read_slice_from_file(&mut file, header.gate_offset, header.gate_len)?
        else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    pub fn read_gate_and_memory_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<(GateSection, MemorySection)>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        if header.fingerprint != expected_fingerprint {
            return Ok(None);
        }
        let Some(gate_bytes) =
            self.read_slice_from_file(&mut file, header.gate_offset, header.gate_len)?
        else {
            return Ok(None);
        };
        let Some(memory_bytes) =
            self.read_slice_from_file(&mut file, header.memory_offset, header.memory_len)?
        else {
            return Ok(None);
        };
        let (Ok(compact), Ok(memory)) = (
            postcard::from_bytes::<CompactGate>(&gate_bytes),
            postcard::from_bytes(&memory_bytes),
        ) else {
            return Ok(None);
        };
        Ok(Some((compact.expand_to_section(), memory)))
    }

    fn read_slice_from_file(
        &self,
        file: &mut File,
        offset: u64,
        len: u64,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        let Ok(size) = usize::try_from(len) else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(offset))
            .map_err(StoreError::wrap_io(&self.path))?;
        let mut buffer = vec![0u8; size];
        if file.read_exact(&mut buffer).is_err() {
            return Ok(None);
        }
        Ok(Some(buffer))
    }
}

fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(StoreError::wrap_io(parent))?;
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".tmp{}.{}.{}",
        std::process::id(),
        crate::read_clock(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(StoreError::wrap_io(path))
}

impl GraphIndex for BinaryGraphIndex {
    fn read_header(&self) -> Result<Option<IndexHeader>, StoreError> {
        Ok(self.open_with_header()?.map(|(_, header)| header))
    }

    fn read_gate(&self) -> Result<Option<GateSection>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        let Some(bytes) =
            self.read_slice_from_file(&mut file, header.gate_offset, header.gate_len)?
        else {
            return Ok(None);
        };
        Ok(postcard::from_bytes::<CompactGate>(&bytes)
            .ok()
            .map(|compact| compact.expand_to_section()))
    }

    fn read_gate_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<GateSection>, StoreError> {
        Ok(self
            .read_compact_gate_if_current(expected_fingerprint)?
            .map(|compact| compact.expand_to_section()))
    }

    fn read_route(&self) -> Result<Option<RouteSection>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        let Some(bytes) =
            self.read_slice_from_file(&mut file, header.route_offset, header.route_len)?
        else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    fn read_memory(&self) -> Result<Option<MemorySection>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        let Some(bytes) =
            self.read_slice_from_file(&mut file, header.memory_offset, header.memory_len)?
        else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    fn read_memory_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<MemorySection>, StoreError> {
        let Some((mut file, header)) = self.open_with_header()? else {
            return Ok(None);
        };
        if header.fingerprint != expected_fingerprint {
            return Ok(None);
        }
        let Some(bytes) =
            self.read_slice_from_file(&mut file, header.memory_offset, header.memory_len)?
        else {
            return Ok(None);
        };
        Ok(postcard::from_bytes(&bytes).ok())
    }

    fn write_compiled(&self, compiled: &CompiledGraph) -> Result<(), StoreError> {
        let compact_gate = CompactGate::build_from_section(&compiled.gate);
        let gate_bytes = postcard::to_allocvec(&compact_gate).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let route_bytes =
            postcard::to_allocvec(&compiled.route).map_err(|err| StoreError::Index {
                path: self.path.clone(),
                message: err.to_string(),
            })?;
        let memory_bytes =
            postcard::to_allocvec(&compiled.memory).map_err(|err| StoreError::Index {
                path: self.path.clone(),
                message: err.to_string(),
            })?;
        let to_u64 = |len: usize| {
            u64::try_from(len).map_err(|err| StoreError::Index {
                path: self.path.clone(),
                message: err.to_string(),
            })
        };
        let gate_offset = to_u64(HEADER_BYTES)?;
        let gate_len = to_u64(gate_bytes.len())?;
        let route_offset = gate_offset
            .checked_add(gate_len)
            .ok_or_else(|| StoreError::Index {
                path: self.path.clone(),
                message: "gate section overflow".to_owned(),
            })?;
        let route_len = to_u64(route_bytes.len())?;
        let bundles_offset =
            route_offset
                .checked_add(route_len)
                .ok_or_else(|| StoreError::Index {
                    path: self.path.clone(),
                    message: "route section overflow".to_owned(),
                })?;
        let bundles_len = to_u64(compiled.bundles.len())?;
        let memory_offset =
            bundles_offset
                .checked_add(bundles_len)
                .ok_or_else(|| StoreError::Index {
                    path: self.path.clone(),
                    message: "bundles section overflow".to_owned(),
                })?;
        let memory_len = to_u64(memory_bytes.len())?;
        let header = IndexHeader {
            magic: GRAPH_INDEX_MAGIC,
            version: GRAPH_INDEX_VERSION,
            fingerprint: compiled.fingerprint,
            gate_offset,
            gate_len,
            route_offset,
            route_len,
            bundles_offset,
            bundles_len,
            memory_offset,
            memory_len,
        };
        let mut all = Vec::with_capacity(
            HEADER_BYTES
                + gate_bytes.len()
                + route_bytes.len()
                + compiled.bundles.len()
                + memory_bytes.len(),
        );
        all.extend_from_slice(&header.encode());
        all.extend_from_slice(&gate_bytes);
        all.extend_from_slice(&route_bytes);
        all.extend_from_slice(&compiled.bundles);
        all.extend_from_slice(&memory_bytes);
        write_atomic_bytes(&self.path, &all)
    }

    fn is_current(&self, expected_fingerprint: u64) -> Result<bool, StoreError> {
        Ok(self
            .read_header()?
            .is_some_and(|header| header.fingerprint == expected_fingerprint))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vg_model::{
        ActionDefinition, ActionId, Basis, Constraint, Entity, EntityId, EntitySpan, Evidence,
        KindId, Rule, RuleId, Source,
    };

    #[test]
    fn four_section_index_round_trips_and_seeks_bundles_independently() {
        let dir = tempfile::tempdir().unwrap();
        let index = BinaryGraphIndex::make(dir.path().join(GRAPH_INDEX_FILE));
        assert!(index.read_header().unwrap().is_none());

        let entity_id = EntityId::make("billing-db").unwrap();
        let prod_kind = KindId::make("production-database").unwrap();
        let action_id = ActionId::make("drop-db").unwrap();
        let evidence = Evidence {
            source: Source::Document {
                path: "docs/db.md".into(),
            },
            quote: "billing-db is production".into(),
        };
        let entity = Entity {
            id: entity_id.clone(),
            label: "Billing DB".into(),
            aliases: vec!["billing".into()],
            kinds: vec![prod_kind.clone()],
            anchors: vec!["src/db.rs#BillingDb".into()],
            evidence: evidence.clone(),
            merged_into: None,
        };

        let mut gate = GateSection::default();
        gate.actions.push(ActionDefinition {
            id: action_id.clone(),
            label: "Drop db".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"dropdb\s+(?P<db>\S+)".into(),
            anywhere: false,
            exceptions: vec![],
        });
        gate.rules.push(Rule {
            id: RuleId::make("no-drop").unwrap(),
            statement: "Never drop production databases".into(),
            action: action_id,
            constraint: Constraint::ParamIsKind {
                param: "db".into(),
                kinds: vec![prod_kind.clone()],
            },
            evidence,
            basis: Basis::AgentProposed,
            blocked_example: "dropdb billing-db".into(),
            allowed_example: "dropdb staging-db".into(),
            also_allowed: vec![],
            alternative: "use migrations".into(),
        });
        gate.name_to_entity
            .insert("billing db".into(), entity_id.clone());
        gate.entity_kinds.insert(entity_id.clone(), vec![prod_kind]);

        let bundle = EntityBundle {
            entity: entity.clone(),
            names: vec!["billing db".into(), "billing".into()],
            neighbours: Vec::new(),
            facts: Vec::new(),
            rules: Vec::new(),
            pages: Vec::new(),
            inferred_triples: Vec::new(),
            violations: Vec::new(),
            contradictions: Vec::new(),
        };
        let bundle_bytes = postcard::to_allocvec(&bundle).unwrap();
        let route = RouteSection {
            entity_names: vec![("billing db".into(), 0, false)],
            entity_spans: vec![EntitySpan {
                id: entity_id,
                offset: 0,
                len: u32::try_from(bundle_bytes.len()).unwrap(),
                has_memory: true,
            }],
            file_entities: vec![("src/db.rs".into(), vec![0])],
            file_intents: Vec::new(),
        };

        let compiled = CompiledGraph {
            fingerprint: 42,
            gate: gate.clone(),
            route: route.clone(),
            bundles: bundle_bytes,
            memory: MemorySection {
                entities: vec![entity],
                ..MemorySection::default()
            },
            report: vg_model::InferenceReport::default(),
        };

        index.write_compiled(&compiled).unwrap();
        assert!(index.is_current(42).unwrap());
        assert!(!index.is_current(43).unwrap());
        assert_eq!(index.read_gate_if_current(42).unwrap(), Some(gate));
        assert_eq!(index.read_route().unwrap(), Some(route.clone()));
        let mut reader = index.open_bundle_reader_if_current(42).unwrap().unwrap();
        assert_eq!(reader.read_route().unwrap(), Some(route));
        let span = &compiled.route.entity_spans[0];
        assert_eq!(
            reader.read_entity_bundle(span.offset, span.len).unwrap(),
            Some(bundle)
        );
        assert_eq!(
            index.read_memory_if_current(42).unwrap(),
            Some(compiled.memory)
        );
    }

    #[test]
    fn corrupt_or_truncated_index_reads_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(GRAPH_INDEX_FILE);
        let index = BinaryGraphIndex::make(path.clone());
        fs::write(&path, b"BAD!").unwrap();
        assert!(index.read_header().unwrap().is_none());
        assert!(index.read_gate().unwrap().is_none());

        let truncated_header = IndexHeader {
            magic: GRAPH_INDEX_MAGIC,
            version: GRAPH_INDEX_VERSION,
            fingerprint: 7,
            gate_offset: HEADER_BYTES as u64,
            gate_len: 100,
            route_offset: (HEADER_BYTES + 100) as u64,
            route_len: 10,
            bundles_offset: (HEADER_BYTES + 110) as u64,
            bundles_len: 10,
            memory_offset: (HEADER_BYTES + 120) as u64,
            memory_len: 100,
        };
        fs::write(&path, truncated_header.encode()).unwrap();
        assert!(index.read_header().unwrap().is_none());
        assert!(!index.is_current(7).unwrap());
    }
}
