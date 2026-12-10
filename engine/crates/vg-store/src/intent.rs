use std::fs;
use std::path::{Path, PathBuf};

use oxrdf::{NamedOrBlankNode, Term as RdfValue};
use oxttl::TurtleParser;
use vg_model::{IntentId, SpecBlock, SpecExport, is_spec_id, turtle, vocab};

use crate::{Store, StoreError};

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
struct StoredIntentItem {
    iri: String,
    spec: String,
    block: String,
    links: Vec<String>,
}

impl StoredIntentItem {
    fn format_name(&self) -> String {
        format!("{}:{}", self.spec, self.block)
    }
}

fn parse_intent_items(file: &Path, text: &str) -> Result<Vec<StoredIntentItem>, StoreError> {
    let mut items: Vec<StoredIntentItem> = Vec::new();
    for triple in TurtleParser::new().for_reader(text.as_bytes()) {
        let triple = triple.map_err(|err| StoreError::Turtle {
            file: file.display().to_string(),
            message: err.to_string(),
        })?;
        let NamedOrBlankNode::NamedNode(subject) = &triple.subject else {
            continue;
        };
        let predicate = triple.predicate.as_str();
        let at = match items.iter().position(|item| item.iri == subject.as_str()) {
            Some(at) => at,
            None => {
                items.push(StoredIntentItem {
                    iri: subject.as_str().to_owned(),
                    ..StoredIntentItem::default()
                });
                items.len() - 1
            }
        };
        let item = &mut items[at];
        match &triple.object {
            RdfValue::Literal(literal) if predicate == vocab::SPEC => {
                literal.value().clone_into(&mut item.spec);
            }
            RdfValue::Literal(literal) if predicate == vocab::BLOCK_ID => {
                literal.value().clone_into(&mut item.block);
            }
            RdfValue::NamedNode(object) if vocab::INTENT_LINKS.contains(&predicate) => {
                item.links.push(object.as_str().to_owned());
            }
            _ => {}
        }
    }
    items.retain(|item| !item.spec.is_empty() && !item.block.is_empty());
    Ok(items)
}

fn read_intent_items(path: &Path) -> Result<Vec<StoredIntentItem>, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => parse_intent_items(path, &text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(StoreError::wrap_io(path)(err)),
    }
}

fn sort_blocks(export: &SpecExport) -> Vec<&SpecBlock> {
    let mut blocks: Vec<&SpecBlock> = export.blocks.iter().collect();
    blocks.sort_by(|left, right| {
        (left.kind, left.read_number(), &left.id).cmp(&(right.kind, right.read_number(), &right.id))
    });
    blocks
}

#[must_use]
pub fn write_intent_file(export: &SpecExport) -> String {
    let mut out = vocab::HEADER.to_owned();
    for block in sort_blocks(export) {
        let Ok(id) = export.make_item_id(block) else {
            continue;
        };
        let Some(item) = turtle::write_intent_item(export, block) else {
            continue;
        };
        let iri = id.format_iri();
        out.push_str(&format!("\n# vg:begin <{iri}>\n{item}# vg:end <{iri}>\n"));
    }
    out
}

fn name_reference(spec: &str, reference: &str) -> String {
    let reference = reference.trim();
    if reference.contains(':') {
        reference.to_owned()
    } else {
        format!("{spec}:{reference}")
    }
}

impl Store {
    #[must_use]
    pub fn locate_intent_folder(&self) -> PathBuf {
        self.locate_root().join("ontology").join("intent")
    }

    #[must_use]
    pub fn locate_intent_file(&self, spec: &str) -> PathBuf {
        self.locate_intent_folder().join(format!("{spec}.ttl"))
    }

    fn has_intent_item(
        &self,
        export: &SpecExport,
        id: &IntentId,
        owner: &str,
    ) -> Result<bool, StoreError> {
        let iri = id.format_iri();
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
        Ok(read_intent_items(&self.locate_intent_file(owner))?
            .iter()
            .any(|item| item.iri == iri))
    }

