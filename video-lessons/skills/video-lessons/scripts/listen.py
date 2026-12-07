#!/usr/bin/env python3
"""listen.py: the video-lessons listener.

Watches what you text yourself in Messages for videos (links or files).
Each new one goes through the pipeline (process.sh: fetch, transcribe,
frames, packet), then to an Irie session of its own, which researches it,
writes its skill and writes its report in ~/Documents/Video Lessons. While
it waits it costs no tokens: a small read of Messages every `poll` seconds
(about 25 ms).

usage: listen.py [run|once|status|index|off|on|stop|retry ID...|backfill ID...|backfill --all]
  run       the loop (the default); a second copy exits at once
  once      one pass (waiting for any pipeline run it starts), then exit
  status    whether it runs, what it saw last, what waits
  index     write the reports folder's README.md and Plan.md again
  off, on   stop acting on new videos (they wait, still noticed), or go on
  stop      end the running listener; Irie starts it again within 30
            seconds while its plugin is on (`irie plugins off video-lessons`
            ends that too)
  retry     try again the videos it gave up fetching
  backfill  give videos from before the listener a report too: ids, or --all

It must run where Messages can be read: Irie runs it as a helper (the
plugin's video-lessons.toml), under Irie's tmux server, which has what
Irie.app was granted, Full Disk Access among it.
Files: state, logs and the pid in ~/.local/state/video-lessons; settings in
~/.config/video-lessons/config.json (settings.py lists them); the reports'
README.md is built from each ~/Documents/Reels/<id>/lesson.json, which its
session writes.
"""
import argparse
import datetime
import fcntl
import json
import os
import re
import signal
import sqlite3
import string
import subprocess
import sys
import time
import urllib.request

HOME = os.path.expanduser("~")
HERE = os.path.dirname(os.path.abspath(__file__))
SKILL = os.path.dirname(HERE)
REELS = os.environ.get("REELS_DIR") or os.path.join(HOME, "Documents", "Reels")
REPORTS = os.environ.get("VL_REPORTS") or os.path.join(HOME, "Documents", "Video Lessons")
RUN = os.environ.get("VL_STATE_DIR") or os.path.join(HOME, ".local", "state", "video-lessons")
INDEX = os.path.join(REELS, "index.jsonl")
STATE = os.path.join(RUN, "state.json")
STATUS = os.path.join(RUN, "status.json")  # what Irie's Helpers tab shows (write_status)
LOG = os.path.join(RUN, "listener.log")
PIPELOG = os.path.join(RUN, "pipeline.log")
PID = os.path.join(RUN, "listener.pid")
LOCK = os.path.join(RUN, "listener.lock")
OFF = os.path.join(RUN, "off")
REQUESTS = os.path.join(RUN, "requests")

sys.path.insert(0, HERE)
import find_links  # noqa: E402  the same patterns, ids and reading of Messages as process.sh
import settings  # noqa: E402  the defaults and config.json, which the other scripts read too

BACKOFF = [180, 900, 3600, 6 * 3600]  # the wait after each failed fetch; then it gives up
FRESH_REPORT = 600  # seconds: a card whose turn ends this soon after its lesson.json closes
SIGNIN_NAME = "Video lessons: Instagram sign-in"  # the card that asks you to sign in
SID = re.compile(r"^(?:[A-Za-z0-9_.-]+/)?s[0-9a-z]{8,}$")


def now():
    return time.time()


def stamp(t=None):
    return datetime.datetime.fromtimestamp(now() if t is None else t).isoformat(timespec="seconds")


def log(msg):
    os.makedirs(RUN, exist_ok=True)
    try:
        if os.path.getsize(LOG) > 1_000_000:
            os.replace(LOG, LOG + ".1")
    except OSError:
        pass
    line = f"{stamp()} {msg}\n"
    with open(LOG, "a") as f:
        f.write(line)
    if sys.stderr.isatty():
        sys.stderr.write(line)


def read_json(path, default):
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = f"{path}.{os.getpid()}.tmp"
    with open(tmp, "w") as f:
        json.dump(data, f, indent=1, sort_keys=True)
        f.write("\n")
    os.replace(tmp, path)


def write_text(path, text):
    """Write only when it changed; True when it did."""
    try:
        with open(path) as f:
            if f.read() == text:
                return False
    except OSError:
        pass
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = f"{path}.{os.getpid()}.tmp"
    with open(tmp, "w") as f:
        f.write(text)
    os.replace(tmp, path)
    return True


def config():
    return settings.load()


def index_entries():
    """The Reels index: each processed video's link, by id, in the order done."""
    out = {}
    for v in find_links.read_jsonl(INDEX):
        if isinstance(v, dict) and v.get("id"):
            out.setdefault(v["id"], v)
    return out


def top_rowid():
    con = sqlite3.connect(f"file:{find_links.DB}?mode=ro", uri=True, timeout=10)
    try:
        return con.execute("select ifnull(max(ROWID), 0) from message").fetchone()[0]
    finally:
        con.close()


def scan(after):
    """The videos in the self-threads since message ROWID `after`, and the ROWID read up to.
    The top is read first, so a message that lands between the two reads is seen again
    next time, never missed."""
    top = top_rowid()
    if top <= after:
        return [], after
    found = find_links.from_messages(argparse.Namespace(since=None, all_chats=False), after=after)
    return found, top


def alive(pid, word):
    try:
        out = subprocess.run(["ps", "-p", str(int(pid)), "-o", "command="],
                             capture_output=True, text=True, timeout=10).stdout
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return False
    return word in out


def cdp_up(port):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/version", timeout=2) as r:
            return r.status == 200
    except OSError:
        return False


def template(name):
    with open(os.path.join(SKILL, "references", name)) as f:
        return string.Template(f.read())


