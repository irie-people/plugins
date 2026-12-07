#!/bin/sh
# igclose.mjs against stand-ins for Chrome's debugging port, in about 35 s:
# nothing running; a headless one that closes on Browser.close; a headless one
# that ignores it and gets SIGTERM; a windowed one, left open; and one whose
# command line lacks --headless, never signalled. No Chrome, no network.
set -u
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
pids=""
trap 'for p in $pids; do kill "$p" 2>/dev/null; done; rm -rf "$tmp"' EXIT
cat > "$tmp/standin.mjs" <<'JS'
// Chrome's debugging port, faked: /json/version says UA (headless or
// windowed), and the WebSocket ends the process on its first message
// (Browser.close) unless STUBBORN=1.
import http from "node:http";
import crypto from "node:crypto";
const port = Number(process.argv.find((a) => a.startsWith("--remote-debugging-port=")).split("=")[1]);
const browser = process.env.UA === "headless" ? "HeadlessChrome/157.0.0.0" : "Chrome/157.0.0.0";
const server = http.createServer((req, res) => {
  res.setHeader("content-type", "application/json");
  res.end(JSON.stringify({ Browser: browser, "User-Agent": `Mozilla/5.0 ${browser}`, webSocketDebuggerUrl: `ws://127.0.0.1:${port}/devtools/browser/stand-in` }));
});
server.on("upgrade", (req, sock) => {
  const accept = crypto.createHash("sha1").update(req.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  sock.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  sock.on("data", () => { if (process.env.STUBBORN !== "1") process.exit(0); });
  sock.on("error", () => {});
});
process.on("SIGTERM", () => process.exit(0)); // so the shell prints no "Terminated"
server.listen(port, "127.0.0.1");
JS
port=$((20000 + $$ % 20000))
while /usr/sbin/lsof -nP -iTCP:$port -sTCP:LISTEN >/dev/null 2>&1; do port=$((port + 1)); done
fail=0
pid=0
start() { # UA STUBBORN [flags...]
  ua=$1 stubborn=$2
  shift 2
  UA=$ua STUBBORN=$stubborn node "$tmp/standin.mjs" "$@" --remote-debugging-port=$port &
  pid=$!
  pids="$pids $pid"
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
    curl -s -m 1 "http://127.0.0.1:$port/json/version" >/dev/null && return 0
    sleep 0.2
  done
  echo "FAIL the stand-in didn't start"
  exit 1
}
check() { # NAME EXIT OUTPUT-START
  out=$(node "$here/igclose.mjs" $port --if-headless)
  got=$?
  case "$out" in
    "$3"*) [ $got = "$2" ] && { echo "ok   $1: $out"; return; } ;;
  esac
  echo "FAIL $1: exit $got, \"$out\" (wanted exit $2, \"$3...\")"
  fail=1
}
gone() { # NAME
  sleep 0.3
  if kill -0 $pid 2>/dev/null; then echo "FAIL $1: still running"; fail=1; else wait $pid; fi
  return 0
}
kept() { # NAME
  kill -0 $pid 2>/dev/null || { echo "FAIL $1: it was closed"; fail=1; }
  kill $pid 2>/dev/null
  wait $pid 2>/dev/null
  return 0
}

check "nothing running" 0 "not running"

start headless 0 --headless=new
check "headless, closes" 0 "closed (it was headless)"
gone "headless, closes"

start headless 1 --headless=new
check "headless, ignores Browser.close" 0 "closed with SIGTERM to $pid"
gone "headless, ignores Browser.close"

start windowed 1
check "windowed" 0 "windowed: left open"
kept "windowed"

start headless 1
check "no --headless on its command line" 1 "still answering after 15 s"
kept "no --headless on its command line"

[ $fail = 0 ] && echo "all passed" || echo "FAILED"
exit $fail
