// The ontology as nodes and edges, the list of things to check, and the filter state.
// Loaded first: every other script reads what is defined here.
//
// buildModel(data) fills everything below from an ontology. It runs once at start-up and
// again whenever a correction is saved (edit.js), so nothing here may be cached elsewhere.

let DATA = null; // what the page was given: the ontology, its title, and the editing settings

// ---------- DOM helpers ----------

const $ = (id) => document.getElementById(id);

/** Append children, skipping null and false and flattening arrays. */
function add(parent, ...children) {
  for (const child of children.flat(3)) {
    if (child != null && child !== false) parent.append(child);
  }
  return parent;
}

/** Create an element. Text always goes in as text nodes, never as markup. */
function h(tag, props, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props || {})) {
    if (key === "class") el.className = value;
    else if (key === "style") el.style.cssText = value;
    else if (key === "on") {
      for (const [event, handler] of Object.entries(value)) el.addEventListener(event, handler);
    } else if (value != null && value !== false) el.setAttribute(key, value);
  }
  return add(el, ...children);
}

const cssVar = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

// ---------- Labels ----------

const FACTUALITY = {
  asserted: "단정",
  negated: "부정",
  conditional: "조건",
  planned: "계획",
  reported: "전언",
};

// Check name -> [text when it passed, text when it failed].
const CHECK_TEXT = {
  named: ["관계 이름이 목록에 있다", "목록에 없는 관계"],
  asserted: ["단정으로 말한 관계다", "단정이 아닌 관계"],
  sentence_names_both_ends: ["근거 문장이 양 끝 표기를 모두 담는다", "근거 문장에 양 끝이 다 없음"],
  kinds_fit: ["양 끝의 종류가 관계의 제한에 맞는다", "종류가 관계와 맞지 않음"],
  quote_found: ["인용을 원문에서 찾았다", "인용을 원문에서 못 찾음"],
  stated: ["원문 문장이 직접 말한다", "원문이 직접 말하지 않음"],
  rederived: ["양 끝을 가리고 다시 물어도 같은 답이 나왔다", "다시 고르기에서 다른 답"],
  predicate_rederived: ["관계 유형을 가리고 다시 물어도 같았다", "관계 유형이 다시 고르기와 다름"],
  domain_range: ["양 끝의 종류가 관계 유형에 맞는다", "종류가 관계 유형과 맞지 않음"],
  confirmed: ["엄격한 확인 질문을 통과했다", "확인 질문을 통과하지 못함"],
  names_both_ends: ["인용이 양 끝 이름을 모두 담는다", "인용에 양 끝이 다 없음"],
  quote_names_entity: ["인용이 엔티티 이름을 담는다", "인용에 엔티티 이름이 없음"],
  mentioned_enough: ["문서가 충분히 자주 언급한다", "언급 횟수가 적음"],
  surface_found: ["표기가 원문에 있다", "표기가 원문에 없음"],
};
const checkText = (name, passed) => (CHECK_TEXT[name] || [name, name])[passed ? 0 : 1];

// ---------- Nodes and edges ----------

let NODES = [];
let EDGES = [];
let DOCUMENTS = [];

const isEdge = (item) => Boolean(item && item.source);
const edgesOf = (node) => [...node.outgoing, ...node.incoming];
const neighboursOf = (node) => [
  ...node.outgoing.map((edge) => edge.target),
  ...node.incoming.map((edge) => edge.source),
];
/** A node with its neighbours: what the graph shows when it is narrowed to that node. */
const neighbourhoodOf = (node) => ({ centre: node, nodes: new Set([node, ...neighboursOf(node)]) });
const documentsOf = (item) => [...new Set((item.evidence || []).map((ev) => ev.document))];
// What a person has ruled on is settled and no longer listed as something to check.
const unruled = (items) => items.filter((item) => !item.corrected);

/** Names that stay the same across a rebuild, so a selection can be found again. */
const tripleOf = (edge) => ({
  source: edge.source.name,
  predicate: edge.predicate,
  target: edge.target.name,
  factuality: edge.factuality || null,
});
const tripleKey = (triple) =>
  `e:${[triple.source, triple.predicate, triple.target, triple.factuality || ""].join("\u0000")}`;
