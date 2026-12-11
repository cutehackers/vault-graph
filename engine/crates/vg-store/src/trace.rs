use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use oxrdf::{NamedOrBlankNode, Term as RdfValue};
use oxttl::TurtleParser;
use vg_model::trace::{TraceLink, write_trace_file};
use vg_model::{IntentId, is_spec_id, vocab};

use crate::store::{TRACE_IGNORED, write_atomic};
use crate::{Store, StoreError};

#[derive(Debug, Default)]
struct StoredTraceLink {
    is_link: bool,
    items: Vec<String>,
    places: Vec<String>,
    files: Vec<String>,
    evidence_lines: Vec<String>,
    commits: Vec<String>,
}

fn take_one(values: Vec<String>, field: &str) -> Result<String, String> {
    let mut values = values.into_iter();
    match (values.next(), values.next()) {
        (Some(value), None) => Ok(value),
        (None, _) => Err(format!("has no {field}")),
        (Some(_), Some(_)) => Err(format!("has more than one {field}")),
    }
}

impl StoredTraceLink {
    fn record(&mut self, predicate: &str, object: &RdfValue) {
        match object {
            RdfValue::NamedNode(object) if predicate == vocab::RDF_TYPE => {
                self.is_link |= object.as_str() == vocab::TRACE_LINK;
            }
            RdfValue::NamedNode(object) if predicate == vocab::TRACES => {
                self.items.push(object.as_str().to_owned());
            }
            RdfValue::Literal(literal) => {
                let value = literal.value().to_owned();
                match predicate {
                    vocab::PLACE => self.places.push(value),
                    vocab::IN_FILE => self.files.push(value),
                    vocab::EVIDENCE_LINE => self.evidence_lines.push(value),
                    vocab::AT_COMMIT => self.commits.push(value),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn make_link(self) -> Result<TraceLink, String> {
        let item = take_one(self.items, "intent item")?;
        Ok(TraceLink {
            item: IntentId::parse_iri(&item)
                .ok_or_else(|| format!("traces {item}, which is not an intent item"))?,
            place: take_one(self.places, "place")?,
            file: take_one(self.files, "file")?,
            evidence_line: take_one(self.evidence_lines, "evidence line")?,
            commit: take_one(self.commits, "commit")?,
        })
    }
}

pub fn read_trace_text(name: &Path, text: &str) -> Result<Vec<TraceLink>, StoreError> {
    let wrap = |message: String| StoreError::Turtle {
        file: name.display().to_string(),
        message,
    };
    let mut stored: BTreeMap<String, StoredTraceLink> = BTreeMap::new();
    for triple in TurtleParser::new().for_reader(text.as_bytes()) {
        let triple = triple.map_err(|err| wrap(err.to_string()))?;
        if let NamedOrBlankNode::NamedNode(subject) = &triple.subject {
            stored
                .entry(subject.as_str().to_owned())
                .or_default()
                .record(triple.predicate.as_str(), &triple.object);
        }
    }
    let mut links = Vec::new();
    for (iri, link) in stored.into_iter().filter(|(_, link)| link.is_link) {
        links.push(
            link.make_link()
                .map_err(|problem| wrap(format!("trace link {iri} {problem}")))?,
        );
    }
    links.sort();
    Ok(links)
}

fn check_spec_name(path: &Path, spec: &str) -> Result<(), StoreError> {
    if is_spec_id(spec) {
        Ok(())
    } else {
        Err(StoreError::wrap_io(path)(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{spec} is not a spec id"),
        )))
    }
}

fn remove_file(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(StoreError::wrap_io(path)(err)),
    }
}

impl Store {
    #[must_use]
    pub fn locate_trace_folder(&self) -> PathBuf {
        self.locate_root().join("ontology").join("trace")
    }

    #[must_use]
    pub fn locate_trace_file(&self, spec: &str) -> PathBuf {
        self.locate_trace_folder().join(format!("{spec}.ttl"))
    }

    pub fn list_trace_files(&self) -> Result<Vec<PathBuf>, StoreError> {
        let folder = self.locate_trace_folder();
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

    pub fn read_trace_file(&self, spec: &str) -> Result<Vec<TraceLink>, StoreError> {
        let path = self.locate_trace_file(spec);
        check_spec_name(&path, spec)?;
        match fs::read_to_string(&path) {
            Ok(text) => read_trace_text(&path, &text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(StoreError::wrap_io(path)(err)),
        }
    }

    pub fn write_traces(
        &self,
        traces: &BTreeMap<String, Vec<TraceLink>>,
    ) -> Result<(), StoreError> {
        let mut planned: Vec<(PathBuf, Option<String>)> = Vec::new();
        for (spec, links) in traces {
            let path = self.locate_trace_file(spec);
            check_spec_name(&path, spec)?;
            let text = (!links.is_empty()).then(|| write_trace_file(links));
            planned.push((path, text));
        }
        self.run_locked(|| {
            for (path, text) in &planned {
                match text {
                    Some(text) => write_atomic(path, text)?,
                    None => remove_file(path)?,
                }
            }
            Ok(())
        })
    }

    pub fn ignore_trace_folder(&self) -> Result<bool, StoreError> {
        let path = self.locate_root().join(".gitignore");
        self.run_locked(|| Self::ensure_lines(&path, &[TRACE_IGNORED]))
    }
}
