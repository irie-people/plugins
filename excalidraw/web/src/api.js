// The server's API. Each request carries the header that marks it as this
// page's own: the server answers no other page.

const MARK = { "X-Excalidraw-Local": "1" };

export class HttpError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

async function fail(r) {
  const text = (await r.text().catch(() => "")) || r.statusText || "The server didn't answer.";
  return new HttpError(r.status, text);
}

/** A path from a header: escaped UTF-8, with + for a space. */
function headerPath(v) {
  try {
    return decodeURIComponent((v || "").replace(/\+/g, " "));
  } catch {
    return v || "";
  }
}

/** The drawing's text and its version on disk. */
export async function readFile(path) {
  const r = await fetch(`/api/file?path=${encodeURIComponent(path)}`, { headers: MARK, cache: "no-store" });
  if (!r.ok) throw await fail(r);
  return { version: r.headers.get("X-Version"), path: headerPath(r.headers.get("X-Path")) || path, text: await r.text() };
}

/** Saves the drawing in place of version base. A conflict says the file
 *  changed on disk since: read it again, take the change in, and save. */
export async function writeFile(path, text, base, keepalive = false) {
  const r = await fetch(`/api/file?path=${encodeURIComponent(path)}`, {
    method: "PUT",
    headers: { ...MARK, "Content-Type": "application/json", "X-Base-Version": base || "none" },
    body: text,
    keepalive,
  });
  if (r.status === 409) return { conflict: true, version: r.headers.get("X-Version") };
  if (!r.ok) throw await fail(r);
  return { version: r.headers.get("X-Version") };
}

export async function listDrawings() {
  const r = await fetch("/api/list", { headers: MARK, cache: "no-store" });
  if (!r.ok) throw await fail(r);
  return r.json();
}

export async function newDrawing(name) {
  const r = await fetch("/api/new", {
    method: "POST",
    headers: { ...MARK, "Content-Type": "application/json" },
    body: JSON.stringify({ name }),
  });
  if (!r.ok) throw await fail(r);
  return (await r.json()).path;
}

export async function readLibrary() {
  const r = await fetch("/api/library", { headers: MARK, cache: "no-store" });
  if (!r.ok) throw await fail(r);
  const data = await r.json();
  return Array.isArray(data?.libraryItems) ? data.libraryItems : [];
}

export async function writeLibrary(items) {
  const r = await fetch("/api/library", {
    method: "PUT",
    headers: { ...MARK, "Content-Type": "application/json" },
    body: JSON.stringify({ type: "excalidrawlib", version: 2, source: location.origin, libraryItems: items }),
  });
  if (!r.ok) throw await fail(r);
}

/** The page that opens a drawing. */
export function drawingHref(path) {
  return `/?file=${encodeURIComponent(path)}`;
}
