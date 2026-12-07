// The drawings: those opened lately and those in the drawings folder, and a
// new one by name.

import { useEffect, useState } from "react";
import { drawingHref, listDrawings, newDrawing } from "./api.js";

function when(secs) {
  const d = new Date(secs * 1000);
  const ago = (Date.now() - d.getTime()) / 1000;
  if (ago < 60) return "just now";
  if (ago < 3600) return `${Math.round(ago / 60)} min ago`;
  if (ago < 86400) return `${Math.round(ago / 3600)} h ago`;
  if (ago < 7 * 86400) return `${Math.round(ago / 86400)} d ago`;
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
}

function Drawings({ title, items, empty }) {
  return (
    <section>
      <h2>{title}</h2>
      {items.length === 0 ? (
        <p className="xl-muted">{empty}</p>
      ) : (
        <ul className="xl-list">
          {items.map((d) => (
            <li key={d.path}>
              <a href={drawingHref(d.path)} title={d.path}>
                <span className="xl-title">{d.name}</span>
                <span className="xl-meta">
                  {d.place} · {when(d.modified)}
                </span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export default function Home() {
  const [list, setList] = useState(null);
  const [error, setError] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    document.title = "Drawings · Excalidraw";
    listDrawings().then(setList, (e) => setError(e.message));
  }, []);

  async function create(e) {
    e.preventDefault();
    const n = name.trim();
    if (!n) return;
    setBusy(true);
    setError("");
    try {
      location.href = drawingHref(await newDrawing(n));
    } catch (err) {
      setError(err.message);
      setBusy(false);
    }
  }

  return (
    <main className="xl-home">
      <header>
        <h1>Drawings</h1>
        <p className="xl-muted">Excalidraw on this Mac. Each drawing saves to its file as you draw.</p>
      </header>
      <form className="xl-new" onSubmit={create}>
        <label htmlFor="xl-name">New drawing</label>
        <div className="xl-row">
          <input id="xl-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Name" maxLength={120} autoComplete="off" />
          <button type="submit" disabled={busy || !name.trim()}>
            Create
          </button>
        </div>
        {list && <p className="xl-muted">It goes in {list.folder}.</p>}
      </form>
      {error && <p className="xl-error">{error}</p>}
      {!list && !error && <p className="xl-muted">Looking…</p>}
      {list && (
        <>
          <Drawings title="Opened lately" items={list.recent} empty="None yet: a drawing you open shows here." />
          <Drawings title={`In ${list.folder}`} items={list.files} empty="No drawings in the folder yet." />
        </>
      )}
    </main>
  );
}
