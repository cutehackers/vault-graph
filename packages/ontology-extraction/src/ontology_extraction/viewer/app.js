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
  $("hud").hidden = view !== "graph";
  $("empty").hidden = visibleNodes.length > 0 || view !== "graph";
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
  if (event.target === searchInput) return; // the search box handles its own keys
  switch (event.key) {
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
  }
});

// ---------- Start ----------

document.documentElement.dataset.theme = initialTheme();
applyFilters();
startGraph();
renderHeader();
renderLegend();
renderIssues();
renderFilters();
showView("graph");
