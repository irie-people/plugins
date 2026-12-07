// A drawing's JSON made ready for the editor. Agents may give elements in
// short (Excalidraw's element skeletons: a type, a place, a label, an arrow's
// start and end) or a Mermaid diagram; the page draws them in full, so the
// drawing saves as Excalidraw itself would save it.
//
// Text is measured as it is drawn in full, so that waits for its font: the
// editor opens first with what is already in full, and draws the rest once
// its fonts are in.

import { FONT_FAMILY, convertToExcalidrawElements, restore } from "@excalidraw/excalidraw";

/** Whether an element is in full, as Excalidraw saves one. */
export const isFull = (e) =>
  !!e && typeof e === "object" && typeof e.id === "string" && typeof e.seed === "number" && typeof e.version === "number";

/** The box round some elements, or null for none. */
export function boundsOf(elements) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const e of elements) {
    if (!e || e.isDeleted) continue;
    const xs = [e.x || 0, (e.x || 0) + (e.width || 0)];
    const ys = [e.y || 0, (e.y || 0) + (e.height || 0)];
    if (Array.isArray(e.points)) {
      for (const p of e.points) {
        if (Array.isArray(p)) {
          xs.push((e.x || 0) + (p[0] || 0));
          ys.push((e.y || 0) + (p[1] || 0));
        }
      }
    }
    x0 = Math.min(x0, ...xs);
    y0 = Math.min(y0, ...ys);
    x1 = Math.max(x1, ...xs);
    y1 = Math.max(y1, ...ys);
  }
  return x0 === Infinity ? null : { x0, y0, x1, y1 };
}

/** A drawing's JSON split: what is in full, restored as Excalidraw restores
 *  a file, and what waits to be drawn in full. */
export function readScene(data, localAppState = null) {
  const raw = Array.isArray(data?.elements) ? data.elements.filter((e) => e && typeof e === "object") : [];
  const full = raw.filter(isFull);
  const short = raw.filter((e) => !isFull(e) && typeof e.type === "string");
  let diagrams = [];
  if (typeof data?.mermaid === "string") diagrams = [data.mermaid];
  else if (Array.isArray(data?.mermaid)) diagrams = data.mermaid.filter((d) => typeof d === "string" && d.trim());
  const files = data?.files && typeof data.files === "object" ? data.files : {};
  const restored = restore({ elements: full, appState: data?.appState ?? {}, files }, localAppState, null, {
    refreshDimensions: false,
    repairBindings: true,
  });
  return {
    elements: restored.elements,
    appState: restored.appState,
    files: restored.files,
    pending: short.length || diagrams.length ? { short, diagrams } : null,
  };
}

const familyName = Object.fromEntries(Object.entries(FONT_FAMILY).map(([name, n]) => [n, name]));

/** Loads the fonts the elements given in short will be measured in. */
async function fontsFor(short, diagrams) {
  const want = new Map();
  const add = (family, text) => {
    const name = familyName[family] ?? "Excalifont";
    want.set(name, (want.get(name) ?? "") + (text ?? ""));
  };
  for (const s of short) {
    add(s.fontFamily, s.text);
    if (s.label) add(s.label.fontFamily ?? s.fontFamily, s.label.text);
  }
  for (const d of diagrams) add(undefined, d);
  await Promise.all(
    [...want].map(([name, text]) => document.fonts.load(`20px "${name}"`, text.slice(0, 2000) || "Aa").catch(() => [])),
  );
}

