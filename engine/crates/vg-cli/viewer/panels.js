const buildToneDot = (tone) => buildElement("span", { class: "pip", style: `background:var(--${tone})` });
const buildKindDot = (node) => buildElement("span", { class: "dot", style: `background:${pickKindColor(findKindOf(node))}` });
const describeState = (edge) => (edge.superseded ? "대체됨" : edge.confirmed ? "확인됨" : isHeld(edge) ? "보류" : "게시");

let toastTimer = 0;

function showToast(text, actionLabel, action) {
  const box = findElement("toast");
  const button = actionLabel && buildElement("button", { on: { click: () => (hideToast(), action()) } }, actionLabel);
  box.replaceChildren(buildElement("span", {}, text), ...(button ? [button] : []));
  box.classList.add("open");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, Math.max(5000, text.length * 110));
}

const hideToast = () => findElement("toast").classList.remove("open");

function renderEmpty() {
  findElement("empty").hidden = visibleNodes.length > 0 || state.view !== "graph";
}

function select(item, reveal = true) {
  if (item !== state.selected) startRipple(item);
  state.selected = item;
  renderDetail();
  markSelectedRow();
  requestDraw();
  if (!item || !reveal) return;
  const around = isEdge(item) ? [item.source, item.target] : [item, ...listNeighboursOf(item)];
  if (!around.every((node) => visibleNodeSet.has(node))) {

    clearFilters();
    applyFilterChange();
  }
  fitView(around, 150);
}

function toggleNeighbourhood(node) {
  const open = state.neighbourhood && state.neighbourhood.centre === node;
  state.neighbourhood = open ? null : openNeighbourhoodOf(node);
  applyFilterChange();
  renderDetail();
  fitView();
}

graphEvents.onSelect = (item) => select(item, false);
graphEvents.onOpenNeighbourhood = toggleNeighbourhood;

function markTerms(text, terms) {
  const lower = text.toLowerCase();
  const ranges = [];
  for (const term of terms) {
    if (!term || term.length < 2) continue;
    const needle = term.toLowerCase();
    for (let at = lower.indexOf(needle); at >= 0; at = lower.indexOf(needle, at + 1)) {
      ranges.push([at, at + needle.length]);
    }
  }
  ranges.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const parts = [];
  let done = 0;
  for (const [start, end] of ranges) {
    if (start < done) continue;
    parts.push(text.slice(done, start), buildElement("mark", {}, text.slice(start, end)));
    done = end;
  }
  parts.push(text.slice(done));
  return parts;
}

function buildQuoteBlocks(item, terms) {
  return (item.evidence || []).slice(0, 12).map((cited) =>
    buildElement(
      "blockquote",
      { class: cited.verified ? "" : "unv" },
      markTerms(cited.quote || "(인용 없음)", terms),
      buildElement("small", {}, `${cited.document}${cited.verified ? "" : " · 지금 문서에 이 문장이 없음"}`),
    ),
  );
}

function buildCheckRows(item) {
  return Object.entries(item.checks || {}).map(([name, passed]) =>
    buildElement("div", { class: `check ${passed ? "pass" : "fail"}` }, buildElement("i", {}, passed ? "✓" : "✕"), describeCheck(name, passed)),
  );
}

const buildSection = (title, count) => buildElement("h4", {}, title, count == null ? null : buildElement("em", {}, count));
const listNamesOf = (node) => [node.name, ...(node.aliases || [])];
const buildStateChip = (edge) =>
  buildElement("span", { class: `chip ${edge.superseded ? "warn" : edge.confirmed ? "ok" : edge.tone}` }, describeState(edge));

function buildFactRow(edge, self) {
  const buildPredicateSpan = (text) => buildElement("span", { class: "p" }, text);
  const buildNameSpan = (node) => buildElement("span", { class: "o" }, node.name);
  let parts;
  if (self === edge.source) parts = [buildPredicateSpan(`${edge.predicate} →`), buildNameSpan(edge.target)];
  else if (self === edge.target) parts = [buildNameSpan(edge.source), buildPredicateSpan(`→ ${edge.predicate}`)];
  else parts = [buildNameSpan(edge.source), buildPredicateSpan(`${edge.predicate} →`), buildNameSpan(edge.target)];
  return buildElement("button", { class: "rel", on: { click: () => select(edge) } }, buildToneDot(edge.tone), parts);
}

