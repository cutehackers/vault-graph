const isEditable = () => Boolean(GRAPH_INPUT.edit);

let isSaving = false;

async function request(method, path, body) {
  const response = await fetch(path, {
    method,
    headers: { "Content-Type": "application/json", "X-Token": GRAPH_INPUT.edit.token },
    body: body ? JSON.stringify(body) : undefined,
  });
  const answer = await response.json();
  if (!response.ok) throw Object.assign(new Error(answer.error || response.statusText), { refused: answer.refused, blockedBy: answer.blocked_by });
  return answer;
}

async function correct(body, nextKey) {
  if (isSaving) return;
  isSaving = true;
  try {
    const corrected = await request("POST", "/corrections", body);
    showCorrected(corrected, nextKey);
    const made = corrected.corrections[corrected.corrections.length - 1];
    showToast("저장했습니다", "되돌리기", () => takeBack(made.id));
  } catch (error) {
    showToast(`저장하지 못했습니다: ${error.message}`);
  } finally {
    isSaving = false;
  }
}

function describeBlocker(error) {
  const later = (GRAPH_INPUT.corrections || []).find((made) => String(made.id) === String(error.blockedBy));
  if (!later) return `뒤에 한 보정이 이 보정에 기대고 있습니다. 그것을 먼저 되돌리세요. (${error.message})`;
  const [what, text] = (CORRECTION_TEXT[later.action] || (() => [later.action, ""]))(later);
  return `뒤에 한 보정 '${what} ${text}'이 이 보정에 기대고 있습니다. 그것을 먼저 되돌리세요.`;
}

async function takeBack(id) {
  try {
    const corrected = await request("DELETE", `/corrections/${id}`);
    showCorrected(corrected, state.selected && makeItemKey(state.selected));
    showToast("되돌렸습니다");
  } catch (error) {
    showToast(`되돌리지 못했습니다: ${error.refused ? describeBlocker(error) : error.message}`);
  }
}

function showCorrected(corrected, nextKey) {
  const isStepping = Boolean(state.issue) && state.issueCursor >= 0;
  const cursor = state.issueCursor;
  ripples.length = 0;
  buildModel(corrected);
  rebindState(nextKey);
  if (isStepping) moveOnInIssue(cursor);
  placeNodes();
  reheat(0.18);
  refreshAll();
  const item = state.selected;
  if (item) select(item, isStepping || !isInView(isEdge(item) ? [item.source, item.target] : [item]));
}

function moveOnInIssue(cursor) {
  const items = state.issue ? state.issue.items : [];
  const stillListed = items.indexOf(state.selected);
  if (stillListed >= 0) state.issueCursor = stillListed;
  else if (items.length) {
    state.issueCursor = Math.min(cursor, items.length - 1);
    state.selected = items[state.issueCursor];
  } else state.issueCursor = -1;
}

const buildField = (label, control) => buildElement("label", { class: "field" }, buildElement("span", {}, label), control);
const buildActionButton = (label, tone, onClick, key) =>
  buildElement("button", { class: `act ${tone}`, on: { click: onClick } }, label, key && buildElement("kbd", {}, key));
const buildSaveButton = (onClick) => buildElement("button", { class: "act primary", on: { click: onClick } }, "저장");

function buildOptions(values, selected, text = (value) => value) {
  return values.map((value) => buildElement("option", { value, selected: value === selected || null }, text(value)));
}

function buildPredicateInput(selected) {
  const used = [...new Set(EDGES.map((edge) => edge.predicate))].sort();
  return buildElement("span", {}, buildElement("input", { value: selected, list: "predicateNames" }), buildElement("datalist", { id: "predicateNames" }, buildOptions(used)));
}

const buildTermInput = () => buildElement("input", { list: "termNames", placeholder: "용어 이름", autocomplete: "off" });
const readValue = (control) => (control.querySelector("input") || control).value.trim();
const findNodeNamed = (name) => NODES.find((node) => listNamesOf(node).includes(name));

