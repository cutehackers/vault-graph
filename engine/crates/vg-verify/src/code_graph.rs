use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::Path;

use crate::code_facts::{CodeReader, FileFacts, Link, LinkKind};
use crate::import_resolve::{ImportResolver, Resolution};
use crate::intent_check::{FileText, ProjectReading};
use crate::scip::ScipIndex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeOrigin {
    StringPath,
    AstImport,
    AstReexport,
    ScipReference,
}

impl EdgeOrigin {
    #[must_use]
    pub fn read_name(self) -> &'static str {
        match self {
            Self::StringPath => "string-path",
            Self::AstImport => "ast-import",
            Self::AstReexport => "ast-reexport",
            Self::ScipReference => "scip",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arrow {
    pub(crate) to: String,
    pub(crate) evidence: String,
    pub(crate) target: String,
    pub(crate) origin: EdgeOrigin,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileArrows {
    pub(crate) arrows: Vec<Arrow>,
    pub(crate) unresolved: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphEdge {
    pub(crate) to: String,
    pub(crate) evidence: String,
    pub(crate) origin: EdgeOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphPath {
    pub(crate) to: String,
    pub(crate) first_evidence: String,
    pub(crate) hops: Vec<String>,
    pub(crate) strongest_origin: EdgeOrigin,
    pub(crate) weakest_origin: EdgeOrigin,
}

#[derive(Default)]
pub(crate) struct CodeGraph {
    arrows: BTreeMap<String, Option<FileArrows>>,
    outgoing: BTreeMap<String, Option<Vec<GraphEdge>>>,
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
        let origin = match link.kind {
            LinkKind::Import => EdgeOrigin::AstImport,
            LinkKind::StringPath => EdgeOrigin::StringPath,
        };
        for (target, resolution) in resolver.resolve(path, link) {
            match resolution {
                Resolution::Files(files) => {
                    for file in files.into_iter().filter(|file| file != path) {
                        drawn.arrows.push(Arrow {
                            to: file,
                            evidence: find_evidence(&lines, link, &target),
                            target: target.clone(),
                            origin,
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

impl CodeGraph {
    pub(crate) fn read_file_arrows<R, F>(
        &mut self,
        file: &str,
        reading: &mut ProjectReading<'_, R, F>,
        resolver: &ImportResolver,
        scip: Option<&ScipIndex>,
    ) -> Option<FileArrows>
    where
        R: CodeReader,
        F: Fn(&Path) -> io::Result<Vec<u8>>,
    {
        if let Some(cached) = self.arrows.get(file) {
            return cached.clone();
        }
        let source = match reading.read_text(file) {
            FileText::Read(text) => text.clone(),
            FileText::Missing | FileText::Failed(_) => {
                self.arrows.insert(file.to_owned(), None);
                return None;
            }
        };
        let Ok(facts) = reading.read_facts(file, &source).clone() else {
            self.arrows.insert(file.to_owned(), None);
            return None;
        };
        let mut drawn = draw_arrows(resolver, file, &source, &facts);
        if let Some(index) = scip {
            index.augment_arrows(file, &source, &mut drawn);
        }
        self.arrows.insert(file.to_owned(), Some(drawn.clone()));
        Some(drawn)
    }

    pub(crate) fn read_outgoing<R, F>(
        &mut self,
        file: &str,
        reading: &mut ProjectReading<'_, R, F>,
        resolver: &ImportResolver,
        scip: Option<&ScipIndex>,
    ) -> Option<Vec<GraphEdge>>
    where
        R: CodeReader,
        F: Fn(&Path) -> io::Result<Vec<u8>>,
    {
        if let Some(cached) = self.outgoing.get(file) {
            return cached.clone();
        }
        let Some(drawn) = self.read_file_arrows(file, reading, resolver, scip) else {
            self.outgoing.insert(file.to_owned(), None);
            return None;
        };
        let source = match reading.read_text(file) {
            FileText::Read(text) => text.clone(),
            FileText::Missing | FileText::Failed(_) => {
                self.outgoing.insert(file.to_owned(), None);
                return None;
            }
        };
        let Ok(facts) = reading.read_facts(file, &source).clone() else {
            self.outgoing.insert(file.to_owned(), None);
            return None;
        };
        let lines: Vec<&str> = source.lines().map(str::trim).collect();
        let mut index_by_target: BTreeMap<String, usize> = BTreeMap::new();
        let mut edges: Vec<GraphEdge> = Vec::new();
        let mut upsert = |to: String, evidence: String, origin: EdgeOrigin| {
            if to == file {
                return;
            }
            if let Some(&slot) = index_by_target.get(&to) {
                if origin > edges[slot].origin {
                    edges[slot].origin = origin;
                    if !evidence.is_empty() {
                        edges[slot].evidence = evidence;
                    }
                }
            } else {
                index_by_target.insert(to.clone(), edges.len());
                edges.push(GraphEdge {
                    to,
                    evidence,
                    origin,
                });
            }
        };
        for arrow in drawn.arrows {
            upsert(arrow.to, arrow.evidence, arrow.origin);
        }
        for reexport in &facts.reexports {
            let link = Link {
                line: reexport.line,
                end_line: reexport.end_line,
                kind: LinkKind::Import,
                text: String::new(),
                targets: vec![reexport.target.clone()],
            };
            for (target, resolution) in resolver.resolve(file, &link) {
                let Resolution::Files(files) = resolution else {
                    continue;
                };
                let evidence = find_evidence(&lines, &link, &target);
                for next_file in files {
                    upsert(next_file, evidence.clone(), EdgeOrigin::AstReexport);
                }
            }
        }
        self.outgoing.insert(file.to_owned(), Some(edges.clone()));
        Some(edges)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn find_shortest_path<R, F>(
        &mut self,
        from_file: &str,
        from_files: &BTreeSet<String>,
        to_files: &BTreeSet<String>,
        reading: &mut ProjectReading<'_, R, F>,
        resolver: &ImportResolver,
        scip: Option<&ScipIndex>,
        min_origin: EdgeOrigin,
        max_hops: usize,
        max_visits: usize,
    ) -> Option<GraphPath>
    where
        R: CodeReader,
        F: Fn(&Path) -> io::Result<Vec<u8>>,
    {
        let direct = self.read_outgoing(from_file, reading, resolver, scip)?;
        if let Some(best_direct) = direct
            .iter()
            .filter(|edge| edge.origin >= min_origin && to_files.contains(&edge.to))
            .max_by_key(|edge| edge.origin)
        {
            return Some(GraphPath {
                to: best_direct.to.clone(),
                first_evidence: best_direct.evidence.clone(),
                hops: Vec::new(),
                strongest_origin: best_direct.origin,
                weakest_origin: best_direct.origin,
            });
        }
        let mut best_seen: BTreeMap<String, (usize, EdgeOrigin)> =
            BTreeMap::from([(from_file.to_owned(), (0, EdgeOrigin::ScipReference))]);
        let mut queue: VecDeque<(String, String, Vec<String>, EdgeOrigin, EdgeOrigin)> =
            VecDeque::new();
        let mut sorted_direct: Vec<GraphEdge> = direct
            .into_iter()
            .filter(|edge| edge.origin >= min_origin)
            .collect();
        sorted_direct.sort_by(|left, right| {
            right
                .origin
                .cmp(&left.origin)
                .then_with(|| left.to.cmp(&right.to))
        });
        for edge in sorted_direct {
            if from_files.contains(&edge.to) {
                continue;
            }
            if best_seen.len() < max_visits && !best_seen.contains_key(&edge.to) {
                best_seen.insert(edge.to.clone(), (1, edge.origin));
                queue.push_back((edge.to, edge.evidence, Vec::new(), edge.origin, edge.origin));
            }
        }
        let mut best_hit: Option<GraphPath> = None;
        let mut best_hops: Option<usize> = None;
        while let Some((current, first_evidence, hops, strongest, weakest)) = queue.pop_front() {
            if best_hops.is_some_and(|limit| hops.len() >= limit) {
                break;
            }
            if hops.len() >= max_hops {
                continue;
            }
            let Some(raw_edges) = self.read_outgoing(&current, reading, resolver, scip) else {
                continue;
            };
            let mut edges: Vec<GraphEdge> = raw_edges
                .into_iter()
                .filter(|edge| edge.origin >= min_origin)
                .collect();
            let mut next_hops = hops;
            next_hops.push(current);
            if let Some(hit) = edges
                .iter()
                .filter(|edge| to_files.contains(&edge.to))
                .max_by_key(|edge| edge.origin)
            {
                let candidate = GraphPath {
                    to: hit.to.clone(),
                    first_evidence,
                    hops: next_hops,
                    strongest_origin: strongest.max(hit.origin),
                    weakest_origin: weakest.min(hit.origin),
                };
                best_hops = Some(candidate.hops.len());
                let is_better = best_hit.as_ref().is_none_or(|previous| {
                    (candidate.weakest_origin, candidate.strongest_origin)
                        > (previous.weakest_origin, previous.strongest_origin)
                });
                if is_better {
                    best_hit = Some(candidate);
                }
                continue;
            }
            if best_hops.is_some() {
                continue;
            }
            edges.sort_by(|left, right| {
                right
                    .origin
                    .cmp(&left.origin)
                    .then_with(|| left.to.cmp(&right.to))
            });
            let next_depth = next_hops.len() + 1;
            for edge in edges {
                if from_files.contains(&edge.to) {
                    continue;
                }
                let next_weakest = weakest.min(edge.origin);
                let should_enqueue = match best_seen.get(&edge.to).copied() {
                    None => best_seen.len() < max_visits,
                    Some((seen_depth, seen_weakest)) => {
                        seen_depth == next_depth && next_weakest > seen_weakest
                    }
                };
                if should_enqueue {
                    best_seen.insert(edge.to.clone(), (next_depth, next_weakest));
                    queue.push_back((
                        edge.to,
                        first_evidence.clone(),
                        next_hops.clone(),
                        strongest.max(edge.origin),
                        next_weakest,
                    ));
                }
            }
        }
        best_hit
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn is_reachable_scip_covered<R, F>(
        &mut self,
        from_files: &BTreeSet<String>,
        to_files: &BTreeSet<String>,
        reading: &mut ProjectReading<'_, R, F>,
        resolver: &ImportResolver,
        scip: &ScipIndex,
        max_hops: usize,
        max_visits: usize,
    ) -> bool
    where
        R: CodeReader,
        F: Fn(&Path) -> io::Result<Vec<u8>>,
    {
        if !from_files.iter().all(|file| scip.has_document(file))
            || !to_files.iter().all(|file| scip.has_document(file))
        {
            return false;
        }
        let mut visited: BTreeSet<String> = from_files.clone();
        let mut queue: VecDeque<(String, usize)> = from_files
            .iter()
            .map(|file| (file.clone(), 0usize))
            .collect();
        while let Some((current, depth)) = queue.pop_front() {
            if !scip.has_document(&current) {
                return false;
            }
            let Some(edges) = self.read_outgoing(&current, reading, resolver, Some(scip)) else {
                return false;
            };
            if depth >= max_hops {
                if edges.iter().any(|edge| {
                    !from_files.contains(&edge.to)
                        && !to_files.contains(&edge.to)
                        && !visited.contains(&edge.to)
                }) {
                    return false;
                }
                continue;
            }
            for edge in edges {
                if !scip.has_document(&edge.to) {
                    return false;
                }
                if !from_files.contains(&edge.to)
                    && !to_files.contains(&edge.to)
                    && visited.insert(edge.to.clone())
                {
                    if visited.len() > max_visits {
                        return false;
                    }
                    queue.push_back((edge.to, depth + 1));
                }
            }
        }
        true
    }
}