function renderNodeDetail(node, head, body) {
  add(
    head,
    buildElement("div", { class: "eyebrow" }, buildElement("span", { class: "chip" }, buildKindDot(node), findKindOf(node))),
    buildElement("div", { class: "title" }, node.name),
    node.aliases?.length > 0 && buildElement("div", { class: "aliases" }, node.aliases.map((alias) => buildElement("span", { class: "chip" }, alias))),
    node.anchors?.length > 0 && buildElement("div", { class: "aliases" }, node.anchors.map((anchor) => buildElement("span", { class: "chip ok" }, anchor))),
    buildElement("div", { class: "sub" }, `사실 ${node.degree}줄 · 나가는 ${node.outgoing.length} · 들어오는 ${node.incoming.length}`),
    buildNodeActions(node),
  );

  if (node.flags.has("isolated")) {
    add(body, buildElement("div", { class: "note" }, "어떤 사실에도 들어 있지 않습니다. 아래 근거 문장에서 이 개체가 다른 개체와 이어져야 하는지 확인하세요."));
  }
  if (node.flags.has("island")) {
    add(body, buildElement("div", { class: "note" }, `가장 큰 묶음과 떨어진 ${groupSize.get(node.group)}개짜리 묶음에 있습니다. 같은 대상을 가리키는 다른 이름의 개체가 본체에 있는지 확인하세요.`));
  }
  if (node.outgoing.length) {
    add(body, buildSection("나가는 사실", node.outgoing.length), node.outgoing.map((edge) => buildFactRow(edge, node)));
  }
  if (node.incoming.length) {
    add(body, buildSection("들어오는 사실", node.incoming.length), node.incoming.map((edge) => buildFactRow(edge, node)));
  }
  add(body, buildSection("근거 문장", (node.evidence || []).length), buildQuoteBlocks(node, listNamesOf(node)));
  if (node.degree) {
    const open = state.neighbourhood?.centre === node;
    const button = buildElement("button", { class: "pill", on: { click: () => toggleNeighbourhood(node) } }, open ? "전체 그래프로 돌아가기" : "이 개체 주변만 보기");
    add(body, buildElement("div", { style: "margin-top:14px" }, button));
  }
}

function describeLife(edge) {
  const parts = [];
  if (edge.valid_from) parts.push(`${edge.valid_from}부터`);
  if (edge.supersedes) parts.push(`앞선 사실을 대신함: ${edge.supersedes}`);
  if (edge.superseded) parts.push("새 사실로 대체됨");
  return parts.length ? buildElement("div", { class: "sub" }, parts.join(" · ")) : null;
}

function renderEdgeDetail(edge, head, body) {
  add(
    head,
    buildElement("div", { class: "eyebrow" }, buildStateChip(edge)),
    buildElement(
      "div",
      { class: "triple" },
      buildElement("button", { on: { click: () => select(edge.source) } }, edge.source.name),
      buildElement("div", { class: "pred" }, edge.predicate),
      buildElement("button", { on: { click: () => select(edge.target) } }, edge.target.name),
    ),
    describeLife(edge),
    buildEdgeActions(edge),
  );

  if (edge.reason) {
    add(body, buildElement("div", { class: "note bad" }, `게시되지 않았습니다. ${edge.reason}`));
  }
  if (edge.flags.has("conflict")) {
    add(body, buildElement("div", { class: "note bad" }, "같은 두 개체 사이에 다른 사실이 함께 있습니다. 근거 문장을 비교해 보세요."));
  }
  const checks = buildCheckRows(edge);
  if (checks.length) {
    const passed = Object.values(edge.checks).filter(Boolean).length;
    add(body, buildSection("스키마 검사", `${passed}/${checks.length} 통과`), checks);
  }
  const quotes = buildQuoteBlocks(edge, [...listNamesOf(edge.source), ...listNamesOf(edge.target)]);
  add(body, buildSection("근거 문장", quotes.length), quotes.length ? quotes : buildElement("div", { class: "sub" }, "근거 문장이 없습니다."));
  const others = edgesByPair.get(makePairKey(edge)).filter((other) => other !== edge);
  if (others.length) {
    add(body, buildSection("같은 쌍의 다른 사실", others.length), others.map((other) => buildFactRow(other)));
  }
}

function renderDetail() {
  const item = state.selected;
  findElement("detail").classList.toggle("open", Boolean(item));
  if (!item) return;
  const head = findElement("dHead");
  const body = findElement("dBody");
  head.replaceChildren();
  body.replaceChildren();
  body.scrollTop = 0;

  findElement("detail").classList.remove("fresh");
  void findElement("detail").offsetWidth;
  findElement("detail").classList.add("fresh");
  if (isEdge(item)) renderEdgeDetail(item, head, body);
  else renderNodeDetail(item, head, body);
}

findElement("dClose").onclick = () => select(null);

function toggleIssue(issue) {
  state.issue = state.issue === issue ? null : issue;
  state.issueCursor = -1;
  state.selected = null;
  renderDetail();
  renderIssues();
  renderBanner();
  renderTables();
  requestDraw();
  if (!state.issue) return;
  const nodes = issue.kind === "node" ? issue.items : issue.items.flatMap((edge) => [edge.source, edge.target]);
  fitView(nodes.filter((node) => visibleNodeSet.has(node)), 90);
}

function stepIssue(direction) {
  const issue = state.issue;
  if (!issue) return;
  const count = issue.items.length;

  const from = state.issueCursor < 0 && direction > 0 ? -1 : Math.max(state.issueCursor, 0);
  state.issueCursor = (from + direction + count) % count;
  select(issue.items[state.issueCursor]);
  renderBanner();
}

