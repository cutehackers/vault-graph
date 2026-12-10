use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use oxrdf::{BlankNode, NamedOrBlankNode, Term as RdfValue};
use oxttl::TurtleParser;
use vg_model::{IntentId, SpecBlock, SpecExport, is_spec_id, turtle, vocab};

use crate::{Store, StoreError};

const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";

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
pub struct IntentEntry {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub places: Vec<String>,
    pub supersedes: Vec<String>,
    pub covers: Vec<String>,
    pub checks: Vec<String>,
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct StoredIntentItem {
    iri: String,
    spec: String,
    block: String,
    kind: String,
    title: String,
    places: Vec<String>,
    links: Vec<String>,
    supersedes: Vec<String>,
    covers: Vec<String>,
    checks: Vec<String>,
    named_fields: Vec<(String, String)>,
    fields: Option<BlankNode>,
    implements: Vec<String>,
    files: Vec<String>,
    is_work: bool,
}

impl StoredIntentItem {
    fn format_name(&self) -> String {
        format!("{}:{}", self.spec, self.block)
    }
}

#[derive(Debug, Default)]
struct FieldNodes {
    names: HashMap<BlankNode, String>,
    values: HashMap<BlankNode, String>,
    firsts: HashMap<BlankNode, BlankNode>,
    rests: HashMap<BlankNode, BlankNode>,
}

impl FieldNodes {
    fn record(&mut self, subject: &BlankNode, predicate: &str, object: &RdfValue) {
        match object {
            RdfValue::Literal(literal) if predicate == vocab::NAME => {
                self.names
                    .insert(subject.clone(), literal.value().to_owned());
            }
            RdfValue::Literal(literal) if predicate == vocab::VALUE => {
                self.values
                    .insert(subject.clone(), literal.value().to_owned());
            }
            RdfValue::BlankNode(object) if predicate == RDF_FIRST => {
                self.firsts.insert(subject.clone(), object.clone());
            }
            RdfValue::BlankNode(object) if predicate == RDF_REST => {
                self.rests.insert(subject.clone(), object.clone());
            }
            _ => {}
        }
    }

