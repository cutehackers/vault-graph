mod manifest;

use std::collections::BTreeSet;

use crate::code_facts::{Link, LinkKind};

use manifest::{Crate, Manifests, TsConfig};

const RUST_FORMS: &[&str] = &[".rs", "/mod.rs"];
const RUST_OUTSIDE: &[&str] = &["std", "core", "alloc", "proc_macro", "test"];
const PYTHON_FORMS: &[&str] = &[".py", "/__init__.py"];
const SCRIPT_FORMS: &[&str] = &[
    "",
    ".ts",
    ".tsx",
    ".d.ts",
    ".js",
    ".jsx",
    ".mjs",
    ".cjs",
    "/index.ts",
    "/index.tsx",
    "/index.js",
    "/index.jsx",
];
const SCRIPT_EXTENSIONS: &[&str] = &[".js", ".jsx", ".mjs", ".cjs"];
const SCRIPT_FILE_EXTENSIONS: &[&str] = &["ts", "tsx", "cts", "mts", "js", "jsx", "mjs", "cjs"];
const JAVA_EXTENSION: &str = ".java";
const JAVA_PACKAGE_DEPTH: usize = 2;
const GO_EXTENSION: &str = ".go";
const GO_TEST_SUFFIX: &str = "_test.go";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolution {
    Files(Vec<String>),
    Outside,
    Unresolved(String),
}

pub(crate) struct ImportResolver {
    files: BTreeSet<String>,
    manifests: Manifests,
}

pub(crate) fn read_parent(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..at])
}