const nodeKey = (name) => `n:${name}`;
const itemKey = (item) => (isEdge(item) ? tripleKey(tripleOf(item)) : nodeKey(item.name));
const findByKey = (key) => [...NODES, ...EDGES].find((item) => itemKey(item) === key);

/** Nodes for the entities. A node that was there before keeps its place on screen. */
function buildNodes(entities, before) {
  return entities.map((entity, index) => {
    const old = before.get(entity.name);
    return {
      ...entity,
      index,
      degree: 0,
      outgoing: [],
      incoming: [],
      flags: new Set(), // ids of the issues this node belongs to
      placed: Boolean(old),
      x: old ? old.x : 0,
      y: old ? old.y : 0,
      z: old ? old.z : 0,
      vx: 0,
      vy: 0,
      vz: 0,
      shown: old ? old.shown : 0, // these three are eased by the graph while it draws
      lit: old ? old.lit : 1,
      pop: 0,
    };
  });
}

function buildEdges(relationships) {
  const byName = new Map(NODES.map((node) => [node.name, node]));
  const edges = [];
  for (const relationship of relationships) {
    const source = byName.get(relationship.source);
    const target = byName.get(relationship.target);
    if (!source || !target) continue;
    // A person's ruling stands above the checks the code ran.
    const failed = relationship.corrected
      ? []
      : Object.entries(relationship.checks || {})
          .filter(([, passed]) => !passed)
          .map(([name]) => name);
    const edge = { ...relationship, index: edges.length, source, target, failed, flags: new Set(), lit: 1 };
    edges.push(edge);
    source.outgoing.push(edge);
    target.incoming.push(edge);
    source.degree++;
    target.degree++;
  }
  return edges;
}

// ---------- Kinds ----------

const KIND_ORDER = ["사람", "조직", "장소", "사물", "활동", "규범", "개념", "모름"];
const NO_KIND = "미분류";
const kindOf = (node) => node.kind || NO_KIND;

let KINDS = [];