function buildFactForm(edge) {
  const to = nameTriple(edge);
  const ends = buildElement("div", { class: "ends" });
  const showEnds = () => ends.replaceChildren(buildElement("b", {}, to.subject), " → ", buildElement("b", {}, to.object));
  const flip = () => {
    [to.subject, to.object] = [to.object, to.subject];
    showEnds();
  };
  const predicate = buildPredicateInput(edge.predicate);
  const save = () => {
    to.predicate = readValue(predicate);
    if (!to.predicate) return showToast("관계 이름을 넣어 주세요");
    if (makeTripleKey(to) === makeTripleKey(nameTriple(edge))) return showToast("바뀐 것이 없습니다");
    correct({ action: "change_fact", fact: nameTriple(edge), to }, makeTripleKey(to));
  };
  showEnds();
  return [
    buildElement("div", { class: "field" }, buildElement("span", {}, "방향"), ends, buildActionButton("뒤집기", "", flip)),
    buildField("관계", predicate),
    buildSaveButton(save),
  ];
}

function listFactsNear(edge) {
  const ends = [edge.source, edge.target];
  return EDGES.filter((other) => other !== edge && !isHeld(other) && !other.superseded && (ends.includes(other.source) || ends.includes(other.target)));
}

function buildReplaceForm(edge) {
  const others = listFactsNear(edge);
  if (!others.length) return [buildElement("div", { class: "sub" }, "이 사실과 같은 용어를 쓰는 다른 게시된 사실이 없습니다.")];
  const old = buildElement("select", {}, others.map((other, i) => buildElement("option", { value: i }, describeTriple(nameTriple(other)))));
  const save = () => correct({ action: "replace_fact", fact: nameTriple(edge), replaces: nameTriple(others[old.value]) }, makeItemKey(edge));
  return [
    buildField("옛 사실", old),
    buildElement("div", { class: "sub" }, "지금 보는 사실이 고른 사실을 대신합니다. 옛 사실은 파일에 남고 Claude에게는 더 전달되지 않습니다."),
    buildSaveButton(save),
  ];
}

function buildEdgeActions(edge) {
  if (!isEditable()) return null;
  const editor = buildElement("div", { class: "editor", hidden: true });
  let shown = null;
  const toggle = (buildForm) => () => {
    const isClosing = shown === buildForm && !editor.hidden;
    editor.hidden = isClosing;
    shown = buildForm;
    if (!isClosing) editor.replaceChildren(...buildForm(edge));
  };
  return [
    buildElement(
      "div",
      { class: "actions" },
      buildActionButton("맞음", "ok", () => confirmFact(edge), "Y"),
      buildActionButton("틀림", "bad", () => rejectFact(edge), "N"),
      buildActionButton("고치기", "", toggle(buildFactForm)),
      !isHeld(edge) && !edge.superseded && buildActionButton("옛 사실 대신하기", "", toggle(buildReplaceForm)),
    ),
    editor,
  ];
}

const confirmFact = (edge) => correct({ action: "confirm_fact", fact: nameTriple(edge) }, makeItemKey(edge));
const rejectFact = (edge) => correct({ action: "reject_fact", fact: nameTriple(edge) }, null);

const NEW_KIND = "새 종류 제안…";

function proposeKind(node, select) {
  const value = (window.prompt(`'${node.name}'의 종류 이름을 적어 주세요. 검토 목록에 제안으로 들어가고, 승인하면 붙습니다.`) || "").trim();
  if (!value) {
    select.value = findKindOf(node);
    return;
  }
  correct({ action: "propose_kind", term: node.name, value }, makeItemKey(node));
}

function buildKindSelect(node) {
  const select = buildElement("select", { class: "kind", title: "종류 바꾸기" }, buildOptions([NO_KIND, ...GRAPH_INPUT.edit.kinds, NEW_KIND], findKindOf(node)));
  select.onchange = () => {
    if (select.value === NEW_KIND) {
      proposeKind(node, select);
      return;
    }
    correct({ action: "set_kind", term: node.name, value: select.value === NO_KIND ? "" : select.value }, makeItemKey(node));
  };
  return select;
}

function buildRenameForm(node) {
  const name = buildElement("input", { value: node.name });
  const save = () => {
    const value = name.value.trim();
    if (!value || value === node.name) return showToast("바뀐 것이 없습니다");
    correct({ action: "rename_term", term: node.name, value }, makeNodeKey(value));
  };
  return [buildField("이름", name), buildElement("div", { class: "sub" }, "지금 이름은 다른 표기로 남습니다."), buildSaveButton(save)];
}

