use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use vg_model::{
    BlockKind, CodeVerified, Entity, EntityId, Evidence, IntentId, Published, Source, SpecBlock,
    SpecExport, fold_name, is_spec_id, normalize_anchor, read_spec_export, split_anchor_file,
};

use crate::{Store, StoreError};

const LINK_FIELDS: [&str; 5] = ["basis", "depends", "covers", "decides", "replaces"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentLink {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentImport {
    pub path: PathBuf,
    pub missing_replaced: Vec<IntentLink>,
    pub removed: Vec<String>,
    pub broken_links: Vec<IntentLink>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntentEntitySync {
    pub created: Vec<EntityId>,
    pub enriched: Vec<EntityId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntentEntry {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub places: Vec<String>,
    pub supersedes: Vec<String>,
    pub covers: Vec<String>,
    pub checks: Vec<String>,
    pub verifies: Vec<String>,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkEntry {
    pub iri: String,
    pub spec: String,
    pub items: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IntentLayer {
    pub items: Vec<IntentEntry>,
    pub work: Vec<WorkEntry>,
    pub broken: Vec<String>,
}

#[must_use]
pub fn resolve_intent_reference(spec: &str, reference: &str) -> Option<IntentId> {
    let reference = reference.trim();
    if reference.is_empty() {
        return None;
    }
    match reference.split_once(':') {
        Some((owner, block)) => IntentId::make(owner.trim(), block.trim()).ok(),
        None => IntentId::make(spec, reference).ok(),
    }
}

fn split_values(fields: &[(String, String)], wanted: &str) -> Vec<String> {
    fields
        .iter()
        .filter(|(name, _)| name == wanted)
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn collect_links(spec: &str, fields: &[(String, String)], wanted: &str) -> Vec<String> {
    split_values(fields, wanted)
        .into_iter()
        .filter_map(|reference| resolve_intent_reference(spec, &reference))
        .map(|id| id.format_iri())
        .collect()
}

fn collect_all_links(spec: &str, fields: &[(String, String)]) -> Vec<String> {
    LINK_FIELDS
        .iter()
        .flat_map(|name| collect_links(spec, fields, name))
        .collect()
}

fn sort_blocks(export: &SpecExport) -> Vec<SpecBlock> {
    let mut blocks = export.blocks.clone();
    blocks.sort_by(|left, right| {
        (left.kind, left.read_number(), &left.id).cmp(&(right.kind, right.read_number(), &right.id))
    });
    blocks
}

#[must_use]
pub fn write_intent_file(export: &SpecExport) -> String {
    let canonical = SpecExport {
        format: export.format,
        spec: export.spec.clone(),
        file: export.file.clone(),
        blocks: sort_blocks(export),
        work: export.work.clone(),
    };
    let mut text = serde_json::to_string_pretty(&canonical).unwrap_or_default();
    text.push('\n');
    text
}

fn convert_export(export: &SpecExport, layer: &mut IntentLayer) {
    for block in sort_blocks(export) {
        let Ok(id) = export.make_item_id(&block) else {
            continue;
        };
        let named_fields: Vec<(String, String)> = block
            .fields
            .iter()
            .map(|field| (field.name.clone(), field.value.clone()))
            .collect();
        layer.items.push(IntentEntry {
            iri: id.format_iri(),
            spec: export.spec.clone(),
            block: block.id.clone(),
            kind: block.kind.to_string(),
            title: block.title.clone(),
            source: if block.file.is_empty() {
                export.file.clone()
            } else {
                block.file.clone()
            },
            places: split_values(&named_fields, "at"),
            supersedes: collect_links(&export.spec, &named_fields, "replaces"),
            covers: collect_links(&export.spec, &named_fields, "covers"),
            checks: split_values(&named_fields, "check"),
            verifies: named_fields
                .iter()
                .filter(|(name, _)| name == "verify")
                .map(|(_, value)| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect(),
            fields: named_fields,
        });
    }
    for (ordinal, record) in export.work.iter().enumerate() {
        let Ok(id) = export.make_work_id(ordinal) else {
            continue;
        };
        let items = record
            .items
            .iter()
            .filter_map(|block| IntentId::make(&export.spec, block).ok())
            .map(|item_id| item_id.format_iri())
            .collect();
        layer.work.push(WorkEntry {
            iri: id.format_iri(),
            spec: export.spec.clone(),
            items,
            files: record.files.clone(),
        });
    }
}

pub fn read_intent_text(name: &Path, text: &str) -> Result<IntentLayer, StoreError> {
    let export = read_spec_export(text).map_err(|err| StoreError::JsonLine {
        file: name.display().to_string(),
        line: 1,
        message: err.to_string(),
    })?;
    let mut layer = IntentLayer::default();
    convert_export(&export, &mut layer);
    Ok(layer)
}

fn read_export_file(path: &Path) -> Result<Option<SpecExport>, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => read_spec_export(&text)
            .map(Some)
            .map_err(|err| StoreError::JsonLine {
                file: path.display().to_string(),
                line: 1,
                message: err.to_string(),
            }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(StoreError::wrap_io(path)(err)),
    }
}

fn name_reference(spec: &str, reference: &str) -> String {
    let reference = reference.trim();
    if reference.contains(':') {
        reference.to_owned()
    } else {
        format!("{spec}:{reference}")
    }
}

fn is_outside_project(path: &str) -> bool {
    let trimmed = path.trim();
    let parsed = Path::new(trimmed);
    parsed.is_absolute()
        || trimmed.starts_with('/')
        || parsed
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::Prefix(_)))
}

fn read_block_field<'a>(block: &'a SpecBlock, wanted: &str) -> &'a str {
    block
        .fields
        .iter()
        .find(|field| field.name == wanted)
        .map_or("", |field| field.value.trim())
}

fn collect_block_anchors(block: &SpecBlock) -> Vec<String> {
    let mut anchors = Vec::new();
    for field in block.fields.iter().filter(|field| field.name == "at") {
        for raw in field.value.split(',') {
            let normalized = normalize_anchor(raw);
            let file_part = split_anchor_file(&normalized);
            if normalized.is_empty() || file_part.is_empty() || is_outside_project(&file_part) {
                continue;
            }
            if !anchors.contains(&normalized) {
                anchors.push(normalized);
            }
        }
    }
    anchors
}

fn build_block_quote(block: &SpecBlock, from: &str, rel: &str, to: &str) -> String {
    let title = block.title.trim();
    if !title.is_empty() {
        return title.to_owned();
    }
    let joined = [from, rel, to]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.is_empty() {
        block.id.clone()
    } else {
        joined
    }
}

struct WorkingEntities {
    project: BTreeMap<EntityId, Entity>,
    personal_only: BTreeMap<EntityId, Entity>,
}

impl WorkingEntities {
    fn find_raw(&self, id: &EntityId) -> Option<&Entity> {
        self.project.get(id).or_else(|| self.personal_only.get(id))
    }

    fn resolve_id(&self, id: &EntityId) -> EntityId {
        let mut current = id;
        let mut visited: BTreeSet<&EntityId> = BTreeSet::new();
        while visited.insert(current) {
            let Some(entity) = self.find_raw(current) else {
                return current.clone();
            };
            match &entity.merged_into {
                Some(target) => current = target,
                None => return current.clone(),
            }
        }
        id.clone()
    }

    fn iter_entities(&self) -> impl Iterator<Item = &Entity> {
        self.project.values().chain(self.personal_only.values())
    }

    fn find_named(&self, name: &str) -> Option<EntityId> {
        let wanted = fold_name(name);
        if wanted.is_empty() {
            return None;
        }
        let matches_name = |entity: &&Entity| {
            fold_name(entity.id.read_text()) == wanted
                || entity.list_names().any(|known| fold_name(known) == wanted)
        };
        let matched = self
            .iter_entities()
            .filter(|entity| !entity.is_merged())
            .find(matches_name)
            .or_else(|| self.iter_entities().find(matches_name))?;
        let canonical = self.resolve_id(&matched.id);
        self.find_raw(&canonical).map(|entity| entity.id.clone())
    }

    fn find_anchored(&self, anchor: &str) -> Option<EntityId> {
        let wanted = normalize_anchor(anchor);
        if wanted.is_empty() {
            return None;
        }
        let matches_exact = |entity: &&Entity| {
            entity
                .anchors
                .iter()
                .any(|known| normalize_anchor(known) == wanted)
        };
        let matched = self
            .iter_entities()
            .filter(|entity| !entity.is_merged())
            .find(matches_exact)
            .or_else(|| self.iter_entities().find(matches_exact))
            .or_else(|| {
                (split_anchor_file(&wanted) == wanted).then(|| {
                    let matches_file = |entity: &&Entity| {
                        entity
                            .anchors
                            .iter()
                            .any(|known| normalize_anchor(&split_anchor_file(known)) == wanted)
                    };
                    self.iter_entities()
                        .filter(|entity| !entity.is_merged())
                        .find(matches_file)
                        .or_else(|| self.iter_entities().find(matches_file))
                })?
            })?;
        let canonical = self.resolve_id(&matched.id);
        self.find_raw(&canonical).map(|entity| entity.id.clone())
    }

    fn add_anchors(&mut self, id: &EntityId, anchors: &[String]) -> bool {
        let Some(entity) = self.project.get_mut(id) else {
            return false;
        };
        let mut added = false;
        for anchor in anchors {
            if !entity
                .anchors
                .iter()
                .any(|known| normalize_anchor(known) == *anchor)
            {
                entity.anchors.push(anchor.clone());
                added = true;
            }
        }
        added
    }
}

impl Store {
    #[must_use]
    pub fn locate_intent_folder(&self) -> PathBuf {
        self.locate_root().join("ontology").join("intent")
    }

    #[must_use]
    pub fn locate_intent_file(&self, spec: &str) -> PathBuf {
        self.locate_intent_folder().join(format!("{spec}.json"))
    }

    pub fn list_intent_files(&self) -> Result<Vec<PathBuf>, StoreError> {
        let folder = self.locate_intent_folder();
        let mut paths = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                .collect::<Vec<_>>(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(StoreError::wrap_io(&folder)(err)),
        };
        paths.sort();
        Ok(paths)
    }

    pub fn read_intent_layer(&self) -> Result<IntentLayer, StoreError> {
        let mut layer = IntentLayer::default();
        for path in self.list_intent_files()? {
            match read_export_file(&path) {
                Ok(Some(export)) => convert_export(&export, &mut layer),
                Ok(None) => {}
                Err(err) => layer.broken.push(err.to_string()),
            }
        }
        Ok(layer)
    }

    fn has_intent_item(
        &self,
        export: &SpecExport,
        id: &IntentId,
        owner: &str,
    ) -> Result<bool, StoreError> {
        if owner == export.spec {
            return Ok(export
                .blocks
                .iter()
                .filter_map(|block| export.make_item_id(block).ok())
                .any(|have| have == *id));
        }
        if !is_spec_id(owner) {
            return Ok(false);
        }
        let Some(other) = read_export_file(&self.locate_intent_file(owner))? else {
            return Ok(false);
        };
        Ok(other
            .blocks
            .iter()
            .filter_map(|block| other.make_item_id(block).ok())
            .any(|have| have == *id))
    }

    fn find_missing_replaced(&self, export: &SpecExport) -> Result<Vec<IntentLink>, StoreError> {
        let mut missing = Vec::new();
        for block in sort_blocks(export) {
            for field in block.fields.iter().filter(|field| field.name == "replaces") {
                for reference in field.value.split(',') {
                    let Some(id) = resolve_intent_reference(&export.spec, reference) else {
                        continue;
                    };
                    let name = name_reference(&export.spec, reference);
                    let owner = name.split_once(':').map_or("", |(owner, _)| owner.trim());
                    if !self.has_intent_item(export, &id, owner)? {
                        missing.push(IntentLink {
                            from: format!("{}:{}", export.spec, block.id),
                            to: name,
                        });
                    }
                }
            }
        }
        Ok(missing)
    }

    fn find_broken_links(
        &self,
        export: &SpecExport,
        removed: &[(String, String)],
    ) -> Result<Vec<IntentLink>, StoreError> {
        let folder = self.locate_intent_folder();
        let mut paths = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                .filter(|path| *path != self.locate_intent_file(&export.spec))
                .collect::<Vec<_>>(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(StoreError::wrap_io(&folder)(err)),
        };
        paths.sort();
        let mut broken = Vec::new();
        for path in paths {
            let Some(other) = read_export_file(&path)? else {
                continue;
            };
            for block in sort_blocks(&other) {
                let fields: Vec<(String, String)> = block
                    .fields
                    .iter()
                    .map(|field| (field.name.clone(), field.value.clone()))
                    .collect();
                let links = collect_all_links(&other.spec, &fields);
                for (target_iri, target_name) in removed {
                    if links.contains(target_iri) {
                        broken.push(IntentLink {
                            from: format!("{}:{}", other.spec, block.id),
                            to: target_name.clone(),
                        });
                    }
                }
            }
        }
        Ok(broken)
    }

    pub fn read_intent_export(&self, spec: &str) -> Result<Option<SpecExport>, StoreError> {
        if !is_spec_id(spec) {
            return Ok(None);
        }
        read_export_file(&self.locate_intent_file(spec))
    }

    pub fn sync_entities_from_intent(
        &self,
        export: &SpecExport,
    ) -> Result<IntentEntitySync, StoreError> {
        self.run_locked(|| {
            self.check_format()?;
            let original_project = self.read_project_entities()?;
            let mut personal_only = BTreeMap::new();
            for entity in self.read_personal_entities()? {
                if !original_project.contains_key(&entity.id) {
                    personal_only.insert(entity.id.clone(), entity);
                }
            }
            let mut working = WorkingEntities {
                project: original_project.clone(),
                personal_only,
            };
            let mut sync = IntentEntitySync::default();
            let mut created_set: BTreeSet<EntityId> = BTreeSet::new();
            let mut enriched_set: BTreeSet<EntityId> = BTreeSet::new();

            for block in export
                .blocks
                .iter()
                .filter(|block| block.kind == BlockKind::M)
            {
                let from = read_block_field(block, "from");
                let rel = read_block_field(block, "rel");
                let to = read_block_field(block, "to");
                let anchors = collect_block_anchors(block);
                let quote = build_block_quote(block, from, rel, to);

                if !from.is_empty() {
                    let resolved = working
                        .find_named(from)
                        .or_else(|| anchors.iter().find_map(|at| working.find_anchored(at)));
                    if let Some(canonical_id) = resolved {
                        if working.add_anchors(&canonical_id, &anchors)
                            && !created_set.contains(&canonical_id)
                            && enriched_set.insert(canonical_id.clone())
                        {
                            sync.enriched.push(canonical_id);
                        }
                    } else if let Ok(new_id) = EntityId::make(from) {
                        if working.personal_only.contains_key(&new_id) {
                        } else if working.project.contains_key(&new_id) {
                            let canonical_id = working.resolve_id(&new_id);
                            if working.add_anchors(&canonical_id, &anchors)
                                && !created_set.contains(&canonical_id)
                                && enriched_set.insert(canonical_id.clone())
                            {
                                sync.enriched.push(canonical_id);
                            }
                        } else {
                            let entity = Published::wrap_verified(
                                Entity {
                                    id: new_id.clone(),
                                    label: from.to_owned(),
                                    aliases: Vec::new(),
                                    kinds: Vec::new(),
                                    anchors: anchors.clone(),
                                    evidence: Evidence {
                                        source: Source::Intent {
                                            spec_id: export.spec.clone(),
                                        },
                                        quote: quote.clone(),
                                    },
                                    merged_into: None,
                                },
                                CodeVerified::make_by_filter(),
                            )
                            .take_inner();
                            working.project.insert(new_id.clone(), entity);
                            created_set.insert(new_id.clone());
                            sync.created.push(new_id);
                        }
                    }
                }

                if !to.is_empty() {
                    let looks_like_path = to.contains('/') || to.contains('#');
                    let resolved = working
                        .find_named(to)
                        .or_else(|| looks_like_path.then(|| working.find_anchored(to)).flatten());
                    if resolved.is_none()
                        && let Ok(new_id) = EntityId::make(to)
                        && !working.personal_only.contains_key(&new_id)
                        && !working.project.contains_key(&new_id)
                    {
                        let normalized_to = normalize_anchor(to);
                        let file_part = split_anchor_file(&normalized_to);
                        let to_anchors = if looks_like_path
                            && !normalized_to.is_empty()
                            && !file_part.is_empty()
                            && !is_outside_project(&file_part)
                        {
                            vec![normalized_to]
                        } else {
                            Vec::new()
                        };
                        let entity = Published::wrap_verified(
                            Entity {
                                id: new_id.clone(),
                                label: to.to_owned(),
                                aliases: Vec::new(),
                                kinds: Vec::new(),
                                anchors: to_anchors,
                                evidence: Evidence {
                                    source: Source::Intent {
                                        spec_id: export.spec.clone(),
                                    },
                                    quote,
                                },
                                merged_into: None,
                            },
                            CodeVerified::make_by_filter(),
                        )
                        .take_inner();
                        working.project.insert(new_id.clone(), entity);
                        created_set.insert(new_id.clone());
                        sync.created.push(new_id);
                    }
                }
            }

            if working.project != original_project {
                self.write_project_entities(&working.project)?;
            }
            Ok(sync)
        })
    }

    pub fn import_intent(&self, export: &SpecExport) -> Result<IntentImport, StoreError> {
        self.run_locked(|| {
            let path = self.locate_intent_file(&export.spec);
            let kept: Vec<String> = export
                .blocks
                .iter()
                .filter_map(|block| export.make_item_id(block).ok())
                .map(|id| id.format_iri())
                .collect();
            let removed: Vec<(String, String)> = read_export_file(&path)?
                .map(|existing| {
                    sort_blocks(&existing)
                        .into_iter()
                        .filter_map(|block| {
                            let iri = existing.make_item_id(&block).ok()?.format_iri();
                            (!kept.contains(&iri))
                                .then(|| (iri, format!("{}:{}", existing.spec, block.id)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let missing_replaced = self.find_missing_replaced(export)?;
            let broken_links = self.find_broken_links(export, &removed)?;
            crate::store::write_atomic(&path, &write_intent_file(export))?;
            Ok(IntentImport {
                path,
                missing_replaced,
                removed: removed.into_iter().map(|(_, name)| name).collect(),
                broken_links,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs::OpenOptions;
    use std::time::{Duration, Instant};

    use vg_model::{BlockKind, SpecField};

    use super::*;
    use crate::Sharing;

    fn make_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();
        (dir, store)
    }

    fn make_block(id: &str, fields: &[(&str, &str)]) -> SpecBlock {
        let kind = BlockKind::find(&id[..1]).unwrap();
        SpecBlock {
            id: id.into(),
            kind,
            title: format!("title of {id}"),
            text: format!("body of {id}"),
            file: "docs/specs/2026-12-09-refund/spec.html".into(),
            line: 7,
            hash: "0a1b2c3d".into(),
            fields: fields
                .iter()
                .map(|(name, value)| SpecField {
                    name: (*name).into(),
                    value: (*value).into(),
                    line: 8,
                })
                .collect(),
        }
    }

    fn make_export(spec: &str, blocks: Vec<SpecBlock>) -> SpecExport {
        SpecExport {
            format: 1,
            spec: spec.into(),
            file: format!("docs/specs/{spec}/spec.html"),
            blocks,
            work: Vec::new(),
        }
    }

    fn make_all_kinds() -> Vec<SpecBlock> {
        vec![
            make_block(
                "M2",
                &[
                    ("from", "Refund"),
                    ("rel", "runsOn"),
                    ("to", "Queue"),
                    ("at", "src/refund.rs#refund, no/such/file.rs"),
                ],
            ),
            make_block("D10", &[("by", "사람"), ("status", "decided")]),
            make_block("O1", &[]),
            make_block("I1", &[("basis", "D2"), ("at", "src/invariant.rs")]),
            make_block("X3", &[("source", "src/lib.rs:1-4@abc")]),
            make_block("D2", &[("depends", "D10"), ("replaces", "D10")]),
            make_block("A1", &[("covers", "I1, D2"), ("check", "tests/a.rs")]),
            make_block("R1", &[]),
            make_block("F1", &[("basis", "D2")]),
        ]
    }

    fn read_folder(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in fs::read_dir(&next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.insert(path.clone(), fs::read(&path).unwrap());
                }
            }
        }
        files
    }

    #[test]
    fn orders_items_by_kind_letter_then_number() {
        let text = write_intent_file(&make_export("2026-12-09-refund", make_all_kinds()));
        let parsed = read_spec_export(&text).unwrap();
        let ids: Vec<&str> = parsed.blocks.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["D2", "D10", "I1", "A1", "F1", "R1", "X3", "O1", "M2"]);
    }

    #[test]
    fn the_same_blocks_in_any_order_give_the_same_bytes() {
        let first = write_intent_file(&make_export("2026-12-09-refund", make_all_kinds()));
        let mut shuffled = make_all_kinds();
        shuffled.reverse();
        shuffled.swap(0, 4);
        let second = write_intent_file(&make_export("2026-12-09-refund", shuffled));
        assert_eq!(first, second);
    }

    #[test]
    fn replaces_becomes_a_supersedes_link_and_a_missing_target_is_reported() {
        let (_dir, store) = make_store();
        let export = make_export(
            "2026-12-09-refund",
            vec![
                make_block("D1", &[("replaces", "D2, 2026-12-01-old:D3")]),
                make_block("D2", &[]),
            ],
        );
        let report = store.import_intent(&export).unwrap();
        assert_eq!(
            report.missing_replaced,
            [IntentLink {
                from: "2026-12-09-refund:D1".into(),
                to: "2026-12-01-old:D3".into()
            }]
        );
        store
            .import_intent(&make_export("2026-12-01-old", vec![make_block("D3", &[])]))
            .unwrap();
        assert!(
            store
                .import_intent(&export)
                .unwrap()
                .missing_replaced
                .is_empty()
        );
    }

    #[test]
    fn importing_again_warns_about_removed_blocks_and_links_to_them() {
        let (_dir, store) = make_store();
        let first = make_export(
            "2026-12-09-refund",
            vec![
                make_block("D1", &[]),
                make_block("D2", &[]),
                make_block("I1", &[]),
            ],
        );
        store.import_intent(&first).unwrap();
        store
            .import_intent(&make_export(
                "2026-12-10-later",
                vec![make_block("D1", &[("basis", "2026-12-09-refund:D2")])],
            ))
            .unwrap();
        let again = make_export(
            "2026-12-09-refund",
            vec![make_block("I1", &[]), make_block("D1", &[])],
        );
        let report = store.import_intent(&again).unwrap();
        assert_eq!(report.removed, ["2026-12-09-refund:D2"]);
        assert_eq!(
            report.broken_links,
            [IntentLink {
                from: "2026-12-10-later:D1".into(),
                to: "2026-12-09-refund:D2".into()
            }]
        );
    }

    #[test]
    fn import_changes_only_its_intent_file() {
        let (dir, store) = make_store();
        store
            .import_intent(&make_export(
                "2026-12-10-later",
                vec![make_block("D1", &[])],
            ))
            .unwrap();
        let before = read_folder(dir.path());
        let report = store
            .import_intent(&make_export("2026-12-09-refund", make_all_kinds()))
            .unwrap();
        let mut after = read_folder(dir.path());
        assert!(after.remove(&report.path).is_some());
        assert_eq!(before, after);
    }

    #[test]
    fn a_held_lock_fails_after_two_seconds_and_leaves_the_file() {
        let (_dir, store) = make_store();
        let first = make_export("2026-12-09-refund", vec![make_block("D1", &[])]);
        let path = store.import_intent(&first).unwrap().path;
        let before = fs::read(&path).unwrap();
        let holder = OpenOptions::new()
            .write(true)
            .open(store.locate_root().join(".lock"))
            .unwrap();
        holder.try_lock().unwrap();
        let started = Instant::now();
        let result = store.import_intent(&make_export("2026-12-09-refund", make_all_kinds()));
        assert!(matches!(result, Err(StoreError::Busy { .. })));
        assert!(started.elapsed() >= Duration::from_secs(2));
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn work_records_are_written_in_order_and_read_back() {
        let (_dir, store) = make_store();
        let mut export = make_export("2026-12-09-refund", make_all_kinds());
        export.work = vec![
            vg_model::WorkRecord {
                items: vec!["I1".into(), "D2".into()],
                files: vec!["src/refund.rs".into(), "src/unused.rs".into()],
            },
            vg_model::WorkRecord {
                items: vec!["M2".into()],
                files: vec!["src/queue.rs".into()],
            },
        ];
        store.import_intent(&export).unwrap();
        let layer = store.read_intent_layer().unwrap();
        assert!(layer.broken.is_empty());
        assert_eq!(layer.items.len(), 9);
        assert_eq!(
            layer.work,
            [
                WorkEntry {
                    iri: "urn:vg:intent:2026-12-09-refund-work1".into(),
                    spec: "2026-12-09-refund".into(),
                    items: vec![
                        "urn:vg:intent:2026-12-09-refund-i1".into(),
                        "urn:vg:intent:2026-12-09-refund-d2".into()
                    ],
                    files: vec!["src/refund.rs".into(), "src/unused.rs".into()],
                },
                WorkEntry {
                    iri: "urn:vg:intent:2026-12-09-refund-work2".into(),
                    spec: "2026-12-09-refund".into(),
                    items: vec!["urn:vg:intent:2026-12-09-refund-m2".into()],
                    files: vec!["src/queue.rs".into()],
                },
            ]
        );
    }

    fn make_doc_evidence(quote: &str) -> vg_model::Evidence {
        vg_model::Evidence {
            source: vg_model::Source::Document {
                path: "docs/a.md".into(),
            },
            quote: quote.into(),
        }
    }

    #[test]
    fn sync_entities_creates_enriches_resolves_aliases_and_skips_personal_and_outside_paths() {
        let dir = tempfile::tempdir().unwrap();
        let personal_dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).add_personal(Some(personal_dir.path().to_path_buf()));
        store.init(Sharing::Team).unwrap();

        let personal_entity = Entity {
            id: EntityId::make("personal-vault").unwrap(),
            label: "Personal Vault".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: make_doc_evidence("personal"),
            merged_into: None,
        };
        let personal_path = personal_dir.path().join(crate::ENTITIES_FILE);
        fs::write(
            &personal_path,
            format!("{}\n", serde_json::to_string(&personal_entity).unwrap()),
        )
        .unwrap();
        let personal_before = fs::read_to_string(&personal_path).unwrap();

        let canonical_pay = Entity {
            id: EntityId::make("payment-service").unwrap(),
            label: "payment service".into(),
            aliases: vec!["pay-svc".into()],
            kinds: Vec::new(),
            anchors: vec!["./src/pay.rs#pay".into()],
            evidence: make_doc_evidence("payment service"),
            merged_into: None,
        };
        let merged_pay = Entity {
            id: EntityId::make("legacy-pay").unwrap(),
            label: "legacy pay".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: make_doc_evidence("legacy pay"),
            merged_into: Some(canonical_pay.id.clone()),
        };
        let ledger = Entity {
            id: EntityId::make("ledger").unwrap(),
            label: "Ledger".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: vec!["src/ledger.ts#Ledger".into()],
            evidence: make_doc_evidence("ledger"),
            merged_into: None,
        };
        for entity in [canonical_pay.clone(), merged_pay, ledger.clone()] {
            store
                .publish_entity(&Published::wrap_original(entity))
                .unwrap();
        }

        let export = make_export(
            "2026-12-14-refund",
            vec![
                make_block(
                    "M1",
                    &[
                        ("from", "legacy_pay"),
                        ("rel", "calls"),
                        ("to", "refund queue"),
                        (
                            "at",
                            "src/pay.rs#pay, src/refund.rs#refund, ../outside.rs, /abs/bad.rs",
                        ),
                    ],
                ),
                make_block(
                    "M2",
                    &[
                        ("from", "refund queue"),
                        ("rel", "writesTo"),
                        ("to", "src/store.ts#Store"),
                        ("at", "src/queue.rs"),
                    ],
                ),
                make_block(
                    "M3",
                    &[
                        ("from", "Ledger Service"),
                        ("rel", "uses"),
                        ("to", "Personal Vault"),
                        ("at", "src/ledger.ts"),
                    ],
                ),
                make_block(
                    "M4",
                    &[
                        ("from", "Personal Vault"),
                        ("rel", "reads"),
                        ("to", "src/ledger.ts"),
                        ("at", "src/personal_call.rs"),
                    ],
                ),
            ],
        );

        let sync = store.sync_entities_from_intent(&export).unwrap();
        assert_eq!(
            sync.created,
            vec![
                EntityId::make("refund queue").unwrap(),
                EntityId::make("src/store.ts#Store").unwrap(),
            ]
        );
        assert_eq!(
            sync.enriched,
            vec![canonical_pay.id.clone(), ledger.id.clone()]
        );

        let ontology = store.load().unwrap();
        let pay_loaded = ontology.find_entity(&canonical_pay.id).unwrap();
        assert_eq!(
            pay_loaded.anchors,
            vec!["./src/pay.rs#pay", "src/refund.rs#refund"]
        );

        let queue_loaded = ontology.find_named_entity("refund queue").unwrap();
        assert_eq!(queue_loaded.anchors, vec!["src/queue.rs"]);
        assert_eq!(
            queue_loaded.evidence.source,
            Source::Intent {
                spec_id: "2026-12-14-refund".into(),
            }
        );

        let store_loaded = ontology.find_anchored_entity("src/store.ts").unwrap();
        assert_eq!(store_loaded.anchors, vec!["src/store.ts#Store"]);

        let ledger_loaded = ontology.find_entity(&ledger.id).unwrap();
        assert_eq!(
            ledger_loaded.anchors,
            vec!["src/ledger.ts#Ledger", "src/ledger.ts"]
        );

        let project_entities_text =
            fs::read_to_string(store.locate_root().join("ontology/entities.jsonl")).unwrap();
        assert!(!project_entities_text.contains("personal-vault"));
        assert_eq!(fs::read_to_string(&personal_path).unwrap(), personal_before);

        let entities_path = store.locate_root().join("ontology/entities.jsonl");
        let before_bytes = fs::read(&entities_path).unwrap();
        let second = store.sync_entities_from_intent(&export).unwrap();
        assert!(second.created.is_empty());
        assert!(second.enriched.is_empty());
        assert_eq!(fs::read(&entities_path).unwrap(), before_bytes);

        assert!(
            store
                .read_intent_export("2026-12-14-refund")
                .unwrap()
                .is_none()
        );
        store.import_intent(&export).unwrap();
        assert_eq!(
            store.read_intent_export("2026-12-14-refund").unwrap(),
            Some(export)
        );
    }
}
