// The page frame: header, view tabs, theme, keyboard shortcuts, and start-up. Loaded last.

// ---------- Views ----------

function showView(view) {
  state.view = view;
  for (const tab of document.querySelectorAll("#tabs button")) {
    tab.classList.toggle("on", tab.dataset.v === view);
  }
  $("tEntities").classList.toggle("open", view === "entities");
  $("tRelations").classList.toggle("open", view === "relations");
  canvas.style.visibility = view === "graph" ? "visible" : "hidden";
  $("hud").hidden = $("space").hidden = view !== "graph";
  renderEmpty();
  renderTables();
  requestDraw();
}

for (const tab of document.querySelectorAll("#tabs button")) {
  tab.onclick = () => showView(tab.dataset.v);
}

// ---------- Header ----------

function renderHeader() {
  const title = DATA.title || "ontology";
  const accepted = EDGES.filter((edge) => edge.decision === "accepted").length;
  const share = EDGES.length ? `${Math.round((accepted / EDGES.length) * 100)}%` : "–";
  const stat = (label, value) => h("span", {}, `${label} `, h("b", {}, value));
  document.title = title;
  $("title").textContent = title;
  $("stats").replaceChildren(
    stat("엔티티", NODES.length),
    stat("관계", EDGES.length),
    stat("승인", share),
    ...(DOCUMENTS.length ? [stat("문서", DOCUMENTS.length)] : []),
    ...(canEdit() ? [stat("보정", (DATA.corrections || []).length)] : []),
  );
}

function renderLegend() {
  const line = (css, text) => h("div", {}, h("i", { class: css }), text);
  $("legend").replaceChildren(
    line("", "승인된 관계"),
    line("rv", "검토가 필요한 관계"),
    line("ng", "부정되었거나 충돌하는 관계"),
    line("nf", "조건, 계획, 전언"),
    line("ring", "관계가 없는 엔티티"),
  );
}

// ---------- Theme ----------

const THEME_KEY = "onto-theme";

/** The theme the user picked earlier, or the system setting. Storage can be blocked. */
function initialTheme() {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved) return saved;
  } catch (error) {
    // No storage: fall through to the system setting.
  }
  return matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch (error) {
    // The choice just will not be remembered.
  }
  // Colours drawn on the canvas and written into inline styles are read from the theme.
  readColors();
  renderFilters();
  renderDetail();
  renderTables();
  requestDraw();
}

$("theme").onclick = () => {
  setTheme(document.documentElement.dataset.theme === "light" ? "dark" : "light");
};

// ---------- 2D or 3D ----------

const SPACE_KEY = "onto-space";

/** Flat unless the user picked 3D earlier. */
function initialSpace() {
  try {
    return localStorage.getItem(SPACE_KEY) === "3d";
  } catch (error) {
    return false;
  }
}

function showSpace() {
  const button = $("space");
  button.textContent = space.on ? "3D" : "2D";
  button.classList.toggle("on", space.on);
  button.title = space.on
    ? "지금 3D. 누르면 2D로 (d). 끌어서 돌리고 Shift와 함께 끌어서 옮긴다."
    : "지금 2D. 누르면 3D로 (d)";
}

function toggleSpace() {
  setSpace(!space.on);
  showSpace();
  if (space.on) toast("끌어서 돌리기 · Shift와 함께 끌어서 옮기기 · d로 2D");
  try {
    localStorage.setItem(SPACE_KEY, space.on ? "3d" : "2d");
  } catch (error) {
    // The choice just will not be remembered.
  }
}

$("space").onclick = toggleSpace;

// ---------- Save the graph as an image ----------

$("png").onclick = () => {
  // The canvas is transparent, so paint the page background behind it first.
  const copy = document.createElement("canvas");
  copy.width = canvas.width;
  copy.height = canvas.height;
  const copyCtx = copy.getContext("2d");
  copyCtx.fillStyle = colors.bg;
  copyCtx.fillRect(0, 0, copy.width, copy.height);
  copyCtx.drawImage(canvas, 0, 0);
  const link = h("a", { download: `${DATA.title || "ontology"}.png`, href: copy.toDataURL("image/png") });
  link.click();
};

// ---------- Keyboard ----------

window.addEventListener("keydown", (event) => {
  const typing = event.target instanceof Element && event.target.closest("input, select, textarea");
  if (typing) return; // not a shortcut
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  const edge = canEdit() && isEdge(state.selected) ? state.selected : null;
  switch (event.key) {
    case "y":
      if (edge) confirmRelation(edge);
      break;
    case "n":
      if (edge) rejectRelation(edge);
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

// ---------- Start ----------

/** Redraw every part of the page from the model: at start-up and after each correction. */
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

document.documentElement.dataset.theme = initialTheme();
document.body.classList.toggle("editing", canEdit());
applyFilters();
space.on = initialSpace();
space.amount = space.on ? 1 : 0;
showSpace();
startGraph();
renderLegend();
refreshAll();
showView("graph");
