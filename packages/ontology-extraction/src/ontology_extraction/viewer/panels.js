// Everything around the graph: the detail panel, the sidebar, the tables, and search.
// Each render* function rebuilds its part of the page from `state`.

const toneDot = (tone) => h("span", { class: "pip", style: `background:var(--${tone})` });
const kindDot = (node) => h("span", { class: "dot", style: `background:${kindColor(kindOf(node))}` });
const CORRECTED_TEXT = { confirmed: "사람이 확인함", changed: "사람이 고침", added: "사람이 더함" };
const decisionText = (item) =>
  CORRECTED_TEXT[item.corrected] || (item.decision === "accepted" ? "승인" : "검토 필요");

// ---------- Toast ----------

let toastTimer = 0;

/** A short message at the bottom of the page, with an optional button. */
function toast(text, actionLabel, action) {
  const box = $("toast");
  const button = actionLabel && h("button", { on: { click: () => (hideToast(), action()) } }, actionLabel);
  box.replaceChildren(h("span", {}, text), ...(button ? [button] : []));
  box.classList.add("open");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, 5000);
}

const hideToast = () => $("toast").classList.remove("open");

/** The note over the graph that says the filters left nothing to show. */
function renderEmpty() {
  $("empty").hidden = visibleNodes.length > 0 || state.view !== "graph";
}

// ---------- Selection ----------

/** Open an item in the detail panel. With `reveal`, also bring it into view in the graph. */
function select(item, reveal = true) {
  if (item !== state.selected) ripple(item);
  state.selected = item;
  renderDetail();
  markSelectedRow();
  requestDraw();
  if (!item || !reveal) return;
  const around = isEdge(item) ? [item.source, item.target] : [item, ...neighboursOf(item)];
  if (!around.every((node) => visibleNodes.includes(node))) {
    // A filter hides it: drop the filters rather than show nothing.
    clearFilters();
    filtersChanged();
    renderBanner();
  }
  fitView(around, 150);
}

function toggleNeighbourhood(node) {
  const open = state.neighbourhood && state.neighbourhood.centre === node;
  state.neighbourhood = open ? null : { centre: node, nodes: new Set([node, ...neighboursOf(node)]) };
  filtersChanged();
  renderBanner();
  renderDetail();
  fitView();
}

graphEvents.onSelect = (item) => select(item, false);
graphEvents.onOpenNeighbourhood = toggleNeighbourhood;

// ---------- Detail panel ----------

/** `text` as nodes, with every occurrence of the given terms wrapped in <mark>. */
function withMarks(text, terms) {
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
    if (start < done) continue; // inside a range already marked
    parts.push(text.slice(done, start), h("mark", {}, text.slice(start, end)));
    done = end;
  }
  parts.push(text.slice(done));
  return parts;
}

function quoteBlocks(item, terms) {
  return (item.evidence || []).slice(0, 12).map((ev) =>
    h(
      "blockquote",
      { class: ev.verified ? "" : "unv" },
      withMarks(ev.quote || "(인용 없음)", terms),
      h("small", {}, `${ev.document} · 구간 ${ev.chunk}${ev.verified ? "" : " · 원문에서 확인되지 않음"}`),
    ),
  );
}

function checkRows(item) {
  return Object.entries(item.checks || {}).map(([name, passed]) =>
    h("div", { class: `check ${passed ? "pass" : "fail"}` }, h("i", {}, passed ? "✓" : "✕"), checkText(name, passed)),
  );
}

const section = (title, count) => h("h4", {}, title, count == null ? null : h("em", {}, count));
const namesOf = (node) => [node.name, ...(node.aliases || [])];
const decisionChip = (item, tone) =>
  h("span", { class: `chip ${item.corrected ? "ok" : tone}` }, decisionText(item));

/** One line for a relationship. `self` is the node whose panel the line is in, if any. */
function relationRow(edge, self) {
  const predicate = (text) => h("span", { class: "p" }, text);
  const name = (node) => h("span", { class: "o" }, node.name);
  let parts;
  if (self === edge.source) parts = [predicate(`${edge.predicate} →`), name(edge.target)];
  else if (self === edge.target) parts = [name(edge.source), predicate(`→ ${edge.predicate}`)];
  else parts = [name(edge.source), predicate(`${edge.predicate} →`), name(edge.target)];
  const hedge = edge.factuality && edge.factuality !== "asserted" ? FACTUALITY[edge.factuality] : "";
  return h(
    "button",
    { class: "rel", on: { click: () => select(edge) } },
    toneDot(edgeTone(edge)),
    parts,
    h("span", { class: "f" }, hedge),
  );
}