function renderIssues() {
  const box = findElement("issues");
  box.replaceChildren();
  const total = ISSUES.reduce((sum, issue) => sum + issue.items.length, 0);
  findElement("issueTotal").textContent = total ? `${total}건` : "";
  if (!ISSUES.length) {
    add(box, buildElement("div", { class: "allclear" }, "눈에 띄는 문제가 없습니다."));
    return;
  }
  for (const issue of ISSUES) {
    add(
      box,
      buildSideRow(
        { class: `row${state.issue === issue ? " on" : ""}`, title: issue.why, on: { click: () => toggleIssue(issue) } },
        buildToneDot(issue.tone), issue.label, issue.items.length,
      ),
    );
  }
  add(box, buildElement("div", { class: "hint" }, "항목을 누르면 해당하는 것만 밝게 보입니다."));
}

function renderBanner() {
  const { issue, neighbourhood, issueCursor } = state;
  findElement("banner").classList.toggle("open", Boolean(issue || neighbourhood));
  findElement("bannerPrev").hidden = findElement("bannerNext").hidden = !issue;
  if (issue) {
    findElement("bannerT").textContent = issue.label;
    findElement("bannerN").textContent = issueCursor >= 0 ? `${issueCursor + 1} / ${issue.items.length}` : `${issue.items.length}건`;
  } else if (neighbourhood) {
    findElement("bannerT").textContent = neighbourhood.centre.name;
    findElement("bannerN").textContent = "주변만 보는 중";
  }
}

function leaveFocus() {
  if (state.issue) toggleIssue(state.issue);
  else if (state.neighbourhood) toggleNeighbourhood(state.neighbourhood.centre);
}

findElement("bannerPrev").onclick = () => stepIssue(-1);
findElement("bannerNext").onclick = () => stepIssue(1);
findElement("bannerX").onclick = leaveFocus;

const buildSideRow = (props, mark, label, count) =>
  buildElement("button", props, mark, buildElement("span", { class: "t" }, label), buildElement("span", { class: "n" }, count));

function applyFilterChange() {
  applyFilters();
  renderFilters();
  renderBanner();
  renderTables();
  renderEmpty();
  requestDraw();
  if (state.view === "graph" && hasEdgeFilter()) fitView();
}

function renderChoices(id, key, options) {
  const box = findElement(id);
  box.replaceChildren();
  for (const [value, label] of options) {
    const pick = () => {
      state[key] = value;
      applyFilterChange();
    };
    add(box, buildElement("button", { class: state[key] === value ? "on" : "", on: { click: pick } }, label));
  }
}

function toggleKind(kind, only) {
  const hidden = state.hiddenKinds;
  if (only) {

    const alreadyOnly = hidden.size === KINDS.length - 1 && !hidden.has(kind);
    state.hiddenKinds = new Set(alreadyOnly ? [] : KINDS.filter((other) => other !== kind));
  } else if (hidden.has(kind)) hidden.delete(kind);
  else hidden.add(kind);
  applyFilterChange();
}

function renderKinds() {
  const box = findElement("kinds");
  box.replaceChildren();
  for (const kind of KINDS) {
    const count = NODES.filter((node) => findKindOf(node) === kind).length;
    add(
      box,
      buildSideRow(
        {
          class: `row${state.hiddenKinds.has(kind) ? " off" : ""}`,
          on: { click: (event) => toggleKind(kind, event.altKey || event.metaKey) },
        },
        buildElement("span", { class: "dot", style: `background:${pickKindColor(kind)}` }), kind, count,
      ),
    );
  }
}

function renderPredicates() {
  const counts = new Map();
  for (const edge of EDGES) counts.set(edge.predicate, (counts.get(edge.predicate) || 0) + 1);
  const box = findElement("preds");
  box.replaceChildren();
  findElement("predCount").textContent = `${counts.size}개`;
  for (const [predicate, count] of [...counts].sort((a, b) => b[1] - a[1])) {
    const pick = () => {
      state.predicate = state.predicate === predicate ? null : predicate;
      applyFilterChange();
    };
    add(
      box,
      buildSideRow({ class: `row${state.predicate === predicate ? " on" : ""}`, on: { click: pick } }, null, predicate, count),
    );
  }
}

function renderFilters() {
  renderChoices("fState", "factState", [["all", "전체"], ["published", "게시"], ["held", "보류"]]);

  const docOptions = state.document && !DOCUMENTS.includes(state.document) ? [state.document, ...DOCUMENTS] : DOCUMENTS;
  findElement("docWrap").hidden = docOptions.length < 2 && !state.document;
  findElement("fDoc").replaceChildren(
    buildElement("option", { value: "" }, `모든 문서 (${DOCUMENTS.length})`),
    ...docOptions.map((name) => buildElement("option", { value: name, selected: state.document === name || null }, name)),
  );

  renderKinds();
  renderPredicates();
}

findElement("fDoc").onchange = (event) => {
  state.document = event.target.value;
  applyFilterChange();
};
findElement("kindAll").onclick = () => {
  state.hiddenKinds.clear();
  applyFilterChange();
};

const TONE_RANK = { bad: 0, warn: 1, info: 2, ok: 3 };
const TABLE_LIMIT = 1500;
const buildIssueChips = (item, tone) =>
  listIssueLabels(item).map((label) => buildElement("span", { class: `chip ${tone}`, style: "margin:0 4px 2px 0" }, label));
const makeRowId = (item) => `${isEdge(item) ? "e" : "n"}${item.index}`;