    fn list_fields(&self, head: &BlankNode) -> Vec<(String, String)> {
        let mut fields = Vec::new();
        let mut next = Some(head);
        let mut seen = 0;
        while let Some(node) = next {
            seen += 1;
            if seen > self.rests.len() + 1 {
                break;
            }
            if let Some(field) = self.firsts.get(node)
                && let Some(name) = self.names.get(field)
                && let Some(value) = self.values.get(field)
            {
                fields.push((name.clone(), value.clone()));
            }
            next = self.rests.get(node);
        }
        fields
    }
}

fn parse_intent_items(file: &Path, text: &str) -> Result<Vec<StoredIntentItem>, StoreError> {
    let mut items: Vec<StoredIntentItem> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut fields = FieldNodes::default();
    for triple in TurtleParser::new().for_reader(text.as_bytes()) {
        let triple = triple.map_err(|err| StoreError::Turtle {
            file: file.display().to_string(),
            message: err.to_string(),
        })?;
        let subject = match &triple.subject {
            NamedOrBlankNode::NamedNode(subject) => subject,
            NamedOrBlankNode::BlankNode(subject) => {
                fields.record(subject, triple.predicate.as_str(), &triple.object);
                continue;
            }
        };
        let predicate = triple.predicate.as_str();
        let at = match positions.get(subject.as_str()) {
            Some(at) => *at,
            None => {
                items.push(StoredIntentItem {
                    iri: subject.as_str().to_owned(),
                    ..StoredIntentItem::default()
                });
                positions.insert(subject.as_str().to_owned(), items.len() - 1);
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
            RdfValue::Literal(literal) if predicate == vocab::BLOCK_KIND => {
                literal.value().clone_into(&mut item.kind);
            }
            RdfValue::Literal(literal) if predicate == vocab::RDFS_LABEL => {
                literal.value().clone_into(&mut item.title);
            }
            RdfValue::Literal(literal) if predicate == vocab::AT => {
                item.places.push(literal.value().to_owned());
            }
            RdfValue::Literal(literal) if predicate == vocab::CHANGES_FILE => {
                item.files.push(literal.value().to_owned());
            }
            RdfValue::NamedNode(object) if predicate == vocab::RDF_TYPE => {
                if object.as_str() == vocab::WORK_RECORD {
                    item.is_work = true;
                }
            }
            RdfValue::BlankNode(object) if predicate == vocab::FIELDS => {
                item.fields = Some(object.clone());
            }
            RdfValue::NamedNode(object) if predicate == vocab::IMPLEMENTS => {
                item.implements.push(object.as_str().to_owned());
            }
            RdfValue::NamedNode(object) if vocab::INTENT_LINKS.contains(&predicate) => {
                item.links.push(object.as_str().to_owned());
                if predicate == vocab::SUPERSEDES {
                    item.supersedes.push(object.as_str().to_owned());
                }
                if predicate == vocab::COVERS {
                    item.covers.push(object.as_str().to_owned());
                }
            }
            _ => {}
        }
    }
    items.retain(|item| !item.spec.is_empty() && (item.is_work || !item.block.is_empty()));
    for item in &mut items {
        if let Some(head) = &item.fields {
            item.named_fields = fields.list_fields(head);
            item.checks = split_checks(&item.named_fields);
        }
    }
    Ok(items)
}

fn split_checks(fields: &[(String, String)]) -> Vec<String> {
    fields
        .iter()
        .filter(|(name, _)| name == "check")
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn split_entries(items: Vec<StoredIntentItem>, layer: &mut IntentLayer) {
    for item in items {
        if item.is_work {
            layer.work.push(WorkEntry {
                iri: item.iri,
                spec: item.spec,
                items: item.implements,
                files: item.files,
            });
        } else {
            layer.items.push(IntentEntry {
                iri: item.iri,
                spec: item.spec,
                block: item.block,
                kind: item.kind,
                title: item.title,
                places: item.places,
                supersedes: item.supersedes,
                covers: item.covers,
                checks: item.checks,
                fields: item.named_fields,
            });
        }
    }
}

pub fn read_intent_text(name: &Path, text: &str) -> Result<IntentLayer, StoreError> {
    let mut layer = IntentLayer::default();
    split_entries(parse_intent_items(name, text)?, &mut layer);
    Ok(layer)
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
    for ordinal in 0..export.work.len() {
        let Ok(id) = export.make_work_id(ordinal) else {
            continue;
        };
        let Some(record) = turtle::write_work_record(export, ordinal) else {
            continue;
        };
        let iri = id.format_iri();
        out.push_str(&format!("\n# vg:begin <{iri}>\n{record}# vg:end <{iri}>\n"));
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

    pub fn list_intent_files(&self) -> Result<Vec<PathBuf>, StoreError> {
        let folder = self.locate_intent_folder();
        let mut paths = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "ttl"))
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
            match read_intent_items(&path) {
                Ok(items) => split_entries(items, &mut layer),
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
                .filter(|item| !item.is_work && !kept.contains(&item.iri))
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
    #[test]
    fn work_records_are_written_after_the_items_in_order_and_read_back() {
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
        let first = write_intent_file(&export);
        let mut shuffled = export.clone();
        shuffled.blocks.reverse();
        assert_eq!(first, write_intent_file(&shuffled));
        let m2 = first
            .find("# vg:begin <urn:vg:intent:2026-12-09-refund-m2>")
            .unwrap();
        let work1 = first
            .find("# vg:begin <urn:vg:intent:2026-12-09-refund-work1>")
            .unwrap();
        let work2 = first
            .find("# vg:begin <urn:vg:intent:2026-12-09-refund-work2>")
            .unwrap();
        assert!(m2 < work1 && work1 < work2);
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

    #[test]
    fn the_layer_holds_kind_title_places_and_replacements() {
        let (_dir, store) = make_store();
        store
            .import_intent(&make_export("2026-12-09-refund", make_all_kinds()))
            .unwrap();
        let layer = store.read_intent_layer().unwrap();
        let m2 = layer.items.iter().find(|item| item.block == "M2").unwrap();
        assert_eq!(m2.kind, "M");
        assert_eq!(m2.title, "title of M2");
        assert_eq!(m2.places, ["src/refund.rs#refund", "no/such/file.rs"]);
        let d2 = layer.items.iter().find(|item| item.block == "D2").unwrap();
        assert_eq!(d2.supersedes, ["urn:vg:intent:2026-12-09-refund-d10"]);
    }

    #[test]
    fn a_broken_intent_file_is_skipped_and_named() {
        let (_dir, store) = make_store();
        store
            .import_intent(&make_export(
                "2026-12-09-refund",
                vec![make_block("D1", &[])],
            ))
            .unwrap();
        fs::write(
            store.locate_intent_file("2026-12-08-broken"),
            "<urn:x> a .\n",
        )
        .unwrap();
        let layer = store.read_intent_layer().unwrap();
        assert_eq!(layer.items.len(), 1);
        assert_eq!(layer.broken.len(), 1);
        assert!(
            layer.broken[0].contains("2026-12-08-broken.ttl"),
            "{}",
            layer.broken[0]
        );
    }

    #[test]
    fn no_intent_folder_is_an_empty_layer() {
        let (_dir, store) = make_store();
        assert_eq!(store.read_intent_layer().unwrap(), IntentLayer::default());
        assert!(store.list_intent_files().unwrap().is_empty());
    }
    #[test]
    fn importing_the_same_work_records_again_warns_about_nothing() {
        let (_dir, store) = make_store();
        let mut export = make_export("2026-12-09-refund", vec![make_block("I1", &[])]);
        export.work = vec![vg_model::WorkRecord {
            items: vec!["I1".into()],
            files: vec!["src/refund.rs".into()],
        }];
        store.import_intent(&export).unwrap();
        let again = store.import_intent(&export).unwrap();
        assert!(again.removed.is_empty(), "{:?}", again.removed);
        export.work.clear();
        let fewer = store.import_intent(&export).unwrap();
        assert!(fewer.removed.is_empty(), "{:?}", fewer.removed);
    }
}