def video_info(d):
    for name in sorted(os.listdir(d)) if os.path.isdir(d) else []:
        if name.endswith(".info.json"):
            j = read_json(os.path.join(d, name), {})
            if isinstance(j, dict):
                return j
    return {}


def lesson(vid):
    j = read_json(os.path.join(REELS, vid, "lesson.json"), None)
    return j if isinstance(j, dict) else None


def close_verdict(state, shown, report_age, seen_done):
    """Whether the listener closes a lesson's card now: "close"; "wait", to look again on
    the next pass (every 20 s); or "keep", to leave it open for good (the listener never
    looks at that card again).

    state       the card's state in Irie: "starting", "working", "needs_you", "done",
                "idle", "exited", or another, such as "frozen"
    shown       True while the card is on your screen, in the terminal slot
    report_age  seconds since its lesson.json was written; a session writes it last, then
                ends its turn within a minute or so
    seen_done   True once an earlier pass saw its turn over, report written, and left it
                open (it was on screen then, say)

    "Report written and turn over" alone isn't enough: you may have answered a lesson
    card's question and given it more work, whose turn ended while a job of it ran in the
    background. Its report is old by then, so an old report keeps the card open.

    The rule: close once the documents are written and the planning doc is made.
    close_done asks only then: lesson.json written, and Plan.md holding its steps.
    """
    over = state in ("done", "idle", "exited")
    if state == "needs_you" or (seen_done and not over):
        return "keep"  # it asked you something, or started again after its turn: yours
    if not over or shown:
        return "wait"  # still at work, starting or frozen, or on your screen
    # A session writes lesson.json last and ends its turn a minute or so later; ten minutes
    # leaves room for a busy Mac. An older report means it went on past its lesson.
    return "close" if report_age < FRESH_REPORT else "keep"


def queued(st):
    """The videos with a packet that wait for a session: newer than the baseline (or
    backfilled), not handed off, with no lesson.json; in the order they were done."""
    base = st.get("baseline_rowid")
    out = {}
    if base is None:
        return out
    for vid, v in index_entries().items():
        if vid in st.get("handed", {}):
            continue
        try:
            newer = int(v.get("message") or 0) > base
        except (TypeError, ValueError):
            newer = False
        if not newer and vid not in st.get("backfill", []):
            continue
        if os.path.exists(os.path.join(REELS, vid, "packet.md")) and not lesson(vid):
            out[vid] = v
    return out


