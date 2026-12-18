use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::Path;

use vg_model::{SettledLinks, split_anchor_file};
use vg_store::{ConceptMap, IntentLayer, Ontology, is_pattern_match};

use crate::code_facts::{CodeReader, LanguageSupport};
use crate::code_graph::CodeGraph;
use crate::import_resolve::ImportResolver;
use crate::intent_check::ProjectReading;
use crate::new_links::{list_placed_concepts, list_spec_pairs, order_pair};
use crate::query::normalize_place;
use crate::relation_check::read_text_file;
use crate::scip::ScipIndex;

const MAX_LPA_ITERATIONS: usize = 20;
const SETTINGS_LANGUAGE: &str = "YAML";
const EXEMPT_KINDS: [&str; 4] = ["utility", "shared", "model", "error"];
const TEST_DIRECTORY_SEGMENTS: [&str; 6] = [
    "tests",
    "test",
    "__tests__",
    "fixtures",
    "benches",
    "examples",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TopologyKind {
    UntrackedHub,
    UndeclaredCoupling,
    FragmentedConcept,
}

impl TopologyKind {
    #[must_use]
    pub fn read_name(self) -> &'static str {
        match self {
            Self::UntrackedHub => "Untracked hub",
            Self::UndeclaredCoupling => "Undeclared coupling",
            Self::FragmentedConcept => "Fragmented concept",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TopologyFinding {
    pub kind: TopologyKind,
    pub subject: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopologyAudit {
    pub findings: Vec<TopologyFinding>,
    pub audited_files: usize,
    pub directed_edges: usize,
    pub communities: usize,
}

#[derive(Default, Clone, Copy)]
pub struct TopologyOptions<'a> {
    pub scip: Option<&'a ScipIndex>,
    pub ignore_patterns: &'a [String],
}

fn is_audited_code_file<R: CodeReader>(reader: &R, path: &str) -> bool {
    matches!(
        reader.find_language(Path::new(path)),
        LanguageSupport::Compiled(language) if language != SETTINGS_LANGUAGE
    )
}

fn is_test_path(path: &str) -> bool {
    let clean = path.strip_prefix("./").unwrap_or(path);
    if clean
        .split('/')
        .any(|segment| TEST_DIRECTORY_SEGMENTS.contains(&segment))
    {
        return true;
    }
    let name = clean.rsplit('/').next().unwrap_or(clean);
    name.starts_with("test_")
        || name.ends_with("_test.rs")
        || name.ends_with("_test.go")
        || name.ends_with("_test.py")
        || name.ends_with("_test.dart")
        || name.ends_with(".test.ts")
        || name.ends_with(".test.tsx")
        || name.ends_with(".test.js")
        || name.ends_with(".test.jsx")
        || name.ends_with(".spec.ts")
        || name.ends_with(".spec.tsx")
        || name.ends_with(".spec.js")
        || name.ends_with(".spec.jsx")
        || name.ends_with("Test.java")
        || name.ends_with("Tests.java")
}

fn is_ignored_path(path: &str, patterns: &[String]) -> bool {
    patterns
        .iter()
        .any(|pattern| is_pattern_match(pattern, path))
}

fn collect_exempt_entity_files(ontology: &Ontology) -> BTreeSet<String> {
    let mut exempt = BTreeSet::new();
    for entity in ontology.list_active_entities() {
        let is_exempt = ontology
            .list_expanded_kinds_of(&entity.id)
            .iter()
            .any(|kind| {
                let lowered = kind.read_text().to_ascii_lowercase();
                EXEMPT_KINDS.contains(&lowered.as_str())
            });
        if !is_exempt {
            continue;
        }
        for anchor in &entity.anchors {
            let file_part = split_anchor_file(anchor);
            if let Some(clean) = normalize_place(&file_part) {
                let trimmed = clean.trim_end_matches('/');
                if !trimmed.is_empty() {
                    exempt.insert(trimmed.to_owned());
                }
            }
        }
    }
    exempt
}

fn is_exempt_entity_file(path: &str, exempt_anchors: &BTreeSet<String>) -> bool {
    if exempt_anchors.contains(path) {
        return true;
    }
    exempt_anchors
        .iter()
        .any(|anchor| path.starts_with(&format!("{anchor}/")))
}

fn join_names(names: &BTreeSet<String>) -> String {
    names.iter().cloned().collect::<Vec<_>>().join(", ")
}

fn reinforce_triangle_weights(adjacency: &[BTreeMap<usize, usize>]) -> Vec<BTreeMap<usize, usize>> {
    adjacency
        .iter()
        .map(|neighbors| {
            neighbors
                .iter()
                .map(|(&neighbor, &base_weight)| {
                    let shared = neighbors
                        .keys()
                        .filter(|&&other| {
                            other != neighbor && adjacency[neighbor].contains_key(&other)
                        })
                        .count();
                    let weight = base_weight + shared.saturating_mul(2);
                    (neighbor, weight)
                })
                .collect()
        })
        .collect()
}

fn propagate_labels(node_count: usize, adjacency: &[BTreeMap<usize, usize>]) -> Vec<usize> {
    let weighted = reinforce_triangle_weights(adjacency);
    let mut order: Vec<usize> = (0..node_count).collect();
    order.sort_by_key(|&node| (adjacency[node].len(), node));
    let mut labels: Vec<usize> = (0..node_count).collect();
    for _ in 0..MAX_LPA_ITERATIONS {
        let mut changed = false;
        for &node in &order {
            let neighbors = &weighted[node];
            if neighbors.is_empty() {
                continue;
            }
            let mut weights: BTreeMap<usize, usize> = BTreeMap::new();
            for (&neighbor, &weight) in neighbors {
                *weights.entry(labels[neighbor]).or_default() += weight;
            }
            let max_weight = weights.values().copied().max().unwrap_or(0);
            let current = labels[node];
            let next_label = if weights.get(&current).copied() == Some(max_weight) {
                current
            } else {
                weights
                    .iter()
                    .find(|(_, weight)| **weight == max_weight)
                    .map_or(current, |(label, _)| *label)
            };
            if next_label != current {
                labels[node] = next_label;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    labels
}

fn find_internal_components(
    members: &BTreeSet<usize>,
    adjacency: &[BTreeMap<usize, usize>],
) -> Vec<BTreeSet<usize>> {
    let mut visited = BTreeSet::new();
    let mut components = Vec::new();
    for &start in members {
        if !visited.insert(start) {
            continue;
        }
        let mut component = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(current) = queue.pop_front() {
            for &neighbor in adjacency[current].keys() {
                if members.contains(&neighbor) && visited.insert(neighbor) {
                    component.insert(neighbor);
                    queue.push_back(neighbor);
                }
            }
        }
        components.push(component);
    }
    components
}

type PairEdgeMap = BTreeMap<(String, String), (BTreeSet<(usize, usize)>, BTreeSet<(usize, usize)>)>;

#[allow(clippy::too_many_arguments)]
pub fn audit_topology<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    ontology: &Ontology,
    settled: &SettledLinks,
    project_files: &[String],
    reader: &R,
    read_file: F,
    options: TopologyOptions<'_>,
) -> TopologyAudit
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let placed = list_placed_concepts(layer);
    let mut nodes_set = BTreeSet::new();
    for path in project_files {
        let Some(clean) = normalize_place(path) else {
            continue;
        };
        if is_test_path(&clean) || !is_audited_code_file(reader, &clean) {
            continue;
        }
        nodes_set.insert(clean);
    }
    let nodes: Vec<String> = nodes_set.iter().cloned().collect();
    let node_index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(index, path)| (path.as_str(), index))
        .collect();

    let mut file_concepts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut concept_files: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in &nodes {
        let mut concepts = BTreeSet::new();
        if let Some(from_spec) = placed.get(path) {
            concepts.extend(from_spec.iter().map(|name| (*name).to_owned()));
        }
        if let Some(from_map) = map.find_concept(path) {
            concepts.insert(from_map.to_owned());
        }
        if !concepts.is_empty() {
            for concept in &concepts {
                concept_files
                    .entry(concept.clone())
                    .or_default()
                    .insert(path.clone());
            }
            file_concepts.insert(path.clone(), concepts);
        }
    }

    let resolver = ImportResolver::load(project_files, |path| read_text_file(&read_file, path));
    let mut reading = ProjectReading::new(reader, &read_file);
    let mut graph = CodeGraph::default();
    let mut directed_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut outgoing: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nodes.len()];
    let mut incoming: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nodes.len()];

    for (from_idx, from_path) in nodes.iter().enumerate() {
        let Some(edges) = graph.read_outgoing(from_path, &mut reading, &resolver, options.scip)
        else {
            continue;
        };
        for edge in edges {
            let Some(clean_to) = normalize_place(&edge.to) else {
                continue;
            };
            let Some(&to_idx) = node_index.get(clean_to.as_str()) else {
                continue;
            };
            if from_idx == to_idx {
                continue;
            }
            if directed_edges.insert((from_idx, to_idx)) {
                outgoing[from_idx].insert(to_idx);
                incoming[to_idx].insert(from_idx);
            }
        }
    }

    let mut undirected: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); nodes.len()];
    for &(from_idx, to_idx) in &directed_edges {
        *undirected[from_idx].entry(to_idx).or_default() += 1;
        *undirected[to_idx].entry(from_idx).or_default() += 1;
    }

    let labels = propagate_labels(nodes.len(), &undirected);
    let community_count = labels.iter().copied().collect::<BTreeSet<_>>().len();

    let mut findings = Vec::new();
    let exempt_files = collect_exempt_entity_files(ontology);

    for (idx, path) in nodes.iter().enumerate() {
        if file_concepts.contains_key(path)
            || is_exempt_entity_file(path, &exempt_files)
            || is_ignored_path(path, options.ignore_patterns)
        {
            continue;
        }
        let mut in_concepts = BTreeSet::new();
        for &src in &incoming[idx] {
            if let Some(concepts) = file_concepts.get(&nodes[src]) {
                in_concepts.extend(concepts.iter().cloned());
            }
        }
        let mut out_concepts = BTreeSet::new();
        for &dst in &outgoing[idx] {
            if let Some(concepts) = file_concepts.get(&nodes[dst]) {
                out_concepts.extend(concepts.iter().cloned());
            }
        }
        if in_concepts.is_empty() || out_concepts.is_empty() {
            continue;
        }
        let distinct: BTreeSet<String> = in_concepts.union(&out_concepts).cloned().collect();
        if distinct.len() >= 3 {
            findings.push(TopologyFinding {
                kind: TopologyKind::UntrackedHub,
                subject: path.clone(),
                detail: format!(
                    "bridges {} concepts (in: {}; out: {})",
                    distinct.len(),
                    join_names(&in_concepts),
                    join_names(&out_concepts)
                ),
            });
        }
    }

    let spec_pairs = list_spec_pairs(layer);
    let settled_detail: BTreeSet<(String, String)> = settled
        .detail
        .iter()
        .map(|(from, to)| order_pair(from, to))
        .collect();
    let mut pair_edges: PairEdgeMap = BTreeMap::new();
    for &(from_idx, to_idx) in &directed_edges {
        let (Some(from_concepts), Some(to_concepts)) = (
            file_concepts.get(&nodes[from_idx]),
            file_concepts.get(&nodes[to_idx]),
        ) else {
            continue;
        };
        for from_concept in from_concepts {
            for to_concept in to_concepts {
                if from_concept == to_concept {
                    continue;
                }
                let pair = order_pair(from_concept, to_concept);
                if spec_pairs.contains(&pair) || settled_detail.contains(&pair) {
                    continue;
                }
                let entry = pair_edges.entry(pair.clone()).or_default();
                if from_concept == &pair.0 {
                    entry.0.insert((from_idx, to_idx));
                } else {
                    entry.1.insert((from_idx, to_idx));
                }
            }
        }
    }
    for ((left, right), (forward, backward)) in pair_edges {
        let is_bidirectional = !forward.is_empty() && !backward.is_empty();
        let total = forward.len() + backward.len();
        if is_bidirectional {
            findings.push(TopologyFinding {
                kind: TopologyKind::UndeclaredCoupling,
                subject: format!("{left} <-> {right}"),
                detail: format!(
                    "bidirectional coupling ({} forward, {} reverse file edge(s)) not declared in any M block",
                    forward.len(),
                    backward.len()
                ),
            });
        } else if total >= 3 {
            let (from_name, to_name) = if !forward.is_empty() {
                (&left, &right)
            } else {
                (&right, &left)
            };
            findings.push(TopologyFinding {
                kind: TopologyKind::UndeclaredCoupling,
                subject: format!("{from_name} -> {to_name}"),
                detail: format!("{total} distinct cross-file edges not declared in any M block"),
            });
        }
    }

    for (concept, files) in &concept_files {
        let members: BTreeSet<usize> = files
            .iter()
            .filter_map(|path| node_index.get(path.as_str()).copied())
            .collect();
        if members.len() < 2 {
            continue;
        }
        let components = find_internal_components(&members, &undirected);
        if components.len() < 2 {
            continue;
        }
        let member_communities: BTreeSet<usize> = members.iter().map(|&idx| labels[idx]).collect();
        if member_communities.len() < 2 {
            continue;
        }
        let mut internal_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut external_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut external_concepts = BTreeSet::new();
        for &member in &members {
            for &neighbor in undirected[member].keys() {
                let pair = if member < neighbor {
                    (member, neighbor)
                } else {
                    (neighbor, member)
                };
                if members.contains(&neighbor) {
                    internal_pairs.insert(pair);
                } else if let Some(neighbor_concepts) = file_concepts.get(&nodes[neighbor]) {
                    let other_concepts: Vec<&String> = neighbor_concepts
                        .iter()
                        .filter(|other| other.as_str() != concept.as_str())
                        .collect();
                    if !other_concepts.is_empty() {
                        external_pairs.insert(pair);
                        for other in other_concepts {
                            external_concepts.insert(other.clone());
                        }
                    }
                }
            }
        }
        if external_pairs.len() <= internal_pairs.len() || external_concepts.len() < 2 {
            continue;
        }
        let mut coupled_component_targets: Vec<BTreeSet<String>> = Vec::new();
        for component in &components {
            let mut targets = BTreeSet::new();
            for &member in component {
                for &neighbor in undirected[member].keys() {
                    if members.contains(&neighbor) {
                        continue;
                    }
                    if let Some(neighbor_concepts) = file_concepts.get(&nodes[neighbor]) {
                        for other in neighbor_concepts {
                            if other.as_str() != concept.as_str() {
                                targets.insert(other.clone());
                            }
                        }
                    }
                }
            }
            if !targets.is_empty() {
                coupled_component_targets.push(targets);
            }
        }
        if coupled_component_targets.len() < 2 {
            continue;
        }
        let has_distinct_pulls = coupled_component_targets
            .iter()
            .skip(1)
            .any(|targets| targets != &coupled_component_targets[0]);
        if !has_distinct_pulls {
            continue;
        }
        findings.push(TopologyFinding {
            kind: TopologyKind::FragmentedConcept,
            subject: concept.clone(),
            detail: format!(
                "split across {} communities ({} disconnected groups; {} internal vs {} external edges to {})",
                member_communities.len(),
                components.len(),
                internal_pairs.len(),
                external_pairs.len(),
                join_names(&external_concepts)
            ),
        });
    }

    findings.sort();
    TopologyAudit {
        findings,
        audited_files: nodes.len(),
        directed_edges: directed_edges.len(),
        communities: community_count,
    }
}
