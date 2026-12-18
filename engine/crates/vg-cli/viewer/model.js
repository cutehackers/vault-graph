let GRAPH_INPUT = null;

const findElement = (id) => document.getElementById(id);

function add(parent, ...children) {
  for (const child of children.flat(3)) {
    if (child != null && child !== false) parent.append(child);
  }
  return parent;
}

function buildElement(tag, props, ...children) {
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

const readCssVariable = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

const CHECK_TEXT = {
  kinds_fit: ["양 끝의 타입이 관계 규칙에 맞는다", "타입이 관계 규칙과 맞지 않음"],
  direction: ["방향이 관계 규칙과 같다", "방향이 관계 규칙과 반대"],
};
const describeCheck = (name, passed) => (CHECK_TEXT[name] || [name, name])[passed ? 0 : 1];

let NODES = [];
let EDGES = [];
let DOCUMENTS = [];

const isEdge = (item) => Boolean(item && item.source);
const isHeld = (edge) => edge.state === "held";
const hasVerifiedQuote = (item) => (item.evidence || []).some((quote) => quote.verified);
const listEdgesOf = (node) => [...node.outgoing, ...node.incoming];
const listNeighboursOf = (node) => [
  ...node.outgoing.map((edge) => edge.target),
  ...node.incoming.map((edge) => edge.source),
];

const openNeighbourhoodOf = (node) => ({ centre: node, nodes: new Set([node, ...listNeighboursOf(node)]) });
const listDocumentsOf = (item) => [...new Set((item.evidence || []).map((quote) => quote.document))];

const listUnconfirmed = (edges) => edges.filter((edge) => !edge.confirmed);

const nameTriple = (edge) => ({
  subject: edge.source.name,
  predicate: edge.predicate,
  object: edge.target.name,
});
const makeTripleKey = (triple) => `e:${[triple.subject, triple.predicate, triple.object].join("\u0000")}`;
const makeNodeKey = (name) => `n:${name}`;
const makeItemKey = (item) => (isEdge(item) ? makeTripleKey(nameTriple(item)) : makeNodeKey(item.name));
const findByKey = (key) => [...NODES, ...EDGES].find((item) => makeItemKey(item) === key);

function buildNodes(terms, before) {
  return terms.map((term, index) => {
    const old = before.get(term.name);
    return {
      ...term,
      index,
      degree: 0,
      outgoing: [],
      incoming: [],
      flags: new Set(),
      placed: Boolean(old),
      x: old ? old.x : 0,
      y: old ? old.y : 0,
      z: old ? old.z : 0,
      vx: 0,
      vy: 0,
      vz: 0,
      shown: old ? old.shown : 0,
      lit: old ? old.lit : 1,
      pop: 0,
    };
  });
}

function buildEdges(facts) {
  const byName = new Map(NODES.map((node) => [node.name, node]));
  const edges = [];
  for (const fact of facts) {
    const source = byName.get(fact.subject);
    const target = byName.get(fact.object);
    if (!source || !target) continue;

    const failed = Object.entries(fact.checks || {})
      .filter(([, passed]) => !passed)
      .map(([name]) => name);
    const edge = { ...fact, index: edges.length, source, target, failed, flags: new Set(), lit: 1 };
    edges.push(edge);
    source.outgoing.push(edge);
    target.incoming.push(edge);
    source.degree++;
    target.degree++;
  }
  return edges;
}

const NO_KIND = "미지정";
const findKindOf = (node) => node.kind || NO_KIND;

let KINDS = [];

function listKinds() {
  const rankLast = (kind) => (kind === NO_KIND ? 1 : 0);
  return [...new Set(NODES.map(findKindOf))].sort((a, b) => rankLast(a) - rankLast(b) || a.localeCompare(b));
}

function pickKindSlot(kind) {
  return kind === NO_KIND ? 7 : Math.max(0, KINDS.indexOf(kind)) % 7;
}

let groupSize = new Map();
let largestGroup = null;

function findGroups() {
  const parent = NODES.map((node) => node.index);
  const findRoot = (i) => {
    while (parent[i] !== i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  for (const edge of EDGES) parent[findRoot(edge.source.index)] = findRoot(edge.target.index);
  groupSize = new Map();
  for (const node of NODES) {
    node.group = findRoot(node.index);
    groupSize.set(node.group, (groupSize.get(node.group) || 0) + 1);
  }
  largestGroup = [...groupSize.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
}

let edgesByPair = new Map();

const makePairKey = (edge) => {
  const [a, b] = [edge.source.index, edge.target.index].sort((x, y) => x - y);
  return `${a}|${b}`;
};

function groupEdgesByPair() {
  edgesByPair = new Map();
  for (const edge of EDGES) {
    const key = makePairKey(edge);
    if (!edgesByPair.has(key)) edgesByPair.set(key, []);
    edgesByPair.get(key).push(edge);
  }
  for (const edges of edgesByPair.values()) {
    edges.forEach((edge, i) => (edge.lane = i - (edges.length - 1) / 2));
    const readings = new Set(edges.map((edge) => `${edge.predicate}>${edge.source.index}`));
    if (readings.size > 1) listUnconfirmed(edges).forEach((edge) => edge.flags.add("conflict"));
  }
}

let ISSUES = [];

function addIssue(id, label, tone, kind, items, why) {
  if (!items.length) return;
  ISSUES.push({ id, label, tone, kind, items, why });
  for (const item of items) item.flags.add(id);
}

function findIssues() {
  ISSUES = [];
  addIssue(
    "isolated", "어떤 사실에도 없는 개체", "warn", "node",
    NODES.filter((node) => node.degree === 0),
    "등록은 됐지만 다른 개체와 이어지지 않았습니다. 사실을 놓쳤거나 개체가 아닐 수 있습니다.",
  );
  addIssue(
    "island", "본체와 떨어진 묶음", "info", "node",
    NODES.filter((node) => node.degree > 0 && node.group !== largestGroup),
    "가장 큰 묶음과 이어지지 않는 작은 묶음입니다. 같은 대상을 다른 이름으로 뽑았을 때 자주 생깁니다.",
  );
  addIssue(
    "conflict", "같은 두 개체에 다른 사실", "bad", "edge",
    EDGES.filter((edge) => edge.flags.has("conflict")),
    "같은 쌍에 관계 이름이나 방향이 다른 사실이 함께 있습니다. 둘 중 하나가 틀렸을 수 있습니다.",
  );
  for (const check of new Set(EDGES.flatMap((edge) => edge.failed))) {
    addIssue(
      `fail:${check}`, describeCheck(check, false), "bad", "edge",
      EDGES.filter((edge) => edge.failed.includes(check)),
      "스키마에 어긋나 게시되지 않고 보류된 사실입니다.",
    );
  }
  addIssue(
    "noquote", "근거 문장이 문서에서 사라진 사실", "warn", "edge",
    listUnconfirmed(EDGES.filter((edge) => !edge.superseded && !hasVerifiedQuote(edge))),
    "지금 문서에서 근거 문장을 찾지 못했습니다.",
  );
  addIssue(
    "nokind", "타입이 없는 개체", "info", "node",
    NODES.filter((node) => !node.kind),
    "아직 어느 타입에도 속하지 않았습니다. 타입을 지정해 주세요.",
  );
}

const listIssueLabels = (item) =>
  ISSUES.filter((issue) => item.flags.has(issue.id)).map((issue) => issue.label);

function pickEdgeTone(edge) {
  if (isHeld(edge) || edge.failed.length || edge.flags.has("conflict")) return "bad";
  if (edge.flags.has("noquote")) return "warn";
  return "ok";
}

const hasWarningRing = (node) => node.flags.has("isolated");

function buildModel(input) {
  const before = new Map(NODES.map((node) => [node.name, node]));
  GRAPH_INPUT = input;
  NODES = buildNodes(input.terms, before);
  EDGES = buildEdges(input.facts);
  DOCUMENTS = [...new Set([...NODES, ...EDGES].flatMap(listDocumentsOf))].sort();
  KINDS = listKinds();
  findGroups();
  groupEdgesByPair();
  findIssues();
  for (const edge of EDGES) edge.tone = pickEdgeTone(edge);
}

const state = {
  view: "graph",
  hiddenKinds: new Set(),
  predicate: null,
  factState: "all",
  document: "",
  issue: null,
  issueCursor: -1,
  selected: null,
  hovered: null,
  neighbourhood: null,
  sort: { terms: ["degree", -1], facts: ["tone", 1] },
};

let visibleNodes = [];
let visibleEdges = [];
let visibleNodeSet = new Set();
let visibleEdgeSet = new Set();

const hasEdgeFilter = () => Boolean(state.predicate) || state.factState !== "all";

const isNodeInDocument = (node, doc) =>
  listDocumentsOf(node).includes(doc) || listEdgesOf(node).some((edge) => listDocumentsOf(edge).includes(doc));

function isNodeShown(node) {
  if (state.hiddenKinds.has(findKindOf(node))) return false;
  if (state.document && !isNodeInDocument(node, state.document)) return false;
  return !state.neighbourhood || state.neighbourhood.nodes.has(node);
}

function isEdgeShown(edge) {
  if (!isNodeShown(edge.source) || !isNodeShown(edge.target)) return false;
  if (state.predicate && edge.predicate !== state.predicate) return false;
  if (state.factState !== "all" && edge.state !== state.factState) return false;
  return !state.document || listDocumentsOf(edge).includes(state.document);
}

function applyFilters() {
  visibleEdges = EDGES.filter(isEdgeShown);
  visibleEdgeSet = new Set(visibleEdges);
  const touched = new Set(visibleEdges.flatMap((edge) => [edge.source, edge.target]));

  visibleNodes = NODES.filter((node) => isNodeShown(node) && (!hasEdgeFilter() || touched.has(node)));
  visibleNodeSet = new Set(visibleNodes);
}

function clearFilters() {
  state.hiddenKinds.clear();
  state.predicate = null;
  state.factState = "all";
  state.document = "";
  state.neighbourhood = null;
}

function rebindState(selectedKey) {
  state.selected = (selectedKey && findByKey(selectedKey)) || null;
  state.hovered = null;
  state.issue = (state.issue && ISSUES.find((issue) => issue.id === state.issue.id)) || null;
  const centre = state.neighbourhood && findByKey(makeItemKey(state.neighbourhood.centre));
  state.neighbourhood = centre ? openNeighbourhoodOf(centre) : null;

  if (!EDGES.some((edge) => edge.predicate === state.predicate)) state.predicate = null;
  if (!DOCUMENTS.includes(state.document)) state.document = "";
}

function findInitialDocument(requested) {
  if (!requested) return "";
  if (DOCUMENTS.includes(requested)) return requested;
  const intentPrefixed = `intent:${requested}`;
  if (DOCUMENTS.includes(intentPrefixed)) return intentPrefixed;
  const suffix = `/${requested}`;
  const matches = DOCUMENTS.filter((name) => name.endsWith(suffix));
  return matches.length === 1 ? matches[0] : requested;
}

buildModel(JSON.parse(document.getElementById("graph-input").textContent));
state.document = findInitialDocument(GRAPH_INPUT.initial_document);