const TERM_COLUMNS = [
  { key: "name", title: "개체", value: (node) => node.name, cell: (node) => [buildKindDot(node), node.name] },
  { key: "kind", title: "타입", value: findKindOf },
  { key: "degree", title: "사실", value: (node) => node.degree, css: "num" },
  { key: "issue", title: "점검", value: (node) => listIssueLabels(node).join(", "), cell: (node) => buildIssueChips(node, "warn") },
  { key: "alias", title: "별칭", value: (node) => (node.aliases || []).join(", "), css: "q" },
  { key: "doc", title: "문서", value: (node) => listDocumentsOf(node).join(", "), css: "q" },
];

const FACT_COLUMNS = [
  { key: "tone", title: "상태", value: (edge) => TONE_RANK[edge.tone], cell: (edge) => buildStateChip(edge) },
  { key: "source", title: "주어", value: (edge) => edge.source.name },
  { key: "predicate", title: "관계", value: (edge) => edge.predicate, cell: (edge) => buildElement("span", { style: "color:var(--accent)" }, edge.predicate) },
  { key: "target", title: "목적어", value: (edge) => edge.target.name },
  { key: "since", title: "유효 시작", value: (edge) => edge.valid_from || "" },
  { key: "issue", title: "점검", value: (edge) => listIssueLabels(edge).join(", "), cell: (edge) => buildIssueChips(edge, edge.tone === "bad" ? "bad" : "warn") },
  { key: "quote", title: "근거 문장", value: (edge) => edge.evidence?.[0]?.quote || "", css: "q" },
];

function renderTable(boxId, name, columns, rows) {
  const [sortKey, direction] = state.sort[name];
  const sortColumn = columns.find((column) => column.key === sortKey) || columns[0];
  const compare = (a, b) => {
    const [x, y] = [sortColumn.value(a), sortColumn.value(b)];
    return (typeof x === "number" ? x - y : String(x).localeCompare(String(y))) * direction;
  };
  const sorted = [...rows].sort(compare);
  const shown = sorted.slice(0, TABLE_LIMIT);

  const sortBy = (column) => {
    state.sort[name] = [column.key, column.key === sortKey ? -direction : 1];
    renderTables();
  };
  const header = columns.map((column) => {
    const arrow = column.key === sortKey ? (direction > 0 ? " ↑" : " ↓") : "";
    return buildElement("th", { class: column.key === sortKey ? "sorted" : "", on: { click: () => sortBy(column) } }, column.title + arrow);
  });
  const body = shown.map((item) =>
    buildElement(
      "tr",
      { "data-id": makeRowId(item), class: state.selected === item ? "sel" : "", on: { click: () => select(item, false) } },
      columns.map((column) => buildElement("td", { class: column.css || "" }, column.cell ? column.cell(item) : String(column.value(item)))),
    ),
  );

  let footer = null;
  if (!sorted.length) footer = "조건에 맞는 항목이 없습니다.";
  else if (sorted.length > shown.length) footer = `${sorted.length}줄 가운데 ${shown.length}줄만 보여 줍니다. 필터로 좁혀 보세요.`;
  findElement(boxId).replaceChildren(
    buildElement("table", {}, buildElement("thead", {}, buildElement("tr", {}, header)), buildElement("tbody", {}, body)),
    ...(footer ? [buildElement("div", { class: "more" }, footer)] : []),
  );
}

function renderTables() {
  const narrowToIssue = (items, kind) =>
    state.issue && state.issue.kind === kind ? items.filter((item) => item.flags.has(state.issue.id)) : items;
  if (state.view === "terms") renderTable("tTerms", "terms", TERM_COLUMNS, narrowToIssue(visibleNodes, "node"));
  if (state.view === "facts") renderTable("tFacts", "facts", FACT_COLUMNS, narrowToIssue(visibleEdges, "edge"));
  if (state.view === "frame") renderFrame();
  if (state.view === "links") renderNewLinks();
}

function buildPlainTable(title, columns, rows, empty) {
  const head = buildElement("tr", {}, columns.map((column) => buildElement("th", {}, column)));
  const body = rows.map((cells) => buildElement("tr", {}, cells.slice(0, columns.length).map((cell) => buildElement("td", { class: "q" }, cell))));
  return [
    buildElement("h4", { class: "frameTitle" }, title, buildElement("em", {}, rows.length)),
    rows.length ? buildElement("table", {}, buildElement("thead", {}, head), buildElement("tbody", {}, body)) : buildElement("div", { class: "more" }, empty),
  ];
}

const SCHEMA_DIAGRAM_KEY = "vg-schema-diagram";
const SVG_NS = document.querySelector("svg").namespaceURI;
const schemaState = { collapsed: null, filter: "all", focus: null };
let schemaObserver = null;

function buildSvgElement(tag, attrs, ...children) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (value != null && value !== false) el.setAttribute(key, String(value));
  }
  for (const child of children.flat(2)) {
    if (child != null && child !== false) el.append(child);
  }
  return el;
}

