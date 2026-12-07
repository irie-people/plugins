// Close the Instagram Chrome profile over CDP (Browser.close). The listener
// starts the profile headless, with no window, when it isn't running (after a
// reboot, say); a sign-in needs it windowed, through `irie away`, so the
// sign-in card closes the headless one first. A headless one still answering
// 15 s after Browser.close gets SIGTERM, and only when the command line of
// the process on the port has --headless and this port (Browser.close can
// leave one up for minutes; SIGTERM ends it in seconds).
// A windowed one is never signalled.
// usage: node igclose.mjs PORT [--if-headless]
// Prints "not running", "windowed: left open" (with --if-headless), or
// "closed ..." once the port stops answering; exits 1 if it still answers.
import { execFileSync } from "node:child_process";

const port = process.argv[2] || "9335";
const onlyHeadless = process.argv.includes("--if-headless");
const version = async (ms) => (await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(ms) })).json();
// true once the port stops answering, asked every 500 ms
const gone = async (tries) => {
  for (let i = 0; i < tries; i++) {
    await new Promise((r) => setTimeout(r, 500));
    try {
      await version(1000);
    } catch {
      return true;
    }
  }
  return false;
};
// the pid listening on the port, when its command line is that headless browser
const headlessPid = () => {
  try {
    const pid = execFileSync("/usr/sbin/lsof", ["-nP", "-t", `-iTCP:${port}`, "-sTCP:LISTEN"], { encoding: "utf8" }).trim().split("\n")[0];
    const cmd = execFileSync("/bin/ps", ["-o", "command=", "-p", pid], { encoding: "utf8" });
    return /\s--headless(=\S*)?(\s|$)/.test(cmd) && cmd.includes(`--remote-debugging-port=${port}`) ? Number(pid) : 0;
  } catch {
    return 0;
  }
};

let v;
try {
  v = await version(5000);
} catch {
  console.log("not running");
  process.exit(0);
}
const headless = /Headless/i.test(`${v.Browser || ""} ${v["User-Agent"] || ""}`);
if (onlyHeadless && !headless) {
  console.log("windowed: left open");
  process.exit(0);
}
const ws = new WebSocket(v.webSocketDebuggerUrl);
await new Promise((ok, bad) => { ws.onopen = ok; ws.onerror = bad; });
ws.send(JSON.stringify({ id: 1, method: "Browser.close" }));
if (await gone(30)) {
  console.log(headless ? "closed (it was headless)" : "closed");
  process.exit(0);
}
const pid = headless ? headlessPid() : 0;
if (pid) {
  process.kill(pid, "SIGTERM");
  if (await gone(40)) {
    console.log(`closed with SIGTERM to ${pid} (it was headless; Browser.close left it up)`);
    process.exit(0);
  }
  console.log(`still answering 20 s after SIGTERM to ${pid}`);
  process.exit(1);
}
console.log("still answering after 15 s");
process.exit(1);