pub(crate) fn join_path(dir: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

fn is_relative(target: &str) -> bool {
    matches!(target, "." | "..") || target.starts_with("./") || target.starts_with("../")
}

fn read_extension(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or_default();
    name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

impl ImportResolver {
    pub(crate) fn load<F>(project_files: &[String], read: F) -> Self
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let files: BTreeSet<String> = project_files.iter().cloned().collect();
        let manifests = Manifests::read(&files, read);
        Self { files, manifests }
    }

    fn has(&self, path: &str) -> bool {
        self.files.contains(path)
    }

    fn has_folder(&self, dir: &str) -> bool {
        let prefix = format!("{dir}/");
        self.files
            .range(prefix.clone()..)
            .next()
            .is_some_and(|path| path.starts_with(&prefix))
    }

    fn find_first(&self, base: &str, forms: &[&str]) -> Option<String> {
        forms
            .iter()
            .map(|form| format!("{base}{form}"))
            .map(|path| path.trim_start_matches('/').to_owned())
            .find(|path| self.has(path))
    }

    fn list_folder(&self, dir: &str, extension: &str, skipped: &str) -> Vec<String> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        self.files
            .range(prefix.clone()..)
            .take_while(|path| path.starts_with(&prefix))
            .filter(|path| !path[prefix.len()..].contains('/'))
            .filter(|path| path.ends_with(extension) && !path.ends_with(skipped))
            .cloned()
            .collect()
    }

    fn list_ending_with(&self, suffix: &str) -> Vec<String> {
        let tail = format!("/{suffix}");
        self.files
            .iter()
            .filter(|path| *path == suffix || path.ends_with(&tail))
            .cloned()
            .collect()
    }

    fn find_module(
        &self,
        root: &str,
        segments: &[&str],
        forms: &[&str],
    ) -> Option<(String, usize)> {
        let mut found = None;
        let mut dir = root.to_owned();
        for (at, segment) in segments.iter().enumerate() {
            dir = join_path(&dir, segment)?;
            if let Some(file) = self.find_first(&dir, forms) {
                found = Some((file, at + 1));
            } else if !self.has_folder(&dir) {
                break;
            }
        }
        found
    }

    fn found_module(found: Option<(String, usize)>, segments: &[&str], target: &str) -> Resolution {
        match found {
            Some((file, used)) if segments.len() - used <= 1 => Resolution::Files(vec![file]),
            _ => Resolution::Unresolved(format!("{target} points to no file")),
        }
    }

    pub(crate) fn resolve(&self, from: &str, link: &Link) -> Vec<(String, Resolution)> {
        link.targets
            .iter()
            .map(|target| {
                let resolution = match link.kind {
                    LinkKind::StringPath => self.resolve_string_path(from, target),
                    LinkKind::Import => self.resolve_import(from, target),
                };
                (target.clone(), resolution)
            })
            .collect()
    }

    fn resolve_string_path(&self, from: &str, target: &str) -> Resolution {
        let path = if is_relative(target) {
            join_path(read_parent(from), target)
        } else {
            join_path("", target)
        };
        match path {
            Some(path) if self.has(&path) => Resolution::Files(vec![path]),
            _ => Resolution::Outside,
        }
    }

    fn resolve_import(&self, from: &str, target: &str) -> Resolution {
        match read_extension(from) {
            "rs" => self.resolve_rust(from, target),
            "py" => self.resolve_python(from, target),
            "go" => self.resolve_go(from, target),
            "java" => self.resolve_java(target),
            "dart" => self.resolve_dart(from, target),
            extension if SCRIPT_FILE_EXTENSIONS.contains(&extension) => {
                self.resolve_script(from, target)
            }
            _ => Resolution::Outside,
        }
    }

    fn found(file: Option<String>, target: &str) -> Resolution {
        file.map_or_else(
            || Resolution::Unresolved(format!("{target} points to no file")),
            |file| Resolution::Files(vec![file]),
        )
    }

    fn find_rust_module(&self, from: &str, krate: &Crate) -> (String, String) {
        if from == krate.root {
            return (from.to_owned(), krate.src.clone());
        }
        let inside_src = from.starts_with(&format!("{}/", krate.src)) || krate.src.is_empty();
        let in_bin = from.starts_with(&format!("{}/bin/", krate.src));
        if !inside_src || in_bin {
            return (from.to_owned(), read_parent(from).to_owned());
        }
        if from.ends_with("/mod.rs") {
            return (from.to_owned(), read_parent(from).to_owned());
        }
        (from.to_owned(), from.trim_end_matches(".rs").to_owned())
    }

    fn find_rust_parent(
        &self,
        module: &(String, String),
        krate: &Crate,
    ) -> Option<(String, String)> {
        let (_, dir) = module;
        if *dir == krate.src {
            return None;
        }
        let parent = read_parent(dir);
        if parent == krate.src {
            return Some((krate.root.clone(), parent.to_owned()));
        }
        self.find_first(parent, RUST_FORMS)
            .map(|file| (file, parent.to_owned()))
    }

    fn resolve_rust(&self, from: &str, target: &str) -> Resolution {
        let krate = self.manifests.find_crate(from, |path| self.has(path));
        let mut segments: Vec<&str> = target.split("::").collect();
        if segments.first() == Some(&"") {
            segments.remove(0);
        }
        let Some(first) = segments.first().copied() else {
            return Resolution::Outside;
        };
        let current = self.find_rust_module(from, &krate);
        let mut module = match first {
            "crate" => {
                segments.remove(0);
                if current.1 == krate.src || current.0 == krate.root || krate.contains_module(from)
                {
                    (krate.root.clone(), krate.src.clone())
                } else {
                    current
                }
            }
            "self" => {
                segments.remove(0);
                current
            }
            "super" => {
                let mut module = current;
                while segments.first() == Some(&"super") {
                    segments.remove(0);
                    match self.find_rust_parent(&module, &krate) {
                        Some(parent) => module = parent,
                        None => {
                            return Resolution::Unresolved(format!(
                                "{target} goes above the crate root"
                            ));
                        }
                    }
                }
                module
            }
            name => {
                if let Some(other) = self.manifests.find_crate_named(name) {
                    segments.remove(0);
                    (other.root.clone(), other.src.clone())
                } else if RUST_OUTSIDE.contains(&name) {
                    return Resolution::Outside;
                } else if self
                    .find_first(&format!("{}/{name}", current.1), RUST_FORMS)
                    .is_some()
                {
                    current
                } else if let Some(reason) = self.manifests.cargo_error(from) {
                    return Resolution::Unresolved(reason);
                } else {
                    return Resolution::Outside;
                }
            }
        };
        let last = segments.len().saturating_sub(1);
        for (at, segment) in segments.into_iter().enumerate() {
            let is_last = at == last;
            if segment == "*" || segment == "self" {
                break;
            }
            let dir = format!("{}/{segment}", module.1);
            let dir = dir.trim_start_matches('/').to_owned();
            match self.find_first(&dir, RUST_FORMS) {
                Some(file) => module = (file, dir),
                None if !is_last && segment.starts_with(|c: char| c.is_lowercase() || c == '_') => {
                    return Resolution::Unresolved(format!("{target} points to no file"));
                }
                None => break,
            }
        }
        if self.has(&module.0) {
            Resolution::Files(vec![module.0])
        } else {
            Resolution::Unresolved(format!("{target} points to no file"))
        }
    }

    fn find_script(&self, base: &str) -> Option<String> {
        if let Some(file) = self.find_first(base, SCRIPT_FORMS) {
            return Some(file);
        }
        SCRIPT_EXTENSIONS
            .iter()
            .find_map(|extension| base.strip_suffix(extension))
            .and_then(|stem| self.find_first(stem, SCRIPT_FORMS))
    }

    fn resolve_alias(&self, config: &TsConfig, target: &str) -> Option<Resolution> {
        let mut matched = false;
        for (pattern, places) in &config.paths {
            let rest = match pattern.split_once('*') {
                Some((head, tail)) => target
                    .strip_prefix(head)
                    .and_then(|rest| rest.strip_suffix(tail)),
                None => (target == pattern).then_some(""),
            };
            let Some(rest) = rest else {
                continue;
            };
            matched = true;
            for place in places {
                let base = place.replacen('*', rest, 1);
                if let Some(file) = self.find_script(&base) {
                    return Some(Resolution::Files(vec![file]));
                }
            }
        }
        if matched {
            return Some(Resolution::Unresolved(format!(
                "the alias {target} points to no file"
            )));
        }
        let base = config.base_url.as_ref()?;
        let base = join_path(base, target)?;
        self.find_script(&base)
            .map(|file| Resolution::Files(vec![file]))
    }

    fn resolve_script(&self, from: &str, target: &str) -> Resolution {
        if is_relative(target) {
            let base = join_path(read_parent(from), target);
            return Self::found(base.and_then(|base| self.find_script(&base)), target);
        }
        let config = self.manifests.find_ts_config(from);
        if let Some(Ok(config)) = config
            && let Some(resolution) = self.resolve_alias(config, target)
        {
            return resolution;
        }
        for (name, dir) in &self.manifests.node_packages {
            let rest = if target == name {
                Some("")
            } else {
                target.strip_prefix(&format!("{name}/"))
            };
            let Some(rest) = rest else {
                continue;
            };
            let found = if rest.is_empty() {
                self.find_script(&format!("{dir}/src/index"))
                    .or_else(|| self.find_script(&format!("{dir}/index")))
            } else {
                join_path(dir, rest)
                    .and_then(|base| self.find_script(&base))
                    .or_else(|| {
                        join_path(&format!("{dir}/src"), rest)
                            .and_then(|base| self.find_script(&base))
                    })
            };
            return Self::found(found, target);
        }
        if let Some(Err(reason)) = config {
            return Resolution::Unresolved(reason.clone());
        }
        Resolution::Outside
    }

    fn resolve_python(&self, from: &str, target: &str) -> Resolution {
        let dots = target.chars().take_while(|c| *c == '.').count();
        let segments: Vec<&str> = target[dots..]
            .split('.')
            .filter(|part| !part.is_empty())
            .collect();
        if dots > 0 {
            let mut base = read_parent(from).to_owned();
            for _ in 1..dots {
                base = read_parent(&base).to_owned();
            }
            let found = self
                .find_module(&base, &segments, PYTHON_FORMS)
                .or_else(|| {
                    self.find_first(&base, &["/__init__.py"])
                        .map(|file| (file, 0))
                });
            return Self::found_module(found, &segments, target);
        }
        let own_folder = read_parent(from).to_owned();
        let found = self
            .manifests
            .python_roots
            .iter()
            .chain(std::iter::once(&own_folder))
            .filter_map(|root| self.find_module(root, &segments, PYTHON_FORMS))
            .max_by_key(|(_, used)| *used);
        match found {
            None => Resolution::Outside,
            found => Self::found_module(found, &segments, target),
        }
    }

    fn list_go_package(&self, dir: &str, target: &str) -> Resolution {
        let files = self.list_folder(dir, GO_EXTENSION, GO_TEST_SUFFIX);
        if files.is_empty() {
            Resolution::Unresolved(format!("{target} points to no Go file"))
        } else {
            Resolution::Files(files)
        }
    }

    fn resolve_go(&self, from: &str, target: &str) -> Resolution {
        if is_relative(target) {
            return match join_path(read_parent(from), target) {
                Some(dir) => self.list_go_package(&dir, target),
                None => Resolution::Unresolved(format!("{target} goes above the project")),
            };
        }
        for (module, dir) in &self.manifests.go_modules {
            let rest = if target == module {
                Some("")
            } else {
                target.strip_prefix(&format!("{module}/"))
            };
            if let Some(rest) = rest {
                let folder = join_path(dir, rest).unwrap_or_default();
                return self.list_go_package(&folder, target);
            }
        }
        match self.manifests.go_errors.first() {
            Some(reason) => Resolution::Unresolved(reason.clone()),
            None => Resolution::Outside,
        }
    }

    fn resolve_java(&self, target: &str) -> Resolution {
        let segments: Vec<&str> = target.split('.').collect();
        if segments.last() == Some(&"*") {
            let folder = segments[..segments.len() - 1].join("/");
            let tail = format!("/{folder}");
            let files: Vec<String> = self
                .files
                .iter()
                .filter(|path| path.ends_with(JAVA_EXTENSION))
                .filter(|path| {
                    let parent = read_parent(path);
                    parent == folder || parent.ends_with(&tail)
                })
                .cloned()
                .collect();
            return if files.is_empty() {
                Resolution::Outside
            } else {
                Resolution::Files(files)
            };
        }
        if let Some(files) = (1..=segments.len())
            .rev()
            .map(|count| format!("{}{JAVA_EXTENSION}", segments[..count].join("/")))
            .map(|suffix| self.list_ending_with(&suffix))
            .find(|files| !files.is_empty())
        {
            return Resolution::Files(files);
        }
        let in_project_package = (JAVA_PACKAGE_DEPTH..segments.len()).any(|count| {
            let folder = segments[..count].join("/");
            let inner = format!("/{folder}/");
            self.files.iter().any(|path| {
                path.ends_with(JAVA_EXTENSION)
                    && (path.starts_with(&inner[1..]) || path.contains(&inner))
            })
        });
        if in_project_package {
            Resolution::Unresolved(format!("{target} points to no file"))
        } else {
            Resolution::Outside
        }
    }

    fn resolve_dart(&self, from: &str, target: &str) -> Resolution {
        if target.starts_with("dart:") {
            return Resolution::Outside;
        }
        if let Some(rest) = target.strip_prefix("package:") {
            let (name, path) = rest.split_once('/').unwrap_or((rest, ""));
            if let Some((_, dir)) = self
                .manifests
                .dart_packages
                .iter()
                .find(|(package, _)| package == name)
            {
                let file = join_path(&format!("{dir}/lib"), path).filter(|file| self.has(file));
                return Self::found(file, target);
            }
            return match self.manifests.dart_errors.first() {
                Some(reason) => Resolution::Unresolved(reason.clone()),
                None => Resolution::Outside,
            };
        }
        let file = join_path(read_parent(from), target).filter(|file| self.has(file));
        Self::found(file, target)
    }
}