function readSchemaCollapsed(kindCount) {
  if (schemaState.collapsed != null) return schemaState.collapsed;
  try {
    const saved = localStorage.getItem(SCHEMA_DIAGRAM_KEY);
    if (saved === "closed") return true;
    if (saved === "open") return false;
  } catch (error) {
  }
  return kindCount > 24;
}

function toggleSchemaCollapsed(kindCount) {
  schemaState.collapsed = !readSchemaCollapsed(kindCount);
  try {
    localStorage.setItem(SCHEMA_DIAGRAM_KEY, schemaState.collapsed ? "closed" : "open");
  } catch (error) {
  }
  renderFrame();
}

function buildKindForest(kinds) {
  const byName = new Map(kinds.map((kind) => [kind.name, { kind, children: [] }]));
  const roots = [];
  for (const kind of kinds) {
    const node = byName.get(kind.name);
    const parent = kind.parent && kind.parent !== kind.name ? byName.get(kind.parent) : null;
    if (parent) parent.children.push(node);
    else roots.push(node);
  }
  const visited = new Set();
  const ordered = [];
  const walk = (node, depth) => {
    if (visited.has(node.kind.name)) return;
    visited.add(node.kind.name);
    ordered.push({ kind: node.kind, depth });
    for (const child of node.children) walk(child, depth + 1);
  };
  for (const root of roots) walk(root, 0);
  for (const kind of kinds) {
    if (!visited.has(kind.name)) walk(byName.get(kind.name), 0);
  }
  return { byName, roots, ordered };
}

function listAncestorNames(name, byName) {
  const names = new Set();
  let current = name;
  while (current && !names.has(current)) {
    names.add(current);
    const entry = byName.get(current);
    current = entry ? entry.kind.parent : null;
  }
  return names;
}

function listDescendantNames(name, byName) {
  const names = new Set();
  const walk = (target) => {
    if (!target || names.has(target)) return;
    names.add(target);
    const entry = byName.get(target);
    if (!entry) return;
    for (const child of entry.children) walk(child.kind.name);
  };
  walk(name);
  return names;
}

function filterSchemaDefinitions(definitions) {
  if (schemaState.filter === "none") return [];
  if (schemaState.filter === "allowed") return definitions.filter((definition) => !definition.forbidden);
  if (schemaState.filter === "forbidden") return definitions.filter((definition) => definition.forbidden);
  return definitions;
}

function isDefinitionRelevant(definition, focusAncestors) {
  if (!focusAncestors) return true;
  return focusAncestors.has(definition.from) || focusAncestors.has(definition.to);
}

function toggleSchemaFocus(name) {
  schemaState.focus = schemaState.focus === name ? null : name;
  renderFrame();
}

function buildSchemaCard(node, byName, definitions, relatedKinds) {
  const name = node.kind.name;
  const count = NODES.filter((entity) => entity.kind === name).length;
  const forbiddenCount = definitions.filter((definition) => definition.forbidden && (definition.from === name || definition.to === name)).length;
  const isFocused = schemaState.focus === name;
  const isDimmed = Boolean(schemaState.focus) && !relatedKinds.has(name);
  const classes = [
    "schemaCard",
    node.children.length ? "schemaParent" : "schemaLeaf",
    isFocused ? "focused" : "",
    isDimmed ? "dim" : "",
  ].filter(Boolean).join(" ");
  const selectKind = (event) => {
    event.stopPropagation();
    toggleSchemaFocus(name);
  };
  const head = buildElement(
    "button",
    { class: "schemaCardHead", "data-kind": name, title: node.kind.description || name, on: { click: selectKind } },
    buildElement("span", { class: "dot", style: `background:${pickKindColor(name)}` }),
    buildElement("span", { class: "schemaCardName" }, name),
    count > 0 && buildElement("span", { class: "schemaBadge" }, String(count)),
    forbiddenCount > 0 && buildElement("span", { class: "schemaBadge bad" }, `✕${forbiddenCount}`),
  );
  const children = node.children.length
    ? buildElement("div", { class: "schemaChildren" }, node.children.map((child) => buildSchemaCard(child, byName, definitions, relatedKinds)))
    : null;
  return buildElement("div", { class: classes }, head, children);
}

function pickAnchorPair(fromRect, toRect) {
  const fromX = fromRect.left + fromRect.width / 2;
  const fromY = fromRect.top + fromRect.height / 2;
  const toX = toRect.left + toRect.width / 2;
  const toY = toRect.top + toRect.height / 2;
  const dx = toX - fromX;
  const dy = toY - fromY;
  if (Math.abs(dx) >= Math.abs(dy)) {
    return dx >= 0
      ? [fromRect.right, fromY, toRect.left, toY]
      : [fromRect.left, fromY, toRect.right, toY];
  }
  return dy >= 0
    ? [fromX, fromRect.bottom, toX, toRect.top]
    : [fromX, fromRect.top, toX, toRect.bottom];
}