function buildMergeForm(node) {
  const other = buildTermInput();
  const save = () => {
    const into = findNodeNamed(other.value.trim());
    if (!into || into === node) return showToast("합칠 용어를 목록에서 골라 주세요");
    correct({ action: "merge_terms", term: node.name, into: into.name }, makeNodeKey(into.name));
  };
  return [
    buildField("합칠 곳", other),
    buildElement("div", { class: "sub" }, `'${node.name}'의 표기와 사실이 고른 용어로 옮겨 갑니다. 고른 용어의 이름이 남습니다.`),
    buildSaveButton(save),
  ];
}

function listQuoteChoices(node, other) {
  const hasNameOf = (cited, who) => listNamesOf(who).some((name) => cited.quote.toLowerCase().includes(name.toLowerCase()));
  const seen = new Set();
  const quotes = [...(node.evidence || []), ...(other.evidence || [])].filter(
    (cited) => cited.quote && !seen.has(cited.quote) && seen.add(cited.quote),
  );
  const hasBoth = (cited) => hasNameOf(cited, node) && hasNameOf(cited, other);
  return quotes.sort((a, b) => hasBoth(b) - hasBoth(a)).slice(0, 12);
}

function buildAddFactForm(node) {
  const direction = buildElement("select", {}, buildElement("option", { value: "out" }, "이 용어 → 상대"), buildElement("option", { value: "in" }, "상대 → 이 용어"));
  const other = buildTermInput();
  const predicate = buildPredicateInput("");
  const quote = buildElement("select", {});
  let quotes = [];
  const listQuotes = () => {
    const target = findNodeNamed(other.value.trim());
    quotes = target && target !== node ? listQuoteChoices(node, target) : [];
    quote.replaceChildren(
      ...quotes.map((cited, i) => buildElement("option", { value: i }, cited.quote.length > 70 ? `${cited.quote.slice(0, 69)}…` : cited.quote)),
    );
  };
  other.addEventListener("input", listQuotes);
  const save = () => {
    const target = findNodeNamed(other.value.trim());
    if (!target || target === node) return showToast("상대 용어를 목록에서 골라 주세요");
    if (!readValue(predicate)) return showToast("관계 이름을 넣어 주세요");
    const cited = quotes[quote.value];
    if (!cited) return showToast("근거 문장이 있어야 합니다. 두 용어의 근거 문장 가운데 하나를 골라 주세요");
    const [subject, object] = direction.value === "out" ? [node, target] : [target, node];
    const fact = { subject: subject.name, predicate: readValue(predicate), object: object.name };
    correct({ action: "add_fact", fact, quote: { document: cited.document, quote: cited.quote } }, makeTripleKey(fact));
  };
  listQuotes();
  return [
    buildField("방향", direction),
    buildField("상대", other),
    buildField("관계", predicate),
    buildField("근거 문장", quote),
    buildSaveButton(save),
  ];
}

function buildNodeActions(node) {
  if (!isEditable()) return null;
  const editor = buildElement("div", { class: "editor", hidden: true });
  let shown = null;
  const toggle = (buildForm) => () => {
    const isClosing = shown === buildForm && !editor.hidden;
    editor.hidden = isClosing;
    shown = buildForm;
    if (isClosing) return;
    editor.replaceChildren(...buildForm(node));
    editor.querySelector("input, select").focus();
  };
  const reject = () => correct({ action: "reject_term", term: node.name }, null);
  return [
    buildElement(
      "div",
      { class: "actions" },
      buildKindSelect(node),
      buildActionButton("이름", "", toggle(buildRenameForm)),
      buildActionButton("합치기", "", toggle(buildMergeForm)),
      buildActionButton("사실 더하기", "", toggle(buildAddFactForm)),
      buildActionButton("용어 아님", "bad", reject),
    ),
    editor,
  ];
}

function buildFrameActions(edits, remove) {
  if (!isEditable()) return null;
  const cell = buildElement("span", { class: "frameActs" });
  const showButtons = () => cell.replaceChildren(...buttons);
  const openForm = (edit) => () => {
    const input = buildElement("input", { value: edit.value, placeholder: edit.label });
    const save = () => {
      const value = input.value.trim();
      if (value === edit.value || (edit.required && !value)) return showToast("바뀐 것이 없습니다");
      edit.save(value);
    };
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") save();
      if (event.key === "Escape") showButtons();
    });
    cell.replaceChildren(input, buildActionButton("저장", "primary", save), buildActionButton("취소", "", showButtons));
    input.focus();
    input.select();
  };
  const askAgain = () => cell.replaceChildren(buildActionButton("정말 지우기", "bad", remove), buildActionButton("취소", "", showButtons));
  const buttons = [...edits.map((edit) => buildActionButton(edit.label, "", openForm(edit))), buildActionButton("지우기", "bad", askAgain)];
  showButtons();
  return cell;
}