    fn find_missing_replaced(&self, export: &SpecExport) -> Result<Vec<IntentLink>, StoreError> {
        let mut missing = Vec::new();
        for block in sort_blocks(export) {
            for field in block.fields.iter().filter(|field| field.name == "replaces") {
                for reference in field.value.split(',') {
                    let Some(id) = turtle::resolve_intent_reference(&export.spec, reference) else {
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
        removed: &[StoredIntentItem],
    ) -> Result<Vec<IntentLink>, StoreError> {
        let folder = self.locate_intent_folder();
        let mut paths = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "ttl"))
                .filter(|path| *path != self.locate_intent_file(&export.spec))
                .collect::<Vec<_>>(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(StoreError::wrap_io(&folder)(err)),
        };
        paths.sort();
        let mut broken = Vec::new();
        for path in paths {
            for item in read_intent_items(&path)? {
                for target in removed {
                    if item.links.contains(&target.iri) {
                        broken.push(IntentLink {
                            from: item.format_name(),
                            to: target.format_name(),
                        });
                    }
                }
            }
        }
        Ok(broken)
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
            let removed: Vec<StoredIntentItem> = read_intent_items(&path)?
                .into_iter()
                .filter(|item| !kept.contains(&item.iri))
                .collect();
            let missing_replaced = self.find_missing_replaced(export)?;
            let broken_links = self.find_broken_links(export, &removed)?;
            crate::store::write_atomic(&path, &write_intent_file(export))?;
            Ok(IntentImport {
                path,
                missing_replaced,
                removed: removed.iter().map(StoredIntentItem::format_name).collect(),
                broken_links,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vg_model::{BlockKind, SpecField};

    use std::fs::OpenOptions;
    use std::time::{Duration, Instant};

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

    fn list_markers(text: &str) -> Vec<String> {
        text.lines()
            .filter_map(|line| line.strip_prefix("# vg:begin <urn:vg:intent:2026-12-09-refund-"))
            .map(|tail| tail.trim_end_matches('>').to_owned())
            .collect()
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
        assert_eq!(
            list_markers(&text),
            ["d2", "d10", "i1", "a1", "f1", "r1", "x3", "o1", "m2"]
        );
    }

    #[test]
    fn the_same_blocks_in_any_order_give_the_same_bytes() {
        let first = write_intent_file(&make_export("2026-12-09-refund", make_all_kinds()));
        let mut shuffled = make_all_kinds();
        shuffled.reverse();
        shuffled.swap(0, 4);
        let second = write_intent_file(&make_export("2026-12-09-refund", shuffled));
        assert_eq!(first, second);
        assert!(first.starts_with(vocab::HEADER));
    }

    #[test]
    fn every_item_sits_between_begin_and_end_lines() {
        let text = write_intent_file(&make_export("2026-12-09-refund", make_all_kinds()));
        for block in make_all_kinds() {
            let iri = IntentId::make("2026-12-09-refund", &block.id)
                .unwrap()
                .format_iri();
            let begin = text.find(&format!("# vg:begin <{iri}>\n")).unwrap();
            let end = text.find(&format!("# vg:end <{iri}>\n")).unwrap();
            assert!(begin < end);
            assert!(text[begin..end].contains(&format!("<{iri}> a vg:IntentItem")));
        }
    }

    #[test]
    fn the_file_holds_no_time_frame_or_term() {
        let text = write_intent_file(&make_export("2026-12-09-refund", make_all_kinds()));
        for absent in [
            "vg:Term",
            "vg:Kind",
            "vg:RelationDefinition",
            "urn:vg:term:",
            "urn:vg:kind:",
            "Time",
            "time",
        ] {
            assert!(!text.contains(absent), "{absent} is in the file");
        }
    }

    #[test]
    fn the_file_is_turtle_with_the_source_place_and_links() {
        let (_dir, store) = make_store();
        let export = make_export("2026-12-09-refund", make_all_kinds());
        let report = store.import_intent(&export).unwrap();
        assert_eq!(report.path, store.locate_intent_file("2026-12-09-refund"));
        let text = fs::read_to_string(&report.path).unwrap();
        let items = parse_intent_items(&report.path, &text).unwrap();
        assert_eq!(items.len(), 9);
        let a1 = items.iter().find(|item| item.block == "A1").unwrap();
        assert_eq!(a1.spec, "2026-12-09-refund");
        assert_eq!(
            a1.links,
            [
                "urn:vg:intent:2026-12-09-refund-i1",
                "urn:vg:intent:2026-12-09-refund-d2"
            ]
        );
        assert!(text.contains("vg:at \"no/such/file.rs\""));
        assert!(text.contains("vg:at \"src/invariant.rs\""));
        assert!(text.contains("vg:sourceFile \"docs/specs/2026-12-09-refund/spec.html\""));
        assert!(text.contains("vg:dependsOn <urn:vg:intent:2026-12-09-refund-d10>"));
        let by = text.find("vg:name \"by\"").unwrap();
        let status = text.find("vg:name \"status\"").unwrap();
        assert!(by < status);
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
        let text = fs::read_to_string(&report.path).unwrap();
        assert!(text.contains("vg:supersedes <urn:vg:intent:2026-12-09-refund-d2>"));
        assert!(text.contains("vg:supersedes <urn:vg:intent:2026-12-01-old-d3>"));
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
    fn a_replaces_target_outside_any_spec_id_is_missing_and_reads_no_file() {
        let (_dir, store) = make_store();
        let export = make_export(
            "2026-12-09-refund",
            vec![make_block("D1", &[("replaces", "../../x:D3")])],
        );
        let report = store.import_intent(&export).unwrap();
        assert_eq!(report.missing_replaced.len(), 1);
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
        let text = fs::read_to_string(&report.path).unwrap();
        assert!(!text.contains("2026-12-09-refund-d2"));
        assert_eq!(text, write_intent_file(&again));
    }

    #[test]
    fn import_changes_only_its_intent_file() {
        let (dir, store) = make_store();
        fs::write(
            store.locate_root().join("ontology").join("terms.ttl"),
            "# terms\n",
        )
        .unwrap();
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
}