let made = 0;
const freshId = () => `agent-${Date.now().toString(36)}-${(made++).toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

/** Where a line from a shape's centre toward a point leaves the shape, a
 *  little way out, as Excalidraw leaves a gap. */
function edgeToward(shape, toward) {
  const w = shape.width || 0, h = shape.height || 0;
  const cx = shape.x + w / 2, cy = shape.y + h / 2;
  const dx = toward.x - cx, dy = toward.y - cy;
  if (dx === 0 && dy === 0) return { x: cx, y: cy };
  const rx = w / 2 || 1, ry = h / 2 || 1;
  let k;
  if (shape.type === "ellipse") k = 1 / Math.hypot(dx / rx, dy / ry);
  else if (shape.type === "diamond") k = 1 / (Math.abs(dx) / rx + Math.abs(dy) / ry);
  else k = Math.min(dx ? rx / Math.abs(dx) : Infinity, dy ? ry / Math.abs(dy) : Infinity);
  const gap = 6 / Math.hypot(dx, dy);
  return { x: cx + dx * (k + gap), y: cy + dy * (k + gap) };
}

const centre = (e) => ({ x: e.x + (e.width || 0) / 2, y: e.y + (e.height || 0) / 2 });

/** Elements given in short, drawn in full. An arrow's start or end named by
 *  id, of an element in this batch or already in the drawing, is drawn from
 *  edge to edge here: Excalidraw's conversion sees only its own batch and
 *  keeps the arrow's length as given. */
function drawShort(short, full) {
  const ends = [];
  const binds = [];
  const given = short.map((s) => {
    if (s.type !== "arrow" && s.type !== "line") return s;
    const start = typeof s.start?.id === "string" ? s.start.id : null;
    const end = typeof s.end?.id === "string" ? s.end.id : null;
    if (!start && !end) return s;
    const copy = { ...s, id: typeof s.id === "string" ? s.id : freshId() };
    if (start) delete copy.start;
    if (end) delete copy.end;
    ends.push({ id: copy.id, start, end });
    return copy;
  });
  const drawn = convertToExcalidrawElements(given, { regenerateIds: false });
  const byId = new Map([...full, ...drawn].map((e) => [e.id, e]));
  for (const { id, start, end } of ends) {
    const i = drawn.findIndex((e) => e.id === id);
    if (i < 0) continue;
    const arrow = drawn[i];
    const pts = Array.isArray(arrow.points) && arrow.points.length ? arrow.points : [[0, 0], [100, 0]];
    const last = pts[pts.length - 1];
    let a = { x: arrow.x, y: arrow.y };
    let b = { x: arrow.x + last[0], y: arrow.y + last[1] };
    const from = start ? byId.get(start) : null;
    const to = end ? byId.get(end) : null;
    if (from) a = edgeToward(from, to ? centre(to) : b);
    if (to) b = edgeToward(to, from ? centre(from) : a);
    const next = { ...arrow, x: a.x, y: a.y, points: [[0, 0], [b.x - a.x, b.y - a.y]], width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) };
    if (from) next.startBinding = { elementId: from.id, focus: 0, gap: 6 };
    if (to) next.endBinding = { elementId: to.id, focus: 0, gap: 6 };
    drawn[i] = next;
    if (from) binds.push({ shape: from.id, arrow: id });
    if (to) binds.push({ shape: to.id, arrow: id });
    // Its label sits at its middle.
    const j = drawn.findIndex((e) => e.type === "text" && e.containerId === id);
    if (j >= 0) {
      const t = drawn[j];
      drawn[j] = { ...t, x: (a.x + b.x) / 2 - (t.width || 0) / 2, y: (a.y + b.y) / 2 - (t.height || 0) / 2 };
    }
  }
  return { drawn, binds };
}

/** Each shape an arrow now starts or ends at lists the arrow, as Excalidraw
 *  needs to move the arrow with the shape. A shape already in the drawing
 *  takes a new version, so the change saves and merges as an edit. */
function listArrows(elements, binds) {
  const want = new Map();
  for (const { shape, arrow } of binds) want.set(shape, [...(want.get(shape) ?? []), arrow]);
  return elements.map((e) => {
    const arrows = want.get(e.id);
    if (!arrows) return e;
    const have = Array.isArray(e.boundElements) ? e.boundElements : [];
    const more = [...new Set(arrows)].filter((id) => !have.some((b) => b?.id === id)).map((id) => ({ id, type: "arrow" }));
    if (!more.length) return e;
    return {
      ...e,
      boundElements: [...have, ...more],
      version: (e.version ?? 1) + 1,
      versionNonce: Math.floor(Math.random() * 2 ** 31),
      updated: Date.now(),
    };
  });
}

/** What waits in a drawing, drawn in full beside what is there: elements
 *  given in short where they say, Mermaid diagrams to the right of the
 *  rest. Notes say what couldn't be drawn; nothing is dropped. */
export async function drawPending(pending, existing) {
  const { short, diagrams } = pending;
  await fontsFor(short, diagrams);
  const notes = [];
  let files = {};
  let drawn = [];
  let binds = [];
  if (short.length) {
    try {
      ({ drawn, binds } = drawShort(short, existing));
    } catch (err) {
      notes.push(`${short.length} element(s) given in short didn't draw: ${err?.message ?? err}`);
    }
  }
  if (diagrams.length) {
    const { parseMermaidToExcalidraw } = await import("@excalidraw/mermaid-to-excalidraw");
    for (const diagram of diagrams) {
      let els;
      try {
        // As Excalidraw's own Mermaid import: again with ' for " if the first try fails.
        const out = await parseMermaidToExcalidraw(diagram).catch(() => parseMermaidToExcalidraw(diagram.replace(/"/g, "'")));
        els = convertToExcalidrawElements(out.elements, { regenerateIds: true });
        if (out.files) files = { ...files, ...out.files };
      } catch (err) {
        // Keep the diagram's words in the drawing, so nothing is lost.
        notes.push(`A Mermaid diagram didn't draw: ${err?.message ?? err}`);
        els = convertToExcalidrawElements(
          [{ type: "text", x: 0, y: 0, text: `Mermaid that didn't draw:\n${diagram}`, fontSize: 16, strokeColor: "#c92a2a" }],
          { regenerateIds: true },
        );
      }
      const there = boundsOf([...existing, ...drawn]);
      const b = boundsOf(els);
      if (there && b) {
        const dx = there.x1 + 120 - b.x0;
        const dy = there.y0 - b.y0;
        els = els.map((e) => ({ ...e, x: e.x + dx, y: e.y + dy }));
      }
      drawn.push(...els);
    }
  }
  existing = listArrows(existing, binds);
  drawn = listArrows(drawn, binds);
  // Restored with what is there, so bindings between them are checked.
  const restored = restore({ elements: [...existing, ...drawn], appState: {}, files }, null, null, {
    refreshDimensions: false,
    repairBindings: true,
  });
  // Restoring leaves out elements too small to see; the drawing keeps its own.
  const back = new Set(restored.elements.map((e) => e.id));
  const kept = existing.filter((e) => !back.has(e.id));
  return { elements: [...restored.elements, ...kept], files: restored.files, notes };
}
