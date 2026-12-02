// The graph: where nodes sit (layout), what part is on screen (camera), how it is drawn,
// and what the pointer does. Other scripts call requestDraw(), fitView() and the on* hooks.

const canvas = $("c");
const ctx = canvas.getContext("2d");

// Hooks the rest of the page fills in.
const graphEvents = {
  onSelect: (item) => {}, // a node, an edge, or null for the background
  onOpenNeighbourhood: (node) => {},
};

let needsDraw = true;
const requestDraw = () => (needsDraw = true);

// ---------- Colours ----------

let colors = {};

function readColors() {
  const names = ["bg", "text", "muted", "edge", "ok", "warn", "bad", "info", "accent"];
  colors = Object.fromEntries(names.map((name) => [name, cssVar(`--${name}`)]));
  colors.kinds = Array.from({ length: 8 }, (_, i) => cssVar(`--k${i}`));
}

const kindColor = (kind) => colors.kinds[kindSlot(kind)];
const toneColor = (tone) => (tone === "ok" ? colors.edge : colors[tone]);

// ---------- Layout: a small force simulation ----------

const REPULSION = 420;
const REPULSION_RANGE = 500; // nodes farther apart than this do not push each other
const LINK_LENGTH = 78;
const LINK_STRENGTH = 0.28;
const GRAVITY = 0.035;
const GRAVITY_UNLINKED = 0.05; // keeps nodes without edges from drifting far away
const FRICTION = 0.58;
const COOLING = 0.985;
const SETTLED = 0.02;

let heat = 1; // falls toward 0 as the layout settles

const nodeRadius = (node) => 5 + Math.sqrt(node.degree) * 3.2;

/** Spread the nodes on a spiral so the simulation starts without overlaps. */
function placeNodes() {
  const spread = Math.sqrt(NODES.length) * 34 + 40;
  NODES.forEach((node, i) => {
    const angle = i * 2.399963; // the golden angle
    const distance = spread * Math.sqrt((i + 0.5) / NODES.length);
    node.x = Math.cos(angle) * distance;
    node.y = Math.sin(angle) * distance;
    node.vx = node.vy = 0;
  });
}

function repel(a, b) {
  let dx = a.x - b.x;
  let dy = a.y - b.y;
  let distanceSquared = dx * dx + dy * dy;
  if (distanceSquared > REPULSION_RANGE * REPULSION_RANGE) return;
  if (distanceSquared < 1) {
    dx = Math.random() - 0.5;
    dy = Math.random() - 0.5;
    distanceSquared = 1;
  }
  const force = (REPULSION * heat) / distanceSquared;
  a.vx += dx * force;
  a.vy += dy * force;
  b.vx -= dx * force;
  b.vy -= dy * force;
}

function repelAll() {
  if (NODES.length <= 500) {
    for (let i = 0; i < NODES.length; i++) {
      for (let j = i + 1; j < NODES.length; j++) repel(NODES[i], NODES[j]);
    }
    return;
  }
  // Many nodes: only compare nodes in the same or a neighbouring grid cell.
  const cells = new Map();
  for (const node of NODES) {
    const key = `${Math.floor(node.x / REPULSION_RANGE)},${Math.floor(node.y / REPULSION_RANGE)}`;
    if (!cells.has(key)) cells.set(key, []);
    cells.get(key).push(node);
  }
  for (const [key, cell] of cells) {
    const [cx, cy] = key.split(",").map(Number);
    for (let i = 0; i < cell.length; i++) {
      for (let j = i + 1; j < cell.length; j++) repel(cell[i], cell[j]);
    }
    for (const [ox, oy] of [[1, 0], [0, 1], [1, 1], [1, -1]]) {
      const other = cells.get(`${cx + ox},${cy + oy}`);
      if (!other) continue;
      for (const a of cell) for (const b of other) repel(a, b);
    }
  }
}