def tool_env():
    env = dict(os.environ)
    have = env.get("PATH", "").split(":")
    want = [os.path.join(HOME, ".local", "bin"), "/opt/homebrew/bin", "/usr/local/bin",
            "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
    env["PATH"] = ":".join(have + [p for p in want if p not in have])
    for k in [k for k in env if k.startswith(("CLAUDE", "IRIE_SESSION"))]:
        del env[k]
    return env


class Listener:
    def __init__(self):
        self.cfg = config()
        st = read_json(STATE, {})
        self.state = st if isinstance(st, dict) else {}
        for k in ("pending", "failed", "handed"):
            self.state.setdefault(k, {})
        self.state.setdefault("backfill", [])
        self.pipe = None
        self.pipe_due = []
        self.pipe_progress = (0, 0.0)
        self.live = None
        self.live_names = {}  # session id -> name, as Irie last listed them
        self.live_at = 0.0

    # ---- one pass -------------------------------------------------------
    def tick(self):
        self.cfg = config()
        self.apply_requests()
        on = not os.path.exists(OFF)
        self.look()
        self.watch_pipeline()
        if on and "baseline_rowid" in self.state:
            self.start_pipeline()
            self.hand_off()
        self.write_index()  # README.md and Plan.md first: a card closes only once its plan is in
        if on and "baseline_rowid" in self.state:
            self.close_done()
            self.signin_card()
        self.write_status(on)
        self.state["on"] = on
        self.state["tick"] = stamp()
        self.state["pid"] = os.getpid()
        write_json(STATE, self.state)

    def look(self):
        st = self.state
        try:
            if "baseline_rowid" not in st:
                top = top_rowid()
                st["baseline_rowid"] = st["last_rowid"] = top
                log(f"baseline: the videos in messages up to {top} were handled before the listener")
                return
            found, top = scan(st["last_rowid"])
        except sqlite3.Error as e:
            if now() - st.get("db_error_ts", 0) > 3600:
                log(f"can't read Messages ({e}): this process needs Full Disk Access, "
                    "which it gets from Irie.app when it runs under Irie's tmux server")
                st["db_error_ts"] = now()
            st["db_error"] = str(e)
            return
        st.pop("db_error", None)
        st["db_ok"] = stamp()
        st["last_rowid"] = top
        idx = index_entries()
        for vid in [k for k in st["pending"] if k in idx]:
            del st["pending"][vid]  # done, by a run of ours or one started by hand
        added = 0
        for v in found:
            vid = v["id"]
            if vid in idx or vid in st["pending"] or vid in st["handed"] or vid in st["failed"]:
                continue
            st["pending"][vid] = {"url": v["url"], "kind": v["kind"], "sent": v["sent"],
                                  "message": v["message"], "seen": stamp(), "tries": 0,
                                  "next": now() + self.cfg["quiet"]}
            added += 1
            log(f"new video: {vid}, sent {v['sent']}")
        if added:
            for p in st["pending"].values():
                if p["tries"] == 0:
                    p["next"] = max(p["next"], now() + self.cfg["quiet"])

    # ---- the pipeline: fetch, transcribe, frames, packet ----------------
    def start_pipeline(self):
        if self.pipe is not None:
            return
        old = self.state.get("pipeline_pid")
        if old and alive(old, "process.sh"):
            return  # a run from before the listener restarted, still going
        self.state.pop("pipeline_pid", None)
        due = sorted(k for k, p in self.state["pending"].items() if p["next"] <= now())
        if not due:
            return
        if any(self.state["pending"][k]["kind"] == "instagram" for k in due):
            self.ensure_instagram()
        os.makedirs(RUN, exist_ok=True)
        try:
            if os.path.getsize(PIPELOG) > 5_000_000:
                os.replace(PIPELOG, PIPELOG + ".1")
        except OSError:
            pass
        with open(PIPELOG, "a") as out:
            out.write(f"\n== {stamp()} for {', '.join(due)}\n")
            out.flush()
            self.pipe = subprocess.Popen(["nice", "-n", "10"] + list(self.cfg["pipeline"]),
                                         stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                                         start_new_session=True, env=tool_env())
        self.pipe_due = due
        self.pipe_progress = (len(index_entries()), now())
        self.state["pipeline_pid"] = self.pipe.pid
        self.state["pipeline_started"] = stamp()
        log(f"pipeline started (pid {self.pipe.pid}) for {len(due)} new video(s)")

    def watch_pipeline(self):
        if self.pipe is None:
            return
        rc = self.pipe.poll()
        n = len(index_entries())
        if rc is None:
            if n > self.pipe_progress[0]:
                self.pipe_progress = (n, now())
            elif now() - self.pipe_progress[1] > self.cfg["stall_minutes"] * 60:
                log(f"pipeline: nothing done in {self.cfg['stall_minutes']} minutes; stopping it")
                try:
                    os.killpg(self.pipe.pid, signal.SIGTERM)
                except OSError:
                    pass
                self.pipe_progress = (n, now())
            return
        self.pipe = None
        self.state.pop("pipeline_pid", None)
        idx = index_entries()
        signin = rc == 3
        for vid in list(self.state["pending"]):
            p = self.state["pending"][vid]
            if vid in idx:
                del self.state["pending"][vid]
                continue
            if vid not in self.pipe_due:
                continue
            if signin and p["kind"] == "instagram":
                p["next"] = now() + 900  # process.sh skips them while signed out; the others were tried
                p["why"] = "Instagram needs a sign-in"
                continue
            p["tries"] += 1
            if p["tries"] > len(BACKOFF):
                p["why"] = f"gave up after {p['tries']} tries (exit {rc}); see {PIPELOG}"
                self.state["failed"][vid] = p
                del self.state["pending"][vid]
                log(f"gave up on {vid}: {p['why']}")
            else:
                p["next"] = now() + BACKOFF[p["tries"] - 1]
                p["why"] = f"try {p['tries']} failed (exit {rc})"
        if signin:
            self.state.setdefault("signin_needed", stamp())
        elif any(k.startswith("instagram-") for k in self.pipe_due):
            self.state.pop("signin_needed", None)
        log(f"pipeline ended (exit {rc}); {len(self.state['pending'])} still to fetch")

    def ensure_instagram(self):
        port = self.cfg["ig_port"]
        if cdp_up(port):
            return True
        # Headless: the fetch only reads the profile's cookies, so no window is
        # needed, and none can land where you work. A window opens only for a
        # sign-in, from the sign-in card, which closes this headless one first
        # (igclose.mjs) and opens the window through `irie away`.
        log("Instagram's Chrome profile isn't running: starting it headless, with no window, to read its cookies")
        cmd = [self.cfg["chrome"], "--headless=new", f"--user-data-dir={self.cfg['ig_profile']}",
               f"--remote-debugging-port={port}", "--no-first-run", "--no-default-browser-check", "about:blank"]
        try:
            subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, start_new_session=True, env=tool_env())
        except OSError as e:
            log(f"couldn't start it: {e}")
            return False
        for _ in range(int(self.cfg.get("ig_wait", 60)) // 2):
            time.sleep(2)
            if cdp_up(port):
                return True
        log("it isn't answering yet; the fetch will say whether it's signed in")
        return False

    # ---- sessions -------------------------------------------------------
    def spawn(self, name, brief):
        """Start an Irie session on brief in the space the config names, which Irie makes when
        none has the name. An Irie without `ctl spawn --space` (before 1.10) refuses the flag:
        the session then goes in a group of the first space instead, so they still stay
        together, and the log and `status` say so until a spawn lands in the space again. A
        silent fallback would hide that the sessions aren't where the settings put them."""
        space, group = self.cfg.get("space") or "", self.cfg.get("group") or ""
        where = (["--space", space] if space else []) + (["--group", group] if group else [])
        sid, err, no_space = self.run_spawn(name, brief, where)
        if no_space and space:
            fallback = group or "Video lessons"
            log(f"Irie refused --space, so {name} goes in the {fallback!r} group of the first space, not {space!r}")
            self.state["space_refused"] = stamp()
            sid, err, _ = self.run_spawn(name, brief, ["--group", fallback])
        elif sid and space:
            self.state.pop("space_refused", None)
        return sid, err

    def run_spawn(self, name, brief, where):
        """(session id, what went wrong, whether this irie has no --space)."""
        cmd = [self.cfg["irie"], "ctl", "spawn", "--cwd", self.cfg["cwd"], "--name", name] + where
        prof = (self.cfg.get("profile") or "").lstrip("+")
        if prof:
            cmd.append("+" + prof)
        cmd.append("-")
        try:
            p = subprocess.run(cmd, input=brief, capture_output=True, text=True, timeout=180, env=tool_env())
        except (OSError, subprocess.TimeoutExpired) as e:
            return None, str(e), False
        sid = next((w for w in reversed(p.stdout.split()) if SID.match(w)), None)
        if p.returncode != 0 or not sid:
            out = (p.stderr or "") + (p.stdout or "")
            return None, out.strip()[-400:] or f"exit {p.returncode}", "not defined: -space" in out
        return sid, None, False

    def live_sessions(self):
        """Session id -> state, from Irie, at most once a minute; None when Irie doesn't answer."""
        if now() - self.live_at < 60:
            return self.live
        self.live_at = now()
        try:
            p = subprocess.run([self.cfg["irie"], "ctl", "list", "--json"], capture_output=True,
                               text=True, timeout=30, env=tool_env())
            d = json.loads(p.stdout)
            rows = d.get("sessions") or []
            self.live = {s.get("id"): s.get("state") for s in rows}
            self.live_names = {s.get("id"): s.get("name") or "" for s in rows}
            self.live_shown = {s.get("id") for s in rows if s.get("shown")}
        except (OSError, ValueError, AttributeError, subprocess.TimeoutExpired):
            self.live = None
        return self.live

    def at_work(self):
        """The handed-off videos whose session is still on them: no lesson.json yet."""
        out = {}
        live = None
        for vid, h in self.state["handed"].items():
            if h.get("kind") != "lesson" or lesson(vid) or h.get("by") == "someone else":
                continue
            if now() - h.get("at_ts", 0) > self.cfg["stuck_hours"] * 3600:
                continue
            if live is None:
                live = self.live_sessions() or {}
            if self.live is not None and h["session"] not in live and now() - h.get("at_ts", 0) > 180:
                continue  # closed without a report: listed under "Not done yet"
            out[vid] = live.get(h["session"], "?")
        return out

    def close_done(self):
        """Close each lesson's card once its lesson is through (config close_done): its
        lesson.json written, with its plan, and Plan.md holding it. close_verdict decides, from
        what Irie says of the card and how old its report is. A card it keeps, and one you
        reopen, the listener never closes."""
        if not self.cfg.get("close_done", True):
            return
        planned = set(self.state.get("planned") or [])
        due = [(vid, h) for vid, h in self.state["handed"].items()
               if h.get("kind") == "lesson" and h.get("by") != "someone else"
               and not h.get("closed") and lesson(vid) and vid in planned]
        if not due:
            return
        self.live_at = 0  # a fresh look: a card closed on a stale state could be at work again
        live = self.live_sessions()
        if live is None:
            return
        for vid, h in due:
            sid = h["session"]
            state = live.get(sid)
            if state is None:
                h["closed"] = "before"  # closed already, by you or by Irie
                continue
            try:
                age = now() - os.path.getmtime(os.path.join(REELS, vid, "lesson.json"))
            except OSError:
                continue
            name = self.live_names.get(sid, "")
            verdict = close_verdict(state, sid in self.live_shown, age, bool(h.get("seen_done")))
            if verdict == "keep":
                h["closed"] = "kept"
                log(f"left {sid} ({name}) open for good: {state}, its report {int(age // 60)} min old")
            elif verdict == "close":
                try:
                    p = subprocess.run([self.cfg["irie"], "ctl", "close", sid], capture_output=True,
                                       text=True, timeout=30, env=tool_env())
                except (OSError, subprocess.TimeoutExpired) as e:
                    log(f"couldn't close {sid}: {e}")
                    continue
                if p.returncode != 0:
                    log(f"couldn't close {sid}: {((p.stderr or '') + (p.stdout or '')).strip()[-200:]}")
                    continue
                h["closed"] = stamp()
                log(f"closed {sid} ({name}): its report and plan are written")
            elif state in ("done", "idle", "exited"):
                h["seen_done"] = True  # its turn was over and it stayed open: on screen, say

    def hand_off(self):
        st = self.state
        running = len(self.at_work())
        day = sum(1 for h in st["handed"].values()
                  if h.get("kind") == "lesson" and now() - h.get("at_ts", 0) < 86400 and h.get("by") != "someone else")
        for vid, v in queued(st).items():
            if running >= self.cfg["max_sessions"] or day >= self.cfg["per_day"]:
                break
            d = os.path.join(REELS, vid)
            claim = read_json(os.path.join(d, "handoff.json"), None)
            if isinstance(claim, dict) and claim.get("session"):
                claim["by"] = "someone else"
                st["handed"][vid] = claim
                continue
            if self.spawn_lesson(vid, v, d):
                running += 1
                day += 1

    def spawn_lesson(self, vid, v, d):
        info = video_info(d)
        creator = info.get("uploader") or info.get("channel") or info.get("uploader_id") or ""
        sent = (v.get("sent") or stamp())[:10]
        if creator:
            headline, name = f"Video lesson: {creator}'s video, sent {sent}", f"Video lesson: {creator}"
        else:  # a file texted from the phone: no caption or creator until the session looks
            creator = "unknown"
            headline, name = f"Video lesson: a video file you texted, sent {sent}", "Video lesson: a texted file"
        report_dir = os.path.join(REPORTS, sent[:7])
        os.makedirs(report_dir, exist_ok=True)
        brief = template("lesson-brief.md").safe_substitute(
            headline=headline, id=vid, url=v.get("url", ""), creator=creator, sent=sent, reel_dir=d,
            report_dir=report_dir, reports=REPORTS, skill_dir=SKILL, skills_dir=self.cfg["skills_dir"])
        write_text(os.path.join(d, "brief.md"), brief)
        sid, err = self.spawn(name, brief)
        if not sid:
            if now() - self.state.get("spawn_error_ts", 0) > 900:
                log(f"couldn't start a session for {vid}: {err}")
                self.state["spawn_error_ts"] = now()
            self.state["spawn_error"] = err
            return None
        self.state.pop("spawn_error", None)
        if self.live is not None:
            self.live[sid] = "starting"
        h = {"session": sid, "name": name, "at": stamp(), "at_ts": now(), "kind": "lesson",
             "report_dir": report_dir}
        write_json(os.path.join(d, "handoff.json"), h)
        self.state["handed"][vid] = h
        log(f"handed {vid} to session {sid} ({name})")
        return sid

    def signin_card(self):
        st = self.state
        if not st.get("signin_needed"):
            return
        if not any(p["kind"] == "instagram" for p in st["pending"].values()):
            return
        if now() - st.get("signin_card_ts", 0) < 86400:
            return
        # One card at a time: an open one still waits on you, and a new one
        # each day only crowds the sidebar.
        # Irie numbers a second of a name ("…sign-in-2"), so the start matches it.
        if self.live_sessions() is None or any(n.startswith(SIGNIN_NAME) for n in self.live_names.values()):
            return
        chrome = self.cfg["chrome"]
        app = chrome[:chrome.find(".app/") + 4] if ".app/" in chrome else chrome  # what open -a takes
        brief = template("signin-brief.md").safe_substitute(
            skill_dir=SKILL, port=self.cfg["ig_port"], profile=self.cfg["ig_profile"],
            irie=self.cfg["irie"], waiting=len(st["pending"]), chrome_app=app,
            account=self.cfg.get("ig_account") or "none set")
        st["signin_card_ts"] = now()
        sid, err = self.spawn(SIGNIN_NAME, brief)
        log(f"Instagram sign-in card: {sid or err}")

    # ---- asks from the command line --------------------------------------
    def apply_requests(self):
        if not os.path.isdir(REQUESTS):
            return
        for name in sorted(os.listdir(REQUESTS)):
            path = os.path.join(REQUESTS, name)
            r = read_json(path, None)
            try:
                os.remove(path)
            except OSError:
                pass
            if isinstance(r, dict):
                self.apply(r.get("op"), r.get("ids") or [])

    def apply(self, op, ids):
        st = self.state
        if op == "backfill":
            idx = index_entries()
            want = list(idx) if ids == ["--all"] else ids
            add = [i for i in want if i in idx and i not in st["handed"] and not lesson(i) and i not in st["backfill"]]
            st["backfill"] += add
            log(f"backfill: {len(add)} earlier video(s) will get reports: {', '.join(add) or 'none'}")
        elif op == "retry":
            for vid in (list(st["failed"]) if not ids else ids):
                p = st["failed"].pop(vid, None)
                if p:
                    p.update(tries=0, next=now(), why="retrying")
                    st["pending"][vid] = p
                    log(f"retry: {vid}")

    # ---- the status Irie's Helpers tab shows --------------------------------
    def write_status(self, on):
        """STATUS: how the listener stands, in the shape of an Irie helper's status file
        (DESIGN §4.17): a state, a line, and items for what it works on, newest
        lessons after, each a session to show or a report to open."""
        st = self.state
        at_work = self.at_work() if st["handed"] else {}
        items = []
        for vid, p in sorted(st["pending"].items(), key=lambda kv: kv[1].get("sent") or ""):
            items.append({"title": f"A video sent {day(p.get('sent'))}", "state": "working",
                          "detail": "Getting it ready: fetch, transcript, frames" + (f" ({p['why']})" if p.get("why") else "")})
        for vid, v in queued(st).items():
            items.append({"title": f"A video sent {day(v.get('sent'))}", "state": "waiting",
                          "detail": "Ready; waits for a free session"})
        for vid, state in sorted(at_work.items(), key=lambda kv: st["handed"][kv[0]].get("at") or ""):
            h = st["handed"][vid]
            items.append({"title": h.get("name") or vid, "state": "needs_you" if state == "needs_you" else "working",
                          "detail": f"With a session since {h['at'][11:16]}" + (": it waits on you" if state == "needs_you" else ""),
                          "session": h["session"]})
        for vid, p in sorted(st["failed"].items()):
            items.append({"title": f"A video sent {day(p.get('sent'))}", "state": "error",
                          "detail": f"Couldn't get it: {p.get('why', '')}; listen.py retry tries again"})
        done = []
        for vid in os.listdir(REELS) if os.path.isdir(REELS) else []:
            j = lesson(vid)
            if j and j.get("title"):
                done.append(j)
        done.sort(key=lambda j: (j.get("sent") or "", j.get("report") or ""), reverse=True)
        for j in done[:max(0, 20 - len(items))][:6]:
            report = j.get("report") or ""
            if report and not os.path.isabs(report):
                report = os.path.join(REPORTS, report)
            items.append({"title": j["title"], "state": "done", "detail": j.get("verdict") or "Report ready",
                          "open": report})
        today = datetime.date.today().isoformat()
        n_today = sum(1 for j in done if (j.get("sent") or "") >= today)
        working = len(st["pending"]) + len(at_work) + len(queued(st))
        if st.get("db_error"):
            state, line = "error", "Can't read Messages: Irie.app needs Full Disk Access"
        elif st.get("signin_needed") and any(p["kind"] == "instagram" for p in st["pending"].values()):
            state, line = "needs_you", "Instagram needs you to sign in again; its videos wait"
        elif not on:
            state, line = "ok", "Off: videos you text are noticed and wait (listen.py on)"
        else:
            state = "working" if working else "ok"
            line = f"Watching what you text yourself: {working} at work, {n_today} report{'s' if n_today != 1 else ''} today"
        write_text(STATUS, json.dumps({"state": state, "line": line, "items": items[:20], "updated": stamp()}, indent=1) + "\n")

    # ---- the index --------------------------------------------------------
    def write_index(self):
        lessons = all_lessons()
        text = render_index(self.state, self.at_work() if self.state["handed"] else {}, lessons)
        if write_text(os.path.join(REPORTS, "README.md"), text):
            log("README.md written")
        text, planned = render_plan(lessons)
        if write_text(os.path.join(REPORTS, "Plan.md"), text):
            log("Plan.md written")
        self.state["planned"] = planned  # the lessons Plan.md holds: close_done waits for these


def project_order():
    names = []
    try:
        with open(os.path.join(REPORTS, "Projects.md")) as f:
            for line in f:
                if line.startswith("## "):
                    names.append(line[3:].strip())
    except OSError:
        pass
    return names


def day(s):
    try:
        d = datetime.date.fromisoformat((s or "")[:10])
    except ValueError:
        return s or "?"
    out = f"{d.day} {d.strftime('%b')}"
    return out if d.year == datetime.date.today().year else f"{out} {d.year}"


NO_LINK = ("nothing", "none", "n/a", "no link", "no real link")


def relates(j):
    """The projects a lesson touches, as its lesson.json says, leaving out "nothing here" lines."""
    rel = j.get("relates") if isinstance(j.get("relates"), dict) else {}
    return {str(k): str(v) for k, v in rel.items() if not str(v).strip().lower().startswith(NO_LINK)}


def link(title, path):
    rel = os.path.relpath(path, REPORTS) if os.path.isabs(path) else path
    return f"[{title}](<{rel}>)"


def all_lessons():
    """Every finished lesson, from its lesson.json, newest first, with the report's full path."""
    lessons = []
    for vid in sorted(os.listdir(REELS)) if os.path.isdir(REELS) else []:
        j = lesson(vid)
        if j and j.get("title"):
            j["id"] = j.get("id") or vid
            report = j.get("report") or ""
            if report and not os.path.isabs(report):
                report = os.path.join(REPORTS, report)
            j["report"] = report
            lessons.append(j)
    lessons.sort(key=lambda j: (j.get("sent") or "", j.get("id") or ""), reverse=True)
    return lessons


# ---- the plan ----------------------------------------------------------------
# Plan.md, the planning doc for putting the lessons to work. Each lesson.json's
# "plan" is a list of steps:
#   do       one action, in plain words (required)
#   project  as Projects.md names it; "Learning" for practice; "none" for a good deed
#   size     how big, in words ("10 minutes", "half a day"); minutes, the same as a number
#   who      "claude" (a session does it once you say yes) or "you" (only you can)
#   when     a condition to wait for, if any ("after the launch")
#   why      one line on why it's worth it
#   status   "proposed" (the default), "yes", "done" or "dropped"; where: the commit, file or card
#   key      the same key in two lessons makes one step
STATUSES = ("proposed", "yes", "done", "dropped")
FURTHEST = {"dropped": 0, "proposed": 1, "yes": 2, "done": 3}  # a shared step shows the furthest along


def plan_steps(j):
    """A lesson's steps, or None when its lesson.json has no plan."""
    p = j.get("plan")
    if not isinstance(p, list):
        return None
    return [s for s in p if isinstance(s, dict) and str(s.get("do") or "").strip()]


def step_minutes(s):
    try:
        return float(s.get("minutes"))
    except (TypeError, ValueError):
        return 60.0


def step_line(s, n=None, show=("size", "why")):
    proj = str(s.get("project") or "").strip()
    proj = "No project" if proj.lower() in ("", "none") else proj
    text = str(s["do"]).strip().rstrip(".")
    parts = [f"**{proj}**"]
    if "size" in show and s.get("size"):
        parts[0] += f" · {s['size']}"
    if "when" in show and s.get("when"):
        parts[0] += f", {str(s['when']).strip().rstrip('.')}"
    where = str(s.get("where") or "").strip().rstrip(".") if "where" in show else ""
    why = str(s.get("why") or "").strip().rstrip(".") if "why" in show else ""
    line = f"{parts[0]}: {text}" + (f" — {where}" if where else "") + "."
    if why:
        line += f" {why[0].upper() + why[1:]}."
    links = ", ".join(link(j["title"], j["report"]) if j["report"] else j["title"] for j in s["lessons"])
    return f"{n}. {line} ({links})" if n else f"- {line} ({links})"


def render_plan(lessons):
    """Plan.md: every step the lessons propose, by what it waits on, smallest first. Returns
    the text and the ids of the lessons it holds."""
    steps, planned, empty, missing = {}, [], [], []
    for j in sorted(lessons, key=lambda j: (j.get("sent") or "", j.get("id") or "")):
        p = plan_steps(j)
        if p is None:
            missing.append(j)
            continue
        planned.append(j["id"])
        if not p:
            empty.append(j)
        for i, s in enumerate(p):
            key = str(s.get("key") or "").strip() or f"{j['id']}#{i}"
            st = str(s.get("status") or "proposed").strip().lower()
            st = st if st in STATUSES else "proposed"
            if key not in steps:  # the first lesson to propose a shared step gives its words
                who = str(s.get("who") or "claude").strip().lower()
                steps[key] = dict(s, status=st, who="you" if who == "you" else "claude", lessons=[])
            elif FURTHEST[st] > FURTHEST[steps[key]["status"]]:
                steps[key]["status"], steps[key]["where"] = st, s.get("where") or steps[key].get("where")
            if all(x["id"] != j["id"] for x in steps[key]["lessons"]):
                steps[key]["lessons"].append(j)

    order = project_order()
    rank = {p: i for i, p in enumerate(order)}
    def by_size(s):
        return (step_minutes(s), rank.get(s.get("project"), len(rank)), str(s.get("project")), s["do"])
    every = sorted(steps.values(), key=by_size)
    def pick(status, who=None, learning=None, when=None):
        out = []
        for s in every:
            if s["status"] != status or (who and s["who"] != who):
                continue
            if learning is not None and (s.get("project") == "Learning") != learning:
                continue
            if when is not None and bool(str(s.get("when") or "").strip()) != when:
                continue
            out.append(s)
        return out
    ask = pick("proposed", "claude", when=False)
    practice = pick("proposed", "you", learning=True)
    yours = pick("proposed", "you", learning=False)
    later = pick("proposed", "claude", when=True)
    yes, done, dropped = pick("yes"), pick("done"), pick("dropped")

    def n(k):
        return f"{k} step{'s' if k != 1 else ''}"
    out = ["# Putting the lessons to work", "",
           f"Every step the video lessons propose, in one plan: {n(len(steps))} from "
           f"{len(planned)} lesson{'s' if len(planned) != 1 else ''}. Say \"yes to 2, 5 and 9\" "
           "in any Irie session and Claude does those steps; each step links its lesson's report. "
           "The listener rebuilds this page from each lesson's `lesson.json` as lessons come in, "
           "so numbers can change. To mark a step done or dropped, change its `status` there.", "",
           f"{n(len(ask))} for Claude on your yes, {len(practice)} to try yourself, "
           f"{len(yours)} only you can do, {len(later)} waiting for something, "
           f"{len(yes)} said yes to, {len(done)} done.", ""]
    if ask:
        out += ["## Say yes, and Claude does it", "", "Smallest first.", ""]
        bands = [("Minutes each", 0, 30), ("An hour or two", 30, 120), ("Half a day or more", 120, float("inf"))]
        k = 0
        for title, lo, hi in bands:
            band = [s for s in ask if lo < step_minutes(s) <= hi or (lo == 0 and step_minutes(s) <= 0)]
            if band:
                out += [f"### {title}", ""]
                for s in band:
                    k += 1
                    out.append(step_line(s, k))
                out.append("")
    if practice:
        out += ["## Try it yourself", "", "For your own learning, smallest first.", ""]
        out += [step_line(s, show=("size", "when", "why")) for s in practice] + [""]
    if yours:
        out += ["## Only you can do these", ""]
        out += [step_line(s, show=("size", "when", "why")) for s in yours] + [""]
    if later:
        out += ["## Waiting for something", ""]
        out += [step_line(s, show=("size", "when", "why")) for s in later] + [""]
    if yes:
        out += ["## Said yes, not done yet", ""]
        out += [step_line(s, show=("size", "where")) for s in yes] + [""]
    if done:
        out += ["## Done", ""]
        out += [step_line(s, show=("where",)) for s in done] + [""]
    if dropped:
        out += ["## Dropped", ""]
        out += [step_line(s, show=("where", "why")) for s in dropped] + [""]
    if empty:
        out += ["## Nothing to put into practice", ""]
        out += [f"- {link(j['title'], j['report']) if j['report'] else j['title']}" for j in empty] + [""]
    if missing:
        out += ["## Not in the plan yet", "",
                "These lessons' reports have proposals, but their `lesson.json` has no plan yet:", ""]
        out += [f"- {link(j['title'], j['report']) if j['report'] else j['title']}" for j in missing] + [""]
    return "\n".join(out), planned


def render_index(st, at_work, lessons=None):
    lessons = all_lessons() if lessons is None else lessons

    space = config().get("space")
    where = f"in Irie's {space} space" if space else "in Irie"
    me = os.path.join(HERE, "listen.py")
    me = "~" + me[len(HOME):] if me.startswith(HOME + os.sep) else me
    out = ["# Video lessons", "",
           "Text a video to yourself in Messages: an Instagram, TikTok, YouTube, X or Facebook link, or the file. "
           f"Within a few minutes a session {where} starts on it: it checks what the video claims, "
           "writes its skill and puts its report here, in about 40 minutes.", "",
           "What to do with them, step by step: [the plan](<Plan.md>).", "",
           f"{len(lessons)} report{'s' if len(lessons) != 1 else ''}, newest first. "
           "This page is rebuilt by the listener; edit the reports, not this. "
           "Is it running? Irie's right sidebar › Helpers shows it, or "
           f"`python3 -I {me} status`", ""]

    if st.get("db_error"):
        out += [f"**The listener can't read Messages** ({st['db_error']}), so new videos wait there. "
                "It reads them with Irie.app's Full Disk Access: System Settings › Privacy & Security › "
                "Full Disk Access, switch Irie off and on (the video-lessons skill has the details).", ""]
    waiting = []
    for vid, p in sorted(st.get("pending", {}).items(), key=lambda kv: kv[1].get("sent") or ""):
        waiting.append(f"- `{vid}`, sent {day(p.get('sent'))}: getting the video ready"
                       + (f" ({p['why']})" if p.get("why") else ""))
    for vid, v in queued(st).items():
        waiting.append(f"- `{vid}`, sent {day(v.get('sent'))}: ready, waits for a free session")
    for vid, state in sorted(at_work.items()):
        h = st["handed"][vid]
        waiting.append(f"- `{vid}`: with session {h['session']} since {h['at'][11:16]} on {day(h['at'])}"
                       + (", which waits on you" if state == "needs_you" else ""))
    for vid, h in sorted(st.get("handed", {}).items()):
        if h.get("kind") == "lesson" and vid not in at_work and not lesson(vid) and h.get("by") != "someone else":
            waiting.append(f"- `{vid}`: its session ({h['session']}) stopped without a report; "
                           f"`irie ctl reopen {h['session']}` to carry it on")
    for vid, p in sorted(st.get("failed", {}).items()):
        waiting.append(f"- `{vid}`, sent {day(p.get('sent'))}: couldn't get the video ({p.get('why', '')}); "
                       "`listen.py retry` tries again")
    if waiting:
        out += ["## Not done yet", ""] + waiting + [""]

    if lessons:
        out += ["## Newest", "", "| Sent | Lesson | Skill | Relates to |", "|---|---|---|---|"]
        for j in lessons:
            rel = ", ".join(relates(j)) or "nothing of ours"
            title = j["title"].replace("|", "/")
            cell = link(title, j["report"]) if j["report"] else title
            skill = f"`{j['skill']}`" if j.get("skill") else "none"
            out.append(f"| {day(j.get('sent'))} | {cell} | {skill} | {rel} |")
        out.append("")

        order = project_order()
        by = {}
        for j in lessons:
            for proj, why in relates(j).items():
                by.setdefault(proj, []).append((j, why))
        if by:
            out += ["## By project", ""]
            for proj in [p for p in order if p in by] + sorted(p for p in by if p not in order):
                out += [f"### {proj}", ""]
                for j, why in by[proj]:
                    out.append(f"- {link(j['title'], j['report']) if j['report'] else j['title']}: {why}")
                out.append("")

    out += ["## Before the listener", "",
            "Videos you texted yourself before the listener started get their packet, but no session: "
            "`listen.py backfill --all` gives each one a report here as well.", ""]
    return "\n".join(out)


# ---- the command line ------------------------------------------------------
def take_lock():
    os.makedirs(RUN, exist_ok=True)
    f = open(LOCK, "a")
    try:
        fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        f.close()
        return None
    return f


def run(once=False):
    lock = take_lock()
    if lock is None:
        if once:
            print("the listener is running, and does this every few seconds itself", file=sys.stderr)
            return 1
        return 0  # one is running already, so this copy goes
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    l = Listener()
    if once:
        l.tick()
        while l.pipe is not None:
            time.sleep(5)
            l.watch_pipeline()
        l.tick()
        return 0
    write_text(PID, f"{os.getpid()}\n")
    log(f"listening (pid {os.getpid()}), a look at Messages every {l.cfg['poll']} s")
    try:
        while True:
            try:
                l.tick()
            except Exception as e:  # keep listening; say what went wrong
                log(f"pass failed: {type(e).__name__}: {e}")
            time.sleep(max(5, int(l.cfg["poll"])))
    finally:
        try:
            if open(PID).read().strip() == str(os.getpid()):
                os.remove(PID)
        except OSError:
            pass


def ask(op, ids):
    lock = take_lock()
    if lock is None:
        os.makedirs(REQUESTS, exist_ok=True)
        write_json(os.path.join(REQUESTS, f"{time.time_ns()}-{os.getpid()}.json"), {"op": op, "ids": ids})
        print(f"asked the running listener: {op}; it acts within {config()['poll']} s")
        return 0
    l = Listener()
    l.apply(op, ids)
    write_json(STATE, l.state)
    print(f"done: {op}; the listener acts on it when it next runs")
    return 0


def status():
    st = read_json(STATE, {})
    pid = (open(PID).read().strip() if os.path.exists(PID) else "")
    running = bool(pid) and alive(pid, "listen.py")
    print(f"listener: {'running, pid ' + pid if running else 'not running'}"
          f"{'' if not os.path.exists(OFF) else ', off (videos wait; listen.py on)'}")
    if not running:
        print("  Irie starts it within 30 seconds while the video-lessons plugin is on (Settings › Plugins);"
              " its window in irie-agents keeps what it printed last.")
    if st.get("tick"):
        print(f"last pass: {st['tick']}")
    if st.get("db_error"):
        print(f"Messages: can't read ({st['db_error']})")
    elif st.get("db_ok"):
        print(f"Messages: read at {st['db_ok']}, up to message {st.get('last_rowid')}")
    for vid, p in sorted(st.get("pending", {}).items()):
        print(f"to fetch: {vid}, sent {p.get('sent')}" + (f" ({p['why']})" if p.get("why") else ""))
    if st.get("pipeline_pid"):
        print(f"pipeline: running since {st.get('pipeline_started')}, pid {st['pipeline_pid']}")
    for vid in queued(st):
        print(f"ready, waits for a free session: {vid}")
    handed = st.get("handed", {})
    done = sum(1 for vid in handed if lesson(vid))
    work = [vid for vid, h in handed.items() if h.get("kind") == "lesson" and not lesson(vid) and h.get("by") != "someone else"]
    for vid in work:
        print(f"with a session: {vid} -> {handed[vid]['session']} since {handed[vid]['at']}")
    for vid, p in sorted(st.get("failed", {}).items()):
        print(f"gave up: {vid} ({p.get('why')})")
    if st.get("signin_needed"):
        print(f"Instagram: needs a sign-in since {st['signin_needed']}")
    if st.get("spawn_error"):
        print(f"last spawn error: {st['spawn_error']}")
    if st.get("space_refused"):
        print(f"Irie refused --space at {st['space_refused']}: sessions go in the first space until an Irie with `ctl spawn --space` runs")
    print(f"reports: {done} from this listener; {os.path.join(REPORTS, 'README.md')}")
    print(f"log: {LOG}")
    return 0


def main(argv):
    cmd = argv[0] if argv else "run"
    if cmd == "run":
        return run()
    if cmd == "once":
        return run(once=True)
    if cmd == "status":
        return status()
    if cmd == "index":
        l = Listener()
        l.write_index()
        print(os.path.join(REPORTS, "README.md"))
        print(os.path.join(REPORTS, "Plan.md"))
        return 0
    if cmd == "off":
        os.makedirs(RUN, exist_ok=True)
        open(OFF, "w").close()
        print("off: new videos are noticed and wait; `listen.py on` goes on")
        return 0
    if cmd == "on":
        if os.path.exists(OFF):
            os.remove(OFF)
        print("on")
        return 0
    if cmd == "stop":
        pid = open(PID).read().strip() if os.path.exists(PID) else ""
        if pid and alive(pid, "listen.py"):
            os.kill(int(pid), signal.SIGTERM)
            print(f"stopped {pid}")
        else:
            print("not running")
        return 0
    if cmd in ("backfill", "retry"):
        if cmd == "backfill" and not argv[1:]:
            print("usage: listen.py backfill ID... | --all", file=sys.stderr)
            return 2
        return ask(cmd, argv[1:])
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