function renderNodeDetail(node, head, body) {
  add(
    head,
    h(
      "div",
      { class: "eyebrow" },
      h("span", { class: "chip" }, kindDot(node), kindOf(node)),
      decisionChip(node, node.decision === "accepted" ? "ok" : "warn"),
      node.inferred && h("span", { class: "chip info" }, "관계에서 추정"),
    ),
    h("div", { class: "title" }, node.name),
    node.aliases?.length > 0 && h("div", { class: "aliases" }, node.aliases.map((alias) => h("span", { class: "chip" }, alias))),
    h("div", { class: "sub" }, `관계 ${node.degree}줄 · 나가는 ${node.outgoing.length} · 들어오는 ${node.incoming.length}`),
    nodeActions(node),
  );

  if (node.flags.has("isolated")) {
    add(body, h("div", { class: "note" }, "어떤 관계에도 들어 있지 않습니다. 아래 근거 문장에서 이 엔티티가 다른 엔티티와 이어져야 하는지 확인하세요."));
  }
  if (node.flags.has("island")) {
    add(body, h("div", { class: "note" }, `가장 큰 묶음과 떨어진 ${groupSize.get(node.group)}개짜리 묶음에 있습니다. 같은 것을 가리키는 다른 이름의 엔티티가 본체에 있는지 확인하세요.`));
  }
  if (node.description) {
    add(body, section("설명"), h("div", {}, node.description), h("div", { class: "sub" }, "모델이 쓴 문장이고 검증되지 않았습니다."));
  }
  if (node.properties?.length) {
    const chips = node.properties.map((p) => h("span", { class: "chip" }, `${p.name}: ${p.datatype}`));
    add(body, section("속성"), h("div", { class: "aliases" }, chips));
  }
  const checks = checkRows(node);
  if (checks.length) add(body, section("확인"), checks);
  if (node.outgoing.length) {
    add(body, section("나가는 관계", node.outgoing.length), node.outgoing.map((edge) => relationRow(edge, node)));
  }
  if (node.incoming.length) {
    add(body, section("들어오는 관계", node.incoming.length), node.incoming.map((edge) => relationRow(edge, node)));
  }
  add(body, section("근거 문장", (node.evidence || []).length), quoteBlocks(node, namesOf(node)));
  if (node.degree) {
    const open = state.neighbourhood?.centre === node;
    const button = h("button", { class: "pill", on: { click: () => toggleNeighbourhood(node) } }, open ? "전체 그래프로 돌아가기" : "이 엔티티 주변만 보기");
    add(body, h("div", { style: "margin-top:14px" }, button));
  }
}

function renderEdgeDetail(edge, head, body) {
  const tone = edgeTone(edge);
  const factualityTone = edge.factuality === "negated" ? "bad" : edge.factuality === "asserted" ? "" : "info";
  const supportText = { stated: "원문이 직접 말함", implied: "원문에서 따라 나옴" }[edge.support];
  add(
    head,
    h(
      "div",
      { class: "eyebrow" },
      decisionChip(edge, tone),
      edge.factuality && h("span", { class: `chip ${factualityTone}` }, FACTUALITY[edge.factuality] || edge.factuality),
      !edge.factuality && supportText && h("span", { class: "chip" }, supportText),
    ),
    h(
      "div",
      { class: "triple" },
      h("button", { on: { click: () => select(edge.source) } }, edge.source.name),
      h("div", { class: "pred" }, edge.predicate),
      h("button", { on: { click: () => select(edge.target) } }, edge.target.name),
    ),
    edgeActions(edge),
  );

  if (edge.factuality === "negated") {
    add(body, h("div", { class: "note bad" }, "원문은 이 관계가 성립하지 않는다고 말합니다. 긍정문 형태로 적혀 있습니다."));
  }
  if (edge.flags.has("conflict")) {
    add(body, h("div", { class: "note bad" }, "같은 두 엔티티 사이에 다른 관계가 함께 있습니다. 근거 문장을 비교해 보세요."));
  }
  const checks = checkRows(edge);
  if (checks.length) {
    const passed = Object.values(edge.checks).filter(Boolean).length;
    add(body, section("확인", `${passed}/${checks.length} 통과`), checks);
  }
  const quotes = quoteBlocks(edge, [...namesOf(edge.source), ...namesOf(edge.target)]);
  add(body, section("근거 문장", quotes.length), quotes.length ? quotes : h("div", { class: "sub" }, "근거 문장이 없습니다."));
  const others = edgesByPair.get(pairKey(edge)).filter((other) => other !== edge);
  if (others.length) {
    add(body, section("같은 쌍의 다른 관계", others.length), others.map((other) => relationRow(other)));
  }
}

