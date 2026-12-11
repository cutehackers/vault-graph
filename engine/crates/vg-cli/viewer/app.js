function showView(view) {
  state.view = view;
  for (const tab of document.querySelectorAll("#tabs button")) {
    tab.classList.toggle("on", tab.dataset.v === view);
  }
  findElement("tTerms").classList.toggle("open", view === "terms");
  findElement("tFacts").classList.toggle("open", view === "facts");
  findElement("tFrame").classList.toggle("open", view === "frame");
  findElement("tLinks").classList.toggle("open", view === "links");
  canvas.style.visibility = view === "graph" ? "visible" : "hidden";
  findElement("hud").hidden = findElement("space").hidden = view !== "graph";
  renderEmpty();
  renderTables();
  requestDraw();
}

for (const tab of document.querySelectorAll("#tabs button")) {
  tab.onclick = () => showView(tab.dataset.v);
}

function renderHeader() {
  const title = GRAPH_INPUT.title || "project";
  const published = EDGES.filter((edge) => !isHeld(edge)).length;
  const share = EDGES.length ? `${Math.round((published / EDGES.length) * 100)}%` : "–";
  const buildStat = (label, value) => buildElement("span", {}, `${label} `, buildElement("b", {}, value));
  document.title = title;
  findElement("title").textContent = title;
  findElement("stats").replaceChildren(
    buildStat("용어", NODES.length),
    buildStat("사실", EDGES.length),
    buildStat("게시", share),
    ...(DOCUMENTS.length ? [buildStat("문서", DOCUMENTS.length)] : []),
    ...(isEditable() ? [buildStat("보정", (GRAPH_INPUT.corrections || []).length)] : []),
  );
}

function renderLegend() {
  const buildLine = (css, text) => buildElement("div", {}, buildElement("i", { class: css }), text);
  findElement("legend").replaceChildren(
    buildLine("", "게시된 사실"),
    buildLine("rv", "근거 문장이 문서에서 사라진 사실"),
    buildLine("ng", "보관되었거나 충돌하는 사실"),
    buildLine("ring", "사실이 없는 용어"),
  );
}

function recall(key) {
  try {
    return localStorage.getItem(key);
  } catch (error) {
    return null;
  }
}

function remember(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch (error) {

  }
}

const THEME_KEY = "vg-theme";

const pickInitialTheme = () =>
  recall(THEME_KEY) || (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");

function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  remember(THEME_KEY, theme);

  readColors();
  renderFilters();
  renderDetail();
  renderTables();
  requestDraw();
}

findElement("theme").onclick = () => {
  setTheme(document.documentElement.dataset.theme === "light" ? "dark" : "light");
};

const SPACE_KEY = "vg-space";

const isSpaceRemembered = () => recall(SPACE_KEY) === "3d";

function showSpace() {
  const button = findElement("space");
  button.textContent = space.on ? "3D" : "2D";
  button.classList.toggle("on", space.on);
  button.title = space.on
    ? "지금 3D. 누르면 2D로 (d). 끌어서 돌리고 Shift와 함께 끌어서 옮긴다."
    : "지금 2D. 누르면 3D로 (d)";
}

function toggleSpace() {
  setSpace(!space.on);
  showSpace();
  if (space.on) showToast("끌어서 돌리기 · Shift와 함께 끌어서 옮기기 · d로 2D");
  remember(SPACE_KEY, space.on ? "3d" : "2d");
}

findElement("space").onclick = toggleSpace;

findElement("png").onclick = () => {

  const copy = document.createElement("canvas");
  copy.width = canvas.width;
  copy.height = canvas.height;
  const copyBrush = copy.getContext("2d");
  copyBrush.fillStyle = colors.bg;
  copyBrush.fillRect(0, 0, copy.width, copy.height);
  copyBrush.drawImage(canvas, 0, 0);
  const link = buildElement("a", { download: `${GRAPH_INPUT.title || "project"}.png`, href: copy.toDataURL("image/png") });
  link.click();
};

window.addEventListener("keydown", (event) => {
  const isTyping = event.target instanceof Element && event.target.closest("input, select, textarea");
  if (isTyping) return;
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  const edge = isEditable() && isEdge(state.selected) ? state.selected : null;
  switch (event.key) {
    case "y":
      if (edge) confirmFact(edge);
      break;
    case "n":
      if (edge) rejectFact(edge);
      break;
    case "/":
      event.preventDefault();
      searchInput.focus();
      searchInput.select();
      break;
    case "Escape":
      if (state.selected) select(null);
      else leaveFocus();
      break;
    case "ArrowRight":
    case "j":
      stepIssue(1);
      break;
    case "ArrowLeft":
    case "k":
      stepIssue(-1);
      break;
    case "f":
      fitView();
      break;
    case "d":
      if (state.view === "graph") toggleSpace();
      break;
  }
});

function refreshAll() {
  applyFilters();
  renderHeader();
  renderIssues();
  renderCorrections();
  renderFilters();
  renderBanner();
  renderDetail();
  renderTables();
  renderEmpty();
  requestDraw();
}

document.documentElement.dataset.theme = pickInitialTheme();
applyFilters();
space.on = isSpaceRemembered();
space.amount = space.on ? 1 : 0;
showSpace();
startGraph();
renderLegend();
refreshAll();
showView("graph");