function pullLinks() {
  for (const edge of EDGES) {
    const { source, target } = edge;
    const dx = target.x - source.x;
    const dy = target.y - source.y;
    const distance = Math.sqrt(dx * dx + dy * dy) || 1;
    const rest = LINK_LENGTH + nodeRadius(source) + nodeRadius(target);
    const force = ((distance - rest) / distance) * heat * LINK_STRENGTH;
    // The end with fewer edges moves more.
    const sourceShare = target.degree / (source.degree + target.degree);
    source.vx += dx * force * sourceShare;
    source.vy += dy * force * sourceShare;
    target.vx -= dx * force * (1 - sourceShare);
    target.vy -= dy * force * (1 - sourceShare);
  }
}

function moveNodes() {
  for (const node of NODES) {
    const gravity = (node.degree ? GRAVITY : GRAVITY_UNLINKED) * heat;
    node.vx -= node.x * gravity;
    node.vy -= node.y * gravity;
    if (node.held) {
      node.vx = node.vy = 0;
      continue;
    }
    node.vx *= FRICTION;
    node.vy *= FRICTION;
    node.x += node.vx;
    node.y += node.vy;
  }
}

function stepLayout() {
  repelAll();
  pullLinks();
  moveNodes();
  heat *= COOLING;
}

// ---------- Camera ----------

const camera = { scale: 1, x: 0, y: 0 };
let width = 0;
let height = 0;
let pixelRatio = 1;
let cameraMove = null; // a function(now) that advances a running camera animation

function resizeCanvas() {
  const box = canvas.getBoundingClientRect();
  pixelRatio = window.devicePixelRatio || 1;
  width = box.width;
  height = box.height;
  canvas.width = width * pixelRatio;
  canvas.height = height * pixelRatio;
  requestDraw();
}

const toWorld = (px, py) => [(px - camera.x) / camera.scale, (py - camera.y) / camera.scale];

function moveCameraTo(goal, animate = true) {
  if (!animate) {
    Object.assign(camera, goal);
    cameraMove = null;
    requestDraw();
    return;
  }
  const from = { ...camera };
  const started = performance.now();
  cameraMove = (now) => {
    const t = Math.min(1, (now - started) / 420);
    const eased = 1 - Math.pow(1 - t, 3);
    for (const key of ["scale", "x", "y"]) camera[key] = from[key] + (goal[key] - from[key]) * eased;
    requestDraw();
    if (t >= 1) cameraMove = null;
  };
}

/** Bring the given nodes (or everything visible) into view. */
function fitView(nodes, padding = 70, animate = true) {
  const targets = nodes && nodes.length ? nodes : visibleNodes;
  if (!targets.length) return;
  const xs = targets.map((node) => node.x);
  const ys = targets.map((node) => node.y);
  const [left, right] = [Math.min(...xs), Math.max(...xs)];
  const [top, bottom] = [Math.min(...ys), Math.max(...ys)];
  const panel = $("detail").classList.contains("open") ? 390 : 0; // the detail panel covers this much
  const maxScale = targets.length < 3 ? 1.25 : 2.2;
  const scale = Math.min(
    maxScale,
    (width - panel - padding * 2) / Math.max(right - left, 60),
    (height - padding * 2) / Math.max(bottom - top, 60),
  );
  moveCameraTo(
    {
      scale,
      x: (width - panel) / 2 - ((left + right) / 2) * scale,
      y: height / 2 - ((top + bottom) / 2) * scale,
    },
    animate,
  );
}

function zoomAt(px, py, factor) {
  cameraMove = null;
  const scale = Math.min(6, Math.max(0.08, camera.scale * factor));
  camera.x = px - (px - camera.x) * (scale / camera.scale);
  camera.y = py - (py - camera.y) * (scale / camera.scale);
  camera.scale = scale;
  requestDraw();
}

// ---------- Drawing ----------

/** The nodes and edges that stay bright, or null when nothing is singled out. */
function highlighted() {
  const item = state.hovered || state.selected;
  if (isEdge(item)) {
    return { nodes: new Set([item.source, item.target]), edges: new Set([item]) };
  }
  if (item) {
    const edges = new Set(edgesOf(item).filter((edge) => visibleEdges.includes(edge)));
    const nodes = new Set([item, ...[...edges].flatMap((edge) => [edge.source, edge.target])]);
    return { nodes, edges };
  }
  if (!state.issue) return null;
  const items = state.issue.items;
  if (state.issue.kind === "edge") {
    return {
      nodes: new Set(items.flatMap((edge) => [edge.source, edge.target])),
      edges: new Set(items),
    };
  }
  const nodes = new Set(items);
  const between = visibleEdges.filter((edge) => nodes.has(edge.source) && nodes.has(edge.target));
  return { nodes, edges: new Set(between) };
}