function renderDetail() {
  const item = state.selected;
  $("detail").classList.toggle("open", Boolean(item));
  if (!item) return;
  const head = $("dHead");
  const body = $("dBody");
  head.replaceChildren();
  body.replaceChildren();
  body.scrollTop = 0;
  // Start the panel's entrance again, so new content does not just swap in.
  $("detail").classList.remove("fresh");
  void $("detail").offsetWidth;
  $("detail").classList.add("fresh");
  if (isEdge(item)) renderEdgeDetail(item, head, body);
  else renderNodeDetail(item, head, body);
}

$("dClose").onclick = () => select(null);

// ---------- Sidebar: things to check ----------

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
  fitView(nodes.filter((node) => visibleNodes.includes(node)), 90);
}

/** Open the next (or previous) item of the highlighted issue. */
function stepIssue(direction) {
  const issue = state.issue;
  if (!issue) return;
  const count = issue.items.length;
  // Before the first step the cursor is on nothing: forward starts at the first, back at the last.
  const from = state.issueCursor < 0 && direction > 0 ? -1 : Math.max(state.issueCursor, 0);
  state.issueCursor = (from + direction + count) % count;
  select(issue.items[state.issueCursor]);
  renderBanner();
}

function renderIssues() {
  const box = $("issues");
  box.replaceChildren();
  const total = ISSUES.reduce((sum, issue) => sum + issue.items.length, 0);
  $("issueTotal").textContent = total ? `${total}건` : "";
  if (!ISSUES.length) {
    add(box, h("div", { class: "allclear" }, "눈에 띄는 문제가 없습니다."));
    return;
  }
  for (const issue of ISSUES) {
    add(
      box,
      h(
        "button",
        { class: `row${state.issue === issue ? " on" : ""}`, title: issue.why, on: { click: () => toggleIssue(issue) } },
        toneDot(issue.tone),
        h("span", { class: "t" }, issue.label),
        h("span", { class: "n" }, issue.items.length),
      ),
    );
  }
  add(box, h("div", { class: "hint" }, "항목을 누르면 해당하는 것만 밝게 보입니다."));
}

/** The pill above the graph that says what is singled out and lets the user step or leave. */
function renderBanner() {
  const { issue, neighbourhood, issueCursor } = state;
  $("banner").classList.toggle("open", Boolean(issue || neighbourhood));
  $("bannerPrev").hidden = $("bannerNext").hidden = !issue;
  if (issue) {
    $("bannerT").textContent = issue.label;
    $("bannerN").textContent = issueCursor >= 0 ? `${issueCursor + 1} / ${issue.items.length}` : `${issue.items.length}건`;
  } else if (neighbourhood) {
    $("bannerT").textContent = neighbourhood.centre.name;
    $("bannerN").textContent = "주변만 보는 중";
  }
}

/** Leave the highlighted issue, or else the neighbourhood view. */
function leaveFocus() {
  if (state.issue) toggleIssue(state.issue);
  else if (state.neighbourhood) toggleNeighbourhood(state.neighbourhood.centre);
}

$("bannerPrev").onclick = () => stepIssue(-1);
$("bannerNext").onclick = () => stepIssue(1);
$("bannerX").onclick = leaveFocus;

// ---------- Sidebar: filters ----------

/** Something in the filters changed: recompute what is visible and redraw what shows it. */
function filtersChanged() {
  applyFilters();
  renderFilters();
  renderTables();
  renderEmpty();
  requestDraw();
  if (state.view === "graph" && edgeFilterOn()) fitView();
}

