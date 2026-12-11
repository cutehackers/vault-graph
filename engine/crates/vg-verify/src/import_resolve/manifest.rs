use std::collections::{BTreeMap, BTreeSet};

use super::{join_path, read_parent};

const CARGO_FILE: &str = "Cargo.toml";
const GO_MOD_FILE: &str = "go.mod";
const PACKAGE_FILE: &str = "package.json";
const TS_CONFIG_FILES: &[&str] = &["tsconfig.json", "jsconfig.json"];
const PUBSPEC_FILE: &str = "pubspec.yaml";
const PYPROJECT_FILE: &str = "pyproject.toml";
const EXTENDS_LIMIT: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Crate {
    pub(super) name: String,
    pub(super) dir: String,
    pub(super) root: String,
    pub(super) src: String,
}

impl Crate {
    pub(super) fn contains_module(&self, path: &str) -> bool {
        self.src.is_empty() || path.starts_with(&format!("{}/", self.src))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct TsConfig {
    pub(super) base_url: Option<String>,
    pub(super) paths: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Default)]
pub(super) struct Manifests {
    crates: Vec<Crate>,
    cargo_errors: Vec<(String, String)>,
    pub(super) go_modules: Vec<(String, String)>,
    pub(super) go_errors: Vec<String>,
    pub(super) node_packages: Vec<(String, String)>,
    ts_configs: BTreeMap<String, Result<TsConfig, String>>,
    pub(super) dart_packages: Vec<(String, String)>,
    pub(super) dart_errors: Vec<String>,
    pub(super) python_roots: Vec<String>,
}

fn is_named(path: &str, name: &str) -> bool {
    path == name || path.ends_with(&format!("/{name}"))
}

fn is_inside(path: &str, dir: &str) -> bool {
    dir.is_empty() || path.starts_with(&format!("{dir}/"))
}

fn join_file(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

fn read_cargo(text: &str) -> Result<Option<(String, Option<String>)>, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| error.to_string())?;
    let Some(name) = table
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(|name| name.as_str())
    else {
        return Ok(None);
    };
    let lib = table
        .get("lib")
        .and_then(|lib| lib.get("path"))
        .and_then(|path| path.as_str())
        .map(str::to_owned);
    Ok(Some((name.replace('-', "_"), lib)))
}

fn read_go_module(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("module ")
            .map(|module| module.trim().trim_matches('"').to_owned())
    })
}

fn read_pubspec_name(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        line.strip_prefix("name:")
            .map(|name| name.trim().trim_matches(['"', '\'']).to_owned())
    })
}

fn strip_json_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            kept.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    kept.push(next);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                kept.push(c);
            }
            ('/', Some('/')) => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        kept.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for skipped in chars.by_ref() {
                    if previous == '*' && skipped == '/' {
                        break;
                    }
                    previous = skipped;
                }
            }
            _ => kept.push(c),
        }
    }
    let mut cleaned = String::with_capacity(kept.len());
    let characters: Vec<char> = kept.chars().collect();
    for (at, c) in characters.iter().enumerate() {
        if *c == ',' {
            let next = characters[at + 1..]
                .iter()
                .find(|next| !next.is_whitespace());
            if matches!(next, Some('}' | ']')) {
                continue;
            }
        }
        cleaned.push(*c);
    }
    cleaned
}