function drawSchemaArrows(stage, definitions, focusAncestors) {
  const svg = stage.querySelector("svg.schemaEdges");
  if (!svg) return;
  const stageRect = stage.getBoundingClientRect();
  if (!stageRect.width || !stageRect.height) return;
  svg.setAttribute("viewBox", `0 0 ${stageRect.width} ${stageRect.height}`);
  svg.setAttribute("width", String(stageRect.width));
  svg.setAttribute("height", String(stageRect.height));

  const boxes = new Map();
  for (const head of stage.querySelectorAll(".schemaCardHead[data-kind]")) {
    const rect = head.getBoundingClientRect();
    boxes.set(head.dataset.kind, {
      left: rect.left - stageRect.left,
      right: rect.right - stageRect.left,
      top: rect.top - stageRect.top,
      bottom: rect.bottom - stageRect.top,
      width: rect.width,
      height: rect.height,
    });
  }

  const visible = filterSchemaDefinitions(definitions).filter((definition) => boxes.has(definition.from) && boxes.has(definition.to));
  const defs = buildSvgElement(
    "defs",
    {},
    buildSvgElement(
      "marker",
      { id: "schemaArrowOk", viewBox: "0 0 10 10", refX: 8.5, refY: 5, markerWidth: 6, markerHeight: 6, orient: "auto-start-reverse" },
      buildSvgElement("path", { d: "M 0 1.5 L 8.5 5 L 0 8.5 z", fill: "var(--accent)" }),
    ),
    buildSvgElement(
      "marker",
      { id: "schemaArrowBad", viewBox: "0 0 10 10", refX: 8.5, refY: 5, markerWidth: 6, markerHeight: 6, orient: "auto-start-reverse" },
      buildSvgElement("path", { d: "M 0 1.5 L 8.5 5 L 0 8.5 z", fill: "var(--bad)" }),
    ),
  );

  const pairCounts = new Map();
  const group = buildSvgElement("g", {});
  const showLabels = Boolean(focusAncestors) || visible.length <= 10;

  for (const definition of visible) {
    const fromRect = boxes.get(definition.from);
    const toRect = boxes.get(definition.to);
    const pairKey = [definition.from, definition.to].sort().join("|");
    const lane = pairCounts.get(pairKey) || 0;
    pairCounts.set(pairKey, lane + 1);
    const relevant = isDefinitionRelevant(definition, focusAncestors);
    const edgeClass = `schemaEdge ${definition.forbidden ? "bad" : "ok"}${focusAncestors ? (relevant ? " lit" : " dim") : ""}`;
    let pathText;
    let labelX;
    let labelY;
    if (definition.from === definition.to) {
      const sx = fromRect.right - 14;
      const sy = fromRect.top;
      const ex = fromRect.right - 2;
      const ey = fromRect.top + 8;
      const lift = 28 + lane * 14;
      pathText = `M ${sx} ${sy} C ${sx - 6} ${sy - lift}, ${ex + lift} ${ey - lift}, ${ex} ${ey}`;
      labelX = ex + 14;
      labelY = sy - lift / 2;
    } else {
      const [x1, y1, x2, y2] = pickAnchorPair(fromRect, toRect);
      const midX = (x1 + x2) / 2;
      const midY = (y1 + y2) / 2;
      const dx = x2 - x1;
      const dy = y2 - y1;
      const dist = Math.hypot(dx, dy) || 1;
      const bend = (lane % 2 === 0 ? 1 : -1) * (20 + Math.floor(lane / 2) * 18 + Math.min(dist * 0.12, 32));
      const cx = midX - (dy / dist) * bend;
      const cy = midY + (dx / dist) * bend;
      pathText = `M ${x1} ${y1} Q ${cx} ${cy} ${x2} ${y2}`;
      labelX = (x1 + 2 * cx + x2) / 4;
      labelY = (y1 + 2 * cy + y2) / 4;
    }

    const labelText = definition.forbidden
      ? `✕ ${definition.predicate}`
      : definition.inverse
        ? `${definition.predicate} ⇄ ${definition.inverse}`
        : definition.predicate;
    const summary = `${definition.from} ${labelText} ${definition.to}${definition.description ? ` — ${definition.description}` : ""}`;
    const edgeNode = buildSvgElement(
      "g",
      { class: edgeClass },
      buildSvgElement("title", {}, summary),
      buildSvgElement("path", {
        d: pathText,
        "marker-end": `url(#${definition.forbidden ? "schemaArrowBad" : "schemaArrowOk"})`,
      }),
    );
    if (showLabels && (!focusAncestors || relevant)) {
      edgeNode.append(buildSvgElement("text", { x: labelX, y: labelY - 4, "text-anchor": "middle" }, labelText));
    }
    group.append(edgeNode);
  }
  svg.replaceChildren(defs, group);
}

