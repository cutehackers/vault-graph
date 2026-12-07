use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vg_store::Store;

/// Finds the project folder: the nearest folder at or above `start` that has `.vg`.
/// Falls back to `start` itself.
pub(crate) fn find(start: &Path) -> PathBuf {
    start
        .ancestors()
        .find(|dir| dir.join(".vg").join("ontology").is_dir())
        .unwrap_or(start)
        .to_owned()
}

fn personal_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("VG_PERSONAL_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME")?)
            .join(".vg")
            .join("ontology"),
    };
    dir.is_dir().then_some(dir)
}

/// Opens the store of the project. `explicit` wins over `start`, which wins
/// over the current folder.
pub(crate) fn open(explicit: Option<&Path>, start: Option<&Path>) -> anyhow::Result<Store> {
    let project = match (explicit, start) {
        (Some(dir), _) => dir.to_owned(),
        (None, Some(dir)) => find(dir),
        (None, None) => find(&std::env::current_dir().context("cannot read the current folder")?),
    };
    Ok(Store::open(&project).with_personal(personal_dir()))
}

/// Opens the store and fails with a hint when `vg init` has not run.
pub(crate) fn open_existing(explicit: Option<&Path>) -> anyhow::Result<Store> {
    let store = open(explicit, None)?;
    anyhow::ensure!(
        store.exists(),
        "no ontology at {}. Run `vg init` in the project folder first.",
        store.root().display()
    );
    Ok(store)
}