impl Manifests {
    pub(super) fn read<F>(files: &BTreeSet<String>, read: F) -> Self
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let mut manifests = Self::default();
        let mut python_roots = BTreeSet::from([String::new(), String::from("src")]);
        for path in files {
            let dir = read_parent(path);
            if is_named(path, CARGO_FILE) {
                manifests.read_cargo_file(files, path, dir, &read);
            } else if is_named(path, GO_MOD_FILE) {
                match read(path).map(|text| read_go_module(&text)) {
                    Ok(Some(module)) => manifests.go_modules.push((module, dir.to_owned())),
                    Ok(None) => manifests
                        .go_errors
                        .push(format!("{path} has no module line")),
                    Err(error) => manifests
                        .go_errors
                        .push(format!("cannot read {path}: {error}")),
                }
            } else if is_named(path, PACKAGE_FILE) {
                let name = read(path).ok().and_then(|text| {
                    serde_json::from_str::<serde_json::Value>(&text)
                        .ok()?
                        .get("name")?
                        .as_str()
                        .map(str::to_owned)
                });
                if let Some(name) = name {
                    manifests.node_packages.push((name, dir.to_owned()));
                }
            } else if TS_CONFIG_FILES.iter().any(|name| is_named(path, name)) {
                if !manifests.ts_configs.contains_key(dir) {
                    let config = read_ts_config(files, path, &read, 0);
                    manifests.ts_configs.insert(dir.to_owned(), config);
                }
            } else if is_named(path, PUBSPEC_FILE) {
                match read(path).map(|text| read_pubspec_name(&text)) {
                    Ok(Some(name)) => manifests.dart_packages.push((name, dir.to_owned())),
                    Ok(None) => manifests
                        .dart_errors
                        .push(format!("{path} has no name line")),
                    Err(error) => manifests
                        .dart_errors
                        .push(format!("cannot read {path}: {error}")),
                }
            } else if is_named(path, PYPROJECT_FILE) {
                python_roots.insert(dir.to_owned());
                python_roots.insert(join_file(dir, "src"));
            }
        }
        manifests
            .go_modules
            .sort_by_key(|(module, _)| std::cmp::Reverse(module.len()));
        manifests.python_roots = python_roots.into_iter().collect();
        manifests
    }

    fn read_cargo_file<F>(&mut self, files: &BTreeSet<String>, path: &str, dir: &str, read: &F)
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let parsed = read(path).and_then(|text| read_cargo(&text));
        let (name, lib) = match parsed {
            Ok(Some(found)) => found,
            Ok(None) => return,
            Err(error) => {
                self.cargo_errors
                    .push((dir.to_owned(), format!("cannot read {path}: {error}")));
                return;
            }
        };
        let root = lib
            .and_then(|lib| join_path(dir, &lib))
            .into_iter()
            .chain(["src/lib.rs", "src/main.rs"].map(|file| join_file(dir, file)))
            .find(|file| files.contains(file));
        if let Some(root) = root {
            self.crates.push(Crate {
                name,
                dir: dir.to_owned(),
                src: read_parent(&root).to_owned(),
                root,
            });
        }
    }

    pub(super) fn find_crate<H>(&self, path: &str, has: H) -> Crate
    where
        H: Fn(&str) -> bool,
    {
        if let Some(found) = self
            .crates
            .iter()
            .filter(|krate| is_inside(path, &krate.dir))
            .max_by_key(|krate| krate.dir.len())
        {
            return found.clone();
        }
        let root = ["src/lib.rs", "src/main.rs"]
            .into_iter()
            .find(|file| has(file))
            .unwrap_or("src/lib.rs");
        Crate {
            name: String::new(),
            dir: String::new(),
            root: root.to_owned(),
            src: String::from("src"),
        }
    }

    pub(super) fn find_crate_named(&self, name: &str) -> Option<&Crate> {
        self.crates.iter().find(|krate| krate.name == name)
    }

    pub(super) fn cargo_error(&self, path: &str) -> Option<String> {
        self.cargo_errors
            .iter()
            .filter(|(dir, _)| is_inside(path, dir))
            .max_by_key(|(dir, _)| dir.len())
            .map(|(_, reason)| reason.clone())
    }

    pub(super) fn find_ts_config(&self, path: &str) -> Option<&Result<TsConfig, String>> {
        self.ts_configs
            .iter()
            .filter(|(dir, _)| is_inside(path, dir))
            .max_by_key(|(dir, _)| dir.len())
            .map(|(_, config)| config)
    }
}

fn read_ts_config<F>(
    files: &BTreeSet<String>,
    path: &str,
    read: &F,
    depth: usize,
) -> Result<TsConfig, String>
where
    F: Fn(&str) -> Result<String, String>,
{
    if depth > EXTENDS_LIMIT {
        return Err(format!("{path} extends too many files"));
    }
    let text = read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let value: serde_json::Value = serde_json::from_str(&strip_json_comments(&text))
        .map_err(|error| format!("cannot read {path}: {error}"))?;
    let dir = read_parent(path);
    let mut config = match value.get("extends").and_then(|extends| extends.as_str()) {
        Some(extends) if extends.starts_with('.') => {
            let parent = join_path(dir, extends)
                .ok_or_else(|| format!("{path} extends a file above the project"))?;
            let parent = if parent.ends_with(".json") {
                parent
            } else {
                format!("{parent}.json")
            };
            if files.contains(&parent) {
                read_ts_config(files, &parent, read, depth + 1)?
            } else {
                return Err(format!(
                    "{path} extends {extends}, which is not in the project"
                ));
            }
        }
        _ => TsConfig::default(),
    };
    let options = value.get("compilerOptions");
    let base_url = options
        .and_then(|options| options.get("baseUrl"))
        .and_then(|base| base.as_str())
        .and_then(|base| join_path(dir, base));
    if base_url.is_some() {
        config.base_url = base_url;
    }
    if let Some(paths) = options
        .and_then(|options| options.get("paths"))
        .and_then(|paths| paths.as_object())
    {
        let base = config.base_url.clone().unwrap_or_else(|| dir.to_owned());
        config.paths = paths
            .iter()
            .map(|(pattern, places)| {
                let places = places
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|place| place.as_str())
                    .filter_map(|place| join_path(&base, place))
                    .collect();
                (pattern.clone(), places)
            })
            .collect();
    }
    Ok(config)
}