function listKinds() {
  const rank = (kind) => (KIND_ORDER.includes(kind) ? KIND_ORDER.indexOf(kind) : 99);
  return [...new Set(NODES.map(kindOf))].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

/** Which of the eight palette colours a kind uses. */
function kindSlot(kind) {
  if (KIND_ORDER.includes(kind)) return KIND_ORDER.indexOf(kind);
  return kind === NO_KIND ? 7 : Math.max(0, KINDS.indexOf(kind)) % 7;
}

// ---------- Connected groups ----------

let groupSize = new Map(); // group id -> number of nodes
let largestGroup = null;

function findGroups() {
  const parent = NODES.map((node) => node.index);
  const root = (i) => {
    while (parent[i] !== i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  for (const edge of EDGES) parent[root(edge.source.index)] = root(edge.target.index);
  groupSize = new Map();
  for (const node of NODES) {
    node.group = root(node.index);
    groupSize.set(node.group, (groupSize.get(node.group) || 0) + 1);
  }
  largestGroup = [...groupSize.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
}

// ---------- Edges between the same two nodes ----------

let edgesByPair = new Map();

const pairKey = (edge) => {
  const [a, b] = [edge.source.index, edge.target.index].sort((x, y) => x - y);
  return `${a}|${b}`;
};

function groupEdgesByPair() {
  edgesByPair = new Map();
  for (const edge of EDGES) {
    const key = pairKey(edge);
    if (!edgesByPair.has(key)) edgesByPair.set(key, []);
    edgesByPair.get(key).push(edge);
  }
  for (const edges of edgesByPair.values()) {
    // lane spreads parallel edges apart when they are drawn.
    edges.forEach((edge, i) => (edge.lane = i - (edges.length - 1) / 2));
    const readings = new Set(
      edges.map((edge) => `${edge.predicate}>${edge.source.index}>${edge.factuality || ""}`),
    );
    // What a person ruled on stands; the other lines of the pair are the ones to look at.
    if (readings.size > 1) unruled(edges).forEach((edge) => edge.flags.add("conflict"));
  }
}

// ---------- Things to check ----------

let ISSUES = [];

/** Register an issue when at least one item has it. `kind` is "node" or "edge". */
function addIssue(id, label, tone, kind, items, why) {
  if (!items.length) return;
  ISSUES.push({ id, label, tone, kind, items, why });
  for (const item of items) item.flags.add(id);
}

const HARD_CHECKS = ["named", "kinds_fit", "domain_range"];
const HEDGED = ["conditional", "planned", "reported"];

function findIssues() {
  ISSUES = [];
  addIssue(
    "isolated", "어떤 관계에도 없는 엔티티", "warn", "node",
    NODES.filter((node) => node.degree === 0),
    "추출은 됐지만 다른 엔티티와 이어지지 않았습니다. 관계를 놓쳤거나 엔티티가 아닐 수 있습니다.",
  );
  addIssue(
    "island", "본체와 떨어진 묶음", "info", "node",
    NODES.filter((node) => node.degree > 0 && node.group !== largestGroup),
    "가장 큰 묶음과 이어지지 않는 작은 묶음입니다. 같은 것을 다른 이름으로 뽑았을 때 자주 생깁니다.",
  );
  addIssue(
    "conflict", "같은 두 엔티티에 다른 관계", "bad", "edge",
    EDGES.filter((edge) => edge.flags.has("conflict")),
    "같은 쌍에 이름, 방향, 사실성이 다른 관계가 함께 있습니다. 둘 중 하나가 틀렸을 수 있습니다.",
  );
  for (const check of new Set(EDGES.flatMap((edge) => edge.failed))) {
    if (check === "asserted") continue; // shown as the factuality issues below
    addIssue(
      `fail:${check}`, checkText(check, false), HARD_CHECKS.includes(check) ? "bad" : "warn", "edge",
      EDGES.filter((edge) => edge.failed.includes(check)),
      "코드로 돌린 확인을 통과하지 못한 관계입니다.",
    );
  }
  addIssue(
    "negated", "부정된 관계", "bad", "edge",
    unruled(EDGES.filter((edge) => edge.factuality === "negated")),
    "원문이 '그렇지 않다'고 말한 관계입니다. 긍정문 형태로 적혀 있으니 사실로 쓰면 안 됩니다.",
  );
  addIssue(
    "hedged", "조건, 계획, 전언인 관계", "info", "edge",
    unruled(EDGES.filter((edge) => HEDGED.includes(edge.factuality))),
    "원문이 사실로 단정하지 않은 관계입니다.",
  );
  // A file from elsewhere (an RDF file, say) may carry no quotes at all: then none is missing.
  const quoted = EDGES.some((edge) => (edge.evidence || []).length);
  addIssue(
    "noquote", "근거 문장이 없는 관계", "bad", "edge",
    unruled(EDGES.filter((edge) => quoted && !(edge.evidence || []).some((ev) => ev.verified))),
    "원문에서 확인된 근거 문장이 없습니다.",
  );
  addIssue(
    "inferred", "관계 때문에 만들어진 엔티티", "info", "node",
    NODES.filter((node) => node.inferred),
    "엔티티 단계에서는 나오지 않았고 관계의 한쪽 끝으로만 나왔습니다.",
  );
  addIssue(
    "nokind", "종류를 정하지 못한 엔티티", "info", "node",
    NODES.filter((node) => node.kind === "모름"),
    "모델이 종류를 정하지 못했습니다.",
  );
  addIssue(
    "ereview", "검증을 통과하지 못한 엔티티", "warn", "node",
    unruled(NODES.filter((node) => Object.values(node.checks || {}).some((passed) => !passed))),
    "코드로 돌린 확인을 통과하지 못한 엔티티입니다.",
  );
}

const issueLabels = (item) =>
  ISSUES.filter((issue) => item.flags.has(issue.id)).map((issue) => issue.label);

/** How an edge is drawn and ranked: "bad", "warn", "info" or "ok". */
function edgeTone(edge) {
  if (edge.factuality === "negated" || edge.flags.has("conflict")) return "bad";
  if (edge.failed.includes("named")) return "bad";
  if (edge.failed.some((check) => check !== "asserted")) return "warn";
  if (edge.factuality && edge.factuality !== "asserted") return "info";
  return edge.decision === "accepted" ? "ok" : "warn";
}

/** Nodes that get a warning ring in the graph. */
const needsRing = (node) => node.flags.has("isolated") || node.flags.has("ereview");

// ---------- Building ----------

function buildModel(data) {
  const before = new Map(NODES.map((node) => [node.name, node]));
  DATA = data;
  NODES = buildNodes(data.entities, before);
  EDGES = buildEdges(data.relationships);
  DOCUMENTS = [...new Set([...NODES, ...EDGES].flatMap(documentsOf))].sort();
  KINDS = listKinds();
  findGroups();
  groupEdgesByPair();
  findIssues();
  for (const edge of EDGES) edge.tone = edgeTone(edge); // read on every frame, so kept
}

// ---------- State ----------

const state = {
  view: "graph", // "graph", "entities" or "relations"
  hiddenKinds: new Set(),
  predicate: null,
  decision: "all", // "all", "accepted" or "review"
  factuality: "all",
  document: "",
  issue: null, // the issue being highlighted
  issueCursor: -1, // which item of that issue is open
  selected: null, // node or edge shown in the detail panel
  hovered: null,
  neighbourhood: null, // { centre, nodes }: only this node and its neighbours are shown
  sort: { entities: ["degree", -1], relations: ["tone", 1] },
};

// What the filters leave visible. Rebuilt by applyFilters().
let visibleNodes = [];
let visibleEdges = [];
let visibleNodeSet = new Set();
let visibleEdgeSet = new Set();

const edgeFilterOn = () =>
  Boolean(state.predicate) || state.decision !== "all" || state.factuality !== "all";

function nodePasses(node) {
  if (state.hiddenKinds.has(kindOf(node))) return false;
  if (state.document && !documentsOf(node).includes(state.document)) return false;
  return !state.neighbourhood || state.neighbourhood.nodes.has(node);
}

function edgePasses(edge) {
  if (!nodePasses(edge.source) || !nodePasses(edge.target)) return false;
  if (state.predicate && edge.predicate !== state.predicate) return false;
  if (state.decision !== "all" && (state.decision === "accepted") !== (edge.decision === "accepted")) {
    return false;
  }
  if (state.factuality !== "all" && (edge.factuality || "asserted") !== state.factuality) return false;
  return !state.document || documentsOf(edge).includes(state.document);
}

function applyFilters() {
  visibleEdges = EDGES.filter(edgePasses);
  visibleEdgeSet = new Set(visibleEdges);
  const touched = new Set(visibleEdges.flatMap((edge) => [edge.source, edge.target]));
  // With an edge filter on, nodes that no remaining edge touches would only be noise.
  visibleNodes = NODES.filter((node) => nodePasses(node) && (!edgeFilterOn() || touched.has(node)));
  visibleNodeSet = new Set(visibleNodes);
}

function clearFilters() {
  state.hiddenKinds.clear();
  state.predicate = null;
  state.decision = "all";
  state.factuality = "all";
  state.document = "";
  state.neighbourhood = null;
}

/** After a rebuild, point the state at the new objects that stand for the same things. */
function rebindState(selectedKey) {
  state.selected = (selectedKey && findByKey(selectedKey)) || null;
  state.hovered = null;
  state.issue = (state.issue && ISSUES.find((issue) => issue.id === state.issue.id)) || null;
  const centre = state.neighbourhood && findByKey(itemKey(state.neighbourhood.centre));
  state.neighbourhood = centre ? neighbourhoodOf(centre) : null;
  // A filter on something the rebuild removed would hide everything, with no row left to undo it.
  if (!EDGES.some((edge) => edge.predicate === state.predicate)) state.predicate = null;
  if (!EDGES.some((edge) => (edge.factuality || "asserted") === state.factuality)) state.factuality = "all";
  if (!DOCUMENTS.includes(state.document)) state.document = "";
}

buildModel(JSON.parse(document.getElementById("data").textContent));