function buildSchemaDiagram(kinds, definitions, forest) {
  if (!kinds.length) return null;
  const collapsed = readSchemaCollapsed(kinds.length);
  const allowedCount = definitions.filter((definition) => !definition.forbidden).length;
  const forbiddenCount = definitions.filter((definition) => definition.forbidden).length;
  const maxDepth = forest.ordered.reduce((deepest, entry) => Math.max(deepest, entry.depth), 0) + 1;

  const filterButtons = [
    ["all", `전체 ${definitions.length}`],
    ["allowed", `허용 ${allowedCount}`],
    ["forbidden", `금지 ${forbiddenCount}`],
    ["none", "화살표 숨김"],
  ].map(([value, label]) =>
    buildElement(
      "button",
      {
        class: schemaState.filter === value ? "on" : "",
        on: { click: () => ((schemaState.filter = value), renderFrame()) },
      },
      label,
    ),
  );

  const toggleButton = buildElement(
    "button",
    { class: "pill", on: { click: () => toggleSchemaCollapsed(kinds.length) } },
    collapsed ? "다이어그램 펼치기" : "접기",
  );
  const clearFocusButton = schemaState.focus
    ? buildElement("button", { class: "pill", on: { click: () => ((schemaState.focus = null), renderFrame()) } }, `${schemaState.focus} 해제 ×`)
    : null;

  const bar = buildElement(
    "div",
    { class: "schemaBar" },
    buildElement("div", { class: "schemaSummary" }, buildElement("b", {}, "스키마 아키텍처"), buildElement("span", {}, `타입 ${kinds.length} (${maxDepth}단계) · 허용 ${allowedCount} · 금지 ${forbiddenCount}`)),
    !collapsed && buildElement("div", { class: "seg" }, filterButtons),
    clearFocusButton,
    toggleButton,
  );
  if (collapsed) return buildElement("section", { class: "schemaBox" }, bar);

  const focusAncestors = schemaState.focus ? listAncestorNames(schemaState.focus, forest.byName) : null;
  const relatedKinds = new Set();
  if (schemaState.focus) {
    for (const name of focusAncestors) relatedKinds.add(name);
    for (const name of listDescendantNames(schemaState.focus, forest.byName)) relatedKinds.add(name);
    for (const definition of filterSchemaDefinitions(definitions)) {
      if (isDefinitionRelevant(definition, focusAncestors)) {
        relatedKinds.add(definition.from);
        relatedKinds.add(definition.to);
      }
    }
  }

  const stage = buildElement(
    "div",
    { class: "schemaStage", on: { click: () => schemaState.focus && ((schemaState.focus = null), renderFrame()) } },
    buildElement("div", { class: "schemaTree" }, forest.roots.map((root) => buildSchemaCard(root, forest.byName, definitions, relatedKinds))),
    buildSvgElement("svg", { class: "schemaEdges" }),
  );
  const legend = buildElement(
    "div",
    { class: "schemaLegend" },
    buildElement("span", {}, "중첩 박스 = 상위·하위 계층"),
    buildElement("span", { class: "ok" }, "──▶ 허용 관계"),
    buildElement("span", { class: "bad" }, "- -▶ 금지 관계"),
    buildElement("span", {}, "타입을 클릭하면 직접·상속 관계만 강조됩니다."),
  );

  const redraw = () => drawSchemaArrows(stage, definitions, focusAncestors);
  requestAnimationFrame(redraw);
  if (schemaObserver) schemaObserver.disconnect();
  if (typeof ResizeObserver === "function") {
    schemaObserver = new ResizeObserver(redraw);
    schemaObserver.observe(stage);
  }
  return buildElement("section", { class: "schemaBox" }, bar, stage, legend);
}

function renderFrame() {
  const rawKinds = GRAPH_INPUT.kinds || [];
  const rawDefinitions = GRAPH_INPUT.relation_definitions || [];
  const forest = buildKindForest(rawKinds);
  if (schemaState.focus && !forest.byName.has(schemaState.focus)) schemaState.focus = null;
  const focusAncestors = schemaState.focus ? listAncestorNames(schemaState.focus, forest.byName) : null;

  const listTermsOf = (kind) => NODES.filter((node) => node.kind === kind.name);
  const kindColumns = isEditable() ? ["타입", "상위 타입", "설명", "개체", "예시", "편집"] : ["타입", "상위 타입", "설명", "개체", "예시"];
  const kindRows = forest.ordered.map(({ kind, depth }) => {
    const labelCell = buildElement(
      "span",
      { class: "treeName", style: `padding-left:${depth * 18}px` },
      depth > 0 && buildElement("span", { class: "treeBranch" }, "└"),
      buildElement("span", { class: "dot", style: `background:${pickKindColor(kind.name)}` }),
      kind.name,
    );
    const cells = [
      labelCell,
      kind.parent || "",
      kind.description,
      String(listTermsOf(kind).length),
      listTermsOf(kind).slice(0, 3).map((node) => node.name).join(", "),
      isEditable() && buildKindActions(kind),
    ].slice(0, kindColumns.length);
    return buildElement(
      "tr",
      {
        class: schemaState.focus === kind.name ? "sel" : "",
        on: {
          click: (event) => {
            if (event.target instanceof Element && event.target.closest(".frameActs")) return;
            toggleSchemaFocus(kind.name);
          },
        },
      },
      cells.map((cell) => buildElement("td", { class: "q" }, cell)),
    );
  });

  const sortedDefinitions = [...rawDefinitions].sort((a, b) => Number(Boolean(a.forbidden)) - Number(Boolean(b.forbidden)));
  const countUses = (definition) =>
    EDGES.filter((edge) => edge.predicate === definition.predicate && edge.source.kind === definition.from && edge.target.kind === definition.to).length;
  const relationColumns = isEditable() ? ["출발 타입", "관계", "도착 타입", "설명", "사실", "편집"] : ["출발 타입", "관계", "도착 타입", "설명", "사실"];
  const relationRows = sortedDefinitions.map((definition) => {
    const relationCell = definition.forbidden
      ? [buildElement("span", { class: "chip bad", style: "margin-right:6px" }, "금지"), definition.predicate]
      : definition.inverse
        ? [definition.predicate, buildElement("span", { class: "chip", style: "margin-left:6px" }, `역: ${definition.inverse}`)]
        : definition.predicate;
    const cells = [
      definition.from,
      relationCell,
      definition.to,
      definition.description || "",
      String(countUses(definition)),
      isEditable() && buildRelationActions(definition),
    ].slice(0, relationColumns.length);
    const lit = focusAncestors && isDefinitionRelevant(definition, focusAncestors);
    return buildElement(
      "tr",
      { class: lit ? "sel" : "" },
      cells.map((cell) => buildElement("td", { class: "q" }, cell)),
    );
  });

  const buildSectionTable = (title, columns, rows, empty) => [
    buildElement("h4", { class: "frameTitle" }, title, buildElement("em", {}, rows.length)),
    rows.length
      ? buildElement("table", {}, buildElement("thead", {}, buildElement("tr", {}, columns.map((column) => buildElement("th", {}, column)))), buildElement("tbody", {}, rows))
      : buildElement("div", { class: "more" }, empty),
  ];

  const statements = (GRAPH_INPUT.statements || []).map((fact) => [fact.statement, fact.quote, fact.document]);
  const diagram = buildSchemaDiagram(rawKinds, rawDefinitions, forest);
  findElement("tFrame").replaceChildren(
    ...(diagram ? [diagram] : []),
    ...buildSectionTable("타입", kindColumns, kindRows, "아직 타입이 없습니다. 에이전트가 제안하면 `vg review`에서 확인합니다."),
    ...buildSectionTable("관계 규칙", relationColumns, relationRows, "아직 관계 규칙이 없습니다."),
    ...buildPlainTable("문장 사실", ["사실", "근거 문장", "문서"], statements, "문장으로만 적힌 사실이 없습니다."),
  );
}

