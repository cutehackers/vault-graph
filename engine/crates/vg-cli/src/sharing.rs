use std::path::Path;
use std::process::Command;

use vg_store::Sharing;

fn run_git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn is_inside_repository(folder: &Path) -> bool {
    run_git(folder, &["rev-parse", "--is-inside-work-tree"])
        .is_some_and(|answer| answer.trim() == "true")
}

pub(crate) fn is_shown_by_git(folder: &Path, relative: &str) -> bool {
    is_inside_repository(folder) && run_git(folder, &["check-ignore", "-q", relative]).is_none()
}

pub(crate) fn find_sharing(project: &Path) -> Sharing {
    match run_git(project, &["ls-files", ".vg/ontology"]) {
        Some(tracked) if !tracked.trim().is_empty() => Sharing::Team,
        _ => Sharing::Solo,
    }
}
