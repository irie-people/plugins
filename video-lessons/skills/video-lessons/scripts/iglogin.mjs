// Get the Instagram login form ready in the separate Chrome profile, so you
// only type the password: opens the login page in a background tab if
// none is open, puts USERNAME in the first box and the cursor in the password
// box. Never types a password and never brings the window to the front.
// usage: node iglogin.mjs PORT USERNAME
// Prints "ready: ..." or what the page says instead (an error, a checkpoint).
const [port = "9335", user] = process.argv.slice(2);
if (!user) {
  console.error("usage: node iglogin.mjs PORT USERNAME");
  process.exit(2);
}
const LOGIN = "https://www.instagram.com/accounts/login/";
const USER = 'input[name="email"],input[name="username"]';
const PASS = 'input[name="pass"],input[name="password"]';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const v = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
const ws = new WebSocket(v.webSocketDebuggerUrl);
await new Promise((ok, bad) => { ws.onopen = ok; ws.onerror = bad; });
let id = 0;
const pend = {};
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; }
};
let sessionId;
const call = (method, params = {}) => new Promise((ok) => {
  const i = ++id; pend[i] = ok;
  ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) }));
});
const js = async (expression) =>
  (await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result?.result?.value;

const ts = await call("Target.getTargets");
const pages = (ts.result?.targetInfos || []).filter((t) => t.type === "page");
let target = pages.find((t) => t.url.startsWith("https://www.instagram.com/"));
let targetId = target?.targetId;
if (!targetId) {
  targetId = (await call("Target.createTarget", { url: LOGIN, background: true })).result.targetId;
}
sessionId = (await call("Target.attachToTarget", { targetId, flatten: true })).result.sessionId;

if (!String(await js("location.href")).startsWith(LOGIN)) {
  await call("Page.navigate", { url: LOGIN });
  await sleep(1500);
}
let ready = false;
for (let i = 0; i < 40 && !ready; i++) {
  ready = await js(`!!document.querySelector(${JSON.stringify(USER)}) && !!document.querySelector(${JSON.stringify(PASS)})`);
  if (!ready) await sleep(500);
}
if (!ready) {
  const text = String(await js("document.body ? document.body.innerText : ''")).replace(/\s+/g, " ");
  console.log("no login form; the page says:", text.slice(0, 300));
  ws.close();
  process.exit(1);
}
await js(`(() => { const e = document.querySelector(${JSON.stringify(USER)}); e.focus(); e.select(); })()`);
await call("Input.insertText", { text: user });
await js(`document.querySelector(${JSON.stringify(PASS)}).focus()`);
const got = await js(`document.querySelector(${JSON.stringify(USER)}).value`);
const err = String(await js("document.body.innerText")).match(/[^\n]*(incorrect|try again|wrong)[^\n]*/i);
console.log(got === user ? `ready: ${user} filled in, cursor in the password box` : `filled "${got}" (expected ${user})`);
if (err) console.log("the page also says:", err[0]);
ws.close();
process.exit(got === user ? 0 : 1);
