//! `vg install`: puts this binary in place as `vg`.
//!
//! The install script downloads a release and runs this. `cargo xtask install`
//! builds and runs this. So there is one implementation of the steps.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, ensure};

/// The text `vg --version` prints only for this engine.
pub(crate) const ENGINE_MARK: &str = "vault-graph engine";

fn is_engine(binary: &Path) -> bool {
    Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(ENGINE_MARK))
}

/// Moves a `vg` that is not this engine out of the way as `vg-py`.
/// Returns true when it moved one.
fn rename_old_vg(bin: &Path) -> anyhow::Result<bool> {
    let vg = bin.join("vg");
    let old = bin.join("vg-py");
    if std::fs::symlink_metadata(&vg).is_err() || is_engine(&vg) {
        return Ok(false);
    }
    ensure!(
        std::fs::symlink_metadata(&old).is_err(),
        "{} is not this engine, and {} already exists. Remove one of them and run again.",
        vg.display(),
        old.display()
    );
    std::fs::rename(&vg, &old)
        .with_context(|| format!("cannot rename {} to {}", vg.display(), old.display()))?;
    println!("renamed the old {} to {}", vg.display(), old.display());
    Ok(true)
}

/// The vault-builder hooks read the path of the Python tool from this file.
fn repoint_vault_hooks(home: &Path, vg: &Path, old: &Path) -> anyhow::Result<()> {
    let path = home.join(".claude/vault-builder/vault-hooks.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if value["vg"].as_str() != vg.to_str() {
        return Ok(());
    }
    value["vg"] = serde_json::json!(old);
    let mut out = serde_json::to_string_pretty(&value)?;
    out.push('\n');
    let temp = path.with_extension("json.vg-tmp");
    std::fs::write(&temp, out)?;
    std::fs::rename(&temp, &path)?;
    println!("{} now names {}", path.display(), old.display());
    Ok(())
}

/// Registers user-scope MCP servers that started the Python tool again, with
/// its new name. Uses the `claude` command, never edits its file directly.
fn repoint_user_mcp(home: &Path, vg: &Path, old: &Path) {
    let Ok(text) = std::fs::read_to_string(home.join(".claude.json")) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(servers) = value["mcpServers"].as_object() else {
        return;
    };
    for (name, server) in servers {
        if server["command"].as_str() != vg.to_str() {
            continue;
        }
        let args: Vec<&str> = server["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect();
        let old_text = old.display().to_string();
        let mut add = vec![
            "mcp",
            "add",
            "--scope",
            "user",
            name.as_str(),
            "--",
            &old_text,
        ];
        add.extend(&args);
        let removed = Command::new("claude")
            .args(["mcp", "remove", "--scope", "user", name.as_str()])
            .status();
        if removed.is_ok_and(|status| status.success())
            && Command::new("claude")
                .args(&add)
                .status()
                .is_ok_and(|s| s.success())
        {
            println!("user MCP server `{name}` now runs {old_text}");
        } else {
            println!(
                "could not change the user MCP server `{name}`. Run:\n  claude mcp remove --scope user {name}\n  claude {}",
                add.join(" ")
            );
        }
    }
}

pub(crate) fn install(bin_dir: Option<PathBuf>) -> anyhow::Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let bin = bin_dir
        .or_else(|| std::env::var_os("VG_INSTALL_DIR").map(PathBuf::from))
        .unwrap_or_else(|| home.join(".local/bin"));
    std::fs::create_dir_all(&bin).with_context(|| format!("cannot create {}", bin.display()))?;
    let vg = bin.join("vg");
    let old = bin.join("vg-py");
    let this = std::env::current_exe().context("cannot find the path of the running vg")?;

    if rename_old_vg(&bin)? {
        repoint_vault_hooks(&home, &vg, &old)?;
        repoint_user_mcp(&home, &vg, &old);
    }
    let same = matches!(
        (std::fs::canonicalize(&this), std::fs::canonicalize(&vg)),
        (Ok(a), Ok(b)) if a == b
    );
    if !same {
        // Copy next to the target first, so a running `vg` is replaced in one step.
        let temp = bin.join(".vg-installing");
        std::fs::copy(&this, &temp)
            .with_context(|| format!("cannot write into {}", bin.display()))?;
        std::fs::rename(&temp, &vg)?;
    }
    ensure!(is_engine(&vg), "{} does not run", vg.display());
    println!("installed {} ({})", vg.display(), env!("CARGO_PKG_VERSION"));

    let on_path = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir == bin));
    if !on_path {
        println!(
            "{} is not on PATH. Add this line to your shell profile:\n  export PATH=\"{}:$PATH\"",
            bin.display(),
            bin.display()
        );
    }
    println!(
        "Next: open Claude Code in a project that has a `.vg` folder, or run `vg setup` to add vg to a project."
    );
    Ok(())
}
