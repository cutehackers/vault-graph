// Correcting the ontology. This is on only when the page is served by `ontology-extract review`:
// DATA.edit is set then, and every correction is posted to that server. The server saves it,
// applies it to what the model extracted, and answers with the ontology to show from now on.
// A page written as a file has no DATA.edit and shows no editing controls.

const canEdit = () => Boolean(DATA.edit);

// ---------- Saving ----------

let saving = false;

async function request(method, path, body) {
  const response = await fetch(path, {
    method,
    headers: { "Content-Type": "application/json", "X-Token": DATA.edit.token },
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await response.json();
  if (!response.ok) throw Object.assign(new Error(data.error || response.statusText), { refused: data.refused });
  return data;
}

/** Save a correction and show the result. `nextKey` names what to select afterwards. */
async function correct(body, nextKey) {
  if (saving) return;
  saving = true;
  try {
    const data = await request("POST", "/corrections", body);
    showCorrected(data, nextKey);
    const made = data.corrections[data.corrections.length - 1];
    toast("저장했습니다", "되돌리기", () => takeBack(made.id));
  } catch (error) {
    toast(`저장하지 못했습니다: ${error.message}`);
  } finally {
    saving = false;
  }
}

async function takeBack(id) {
  try {
    const data = await request("DELETE", `/corrections/${id}`);
    showCorrected(data, state.selected && itemKey(state.selected));
    toast("되돌렸습니다");
  } catch (error) {
    // The server refuses when later corrections only make sense with this one.
    const why = error.refused ? "이 보정에 기대는 뒤의 보정이 있습니다. 그것을 먼저 되돌리세요." : error.message;
    toast(`되돌리지 못했습니다: ${why}`);
  }
}

/** Rebuild the page from the corrected ontology the server sent. */
function showCorrected(data, nextKey) {
  const stepping = Boolean(state.issue) && state.issueCursor >= 0;
  const cursor = state.issueCursor;
  buildModel(data);
  rebindState(nextKey);
  if (stepping) moveOnInIssue(cursor);
  placeNodes();
  reheat(0.18);
  refreshAll();
  const item = state.selected;
  // Bring the result into view only when it ended up off screen.
  if (item) select(item, stepping || !inView(isEdge(item) ? [item.source, item.target] : [item]));
}

/** While going through an issue item by item, a ruling moves on to the next open item. */
function moveOnInIssue(cursor) {
  const items = state.issue ? state.issue.items : [];
  const stillListed = items.indexOf(state.selected);
  if (stillListed >= 0) state.issueCursor = stillListed;
  else if (items.length) {
    state.issueCursor = Math.min(cursor, items.length - 1);
    state.selected = items[state.issueCursor];
  } else state.issueCursor = -1;
}

// ---------- Form parts ----------

const tripleOf = (edge) => ({
  source: edge.source.name,
  predicate: edge.predicate,
  target: edge.target.name,
  factuality: edge.factuality || null,
});
const tripleKey = (triple) =>
  `e:${[triple.source, triple.predicate, triple.target, triple.factuality || ""].join("\u0000")}`;

const field = (label, control) => h("label", { class: "field" }, h("span", {}, label), control);
const actionButton = (label, tone, onClick, key) =>
  h("button", { class: `act ${tone}`, on: { click: onClick } }, label, key && h("kbd", {}, key));
const saveButton = (onClick) => h("button", { class: "act primary", on: { click: onClick } }, "저장");

function options(values, selected, text = (value) => value) {
  return values.map((value) => h("option", { value, selected: value === selected || null }, text(value)));
}

/** A relationship name: one of the fixed list when the extraction has one, else free text. */
function predicateInput(selected) {
  const fixed = DATA.edit.relations;
  if (fixed) {
    const names = Object.keys(fixed);
    return h("select", {}, options(names.includes(selected) ? names : [selected, ...names], selected));
  }
  const used = [...new Set(EDGES.map((edge) => edge.predicate))].sort();
  return h("span", {}, h("input", { value: selected, list: "predicateNames" }), h("datalist", { id: "predicateNames" }, options(used)));
}

function factualityInput(selected) {
  const values = DATA.edit.factualities;
  return values && h("select", {}, options(values, selected || "asserted", (value) => FACTUALITY[value]));
}

const entityInput = () => h("input", { list: "entityNames", placeholder: "엔티티 이름", autocomplete: "off" });
const valueOf = (control) => (control ? (control.querySelector("input") || control).value.trim() : null);
const nodeNamed = (name) => NODES.find((node) => namesOf(node).includes(name));

// ---------- Correcting a relationship ----------

function relationForm(edge) {
  const to = tripleOf(edge);
  const ends = h("div", { class: "ends" });
  const showEnds = () => ends.replaceChildren(h("b", {}, to.source), " → ", h("b", {}, to.target));
  const flip = () => {
    [to.source, to.target] = [to.target, to.source];
    showEnds();
  };
  const predicate = predicateInput(edge.predicate);
  const factuality = factualityInput(edge.factuality);
  const save = () => {
    to.predicate = valueOf(predicate);
    to.factuality = valueOf(factuality);
    if (!to.predicate) return toast("관계 이름을 넣어 주세요");
    if (tripleKey(to) === tripleKey(tripleOf(edge))) return toast("바뀐 것이 없습니다");
    correct({ action: "change_relation", relation: tripleOf(edge), to }, tripleKey(to));
  };
  showEnds();
  return [
    h("div", { class: "field" }, h("span", {}, "방향"), ends, actionButton("뒤집기", "", flip)),
    field("관계", predicate),
    factuality && field("사실성", factuality),
    saveButton(save),
  ];
}

function edgeActions(edge) {
  if (!canEdit()) return null;
  const relation = tripleOf(edge);
  const editor = h("div", { class: "editor", hidden: true });
  const toggle = () => {
    if (editor.hidden) editor.replaceChildren(...relationForm(edge).filter(Boolean));
    editor.hidden = !editor.hidden;
  };
  return [
    h(
      "div",
      { class: "actions" },
      actionButton("맞음", "ok", () => confirmRelation(edge), "Y"),
      actionButton("틀림", "bad", () => rejectRelation(edge), "N"),
      actionButton("고치기", "", toggle),
    ),
    editor,
  ];
}

const confirmRelation = (edge) =>
  correct({ action: "confirm_relation", relation: tripleOf(edge) }, itemKey(edge));
const rejectRelation = (edge) => correct({ action: "reject_relation", relation: tripleOf(edge) }, null);

// ---------- Correcting an entity ----------

function kindSelect(node) {
  const kinds = DATA.edit.kinds;
  if (!kinds) return null;
  const select = h("select", { class: "kind", title: "종류 바꾸기" }, options(kinds.includes(node.kind) ? kinds : [kindOf(node), ...kinds], kindOf(node)));
  select.onchange = () => correct({ action: "set_kind", entity: node.name, value: select.value }, itemKey(node));
  return select;
}

function renameForm(node) {
  const name = h("input", { value: node.name });
  const save = () => {
    const value = name.value.trim();
    if (!value || value === node.name) return toast("바뀐 것이 없습니다");
    correct({ action: "rename", entity: node.name, value }, `n:${value}`);
  };
  return [field("이름", name), h("div", { class: "sub" }, "지금 이름은 다른 표기로 남습니다."), saveButton(save)];
}

function mergeForm(node) {
  const other = entityInput();
  const save = () => {
    const into = nodeNamed(other.value.trim());
    if (!into || into === node) return toast("합칠 엔티티를 목록에서 골라 주세요");
    correct({ action: "merge", entity: node.name, value: into.name }, `n:${into.name}`);
  };
  return [
    field("합칠 곳", other),
    h("div", { class: "sub" }, `'${node.name}'의 표기와 관계가 고른 엔티티로 옮겨 갑니다. 고른 엔티티의 이름이 남습니다.`),
    saveButton(save),
  ];
}

/** Sentences that could back a relationship between two nodes: those naming both come first. */
function quoteChoices(node, other) {
  const mentions = (ev, who) => namesOf(who).some((name) => ev.quote.toLowerCase().includes(name.toLowerCase()));
  const seen = new Set();
  const quotes = [...(node.evidence || []), ...(other.evidence || [])].filter(
    (ev) => ev.quote && !seen.has(ev.quote) && seen.add(ev.quote),
  );
  const both = (ev) => mentions(ev, node) && mentions(ev, other);
  return quotes.sort((a, b) => both(b) - both(a)).slice(0, 12);
}

function addRelationForm(node) {
  const direction = h("select", {}, h("option", { value: "out" }, "이 엔티티 → 상대"), h("option", { value: "in" }, "상대 → 이 엔티티"));
  const other = entityInput();
  const predicate = predicateInput(DATA.edit.relations ? Object.keys(DATA.edit.relations)[0] : "");
  const factuality = factualityInput("asserted");
  const quote = h("select", {});
  let quotes = [];
  const listQuotes = () => {
    const target = nodeNamed(other.value.trim());
    quotes = target && target !== node ? quoteChoices(node, target) : [];
    quote.replaceChildren(
      ...quotes.map((ev, i) => h("option", { value: i }, ev.quote.length > 70 ? `${ev.quote.slice(0, 69)}…` : ev.quote)),
      h("option", { value: "" }, "근거 문장 없이"),
    );
  };
  other.addEventListener("input", listQuotes);
  const save = () => {
    const target = nodeNamed(other.value.trim());
    if (!target || target === node) return toast("상대 엔티티를 목록에서 골라 주세요");
    if (!valueOf(predicate)) return toast("관계 이름을 넣어 주세요");
    const [source, end] = direction.value === "out" ? [node, target] : [target, node];
    const relation = { source: source.name, predicate: valueOf(predicate), target: end.name, factuality: valueOf(factuality) };
    correct({ action: "add_relation", relation, quote: quotes[quote.value] || undefined }, tripleKey(relation));
  };
  listQuotes();
  return [
    field("방향", direction),
    field("상대", other),
    field("관계", predicate),
    factuality && field("사실성", factuality),
    field("근거", quote),
    saveButton(save),
  ];
}

function nodeActions(node) {
  if (!canEdit()) return null;
  const editor = h("div", { class: "editor", hidden: true });
  let shown = null;
  const toggle = (form) => () => {
    const closing = shown === form && !editor.hidden;
    editor.hidden = closing;
    shown = form;
    if (closing) return;
    editor.replaceChildren(...form(node).filter(Boolean));
    editor.querySelector("input, select").focus();
  };
  const reject = () => correct({ action: "reject_entity", entity: node.name }, null);
  return [
    h(
      "div",
      { class: "actions" },
      kindSelect(node),
      actionButton("이름", "", toggle(renameForm)),
      actionButton("합치기", "", toggle(mergeForm)),
      actionButton("관계 더하기", "", toggle(addRelationForm)),
      actionButton("엔티티 아님", "bad", reject),
    ),
    editor,
  ];
}

// ---------- Sidebar: what has been corrected ----------

const FIXES_SHOWN = 40;
const tripleText = (t) => `${t.source} ${t.predicate} ${t.target}`;
const CORRECTION_TEXT = {
  set_kind: (c) => ["종류", `${c.entity} → ${c.value}`],
  rename: (c) => ["이름", `${c.entity} → ${c.value}`],
  merge: (c) => ["합침", `${c.entity} → ${c.value}`],
  reject_entity: (c) => ["엔티티 아님", c.entity],
  confirm_relation: (c) => ["맞음", tripleText(c.relation)],
  reject_relation: (c) => ["틀림", tripleText(c.relation)],
  change_relation: (c) => ["고침", `${tripleText(c.relation)} → ${tripleText(c.to)}`],
  add_relation: (c) => ["더함", tripleText(c.relation)],
};

function correctionRow(c) {
  const [what, text] = CORRECTION_TEXT[c.action](c);
  const unused = c.outcome === "absent";
  return h(
    "div",
    { class: `fix${unused ? " off" : ""}`, title: unused ? "지금 추출 결과에는 해당하는 것이 없습니다" : text },
    h("b", {}, what),
    h("span", { class: "t" }, text),
    h("button", { title: "되돌리기", on: { click: () => takeBack(c.id) } }, "×"),
  );
}

function renderCorrections() {
  $("fixWrap").hidden = !canEdit();
  if (!canEdit()) return;
  const made = DATA.corrections || [];
  $("fixTotal").textContent = made.length ? `${made.length}건` : "";
  const rows = made.slice(-FIXES_SHOWN).reverse().map(correctionRow);
  const empty = h("div", { class: "hint" }, "엔티티나 관계를 눌러 맞음, 틀림을 표시하거나 고치면 여기에 쌓입니다.");
  $("fixes").replaceChildren(...(rows.length ? rows : [empty]));
  $("entityNames").replaceChildren(...options(NODES.map((node) => node.name)));
}