function markSelectedRow() {
  document.querySelectorAll("tr.sel").forEach((row) => row.classList.remove("sel"));
  if (!state.selected) return;
  document.querySelectorAll(`tr[data-id="${makeRowId(state.selected)}"]`).forEach((row) => row.classList.add("sel"));
}

const searchInput = findElement("q");
const searchResults = findElement("results");
const SEARCH_LIMIT = 40;
let matches = [];
let matchCursor = 0;

function findMatches(query) {
  const ranked = [];
  for (const node of NODES) {
    if (!listNamesOf(node).some((name) => name.toLowerCase().includes(query))) continue;
    ranked.push([node, node.name.toLowerCase().startsWith(query) ? 0 : 1]);
  }
  for (const edge of EDGES) {
    const inQuote = (edge.evidence || []).some((cited) => (cited.quote || "").toLowerCase().includes(query));
    if (edge.predicate.toLowerCase().includes(query) || inQuote) ranked.push([edge, 2]);
  }
  ranked.sort((a, b) => a[1] - b[1] || (b[0].degree || 0) - (a[0].degree || 0));
  return ranked.slice(0, SEARCH_LIMIT).map(([item]) => item);
}

function matchRow(item, index) {
  const label = isEdge(item)
    ? [buildToneDot(item.tone), `${item.source.name} `, buildElement("span", { style: "color:var(--accent)" }, item.predicate), ` ${item.target.name}`]
    : [buildKindDot(item), item.name];

  const open = (event) => {
    event.preventDefault();
    openMatch(item);
  };
  return buildElement("button", { class: index === matchCursor ? "on" : "", on: { mousedown: open } }, label, buildElement("small", {}, isEdge(item) ? "사실" : findKindOf(item)));
}

function renderMatches() {
  const query = searchInput.value.trim().toLowerCase();
  matches = query ? findMatches(query) : [];
  matchCursor = 0;
  searchResults.replaceChildren(...matches.map(matchRow));
  searchResults.classList.toggle("open", matches.length > 0);
}

function openMatch(item) {
  searchResults.classList.remove("open");
  searchInput.blur();
  if (state.view !== "graph") showView("graph");
  select(item);
}

function moveMatchCursor(direction) {
  if (!matches.length) return;
  matchCursor = (matchCursor + direction + matches.length) % matches.length;
  [...searchResults.children].forEach((row, index) => row.classList.toggle("on", index === matchCursor));
  searchResults.children[matchCursor].scrollIntoView({ block: "nearest" });
}

searchInput.addEventListener("input", renderMatches);
searchInput.addEventListener("focus", renderMatches);
searchInput.addEventListener("blur", () => searchResults.classList.remove("open"));
searchInput.addEventListener("keydown", (event) => {
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    moveMatchCursor(event.key === "ArrowDown" ? 1 : -1);
  } else if (event.key === "Enter" && matches[matchCursor]) {
    openMatch(matches[matchCursor]);
  } else if (event.key === "Escape") {
    searchInput.value = "";
    searchInput.blur();
  }
});
