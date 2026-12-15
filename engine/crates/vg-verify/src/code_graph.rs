use std::collections::BTreeSet;

use crate::code_facts::{FileFacts, Link};
use crate::import_resolve::{ImportResolver, Resolution};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arrow {
    pub(crate) to: String,
    pub(crate) evidence: String,
    pub(crate) target: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileArrows {
    pub(crate) arrows: Vec<Arrow>,
    pub(crate) unresolved: Vec<String>,
}

fn read_needles(target: &str) -> Vec<String> {
    let parts: Vec<&str> = target
        .split("::")
        .filter(|part| !part.is_empty() && *part != "*")
        .collect();
    let mut needles = vec![target.to_owned()];
    if parts.len() >= 2 {
        needles.push(parts[parts.len() - 2..].join("::"));
    }
    needles.extend(parts.last().map(|last| (*last).to_owned()));
    needles
}

pub(crate) fn find_evidence(lines: &[&str], link: &Link, target: &str) -> String {
    let span: Vec<&str> = lines
        .iter()
        .take(link.end_line.max(link.line) + 1)
        .skip(link.line)
        .copied()
        .collect();
    read_needles(target)
        .iter()
        .find_map(|needle| span.iter().find(|line| line.contains(needle.as_str())))
        .or_else(|| span.first())
        .map_or_else(String::new, |line| (*line).to_owned())
}

pub(crate) fn draw_arrows(
    resolver: &ImportResolver,
    path: &str,
    source: &str,
    facts: &FileFacts,
) -> FileArrows {
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    let mut drawn = FileArrows::default();
    let mut unresolved = BTreeSet::new();
    for link in &facts.links {
        for (target, resolution) in resolver.resolve(path, link) {
            match resolution {
                Resolution::Files(files) => {
                    for file in files.into_iter().filter(|file| file != path) {
                        drawn.arrows.push(Arrow {
                            to: file,
                            evidence: find_evidence(&lines, link, &target),
                            target: target.clone(),
                        });
                    }
                }
                Resolution::Outside => {}
                Resolution::Unresolved(reason) => {
                    unresolved.insert(format!("{target} ({reason})"));
                }
            }
        }
    }
    drawn.unresolved = unresolved.into_iter().collect();
    drawn
}
