const buildToneDot = (tone) => buildElement("span", { class: "pip", style: `background:var(--${tone})` });
const buildKindDot = (node) => buildElement("span", { class: "dot", style: `background:${pickKindColor(findKindOf(node))}` });
const describeState = (edge) => (edge.superseded ? "대체됨" : edge.confirmed ? "사람이 확인함" : isHeld(edge) ? "보관" : "게시");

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
    add(body, buildElement("div", { class: "note" }, "어떤 사실에도 들어 있지 않습니다. 아래 근거 문장에서 이 용어가 다른 용어와 이어져야 하는지 확인하세요."));
  }
  if (node.flags.has("island")) {
    add(body, buildElement("div", { class: "note" }, `가장 큰 묶음과 떨어진 ${groupSize.get(node.group)}개짜리 묶음에 있습니다. 같은 것을 가리키는 다른 이름의 용어가 본체에 있는지 확인하세요.`));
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
    const button = buildElement("button", { class: "pill", on: { click: () => toggleNeighbourhood(node) } }, open ? "전체 그래프로 돌아가기" : "이 용어 주변만 보기");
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
    add(body, buildElement("div", { class: "note bad" }, "같은 두 용어 사이에 다른 사실이 함께 있습니다. 근거 문장을 비교해 보세요."));
  }
  const checks = buildCheckRows(edge);
  if (checks.length) {
    const passed = Object.values(edge.checks).filter(Boolean).length;
    add(body, buildSection("틀 검사", `${passed}/${checks.length} 통과`), checks);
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
  renderChoices("fState", "factState", [["all", "전체"], ["published", "게시"], ["held", "보관"]]);

  findElement("docWrap").hidden = DOCUMENTS.length < 2;
  findElement("fDoc").replaceChildren(
    buildElement("option", { value: "" }, `모든 문서 (${DOCUMENTS.length})`),
    ...DOCUMENTS.map((name) => buildElement("option", { value: name, selected: state.document === name || null }, name)),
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
  { key: "name", title: "용어", value: (node) => node.name, cell: (node) => [buildKindDot(node), node.name] },
  { key: "kind", title: "종류", value: findKindOf },
  { key: "degree", title: "사실", value: (node) => node.degree, css: "num" },
  { key: "issue", title: "점검", value: (node) => listIssueLabels(node).join(", "), cell: (node) => buildIssueChips(node, "warn") },
  { key: "alias", title: "다른 표기", value: (node) => (node.aliases || []).join(", "), css: "q" },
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

function renderFrame() {
  const listTermsOf = (kind) => NODES.filter((node) => node.kind === kind.name);
  const kinds = (GRAPH_INPUT.kinds || []).map((kind) => [
    [buildElement("span", { class: "dot", style: `background:${pickKindColor(kind.name)}` }), ` ${kind.name}`],
    kind.parent || "",
    kind.description,
    String(listTermsOf(kind).length),
    listTermsOf(kind).slice(0, 3).map((node) => node.name).join(", "),
    isEditable() && buildKindActions(kind),
  ]);
  const countUses = (definition) =>
    EDGES.filter((edge) => edge.predicate === definition.predicate && edge.source.kind === definition.from && edge.target.kind === definition.to).length;
  const definitions = (GRAPH_INPUT.relation_definitions || []).map((definition) => [
    definition.from,
    definition.forbidden
      ? [buildElement("span", { class: "chip bad", style: "margin-right:6px" }, "금지"), definition.predicate]
      : definition.inverse
        ? [definition.predicate, buildElement("span", { class: "sub", style: "margin-left:6px" }, `(역: ${definition.inverse})`)]
        : definition.predicate,
    definition.to,
    definition.description || "",
    String(countUses(definition)),
    isEditable() && buildRelationActions(definition),
  ]);
  const withActions = (columns) => (isEditable() ? [...columns, "고치기"] : columns);
  const statements = (GRAPH_INPUT.statements || []).map((fact) => [fact.statement, fact.quote, fact.document]);
  findElement("tFrame").replaceChildren(
    ...buildPlainTable("종류", withActions(["종류", "상위 종류", "설명", "용어", "예"]), kinds, "아직 종류가 없습니다. 에이전트가 제안하면 `vg review`에서 확인합니다."),
    ...buildPlainTable("관계 정의", withActions(["어느 종류에서", "관계", "어느 종류로", "설명", "사실"]), definitions, "아직 관계 정의가 없습니다."),
    ...buildPlainTable("문장으로 적힌 사실", ["사실", "근거 문장", "문서"], statements, "문장으로만 적힌 사실이 없습니다."),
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
