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
  colors.grid = cssVar("--line-2");
  colors.kinds = Array.from({ length: 8 }, (_, i) => cssVar(`--k${i}`));
}

const kindColor = (kind) => colors.kinds[kindSlot(kind)];
const toneColor = (tone) => (tone === "ok" ? colors.edge : colors[tone]);

// ---------- Flat or deep ----------
// The graph is laid out flat (2D) or in depth (3D). `amount` eases between the two, so the
// graph tilts into depth and flattens back instead of jumping.

const space = { on: false, amount: 0, yaw: 0.55, pitch: -0.32 };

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

/** Give every node without a place one. Nodes that already have a place keep it. */
function placeNodes() {
  const fresh = NODES.filter((node) => !node.placed);
  if (fresh.length === NODES.length) {
    // Start-up: a spiral, so the simulation starts without overlaps.
    const spread = Math.sqrt(NODES.length) * 34 + 40;
    NODES.forEach((node, i) => {
      const angle = i * 2.399963; // the golden angle
      const distance = spread * Math.sqrt((i + 0.5) / NODES.length);
      node.x = Math.cos(angle) * distance;
      node.y = Math.sin(angle) * distance;
      node.z = Math.sin(i * 1.7) * spread * 0.4; // used only in 3D
    });
  } else {
    // A node a correction brought in: next to a neighbour that is already placed.
    for (const node of fresh) {
      const anchor = neighboursOf(node).find((other) => other.placed) || { x: 0, y: 0, z: 0 };
      node.x = anchor.x + (Math.random() - 0.5) * 60;
      node.y = anchor.y + (Math.random() - 0.5) * 60;
      node.z = anchor.z + (Math.random() - 0.5) * 60;
    }
  }
  for (const node of fresh) node.placed = true;
}

/** Let the layout move again for a moment, after nodes or edges changed. */
const reheat = (amount) => (heat = Math.max(heat, amount));

function repel(a, b) {
  let dx = a.x - b.x;
  let dy = a.y - b.y;
  const dz = space.on ? a.z - b.z : 0; // a flat layout ignores depth
  let distanceSquared = dx * dx + dy * dy + dz * dz;
  if (distanceSquared > REPULSION_RANGE * REPULSION_RANGE) return;
  if (distanceSquared < 1) {
    dx = Math.random() - 0.5;
    dy = Math.random() - 0.5;
    distanceSquared = 1;
  }
  const force = (REPULSION * heat) / distanceSquared;
  a.vx += dx * force;
  a.vy += dy * force;
  a.vz += dz * force;
  b.vx -= dx * force;
  b.vy -= dy * force;
  b.vz -= dz * force;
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
    const dz = space.on ? target.z - source.z : 0;
    const distance = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1;
    const rest = LINK_LENGTH + nodeRadius(source) + nodeRadius(target);
    const force = ((distance - rest) / distance) * heat * LINK_STRENGTH;
    // The end with fewer edges moves more.
    const sourceShare = target.degree / (source.degree + target.degree);
    source.vx += dx * force * sourceShare;
    source.vy += dy * force * sourceShare;
    source.vz += dz * force * sourceShare;
    target.vx -= dx * force * (1 - sourceShare);
    target.vy -= dy * force * (1 - sourceShare);
    target.vz -= dz * force * (1 - sourceShare);
  }
}