/** A row of exclusive choices bound to one key of `state`. */
function renderChoices(id, key, options) {
  const box = $(id);
  box.replaceChildren();
  for (const [value, label] of options) {
    const pick = () => {
      state[key] = value;
      filtersChanged();
    };
    add(box, h("button", { class: state[key] === value ? "on" : "", on: { click: pick } }, label));
  }
}

function toggleKind(kind, only) {
  const hidden = state.hiddenKinds;
  if (only) {
    // Show just this kind, or everything again if it already is the only one.
    const alreadyOnly = hidden.size === KINDS.length - 1 && !hidden.has(kind);
    state.hiddenKinds = new Set(alreadyOnly ? [] : KINDS.filter((other) => other !== kind));
  } else if (hidden.has(kind)) hidden.delete(kind);
  else hidden.add(kind);
  filtersChanged();
}

function renderKinds() {
  const box = $("kinds");
  box.replaceChildren();
  for (const kind of KINDS) {
    const count = NODES.filter((node) => kindOf(node) === kind).length;
    add(
      box,
      h(
        "button",
        {
          class: `row${state.hiddenKinds.has(kind) ? " off" : ""}`,
          on: { click: (event) => toggleKind(kind, event.altKey || event.metaKey) },
        },
        h("span", { class: "dot", style: `background:${kindColor(kind)}` }),
        h("span", { class: "t" }, kind),
        h("span", { class: "n" }, count),
      ),
    );
  }
}

function renderPredicates() {
  const counts = new Map();
  for (const edge of EDGES) counts.set(edge.predicate, (counts.get(edge.predicate) || 0) + 1);
  const box = $("preds");
  box.replaceChildren();
  $("predCount").textContent = `${counts.size}개`;
  for (const [predicate, count] of [...counts].sort((a, b) => b[1] - a[1])) {
    const pick = () => {
      state.predicate = state.predicate === predicate ? null : predicate;
      filtersChanged();
    };
    add(
      box,
      h(
        "button",
        { class: `row${state.predicate === predicate ? " on" : ""}`, on: { click: pick } },
        h("span", { class: "t" }, predicate),
        h("span", { class: "n" }, count),
      ),
    );
  }
}

function renderFilters() {
  renderChoices("fDecision", "decision", [["all", "전체"], ["accepted", "승인"], ["review", "검토 필요"]]);

  // Factuality only exists in results of the typed pipeline.
  const used = Object.keys(FACTUALITY).filter((value) => EDGES.some((edge) => edge.factuality === value));
  $("factWrap").hidden = !used.length;
  renderChoices("fFact", "factuality", [["all", "전체"], ...used.map((value) => [value, FACTUALITY[value]])]);

  $("docWrap").hidden = DOCUMENTS.length < 2;
  $("fDoc").replaceChildren(
    h("option", { value: "" }, `모든 문서 (${DOCUMENTS.length})`),
    ...DOCUMENTS.map((name) => h("option", { value: name, selected: state.document === name || null }, name)),
  );

  renderKinds();
  renderPredicates();
}

$("fDoc").onchange = (event) => {
  state.document = event.target.value;
  filtersChanged();
};
$("kindAll").onclick = () => {
  state.hiddenKinds.clear();
  filtersChanged();
};

// ---------- Tables ----------

const TONE_RANK = { bad: 0, warn: 1, info: 2, ok: 3 };
const TABLE_LIMIT = 1500;
const issueChips = (item, tone) =>
  issueLabels(item).map((label) => h("span", { class: `chip ${tone}`, style: "margin:0 4px 2px 0" }, label));
const rowId = (item) => `${isEdge(item) ? "e" : "n"}${item.index}`;

// A column: key, title, value(item) used for sorting, and optionally cell(item) and a cell class.
const ENTITY_COLUMNS = [
  { key: "name", title: "엔티티", value: (node) => node.name, cell: (node) => [kindDot(node), node.name] },
  { key: "kind", title: "종류", value: kindOf },
  { key: "degree", title: "관계", value: (node) => node.degree, css: "num" },
  { key: "issue", title: "점검", value: (node) => issueLabels(node).join(", "), cell: (node) => issueChips(node, "warn") },
  { key: "alias", title: "다른 표기", value: (node) => (node.aliases || []).join(", "), css: "q" },
  { key: "doc", title: "문서", value: (node) => documentsOf(node).join(", "), css: "q" },
];