const keepSelection = () => state.selected && makeItemKey(state.selected);

function buildKindActions(kind) {
  return buildFrameActions(
    [
      { label: "이름", value: kind.name, required: true, save: (value) => correct({ action: "rename_kind", kind: kind.name, value }, keepSelection()) },
      { label: "설명", value: kind.description || "", save: (value) => correct({ action: "describe_kind", kind: kind.name, value }, keepSelection()) },
    ],
    () => correct({ action: "remove_kind", kind: kind.name }, keepSelection()),
  );
}

function buildRelationActions(definition) {
  const relation = { predicate: definition.predicate, from: definition.from, to: definition.to };
  return buildFrameActions(
    [
      { label: "이름", value: definition.predicate, required: true, save: (value) => correct({ action: "rename_relation", relation, value }, keepSelection()) },
      { label: "설명", value: definition.description || "", save: (value) => correct({ action: "describe_relation", relation, value }, keepSelection()) },
    ],
    () => correct({ action: "remove_relation", relation }, keepSelection()),
  );
}

const CORRECTIONS_SHOWN = 40;
const describeTriple = (triple) => `${triple.subject} ${triple.predicate} ${triple.object}`;
const describeRelation = (relation) => `${relation.from} ${relation.predicate} ${relation.to}`;
const CORRECTION_TEXT = {
  set_kind: (made) => ["종류", `${made.term} → ${made.value || NO_KIND}`],
  propose_kind: (made) => ["종류 제안", `${made.term} → ${made.value} (승인 대기)`],
  rename_term: (made) => ["이름", `${made.term} → ${made.value}`],
  merge_terms: (made) => ["합침", `${made.term} → ${made.into}`],
  reject_term: (made) => ["용어 아님", made.term],
  confirm_fact: (made) => ["맞음", describeTriple(made.fact)],
  reject_fact: (made) => ["틀림", describeTriple(made.fact)],
  change_fact: (made) => ["고침", `${describeTriple(made.fact)} → ${describeTriple(made.to)}`],
  add_fact: (made) => ["더함", describeTriple(made.fact)],
  replace_fact: (made) => ["대신함", `${describeTriple(made.fact)} ← ${describeTriple(made.replaces)}`],
  rename_kind: (made) => ["종류 이름", `${made.kind} → ${made.value}`],
  describe_kind: (made) => ["종류 설명", `${made.kind}: ${made.value || "(비움)"}`],
  remove_kind: (made) => ["종류 지움", made.kind],
  rename_relation: (made) => ["관계 이름", `${describeRelation(made.relation)} → ${made.value}`],
  describe_relation: (made) => ["관계 설명", `${describeRelation(made.relation)}: ${made.value || "(비움)"}`],
  remove_relation: (made) => ["관계 지움", describeRelation(made.relation)],
};

function buildCorrectionRow(made) {
  const [what, text] = (CORRECTION_TEXT[made.action] || (() => [made.action, ""]))(made);
  return buildElement(
    "div",
    { class: "fix", title: text },
    buildElement("b", {}, what),
    buildElement("span", { class: "t" }, text),
    buildElement("button", { title: "되돌리기", on: { click: () => takeBack(made.id) } }, "×"),
  );
}

function renderCorrections() {
  findElement("fixWrap").hidden = !isEditable();
  if (!isEditable()) return;
  const made = GRAPH_INPUT.corrections || [];
  findElement("fixTotal").textContent = made.length ? `${made.length}건` : "";
  const rows = made.slice(-CORRECTIONS_SHOWN).reverse().map(buildCorrectionRow);
  const empty = buildElement("div", { class: "hint" }, "용어나 사실을 눌러 맞음, 틀림을 표시하거나 고치면 여기에 쌓입니다.");
  findElement("fixes").replaceChildren(...(rows.length ? rows : [empty]));
  findElement("termNames").replaceChildren(...buildOptions(NODES.map((node) => node.name)));
}
