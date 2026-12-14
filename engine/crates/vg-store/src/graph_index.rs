use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use vg_model::{GateSection, MemorySection};

use crate::StoreError;

pub const GRAPH_INDEX_FILE: &str = "graph.idx";
pub const GRAPH_INDEX_MAGIC: [u8; 4] = *b"VGX2";
pub const GRAPH_INDEX_VERSION: u32 = 1;
pub const HEADER_BYTES: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub fingerprint: u64,
    pub gate_offset: u64,
    pub gate_len: u64,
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
        out[32..40].copy_from_slice(&self.memory_offset.to_le_bytes());
        out[40..48].copy_from_slice(&self.memory_len.to_le_bytes());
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
            memory_offset: read_u64(32),
            memory_len: read_u64(40),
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
    fn read_memory(&self) -> Result<Option<MemorySection>, StoreError>;
    fn write_sections(
        &self,
        fingerprint: u64,
        gate: &GateSection,
        memory: &MemorySection,
    ) -> Result<(), StoreError>;
    fn is_current(&self, expected_fingerprint: u64) -> Result<bool, StoreError>;
}

#[derive(Debug, Clone)]
pub struct BinaryGraphIndex {
    path: PathBuf,
}

fn has_valid_bounds(header: &IndexHeader, total: u64) -> bool {
    header
        .gate_offset
        .checked_add(header.gate_len)
        .is_some_and(|end| end <= total)
        && header
            .memory_offset
            .checked_add(header.memory_len)
            .is_some_and(|end| end <= total)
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
        Ok(postcard::from_bytes(&bytes).ok())
    }

    fn read_gate_if_current(
        &self,
        expected_fingerprint: u64,
    ) -> Result<Option<GateSection>, StoreError> {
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

    fn write_sections(
        &self,
        fingerprint: u64,
        gate: &GateSection,
        memory: &MemorySection,
    ) -> Result<(), StoreError> {
        let gate_bytes = postcard::to_allocvec(gate).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let memory_bytes = postcard::to_allocvec(memory).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let gate_offset = u64::try_from(HEADER_BYTES).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let gate_len = u64::try_from(gate_bytes.len()).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let memory_offset = gate_offset
            .checked_add(gate_len)
            .ok_or_else(|| StoreError::Index {
                path: self.path.clone(),
                message: "gate section overflow".to_owned(),
            })?;
        let memory_len = u64::try_from(memory_bytes.len()).map_err(|err| StoreError::Index {
            path: self.path.clone(),
            message: err.to_string(),
        })?;
        let header = IndexHeader {
            magic: GRAPH_INDEX_MAGIC,
            version: GRAPH_INDEX_VERSION,
            fingerprint,
            gate_offset,
            gate_len,
            memory_offset,
            memory_len,
        };
        let mut all = Vec::with_capacity(HEADER_BYTES + gate_bytes.len() + memory_bytes.len());
        all.extend_from_slice(&header.encode());
        all.extend_from_slice(&gate_bytes);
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
        ActionDefinition, ActionId, Basis, Constraint, Contradiction, Entity, EntityId, Evidence,
        Fact, IndexedIntentItem, InferredTriple, IntentId, Kind, KindId, RelationSchema, Rule,
        RuleId, SchemaViolation, SchemaViolationKind, Source, TraceLink, Triple, VaultPage,
    };

    #[test]
    fn two_section_index_round_trips_and_seeks_independently() {
        let dir = tempfile::tempdir().unwrap();
        let index = BinaryGraphIndex::make(dir.path().join(GRAPH_INDEX_FILE));
        assert!(index.read_header().unwrap().is_none());

        let entity = EntityId::make("billing-db").unwrap();
        let alias_entity = EntityId::make("old-billing-db").unwrap();
        let parent_kind = KindId::make("database").unwrap();
        let child_kind = KindId::make("production-database").unwrap();
        let action_id = ActionId::make("drop-db").unwrap();
        let evidence = Evidence {
            source: Source::Document {
                path: "docs/db.md".into(),
            },
            quote: "billing-db is production".into(),
        };

        let mut gate = GateSection::default();
        gate.actions.push(ActionDefinition {
            id: action_id.clone(),
            label: "Drop db".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: "dropdb".into(),
            anywhere: false,
            exceptions: vec![],
        });
        gate.rules.push(Rule {
            id: RuleId::make("no-drop").unwrap(),
            statement: "Never drop billing-db".into(),
            action: action_id,
            constraint: Constraint::ParamNotIn {
                param: "command".into(),
                values: vec!["staging".into()],
            },
            evidence: evidence.clone(),
            basis: Basis::AgentProposed,
            blocked_example: "dropdb billing-db".into(),
            allowed_example: "dropdb staging".into(),
            also_allowed: vec![],
            alternative: "use migrations".into(),
        });
        gate.name_to_entity
            .insert("billing db".into(), entity.clone());
        gate.redirects.insert(alias_entity.clone(), entity.clone());
        gate.entity_kinds.insert(
            entity.clone(),
            vec![child_kind.clone(), parent_kind.clone()],
        );

        let fact = Fact::make_from_triple(
            Triple {
                subject: entity.clone(),
                predicate: "hosts".into(),
                object: entity.clone(),
            },
            "billing-db hosts itself".into(),
            evidence.clone(),
        )
        .unwrap();
        let mut memory = MemorySection::default();
        memory.kinds.push(Kind {
            id: parent_kind.clone(),
            label: "Database".into(),
            description: "Storage".into(),
            parent: None,
        });
        memory.kinds.push(Kind {
            id: child_kind.clone(),
            label: "Production Database".into(),
            description: "Live".into(),
            parent: Some(parent_kind.clone()),
        });
        let mut rel = RelationSchema::make("hosts", &child_kind, &parent_kind).unwrap();
        rel.inverse = Some("hosted-by".into());
        memory.relations.push(rel);
        memory.entities.push(Entity {
            id: entity.clone(),
            label: "Billing DB".into(),
            aliases: vec!["billing".into()],
            kinds: vec![child_kind],
            anchors: vec!["src/db.rs#BillingDb".into()],
            evidence: evidence.clone(),
            merged_into: None,
        });
        memory.entities.push(Entity {
            id: alias_entity,
            label: "Old Billing DB".into(),
            aliases: vec![],
            kinds: vec![],
            anchors: vec![],
            evidence,
            merged_into: Some(entity.clone()),
        });
        memory.inferred_triples.push(InferredTriple {
            subject: entity.clone(),
            predicate: "hosted-by".into(),
            object: entity.clone(),
            derived_from: fact.id.clone(),
            via_inverse: true,
        });
        memory.violations.push(SchemaViolation {
            fact_id: fact.id.clone(),
            kind: SchemaViolationKind::ForbiddenRelation,
            message: "test".into(),
        });
        memory.contradictions.push(Contradiction {
            kind: "test".into(),
            subjects: vec![entity.format_iri()],
            message: "conflict".into(),
        });
        memory.facts.push(fact);
        memory.intents.push(IndexedIntentItem {
            iri: "urn:vg:intent:test/1".into(),
            spec: "test".into(),
            block: "decision".into(),
            kind: "Decision".into(),
            title: "Use Postgres".into(),
            places: vec!["src/db.rs".into()],
            supersedes: vec![],
            covers: vec![],
            checks: vec![],
            fields: vec![("choice".into(), "postgres".into())],
        });
        memory.traces.push(TraceLink {
            item: IntentId::make("test", "decision-1").unwrap(),
            place: "src/db.rs".into(),
            file: "src/db.rs".into(),
            evidence_line: "pub struct BillingDb;".into(),
            commit: "a".repeat(40),
        });
        memory.vault_pages.push(VaultPage {
            vault: "docs".into(),
            path: "db.md".into(),
            title: "DB".into(),
            kind: "decision".into(),
            date: Some("2026-01-01".into()),
            status: None,
            summary: "DB notes".into(),
            mentions: vec![entity],
            modified: 100,
            size: 50,
        });

        index.write_sections(42, &gate, &memory).unwrap();
        assert!(index.is_current(42).unwrap());
        assert!(!index.is_current(43).unwrap());
        let header = index.read_header().unwrap().unwrap();
        assert_eq!(header.magic, GRAPH_INDEX_MAGIC);
        assert_eq!(header.version, GRAPH_INDEX_VERSION);
        assert_eq!(header.gate_offset, HEADER_BYTES as u64);
        assert_eq!(header.memory_offset, header.gate_offset + header.gate_len);
        assert_eq!(index.read_gate().unwrap(), Some(gate));
        assert_eq!(index.read_memory().unwrap(), Some(memory));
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
            memory_offset: (HEADER_BYTES + 100) as u64,
            memory_len: 100,
        };
        fs::write(&path, truncated_header.encode()).unwrap();
        assert!(index.read_header().unwrap().is_none());
        assert!(!index.is_current(7).unwrap());

        let corrupt_body_header = IndexHeader {
            magic: GRAPH_INDEX_MAGIC,
            version: GRAPH_INDEX_VERSION,
            fingerprint: 9,
            gate_offset: HEADER_BYTES as u64,
            gate_len: 4,
            memory_offset: (HEADER_BYTES + 4) as u64,
            memory_len: 4,
        };
        let mut bytes = Vec::from(corrupt_body_header.encode());
        bytes.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        fs::write(&path, bytes).unwrap();
        assert!(index.read_header().unwrap().is_some());
        assert!(index.read_gate_if_current(9).unwrap().is_none());
    }
}
