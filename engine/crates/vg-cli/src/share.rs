use std::path::Path;

use anyhow::Context as _;
use serde_json::{Map, Value};
use vg_store::{Sharing, Store};

use crate::setup::{self, HOOKS};

fn remove_vg_hooks(settings: &mut Map<String, Value>) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    for (event, kind, _) in HOOKS {
        let Some(groups) = hooks.get_mut(event).and_then(Value::as_array_mut) else {
            continue;
        };
        let mut emptied = Vec::new();
        for (at, group) in groups.iter_mut().enumerate() {
            let Some(entries) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                continue;
            };
            let before = entries.len();
            entries.retain(|entry| {
                !entry
                    .get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|command| setup::is_vg_hook(command, kind))
            });
            if before != entries.len() && entries.is_empty() {
                emptied.push(at);
            }
        }
        for at in emptied.into_iter().rev() {
            groups.remove(at);
        }
        if groups.is_empty() {
            hooks.remove(event);
        }
    }
    if hooks.is_empty() {
        settings.remove("hooks");
    }
}

fn write_when_changed(
    path: &Path,
    before: &Map<String, Value>,
    after: Map<String, Value>,
) -> anyhow::Result<bool> {
    if path.exists() && *before == after {
        return Ok(false);
    }
    setup::write_json(path, after)?;
    Ok(true)
}

fn report_file(path: &Path, changed: bool) {
    if changed {
        println!("wrote {}", path.display());
    } else {
        println!("already shared: {}", path.display());
    }
}

fn remove_local_mcp(folder: &Path) {
    let removed = std::process::Command::new("claude")
        .args(["mcp", "remove", "--scope", "local", "vg"])
        .current_dir(folder)
        .output()
        .is_ok_and(|output| output.status.success());
    if removed {
        println!(
            "MCP server: removed the registration for {} only (claude mcp remove --scope local vg)",
            folder.display()
        );
    } else {
        println!(
            "could not remove the vg MCP server registered for {} only. If `claude mcp list` there still shows it, run in {}:\n  claude mcp remove --scope local vg",
            folder.display(),
            folder.display()
        );
    }
}

pub(crate) fn share(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = setup::find_project_dir(explicit)?;
    if !crate::sharing::is_inside_repository(&dir) {
        anyhow::bail!(
            "{} is not in a git repository. vg can be shared with a team only in a git repository. Nothing was changed.",
            dir.display()
        );
    }
    let settings_path = dir.join(".claude").join("settings.json");
    let local_path = dir.join(".claude").join("settings.local.json");
    let mcp_path = dir.join(".mcp.json");

    let settings_before = setup::read_json(&settings_path)?;
    let mut settings = settings_before.clone();
    setup::merge_hooks(&mut settings, None, &settings_path)?;
    let mcp_before = setup::read_json(&mcp_path)?;
    let mut mcp = mcp_before.clone();
    setup::merge_mcp(&mut mcp, None, &mcp_path)?;
    let local_before = setup::read_json(&local_path)?;
    let mut local = local_before.clone();
    remove_vg_hooks(&mut local);

    let store = Store::open(&dir);
    store
        .init(Sharing::Team)
        .context("cannot write the team ignore list of .vg")?;
    println!("ontology folder: {}", store.locate_root().display());
    report_file(
        &settings_path,
        write_when_changed(&settings_path, &settings_before, settings)?,
    );
    report_file(&mcp_path, write_when_changed(&mcp_path, &mcp_before, mcp)?);
    if local_path.exists() && local_before != local {
        setup::write_json(&local_path, local)?;
        println!("removed the vg hooks from {}", local_path.display());
    }
    remove_local_mcp(&dir);
    println!(
        "\nvg did not run git add or git commit. Commit these files to share vg with your team:\n  .vg/\n  .claude/settings.json\n  .mcp.json\n\nUntil git tracks .vg/ontology, vg still treats this project as yours alone. Commit before you run `vg setup` again: before the commit, vg setup puts vg back into your own files, and the hooks then run twice."
    );
    Ok(())
}