/** Control point of the curve an edge is drawn as. Parallel edges bend apart. */
function controlPoint(edge) {
  const { source, target } = edge;
  const dx = target.x - source.x;
  const dy = target.y - source.y;
  const length = Math.sqrt(dx * dx + dy * dy) || 1;
  // Bend to the same side whichever way the edge points, so lanes do not cross.
  const side = source.index < target.index ? 1 : -1;
  const bend = edge.lane * 26 * side;
  return {
    x: (source.x + target.x) / 2 + (-dy / length) * bend,
    y: (source.y + target.y) / 2 + (dx / length) * bend,
  };
}

const pointOnCurve = (edge, control, t) => ({
  x: (1 - t) ** 2 * edge.source.x + 2 * (1 - t) * t * control.x + t ** 2 * edge.target.x,
  y: (1 - t) ** 2 * edge.source.y + 2 * (1 - t) * t * control.y + t ** 2 * edge.target.y,
});

const DASHES = { warn: [6, 4], info: [2, 4] };

function drawEdge(edge, focus) {
  const scale = camera.scale;
  const tone = edgeTone(edge);
  const lit = !focus || focus.edges.has(edge);
  const control = controlPoint(edge);
  const color = toneColor(tone);

  ctx.globalAlpha = !lit ? 0.07 : tone === "ok" && !focus ? 0.6 : 0.95;
  ctx.strokeStyle = ctx.fillStyle = color;
  ctx.lineWidth = (lit && focus ? 1.9 : tone === "ok" ? 1.1 : 1.5) / Math.sqrt(scale);
  ctx.setLineDash((DASHES[tone] || []).map((length) => length / scale));
  ctx.beginPath();
  ctx.moveTo(edge.source.x, edge.source.y);
  ctx.quadraticCurveTo(control.x, control.y, edge.target.x, edge.target.y);
  ctx.stroke();
  ctx.setLineDash([]);

  // Arrowhead, stopping at the rim of the target node.
  const dx = edge.target.x - control.x;
  const dy = edge.target.y - control.y;
  const length = Math.sqrt(dx * dx + dy * dy) || 1;
  const [ux, uy] = [dx / length, dy / length];
  const rim = nodeRadius(edge.target) + 2;
  const [tipX, tipY] = [edge.target.x - ux * rim, edge.target.y - uy * rim];
  const size = Math.max(5, 7 / Math.sqrt(scale));
  ctx.beginPath();
  ctx.moveTo(tipX, tipY);
  ctx.lineTo(tipX - ux * size - uy * size * 0.5, tipY - uy * size + ux * size * 0.5);
  ctx.lineTo(tipX - ux * size + uy * size * 0.5, tipY - uy * size - ux * size * 0.5);
  ctx.closePath();
  ctx.fill();
}

function drawEdgeLabel(edge) {
  const scale = camera.scale;
  const middle = pointOnCurve(edge, controlPoint(edge), 0.5);
  const size = (10.5 / Math.max(scale, 0.8)) * Math.min(scale, 1.25);
  const text = edge.factuality === "negated" ? `≠ ${edge.predicate}` : edge.predicate;
  const tone = edgeTone(edge);

  ctx.font = `600 ${size}px ui-sans-serif, system-ui, sans-serif`;
  const boxWidth = ctx.measureText(text).width + 8 / scale;
  ctx.globalAlpha = 0.92;
  ctx.fillStyle = colors.bg;
  ctx.beginPath();
  ctx.roundRect(middle.x - boxWidth / 2, middle.y - size * 0.75, boxWidth, size * 1.5, size * 0.5);
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.fillStyle = tone === "ok" ? colors.muted : toneColor(tone);
  ctx.fillText(text, middle.x, middle.y);
}

