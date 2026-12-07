// One drawing, open in Excalidraw's editor and kept in step with its file:
// each change saves a moment later, in place of the version this page read,
// and a change made on disk (an agent's, another app's) comes into the page
// as it happens. A change on both sides at once is merged by element, the
// newer edit of each winning, as Excalidraw merges collaborators' edits.

import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import {
  CaptureUpdateAction,
  Excalidraw,
  MainMenu,
  WelcomeScreen,
  hashElementsVersion,
  reconcileElements,
  serializeAsJSON,
} from "@excalidraw/excalidraw";
import { HttpError, readFile, readLibrary, writeFile, writeLibrary } from "./api.js";
import { boundsOf, drawPending, readScene } from "./prepare.js";

/** How long after a change the page saves. */
const SAVE_AFTER = 400;

const UI = {
  canvasActions: {
    // Open would put another file's drawing in this one's place, and its
    // own save asks where: this page opens and saves its file itself.
    loadScene: false,
    saveToActiveFile: false,
    export: { saveFileToDisk: true },
    saveAsImage: true,
    toggleTheme: true,
    changeViewBackgroundColor: true,
    clearCanvas: true,
  },
};

const sigFrom = (elements, appState) => `${hashElementsVersion(elements)}:${appState?.viewBackgroundColor ?? ""}`;

function systemTheme() {
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}
function savedTheme() {
  try {
    return localStorage.getItem("excalidraw-local.theme");
  } catch {
    return null;
  }
}
function keepTheme(t) {
  try {
    localStorage.setItem("excalidraw-local.theme", t);
  } catch {
    /* a page without storage keeps the theme until it closes */
  }
}

/** Waits, a few seconds at most, for Excalidraw to hand the page its fonts,
 *  so text drawn in full here is measured in them. */
