// Read Instagram cookies from the dedicated Chrome profile over CDP.
// usage: node igcookies.mjs PORT [--export cookies.txt] [--wait SECONDS]
// Prints "signed-in" once a sessionid cookie exists, else "signed-out".
// Works with no window open: it reads through a background about:blank tab.
import { writeFileSync } from "node:fs";

const port = process.argv[2] || "9335";
const exportAt = process.argv.indexOf("--export");
const waitAt = process.argv.indexOf("--wait");
const waitSecs = waitAt > 0 ? Number(process.argv[waitAt + 1]) : 0;

async function cookies() {
  const v = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  const ws = new WebSocket(v.webSocketDebuggerUrl);
  await new Promise((ok, bad) => { ws.onopen = ok; ws.onerror = bad; });
  let id = 0;
  const pend = {};
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; }
  };
  const call = (method, params = {}, sessionId) => new Promise((ok) => {
    const i = ++id; pend[i] = ok;
    ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
  try {
    const ts = await call("Target.getTargets");
    let page = (ts.result?.targetInfos || []).find((t) => t.type === "page");
    let targetId = page?.targetId;
    if (!targetId) {
      const t = await call("Target.createTarget", { url: "about:blank", background: true });
      targetId = t.result.targetId;
    }
    const a = await call("Target.attachToTarget", { targetId, flatten: true });
    const c = await call("Network.getCookies", { urls: ["https://www.instagram.com/"] }, a.result.sessionId);
    if (!c.result) throw new Error(JSON.stringify(c.error));
    return c.result.cookies;
  } finally {
    ws.close();
  }
}

const deadline = Date.now() + waitSecs * 1000;
// A Chrome that stops answering (a dialog, a window being moved, a sleep)
// would hang the look, and the fetch behind it, for as long as it lasts: a
// fetch that should fail at once could take most of an hour. 20 s is a look's most.
const ASK_MS = 20000;
const answered = (p) => Promise.race([p, new Promise((_, bad) =>
  setTimeout(() => bad(new Error(`the Chrome profile on port ${port} didn't answer in ${ASK_MS / 1000} s`)), ASK_MS).unref())]);

for (;;) {
  let cs = [];
  try { cs = await answered(cookies()); } catch (e) { if (!waitSecs) { console.error(String(e.message || e)); process.exit(3); } }
  const signedIn = cs.some((c) => c.name === "sessionid" && c.value);
  if (signedIn || Date.now() >= deadline) {
    console.log(signedIn ? "signed-in" : "signed-out");
    if (signedIn && exportAt > 0) {
      const lines = ["# Netscape HTTP Cookie File"];
      for (const c of cs) {
        const dom = c.domain.startsWith(".") ? c.domain : "." + c.domain;
        const exp = c.expires > 0 ? Math.floor(c.expires) : 0;
        lines.push([dom, "TRUE", c.path, c.secure ? "TRUE" : "FALSE", exp, c.name, c.value].join("\t"));
      }
      writeFileSync(process.argv[exportAt + 1], lines.join("\n") + "\n", { mode: 0o600 });
    }
    process.exit(signedIn ? 0 : 3);
  }
  await new Promise((r) => setTimeout(r, 5000));
}