function moveNodes() {
  for (const node of NODES) {
    const gravity = (node.degree ? GRAVITY : GRAVITY_UNLINKED) * heat;
    node.vx -= node.x * gravity;
    node.vy -= node.y * gravity;
    node.vz -= node.z * gravity;
    if (node.held) {
      node.vx = node.vy = node.vz = 0;
      continue;
    }
    node.vx *= FRICTION;
    node.vy *= FRICTION;
    node.vz *= space.on ? FRICTION : 0; // depth is kept while flat, for the next time in 3D
    node.x += node.vx;
    node.y += node.vy;
    node.z += node.vz;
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
const MIN_SCALE = 0.08;
let width = 0;
let height = 0;
let pixelRatio = 1;
let cameraMove = null; // a function(now) that advances a running camera animation
let refitWhenSettled = false; // fit the view once more when the layout has come to rest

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
const toScreen = (x, y) => [x * camera.scale + camera.x, y * camera.scale + camera.y];

function moveCameraTo(goal, animate = true, duration = 420) {
  if (!animate || calm) {
    Object.assign(camera, goal);
    cameraMove = null;
    requestDraw();
    return;
  }
  const from = { ...camera };
  const started = performance.now();
  cameraMove = (now) => {
    const t = Math.min(1, (now - started) / duration);
    const progress = 1 - Math.pow(1 - t, 3);
    for (const key of ["scale", "x", "y"]) camera[key] = from[key] + (goal[key] - from[key]) * progress;
    requestDraw();
    if (t >= 1) cameraMove = null;
  };
}

// ---------- Projection ----------
// Everything is drawn and picked at a node's `sx`, `sy`: where it lands on the camera's plane.
// Flat, that is its own `x`, `y`. In 3D the graph is turned about its middle and seen in
// perspective: `k` is how much nearer things grow and `fog` how much farther things dim.

/** The opposite of the turn in project(): a move on the screen as a move in the graph. */
function turnBack(x, y, z) {
  const [yaw, pitch] = [space.yaw * space.amount, space.pitch * space.amount];
  const depth = -y * Math.sin(pitch) + z * Math.cos(pitch);
  return [
    x * Math.cos(yaw) - depth * Math.sin(yaw),
    y * Math.cos(pitch) + z * Math.sin(pitch),
    x * Math.sin(yaw) + depth * Math.cos(yaw),
  ];
}

function project(amount = space.amount) {
  if (!amount) {
    for (const node of NODES) {
      node.sx = node.x;
      node.sy = node.y;
      node.k = node.fog = 1;
      node.depth = 0;
    }
    return;
  }
  let reach = 1; // how far the farthest node is from the middle
  for (const node of NODES) reach = Math.max(reach, Math.hypot(node.x, node.y, node.z));
  const eye = reach * 2.4 + 300; // how far the viewer stands from the middle of the graph
  // Turn the graph by the yaw, then by the pitch.
  const [yaw, pitch] = [space.yaw * amount, space.pitch * amount];
  const [sinYaw, cosYaw, sinPitch, cosPitch] = [Math.sin(yaw), Math.cos(yaw), Math.sin(pitch), Math.cos(pitch)];
  for (const node of NODES) {
    const z = node.z * amount;
    const back = -node.x * sinYaw + z * cosYaw;
    const depth = node.y * sinPitch + back * cosPitch;
    node.depth = depth; // toward the viewer is positive
    node.k = eye / (eye - depth);
    node.sx = (node.x * cosYaw + z * sinYaw) * node.k;
    node.sy = (node.y * cosPitch - back * sinPitch) * node.k;
    node.fog = 1 - 0.5 * amount * (0.5 - depth / (2 * reach));
  }
}

const drawnRadius = (node) => nodeRadius(node) * node.k;
/** The node the pointer is on and the selected one are drawn a little larger. */
const isActive = (node) => node === state.selected || node === state.hovered;
const poppedRadius = (node) => drawnRadius(node) * (1 + 0.14 * node.pop);

/** Switch between the flat and the deep graph. */
function setSpace(on) {
  space.on = on;
  reheat(0.5); // the layout differs: flat, nodes must not overlap, and deep they spread out
  fitView();
  refitWhenSettled = true;
}

/** How much of the canvas width the detail panel leaves free. */
const freeWidth = () => width - ($("detail").classList.contains("open") ? 390 : 0);

/** Bring the given nodes (or everything visible) into view. */
function fitView(nodes, padding = 70, animate = true) {
  const targets = nodes && nodes.length ? nodes : visibleNodes;
  if (!targets.length) return;
  refitWhenSettled = false; // this fit is the newer wish
  project(space.on ? 1 : 0); // where things will be once a switch of 2D and 3D has finished
  const xs = targets.map((node) => node.sx);
  const ys = targets.map((node) => node.sy);
  const [left, right] = [Math.min(...xs), Math.max(...xs)];
  const [top, bottom] = [Math.min(...ys), Math.max(...ys)];
  const maxScale = targets.length < 3 ? 1.25 : 2.2;
  // Never below the smallest zoom: on a small window the room left can be zero or less.
  const scale = Math.max(
    MIN_SCALE,
    Math.min(
      maxScale,
      (freeWidth() - padding * 2) / Math.max(right - left, 60),
      (height - padding * 2) / Math.max(bottom - top, 60),
    ),
  );
  moveCameraTo(
    {
      scale,
      x: freeWidth() / 2 - ((left + right) / 2) * scale,
      y: height / 2 - ((top + bottom) / 2) * scale,
    },
    animate,
  );
}

/** Whether all the given nodes are on the part of the canvas the detail panel leaves free. */
function inView(nodes) {
  const right = freeWidth();
  project();
  return nodes.every((node) => {
    const [x, y] = toScreen(node.sx, node.sy);
    return x > 20 && x < right - 20 && y > 20 && y < height - 20;
  });
}

function zoomAt(px, py, factor) {
  cameraMove = null;
  refitWhenSettled = false;
  const scale = Math.min(6, Math.max(MIN_SCALE, camera.scale * factor));
  camera.x = px - (px - camera.x) * (scale / camera.scale);
  camera.y = py - (py - camera.y) * (scale / camera.scale);
  camera.scale = scale;
  requestDraw();
}

// ---------- Motion ----------
// Brightness, size and appearance of nodes and edges ease toward where they should be instead
// of jumping. While anything is still on its way, `moving` keeps the frames coming.

const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
let clock = 0; // time of the frame being drawn, in ms
let frameSeconds = 0; // time since the frame before
let moving = false;
const ripples = []; // rings that spread once from an item when it is picked
const RIPPLE_MS = 620;
const FLOW_MS = 1700; // one trip of the dot that shows which way a relationship points

function eased(value, target, speed) {
  if (calm) return target;
  const next = value + (target - value) * Math.min(1, frameSeconds * speed);
  if (Math.abs(target - next) < 0.004) return target;
  moving = true;
  return next;
}

function ripple(item) {
  if (calm || !item) return;
  ripples.push({ item, start: performance.now() });
  requestDraw();
}

/** Ease every node and edge one frame toward how the current focus wants it shown. */
function stepMotion(focus) {
  space.amount = eased(space.amount, space.on ? 1 : 0, 4.5);
  for (const node of visibleNodes) {
    const waiting = clock < (node.appearAt || 0);
    if (waiting) moving = true;
    node.shown = eased(node.shown, waiting ? 0 : 1, 7);
    node.lit = eased(node.lit, !focus || focus.nodes.has(node) ? 1 : 0, 12);
    node.pop = eased(node.pop, isActive(node) ? 1 : 0, 14);
  }
  for (const edge of visibleEdges) {
    edge.lit = eased(edge.lit, !focus || focus.edges.has(edge) ? 1 : 0, 12);
  }
}

// ---------- Drawing ----------

function circlePath(x, y, radius) {
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, Math.PI * 2);
}

/** A faint grid of dots that moves with the camera, so panning and zooming can be felt. */
function drawBackdrop() {
  let gap = 28 * camera.scale;
  while (gap < 22) gap *= 2;
  while (gap > 44) gap /= 2;
  const fine = (gap - 22) / 22; // 0 just after the grid got denser, 1 just before it thins out
  ctx.fillStyle = colors.grid;
  const flat = 1 - 0.65 * space.amount; // a flat grid behind a deep graph is kept faint
  const dots = (step, alpha) => {
    ctx.globalAlpha = alpha * flat;
    const startX = ((camera.x % step) + step) % step;
    const startY = ((camera.y % step) + step) % step;
    for (let x = startX; x < width; x += step) {
      for (let y = startY; y < height; y += step) ctx.fillRect(x - 0.6, y - 0.6, 1.2, 1.2);
    }
  };
  dots(gap, 0.5 * fine);
  dots(gap * 2, 0.5 * (1 - fine));
  ctx.globalAlpha = 1;
}

/** The nodes and edges that stay bright, or null when nothing is singled out. */
function highlighted() {
  const item = state.hovered || state.selected;
  if (isEdge(item)) {
    return { nodes: new Set([item.source, item.target]), edges: new Set([item]) };
  }
  if (item) {
    const edges = new Set(edgesOf(item).filter((edge) => visibleEdgeSet.has(edge)));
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
  const dx = target.sx - source.sx;
  const dy = target.sy - source.sy;
  const length = Math.sqrt(dx * dx + dy * dy) || 1;
  // Bend to the same side whichever way the edge points, so lanes do not cross.
  const side = source.index < target.index ? 1 : -1;
  const bend = edge.lane * 26 * side;
  return {
    x: (source.sx + target.sx) / 2 + (-dy / length) * bend,
    y: (source.sy + target.sy) / 2 + (dx / length) * bend,
  };
}

const pointOnCurve = (edge, control, t) => ({
  x: (1 - t) ** 2 * edge.source.sx + 2 * (1 - t) * t * control.x + t ** 2 * edge.target.sx,
  y: (1 - t) ** 2 * edge.source.sy + 2 * (1 - t) * t * control.y + t ** 2 * edge.target.sy,
});

const DASHES = { warn: [6, 4], info: [2, 4] };

function drawEdge(edge, focus) {
  const scale = camera.scale;
  const tone = edge.tone;
  const inFocus = Boolean(focus && focus.edges.has(edge));
  const control = controlPoint(edge);
  const color = toneColor(tone);
  const bright = tone === "ok" && !inFocus ? 0.6 : 0.95;
  const shown = Math.min(edge.source.shown, edge.target.shown);
  const near = (edge.source.k + edge.target.k) / 2;
  const fog = (edge.source.fog + edge.target.fog) / 2;

  ctx.globalAlpha = (0.07 + (bright - 0.07) * edge.lit) * shown * fog;
  ctx.strokeStyle = ctx.fillStyle = color;
  ctx.lineWidth = ((inFocus ? 1.9 : tone === "ok" ? 1.1 : 1.5) / Math.sqrt(scale)) * near;
  const dash = DASHES[tone];
  if (dash) ctx.setLineDash(dash.map((length) => length / scale));
  ctx.beginPath();
  ctx.moveTo(edge.source.sx, edge.source.sy);
  ctx.quadraticCurveTo(control.x, control.y, edge.target.sx, edge.target.sy);
  ctx.stroke();
  if (dash) ctx.setLineDash([]);

  // Arrowhead, stopping at the rim of the target node.
  const dx = edge.target.sx - control.x;
  const dy = edge.target.sy - control.y;
  const length = Math.sqrt(dx * dx + dy * dy) || 1;
  const [ux, uy] = [dx / length, dy / length];
  const rim = drawnRadius(edge.target) + 2;
  const [tipX, tipY] = [edge.target.sx - ux * rim, edge.target.sy - uy * rim];
  const size = Math.max(5, 7 / Math.sqrt(scale)) * edge.target.k;
  ctx.beginPath();
  ctx.moveTo(tipX, tipY);
  ctx.lineTo(tipX - ux * size - uy * size * 0.5, tipY - uy * size + ux * size * 0.5);
  ctx.lineTo(tipX - ux * size + uy * size * 0.5, tipY - uy * size - ux * size * 0.5);
  ctx.closePath();
  ctx.fill();
}

/** A dot that travels along the edges in focus, from the source to the target. */
function drawFlow(focus) {
  if (calm || !focus || !focus.edges.size || focus.edges.size > 60) return;
  moving = true;
  const radius = 2.4 / Math.sqrt(camera.scale);
  for (const edge of visibleEdges) {
    if (!focus.edges.has(edge)) continue;
    const trip = (clock / FLOW_MS + edge.index * 0.137) % 1;
    const point = pointOnCurve(edge, controlPoint(edge), 0.12 + trip * 0.76);
    ctx.globalAlpha = Math.sin(trip * Math.PI) * edge.lit;
    ctx.fillStyle = edge.tone === "ok" ? colors.accent : toneColor(edge.tone);
    circlePath(point.x, point.y, radius);
    ctx.fill();
  }
}

function drawRipples() {
  for (let i = ripples.length - 1; i >= 0; i--) {
    const { item, start } = ripples[i];
    const t = (clock - start) / RIPPLE_MS;
    if (t >= 1) {
      ripples.splice(i, 1);
      continue;
    }
    moving = true;
    const at = isEdge(item) ? pointOnCurve(item, controlPoint(item), 0.5) : { x: item.sx, y: item.sy };
    const from = isEdge(item) ? 4 : drawnRadius(item) + 3;
    const spread = 1 - Math.pow(1 - t, 3);
    ctx.globalAlpha = (1 - t) * 0.55;
    ctx.strokeStyle = colors.accent;
    ctx.lineWidth = 1.6 / Math.sqrt(camera.scale);
    circlePath(at.x, at.y, from + spread * 30);
    ctx.stroke();
  }
}

/** Whether a point of the graph is on the canvas, or within a label's reach of it. */
function onScreen(x, y) {
  const margin = 80;
  const [px, py] = toScreen(x, y);
  return px > -margin && px < width + margin && py > -margin && py < height + margin;
}

function drawEdgeLabel(edge, size) {
  const scale = camera.scale;
  const middle = pointOnCurve(edge, controlPoint(edge), 0.5);
  if (!onScreen(middle.x, middle.y)) return;
  const text = edge.factuality === "negated" ? `≠ ${edge.predicate}` : edge.predicate;
  const tone = edge.tone;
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
  const size = (10.5 / Math.max(camera.scale, 0.8)) * Math.min(camera.scale, 1.25);
  ctx.font = `600 ${size}px ui-sans-serif, system-ui, sans-serif`;
  for (const edge of visibleEdges) {
    const show = focus ? focus.edges.has(edge) && !crowded : camera.scale > 1.25;
    if (show) drawEdgeLabel(edge, size);
  }
}

const SHADED_LIMIT = 600; // above this many nodes they are drawn flat, to keep frames quick

/** A soft light from the upper left, so a node reads as a small bead rather than a flat disc. */
function shade(node, radius) {
  const light = ctx.createRadialGradient(
    node.sx - radius * 0.38, node.sy - radius * 0.42, radius * 0.05, node.sx, node.sy, radius,
  );
  light.addColorStop(0, "rgba(255,255,255,.42)");
  light.addColorStop(0.55, "rgba(255,255,255,.06)");
  light.addColorStop(1, "rgba(0,0,0,.14)");
  ctx.fillStyle = light;
  ctx.fill();
}

/** The glow around a node the pointer is on or that is selected. */
function drawHalo(node, radius, color, alpha) {
  const reach = radius * 2 + 6;
  const glow = ctx.createRadialGradient(node.sx, node.sy, radius * 0.6, node.sx, node.sy, reach);
  glow.addColorStop(0, color);
  glow.addColorStop(1, "rgba(0,0,0,0)");
  ctx.globalAlpha = alpha * 0.3 * node.pop;
  ctx.fillStyle = glow;
  circlePath(node.sx, node.sy, reach);
  ctx.fill();
}

function drawNode(node) {
  const thin = Math.sqrt(camera.scale);
  const radius = poppedRadius(node) * (0.5 + 0.5 * node.shown);
  const color = kindColor(kindOf(node));
  // A node in focus stays bright however far back it is.
  const fog = node.pop > 0 ? 1 : node.fog;
  const alpha = (0.12 + 0.88 * node.lit) * node.shown * fog;
  const circle = (r) => circlePath(node.sx, node.sy, r);

  if (node.pop > 0) drawHalo(node, radius, color, alpha);
  ctx.globalAlpha = alpha;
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
    if (visibleNodes.length <= SHADED_LIMIT) shade(node, radius);
    ctx.strokeStyle = colors.bg;
    ctx.lineWidth = 1.5;
  }
  ctx.stroke();
  if (node.pop > 0) {
    ctx.globalAlpha = alpha * node.pop;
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
  // Stay about 11px on screen when zoomed out and grow a little when zoomed in.
  const size = (scale < 0.75 ? 11 : Math.min(13.5, 11 + (scale - 0.75) * 4)) / scale;
  const taken = []; // boxes of the names already drawn

  ctx.font = `600 ${size}px "Pretendard", -apple-system, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.lineJoin = "round";
  ctx.globalAlpha = 1;

  // Active nodes first, then the nearest (in 3D), then the best connected, so those win when
  // names would overlap.
  const depthBand = (node) => Math.round(node.depth / 40);
  nodes.sort((a, b) => isActive(b) - isActive(a) || depthBand(b) - depthBand(a) || b.degree - a.degree);
  for (const node of nodes) {
    const text = node.name.length > 26 ? `${node.name.slice(0, 25)}…` : node.name;
    const half = ctx.measureText(text).width / 2;
    const top = node.sy + poppedRadius(node) + 4 / scale + 3 * node.pop;
    const box = [node.sx - half, top, node.sx + half, top + size * 1.2];
    const overlaps = taken.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1]);
    if (overlaps && !isActive(node)) continue;
    taken.push(box);
    ctx.globalAlpha = isActive(node) ? 1 : node.fog;
    ctx.strokeStyle = colors.bg; // an outline in the background colour keeps the name readable
    ctx.lineWidth = 3.5 / scale;
    ctx.strokeText(text, node.sx, top);
    ctx.fillStyle = isActive(node) ? colors.accent : colors.text;
    ctx.fillText(text, node.sx, top);
  }
}

function drawGraph() {
  ctx.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
  ctx.clearRect(0, 0, width, height);
  drawBackdrop();
  ctx.translate(camera.x, camera.y);
  ctx.scale(camera.scale, camera.scale);

  const focus = highlighted();
  moving = false;
  stepMotion(focus);
  project();
  for (const edge of visibleEdges) drawEdge(edge, focus);
  drawFlow(focus);
  drawEdgeLabels(focus);

  const threshold = labelThreshold();
  const named = [];
  // In 3D the farthest nodes are drawn first, so nearer ones cover them.
  const backToFront = space.amount ? [...visibleNodes].sort((a, b) => a.depth - b.depth) : visibleNodes;
  for (const node of backToFront) {
    drawNode(node);
    if (node.shown < 0.6) continue; // its name comes once the node itself is there
    const inSmallFocus = focus && focus.nodes.has(node) && focus.nodes.size <= 80;
    const wellConnected = !focus && node.degree >= threshold;
    const wanted = inSmallFocus || wellConnected || isActive(node);
    if (wanted && onScreen(node.sx, node.sy)) named.push(node);
  }
  drawNodeLabels(named);
  drawRipples();
  ctx.globalAlpha = 1;
}

function frame(now) {
  frameSeconds = Math.min(0.05, (now - clock) / 1000);
  clock = now;
  if (cameraMove) cameraMove(now);
  if (heat > SETTLED) {
    stepLayout();
    requestDraw();
  } else if (refitWhenSettled) {
    fitView();
  }
  if (needsDraw && state.view === "graph") {
    needsDraw = false;
    drawGraph();
    if (moving) requestDraw();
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
    const distance = Math.hypot(node.sx - x, node.sy - y) - drawnRadius(node);
    if (distance >= 5 / camera.scale) continue;
    // In 3D, of the nodes the pointer is on, the one in front is the one that is seen.
    const rank = space.amount && distance <= 0 ? -1e6 - node.depth : distance;
    if (rank < bestDistance) {
      best = node;
      bestDistance = rank;
    }
  }
  if (best) return best;
  bestDistance = Infinity;
  const reach = 6 / camera.scale;
  for (const edge of visibleEdges) {
    const control = controlPoint(edge);
    // The curve stays inside the box around its two ends and its control point.
    const { source, target } = edge;
    if (
      x < Math.min(source.sx, control.x, target.sx) - reach || x > Math.max(source.sx, control.x, target.sx) + reach ||
      y < Math.min(source.sy, control.y, target.sy) - reach || y > Math.max(source.sy, control.y, target.sy) + reach
    ) continue;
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
  if (event.button !== 0) return; // a right click opens the browser's menu and never comes up
  canvas.setPointerCapture(event.pointerId);
  refitWhenSettled = false; // the user took the camera
  const item = itemAt(event.offsetX, event.offsetY);
  press = {
    startX: event.offsetX,
    startY: event.offsetY,
    lastX: event.offsetX,
    lastY: event.offsetY,
    item,
    node: isEdge(item) ? null : item, // the node being dragged, if the press is on one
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
  // Everything follows the move since the last event, so Shift can be pressed mid-drag.
  const stepX = event.offsetX - press.lastX;
  const stepY = event.offsetY - press.lastY;
  if (press.node) {
    // Dragging a node moves it across the screen and lets the rest of the layout follow.
    const node = press.node;
    const perPixel = 1 / (camera.scale * node.k);
    const move = turnBack(stepX * perPixel, stepY * perPixel, 0);
    node.x += move[0];
    node.y += move[1];
    if (space.on) node.z += move[2];
    node.held = true;
    reheat(0.12);
  } else if (space.on && !event.shiftKey) {
    // 3D: dragging the background turns the graph. Shift and drag moves it instead.
    space.yaw += stepX * 0.006;
    space.pitch = Math.max(-1.45, Math.min(1.45, space.pitch - stepY * 0.006));
  } else {
    camera.x += stepX;
    camera.y += stepY;
  }
  press.lastX = event.offsetX;
  press.lastY = event.offsetY;
  requestDraw();
});

/** End the press in progress. A click (no drag) selects what was pressed. */
function endPress(select) {
  if (!press) return;
  canvas.classList.remove("drag");
  if (press.node) press.node.held = false;
  if (select && !press.dragged) graphEvents.onSelect(press.item || null);
  press = null;
}

canvas.addEventListener("pointerup", () => endPress(true));
canvas.addEventListener("pointercancel", () => endPress(false));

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
  playEntrance();
  refitWhenSettled = heat > SETTLED; // a large graph is still moving after the warm-up
  new ResizeObserver(resizeCanvas).observe(canvas);
  requestAnimationFrame(frame);
}

/** The first look: nodes come in from the middle outward while the camera eases closer. */
function playEntrance() {
  if (calm) return;
  const now = performance.now();
  const reach = Math.max(...NODES.map((node) => Math.hypot(node.x, node.y)), 1);
  for (const node of NODES) node.appearAt = now + 80 + (Math.hypot(node.x, node.y) / reach) * 520;
  const settled = { ...camera };
  const back = 0.9; // start a little farther away, about the middle of the canvas
  moveCameraTo(
    {
      scale: settled.scale * back,
      x: width / 2 - (width / 2 - settled.x) * back,
      y: height / 2 - (height / 2 - settled.y) * back,
    },
    false,
  );
  moveCameraTo(settled, true, 900);
}