async function excalidrawFonts() {
  const end = Date.now() + 3000;
  while (Date.now() < end) {
    if ([...document.fonts].some((f) => f.family.replace(/["']/g, "") === "Excalifont")) return;
    await new Promise((r) => setTimeout(r, 100));
  }
}

/** How the drawing stands with its file, for the chip. */
function makeStatus() {
  let state = { word: "Opening…", tone: "quiet", detail: "" };
  const subs = new Set();
  return {
    get: () => state,
    set(word, tone = "quiet", detail = "") {
      if (state.word === word && state.tone === tone && state.detail === detail) return;
      state = { word, tone, detail };
      subs.forEach((f) => f());
    },
    subscribe(f) {
      subs.add(f);
      return () => subs.delete(f);
    },
  };
}

/** What keeps the page and the file in step. */
function makeSync(path, status) {
  const k = {
    api: null,
    version: null, // the file's version this page has
    savedSig: null, // the scene as last saved or read
    pending: null, // what came in short, for drawing once the fonts are in
    ready: false,
    timer: 0,
    saving: false,
    pulling: false,
    again: false,
    pullAfter: false,
  };
  k.sig = () => sigFrom(k.api.getSceneElementsIncludingDeleted(), k.api.getAppState());
  k.dirty = () => k.ready && !!k.api && k.sig() !== k.savedSig;
  k.schedule = (ms = SAVE_AFTER) => {
    clearTimeout(k.timer);
    k.timer = setTimeout(() => k.save(), ms);
  };
  k.toast = (message) => k.api?.setToast({ message, closable: true, duration: 8000 });
  k.addFiles = (files) => {
    const have = k.api.getFiles();
    const fresh = Object.values(files || {}).filter((f) => f && f.id && !have[f.id]);
    if (fresh.length) k.api.addFiles(fresh);
  };

  /** Draws in full what the file gave in short, once the fonts are in. */
  k.drawPending = async () => {
    const pending = k.pending;
    k.pending = null;
    if (!pending || !k.api) return;
    status.set("Drawing…");
    await excalidrawFonts();
    const out = await drawPending(pending, k.api.getSceneElementsIncludingDeleted());
    k.addFiles(out.files);
    k.api.updateScene({ elements: out.elements, captureUpdate: CaptureUpdateAction.IMMEDIATELY });
    out.notes.forEach(k.toast);
    k.schedule(0);
  };

  k.save = async () => {
    if (!k.ready || !k.api) return;
    if (k.saving || k.pulling) {
      k.again = true;
      return;
    }
    const sig = k.sig();
    if (sig === k.savedSig) {
      status.set("Saved");
      return;
    }
    k.saving = true;
    status.set("Saving…");
    try {
      const api = k.api;
      const text = serializeAsJSON(api.getSceneElements(), api.getAppState(), api.getFiles(), "local");
      const r = await writeFile(path, text, k.version);
      if (r.conflict) {
        // The file changed on disk since: take that in, then save again.
        k.saving = false;
        await k.pull();
        k.again = true;
        return;
      }
      k.version = r.version;
      k.savedSig = sig;
      status.set(k.sig() === sig ? "Saved" : "Unsaved");
    } catch (e) {
      status.set("Not saved", "bad", `${e.message} Trying again in a few seconds.`);
      clearTimeout(k.timer);
      k.timer = setTimeout(() => k.save(), 4000);
    } finally {
      k.saving = false;
      if (k.pullAfter) {
        k.pullAfter = false;
        await k.pull();
      }
      if (k.again) {
        k.again = false;
        k.schedule(0);
      }
    }
  };

  /** Takes in what the file holds now: in place of the page's drawing when
   *  the page has nothing unsaved, else merged with it. */
  k.pull = async () => {
    if (!k.ready || !k.api || k.pulling) return;
    if (k.saving) {
      // After the save in flight, which may itself be the change.
      k.pullAfter = true;
      return;
    }
    k.pulling = true;
    try {
      const file = await readFile(path);
      if (file.version === k.version) return;
      const api = k.api;
      const p = readScene(JSON.parse(file.text), api.getAppState());
      let remote = p.elements;
      let notes = [];
      k.addFiles(p.files);
      if (p.pending) {
        await excalidrawFonts();
        const out = await drawPending(p.pending, remote);
        remote = out.elements;
        notes = out.notes;
        k.addFiles(out.files);
      }
      const clean = k.sig() === k.savedSig;
      const elements = clean ? remote : reconcileElements(api.getSceneElementsIncludingDeleted(), remote, api.getAppState());
      const appState = clean && p.appState?.viewBackgroundColor ? { viewBackgroundColor: p.appState.viewBackgroundColor } : undefined;
      // Undoable, so a change that came from disk goes with ⌘Z.
      api.updateScene({ elements, appState, captureUpdate: CaptureUpdateAction.IMMEDIATELY });
      k.version = file.version;
      if (clean && !p.pending) {
        k.savedSig = k.sig();
        status.set("Saved", "quiet", "Took in a change made on disk.");
      } else {
        k.schedule(0);
      }
      notes.forEach(k.toast);
    } catch (e) {
      if (e instanceof HttpError && e.status === 404) {
        k.version = "none";
        status.set("Gone from disk", "warn", "The file isn't there any more: a change here saves it again.");
      } else {
        status.set("Not up to date", "warn", e.message);
      }
    } finally {
      k.pulling = false;
    }
  };
  return k;
}

function Chip({ status, name, onSave }) {
  const st = useSyncExternalStore(status.subscribe, status.get);
  return (
    <button
      type="button"
      className={`xl-chip xl-${st.tone}`}
      title={st.detail ? `${name}: ${st.word}. ${st.detail}` : `${name}: ${st.word}. Click or ⌘S to save now.`}
      aria-label={`${name}: ${st.word}`}
      onClick={onSave}
    >
      <span className="xl-dot" aria-hidden="true" />
      <span className="xl-name">{name}</span>
      <span className="xl-word">{st.word}</span>
    </button>
  );
}

const listIcon = (
  <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" aria-hidden="true">
    <path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01" />
  </svg>
);

export default function Editor({ path }) {
  const name = useMemo(() => (path.split("/").pop() || "Drawing").replace(/\.excalidraw$/i, ""), [path]);
  const status = useMemo(makeStatus, [path]);
  const k = useMemo(() => makeSync(path, status), [path, status]);
  const [initial, setInitial] = useState(null);
  const [failure, setFailure] = useState(null);

  useEffect(() => {
    document.title = `${name} · Excalidraw`;
  }, [name]);

  // Read the drawing: what is in full opens now, what came in short is
  // drawn once the editor has its fonts.
  useEffect(() => {
    let gone = false;
    (async () => {
      const [file, libraryItems] = await Promise.all([readFile(path), readLibrary().catch(() => [])]);
      let data;
      try {
        data = JSON.parse(file.text);
      } catch (e) {
        throw new Error(`${name} isn't a drawing's JSON: ${e.message}`);
      }
      if (data?.type !== "excalidraw") throw new Error(`${name} isn't an Excalidraw drawing.`);
      const p = readScene(data);
      if (gone) return;
      k.version = file.version;
      k.savedSig = sigFrom(p.elements, p.appState);
      k.pending = p.pending;
      const theme = savedTheme() ?? systemTheme();
      setInitial({
        elements: p.elements,
        appState: { ...p.appState, theme },
        files: p.files,
        libraryItems,
        scrollToContent: true,
      });
      status.set(p.pending ? "Drawing…" : "Saved");
    })().catch((e) => {
      if (!gone) setFailure(e);
    });
    return () => {
      gone = true;
    };
  }, [path, name, k, status]);

  const onApi = useCallback(
    (api) => {
      k.api = api;
      if (!api || !initial) return;
      // Let the editor take in its first scene before comparing with it.
      setTimeout(() => {
        k.ready = true;
        // A drawing bigger than the view opens zoomed out to show it whole.
        const b = boundsOf(initial.elements);
        if (b && (b.x1 - b.x0 > innerWidth * 0.95 || b.y1 - b.y0 > innerHeight * 0.85)) {
          api.scrollToContent(undefined, { fitToViewport: true, viewportZoomFactor: 0.9, animate: false });
        }
        if (k.pending) k.drawPending();
        else if (k.dirty()) k.schedule(0);
      }, 300);
    },
    [k, initial],
  );

  const onChange = useCallback(
    (elements, appState) => {
      if (appState?.theme && appState.theme !== savedTheme()) keepTheme(appState.theme);
      if (!k.ready) return;
      if (sigFrom(elements, appState) === k.savedSig) return;
      status.set("Unsaved");
      k.schedule();
    },
    [k, status],
  );

  const onLibraryChange = useMemo(() => {
    let t = 0;
    return (items) => {
      clearTimeout(t);
      t = setTimeout(() => writeLibrary(items).catch((e) => k.toast(`The library didn't save: ${e.message}`)), 800);
    };
  }, [k]);

  // A change on disk comes in as it happens.
  useEffect(() => {
    if (!initial) return;
    const es = new EventSource(`/api/events?path=${encodeURIComponent(path)}`);
    es.addEventListener("version", (ev) => {
      if (status.get().word === "Offline") status.set(k.dirty() ? "Unsaved" : "Saved");
      if (ev.data !== k.version) {
        if (k.ready) k.pull();
        else setTimeout(() => k.pull(), 800);
      }
    });
    es.onerror = () => {
      if (es.readyState !== EventSource.OPEN) {
        status.set("Offline", "warn", "The server isn't answering: changes stay here and save once it is back.");
      }
    };
    return () => es.close();
  }, [initial, path, k, status]);

  // ⌘S saves now; so does leaving the page.
  useEffect(() => {
    const onKey = (e) => {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        e.stopImmediatePropagation();
        k.schedule(0);
      }
    };
    const onHide = () => {
      if (!k.dirty()) return;
      const api = k.api;
      const text = serializeAsJSON(api.getSceneElements(), api.getAppState(), api.getFiles(), "local");
      // A request that outlives the page carries at most 64 KB.
      if (text.length < 60000) writeFile(path, text, k.version, true).catch(() => {});
    };
    const onVisible = () => {
      if (document.visibilityState === "hidden" && k.dirty()) k.schedule(0);
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("pagehide", onHide);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("pagehide", onHide);
      document.removeEventListener("visibilitychange", onVisible);
      clearTimeout(k.timer);
    };
  }, [path, k]);

  const renderTopRight = useCallback(() => <Chip status={status} name={name} onSave={() => k.schedule(0)} />, [status, name, k]);

  if (failure) {
    return (
      <main className="xl-home">
        <h1>Can’t open this drawing</h1>
        <p className="xl-error">{String(failure?.message ?? failure)}</p>
        <p>
          <a href="/">All drawings</a>
        </p>
      </main>
    );
  }
  if (!initial) return <div className="xl-opening">Opening {name}…</div>;
  return (
    <div className="xl-editor">
      <Excalidraw
        excalidrawAPI={onApi}
        initialData={initial}
        onChange={onChange}
        onLibraryChange={onLibraryChange}
        name={name}
        UIOptions={UI}
        renderTopRightUI={renderTopRight}
        autoFocus
      >
        <MainMenu>
          <MainMenu.Item onSelect={() => (location.href = "/")} icon={listIcon}>
            All drawings
          </MainMenu.Item>
          <MainMenu.Separator />
          <MainMenu.DefaultItems.SaveAsImage />
          <MainMenu.DefaultItems.Export />
          <MainMenu.DefaultItems.SearchMenu />
          <MainMenu.DefaultItems.Help />
          <MainMenu.DefaultItems.ClearCanvas />
          <MainMenu.Separator />
          <MainMenu.DefaultItems.ToggleTheme />
          <MainMenu.DefaultItems.ChangeCanvasBackground />
        </MainMenu>
        <WelcomeScreen>
          <WelcomeScreen.Hints.MenuHint />
          <WelcomeScreen.Hints.ToolbarHint />
          <WelcomeScreen.Hints.HelpHint />
        </WelcomeScreen>
      </Excalidraw>
    </div>
  );
}
