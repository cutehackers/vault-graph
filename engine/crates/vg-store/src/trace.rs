use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use vg_model::is_spec_id;
use vg_model::trace::{TraceLink, read_trace_lines, write_trace_lines};

use crate::store::{TRACE_IGNORED, write_atomic};
use crate::{Store, StoreError};

pub fn read_trace_text(name: &Path, text: &str) -> Result<Vec<TraceLink>, StoreError> {
    read_trace_lines(text).map_err(|err| StoreError::JsonLine {
        file: name.display().to_string(),
        line: 1,
        message: err.to_string(),
    })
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
        self.locate_trace_folder().join(format!("{spec}.jsonl"))
    }

    pub fn list_trace_files(&self) -> Result<Vec<PathBuf>, StoreError> {
        let folder = self.locate_trace_folder();
        let mut paths = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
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

    pub fn read_all_traces(&self) -> Result<Vec<TraceLink>, StoreError> {
        let mut all = Vec::new();
        for path in self.list_trace_files()? {
            let text = fs::read_to_string(&path).map_err(StoreError::wrap_io(&path))?;
            if let Ok(links) = read_trace_text(&path, &text) {
                all.extend(links);
            }
        }
        all.sort();
        Ok(all)
    }

    pub fn write_traces(
        &self,
        traces: &BTreeMap<String, Vec<TraceLink>>,
    ) -> Result<(), StoreError> {
        let mut planned: Vec<(PathBuf, Option<String>)> = Vec::new();
        for (spec, links) in traces {
            let path = self.locate_trace_file(spec);
            check_spec_name(&path, spec)?;
            let text = (!links.is_empty()).then(|| write_trace_lines(links));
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
