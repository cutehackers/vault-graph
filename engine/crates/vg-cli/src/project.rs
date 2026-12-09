use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vg_store::Store;

pub(crate) fn find_project(start: &Path) -> PathBuf {
    start
        .ancestors()
        .find(|dir| dir.join(".vg").join("ontology").is_dir())
        .unwrap_or(start)
        .to_owned()
}

pub(crate) fn find_personal_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("VG_PERSONAL_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME")?)
            .join(".vg")
            .join("ontology"),
    };
    dir.is_dir().then_some(dir)
}

pub(crate) fn open(explicit: Option<&Path>, start: Option<&Path>) -> anyhow::Result<Store> {
    let project = match (explicit, start) {
        (Some(dir), _) => dir.to_owned(),
        (None, Some(dir)) => find_project(dir),
        (None, None) => {
            find_project(&std::env::current_dir().context("cannot read the current folder")?)
        }
    };
    Ok(Store::open(&project).add_personal(find_personal_dir()))
}

pub(crate) fn open_existing(explicit: Option<&Path>) -> anyhow::Result<Store> {
    let store = open(explicit, None)?;
    anyhow::ensure!(
        store.has_ontology(),
        "no ontology at {}. Run `vg init` in the project folder first.",
        store.locate_root().display()
    );
    Ok(store)
}