function drawEdgeLabels(focus) {
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  const crowded = focus && focus.edges.size > 60 && camera.scale < 1.1;
  for (const edge of visibleEdges) {
    const show = focus ? focus.edges.has(edge) && !crowded : camera.scale > 1.25;
    if (show) drawEdgeLabel(edge);
  }
}

function drawNode(node, lit) {
  const thin = Math.sqrt(camera.scale);
  const radius = nodeRadius(node);
  const color = kindColor(kindOf(node));
  const circle = (r) => {
    ctx.beginPath();
    ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
  };

  ctx.globalAlpha = lit ? 1 : 0.12;
  if (needsRing(node)) {
    ctx.strokeStyle = colors.warn;
    ctx.lineWidth = 1.6 / thin;
    ctx.setLineDash([3.5 / thin, 3 / thin]);
    circle(radius + 4.5);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  circle(radius);
  if (node.degree === 0) {
    // No edges: a hollow circle.
    ctx.fillStyle = colors.bg;
    ctx.fill();
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
  } else {
    ctx.fillStyle = color;
    ctx.fill();
    ctx.strokeStyle = colors.bg;
    ctx.lineWidth = 1.5;
  }
  ctx.stroke();
  if (node === state.selected || node === state.hovered) {
    ctx.strokeStyle = colors.accent;
    ctx.lineWidth = 2.4 / thin;
    circle(radius + 3);
    ctx.stroke();
  }
}

/** Fewest edges a node needs for its name to show at the current zoom. */
function labelThreshold() {
  const scale = camera.scale;
  if (scale > 1.2) return 0;
  if (scale > 0.8) return 1;
  if (scale > 0.5) return 2;
  return scale > 0.3 ? 4 : 7;
}

function drawNodeLabels(nodes) {
  const scale = camera.scale;
  const isActive = (node) => node === state.selected || node === state.hovered;
  // Stay about 11px on screen when zoomed out and grow a little when zoomed in.
  const size = (scale < 0.75 ? 11 : Math.min(13.5, 11 + (scale - 0.75) * 4)) / scale;
  const taken = []; // boxes of the names already drawn

  ctx.font = `600 ${size}px "Pretendard", -apple-system, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.lineJoin = "round";
  ctx.globalAlpha = 1;

  // Active nodes first, then the best connected, so those win when names would overlap.
  nodes.sort((a, b) => isActive(b) - isActive(a) || b.degree - a.degree);
  for (const node of nodes) {
    const text = node.name.length > 26 ? `${node.name.slice(0, 25)}…` : node.name;
    const half = ctx.measureText(text).width / 2;
    const top = node.y + nodeRadius(node) + 4 / scale;
    const box = [node.x - half, top, node.x + half, top + size * 1.2];
    const overlaps = taken.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1]);
    if (overlaps && !isActive(node)) continue;
    taken.push(box);
    ctx.strokeStyle = colors.bg; // an outline in the background colour keeps the name readable
    ctx.lineWidth = 3.5 / scale;
    ctx.strokeText(text, node.x, top);
    ctx.fillStyle = isActive(node) ? colors.accent : colors.text;
    ctx.fillText(text, node.x, top);
  }
}

function drawGraph() {
  ctx.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
  ctx.clearRect(0, 0, width, height);
  ctx.translate(camera.x, camera.y);
  ctx.scale(camera.scale, camera.scale);

  const focus = highlighted();
  for (const edge of visibleEdges) drawEdge(edge, focus);
  drawEdgeLabels(focus);

  const threshold = labelThreshold();
  const named = [];
  for (const node of visibleNodes) {
    const lit = !focus || focus.nodes.has(node);
    drawNode(node, lit);
    const inSmallFocus = focus && lit && focus.nodes.size <= 80;
    const wellConnected = !focus && node.degree >= threshold;
    if (inSmallFocus || wellConnected || node === state.selected || node === state.hovered) {
      named.push(node);
    }
  }
  drawNodeLabels(named);
  ctx.globalAlpha = 1;
}

function frame(now) {
  if (cameraMove) cameraMove(now);
  if (heat > SETTLED) {
    stepLayout();
    requestDraw();
  }
  if (needsDraw && state.view === "graph") {
    drawGraph();
    needsDraw = false;
  }
  requestAnimationFrame(frame);
}

// ---------- Pointer ----------

/** The node or edge under a screen position. Nodes win over edges. */
function itemAt(px, py) {
  const [x, y] = toWorld(px, py);
  let best = null;
  let bestDistance = Infinity;
  for (const node of visibleNodes) {
    const distance = Math.hypot(node.x - x, node.y - y) - nodeRadius(node);
    if (distance < 5 / camera.scale && distance < bestDistance) {
      best = node;
      bestDistance = distance;
    }
  }
  if (best) return best;
  const reach = 6 / camera.scale;
  for (const edge of visibleEdges) {
    const control = controlPoint(edge);
    for (let t = 0.08; t <= 0.92; t += 0.07) {
      const point = pointOnCurve(edge, control, t);
      const distance = Math.hypot(point.x - x, point.y - y);
      if (distance < reach && distance < bestDistance) {
        best = edge;
        bestDistance = distance;
      }
    }
  }
  return best;
}

let press = null; // the pointer press in progress

canvas.addEventListener("pointerdown", (event) => {
  canvas.setPointerCapture(event.pointerId);
  const item = itemAt(event.offsetX, event.offsetY);
  press = {
    startX: event.offsetX,
    startY: event.offsetY,
    cameraX: camera.x,
    cameraY: camera.y,
    item,
    node: isEdge(item) ? null : item,
    dragged: false,
  };
});

canvas.addEventListener("pointermove", (event) => {
  if (!press) {
    const item = itemAt(event.offsetX, event.offsetY);
    if (item !== state.hovered) {
      state.hovered = item;
      canvas.classList.toggle("point", Boolean(item));
      requestDraw();
    }
    return;
  }
  const dx = event.offsetX - press.startX;
  const dy = event.offsetY - press.startY;
  if (Math.abs(dx) + Math.abs(dy) > 3) press.dragged = true;
  if (!press.dragged) return;
  cameraMove = null;
  canvas.classList.add("drag");
  if (press.node) {
    // Dragging a node moves it and lets the rest of the layout follow.
    [press.node.x, press.node.y] = toWorld(event.offsetX, event.offsetY);
    press.node.held = true;
    heat = Math.max(heat, 0.12);
  } else {
    camera.x = press.cameraX + dx;
    camera.y = press.cameraY + dy;
  }
  requestDraw();
});

canvas.addEventListener("pointerup", () => {
  if (!press) return;
  canvas.classList.remove("drag");
  if (press.node) press.node.held = false;
  if (!press.dragged) graphEvents.onSelect(press.item || null);
  press = null;
});

canvas.addEventListener("pointerleave", () => {
  if (!state.hovered) return;
  state.hovered = null;
  requestDraw();
});

canvas.addEventListener("dblclick", (event) => {
  const item = itemAt(event.offsetX, event.offsetY);
  if (item && !isEdge(item)) graphEvents.onOpenNeighbourhood(item);
});

canvas.addEventListener(
  "wheel",
  (event) => {
    event.preventDefault();
    const speed = event.ctrlKey ? 0.012 : 0.0016; // ctrlKey is set for a trackpad pinch
    zoomAt(event.offsetX, event.offsetY, Math.exp(-event.deltaY * speed));
  },
  { passive: false },
);

$("zin").onclick = () => zoomAt(width / 2, height / 2, 1.35);
$("zout").onclick = () => zoomAt(width / 2, height / 2, 1 / 1.35);
$("zfit").onclick = () => fitView();

/** Lay the graph out and start drawing. Called once, after the first applyFilters(). */
function startGraph() {
  readColors();
  resizeCanvas();
  placeNodes();
  // Settle most of the layout before the first frame so the graph does not fly in.
  const warmup = Math.min(260, 60000 / Math.max(NODES.length, 1) + 40);
  for (let i = 0; i < warmup; i++) stepLayout();
  fitView(null, 70, false);
  new ResizeObserver(resizeCanvas).observe(canvas);
  requestAnimationFrame(frame);
}