const RELATION_COLUMNS = [
  { key: "tone", title: "판정", value: (edge) => TONE_RANK[edgeTone(edge)], cell: (edge) => decisionChip(edge, edgeTone(edge)) },
  { key: "source", title: "주어", value: (edge) => edge.source.name },
  { key: "predicate", title: "관계", value: (edge) => edge.predicate, cell: (edge) => h("span", { style: "color:var(--accent)" }, edge.predicate) },
  { key: "target", title: "목적어", value: (edge) => edge.target.name },
  { key: "factuality", title: "사실성", value: (edge) => FACTUALITY[edge.factuality] || "" },
  { key: "issue", title: "점검", value: (edge) => issueLabels(edge).join(", "), cell: (edge) => issueChips(edge, edgeTone(edge) === "bad" ? "bad" : "warn") },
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
    return h("th", { class: column.key === sortKey ? "sorted" : "", on: { click: () => sortBy(column) } }, column.title + arrow);
  });
  const body = shown.map((item) =>
    h(
      "tr",
      { "data-id": rowId(item), class: state.selected === item ? "sel" : "", on: { click: () => select(item, false) } },
      columns.map((column) => h("td", { class: column.css || "" }, column.cell ? column.cell(item) : String(column.value(item)))),
    ),
  );

  let footer = null;
  if (!sorted.length) footer = "조건에 맞는 항목이 없습니다.";
  else if (sorted.length > shown.length) footer = `${sorted.length}줄 가운데 ${shown.length}줄만 보여 줍니다. 필터로 좁혀 보세요.`;
  $(boxId).replaceChildren(
    h("table", {}, h("thead", {}, h("tr", {}, header)), h("tbody", {}, body)),
    ...(footer ? [h("div", { class: "more" }, footer)] : []),
  );
}

/** Rebuild the table that is on screen. A highlighted issue narrows it to that issue's items. */
function renderTables() {
  const narrowed = (items, kind) =>
    state.issue && state.issue.kind === kind ? items.filter((item) => state.issue.items.includes(item)) : items;
  if (state.view === "entities") renderTable("tEntities", "entities", ENTITY_COLUMNS, narrowed(visibleNodes, "node"));
  if (state.view === "relations") renderTable("tRelations", "relations", RELATION_COLUMNS, narrowed(visibleEdges, "edge"));
}

function markSelectedRow() {
  document.querySelectorAll("tr.sel").forEach((row) => row.classList.remove("sel"));
  if (!state.selected) return;
  document.querySelectorAll(`tr[data-id="${rowId(state.selected)}"]`).forEach((row) => row.classList.add("sel"));
}

// ---------- Search ----------

const searchInput = $("q");
const searchResults = $("results");
const SEARCH_LIMIT = 40;
let matches = [];
let matchCursor = 0;

/** Entities whose name starts with the query, then other entities, then relationships. */
function findMatches(query) {
  const ranked = [];
  for (const node of NODES) {
    if (!namesOf(node).some((name) => name.toLowerCase().includes(query))) continue;
    ranked.push([node, node.name.toLowerCase().startsWith(query) ? 0 : 1]);
  }
  for (const edge of EDGES) {
    const inQuote = (edge.evidence || []).some((ev) => (ev.quote || "").toLowerCase().includes(query));
    if (edge.predicate.toLowerCase().includes(query) || inQuote) ranked.push([edge, 2]);
  }
  ranked.sort((a, b) => a[1] - b[1] || (b[0].degree || 0) - (a[0].degree || 0));
  return ranked.slice(0, SEARCH_LIMIT).map(([item]) => item);
}

function matchRow(item, index) {
  const label = isEdge(item)
    ? [toneDot(edgeTone(item)), `${item.source.name} `, h("span", { style: "color:var(--accent)" }, item.predicate), ` ${item.target.name}`]
    : [kindDot(item), item.name];
  // mousedown, not click: the input's blur would close the list before a click arrives.
  const open = (event) => {
    event.preventDefault();
    openMatch(item);
  };
  return h("button", { class: index === matchCursor ? "on" : "", on: { mousedown: open } }, label, h("small", {}, isEdge(item) ? "관계" : kindOf(item)));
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
