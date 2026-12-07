#!/usr/bin/env python3
"""List the video links and video files you sent to yourself in Messages.

Self-threads are the chats the setting self_chats names (settings.py), or,
when it names none, the chats whose identifier is one of your own
addresses: the addresses messages arrive on (message.destination_caller_id).
Reads chat.db read-only. Prints one JSON object per video, oldest first.

usage: find_links.py [--since YYYY-MM-DD] [--all-chats] [--new INDEX.jsonl]
  --since      only messages on or after this day (local time)
  --all-chats  also look in threads with other people
  --new FILE   leave out ids already listed in FILE (the Reels index)

Every self-thread link found is also kept in $REELS_DIR/links.jsonl. When
chat.db can't be read (the app running this shell has no Full Disk Access),
it warns and lists from that file instead, so known links still get done.
"""
import argparse, datetime, json, os, re, sqlite3, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python3 -I leaves this folder out
import settings  # noqa: E402

DB = os.environ.get("VL_CHAT_DB") or os.path.expanduser("~/Library/Messages/chat.db")  # VL_CHAT_DB: tests
CACHE = os.path.join(os.environ.get("REELS_DIR") or os.path.expanduser("~/Documents/Reels"), "links.jsonl")
APPLE_EPOCH = 978307200
NO_ACCESS = """find_links: can't read Messages ({err}).
  The app running this shell lacks Full Disk Access. In an Irie pane that app is
  Irie.app, and an ad-hoc signed Irie.app loses the grant with every new build:
  System Settings > Privacy & Security > Full Disk Access, switch Irie off and on
  (or add Irie.app with +)."""

PATTERNS = [
    ("instagram", re.compile(r"https?://(?:www\.)?instagram\.com/(?:reel|reels|p|tv)/([A-Za-z0-9_-]+)")),
    ("tiktok", re.compile(r"https?://(?:www\.|vm\.|vt\.)?tiktok\.com/(?:@[^/\s]+/video/(\d+)|([A-Za-z0-9]+)/?)")),
    ("youtube", re.compile(r"https?://(?:www\.|m\.)?(?:youtube\.com/(?:shorts/|watch\?v=|live/)|youtu\.be/)([A-Za-z0-9_-]{11})")),
    ("x", re.compile(r"https?://(?:www\.)?(?:x|twitter)\.com/[^/\s]+/status/(\d+)")),
    ("facebook", re.compile(r"https?://(?:www\.)?facebook\.com/(?:reel|watch)/?\??(?:v=)?(\d+)")),
]


def decode_body(blob):
    """Text of an attributedBody typedstream: after NSString, '+', a length, UTF-8."""
    if blob is None:
        return None
    b = bytes(blob)
    i = b.find(b"NSString")
    if i < 0:
        return None
    j = b.find(b"+", i)
    if j < 0:
        return None
    j += 1
    n = b[j]
    if n == 0x81:
        ln, s = int.from_bytes(b[j + 1:j + 3], "little"), j + 3
    elif n == 0x82:
        ln, s = int.from_bytes(b[j + 1:j + 5], "little"), j + 5
    else:
        ln, s = n, j + 1
    return b[s:s + ln].decode("utf-8", "replace")


def read_jsonl(path):
    out = []
    if path and os.path.exists(path):
        for line in open(path):
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
    return out


def remember(found):
    """Merge the self-thread links just found into the cache, oldest first."""
    keep = {v["id"]: v for v in read_jsonl(CACHE)}
    keep.update({v["id"]: v for v in found})
    os.makedirs(os.path.dirname(CACHE), exist_ok=True)
    tmp = CACHE + ".tmp"
    with open(tmp, "w") as f:
        for v in sorted(keep.values(), key=lambda v: v.get("sent") or ""):
            f.write(json.dumps(v) + "\n")
    os.replace(tmp, CACHE)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--since")
    ap.add_argument("--all-chats", action="store_true")
    ap.add_argument("--new")
    a = ap.parse_args()

    seen = {v.get("id") for v in read_jsonl(a.new)}
    try:
        out = from_messages(a)
        if not a.all_chats:
            remember(out)
    except sqlite3.DatabaseError as e:
        print(NO_ACCESS.format(err=e), file=sys.stderr)
        if not os.path.exists(CACHE):
            return 2
        print(f"find_links: listing the links last seen, from {CACHE}", file=sys.stderr)
        out = [v for v in read_jsonl(CACHE) if not a.since or (v.get("sent") or "") >= a.since]

    done = set()
    for v in out:
        if v["id"] in seen or v["id"] in done:
            continue
        done.add(v["id"])
        print(json.dumps(v))


def own_chats(con):
    """The chats that count as texted to yourself: those self_chats names, or else
    the ones named for an address your messages arrive on."""
    mine = settings.load().get("self_chats") or []
    if isinstance(mine, str):
        mine = [mine]
    if mine:
        return {str(c).strip().removeprefix("tel:").removeprefix("mailto:") for c in mine}
    return {r[0].removeprefix("tel:").removeprefix("mailto:") for r in con.execute(
        "select distinct destination_caller_id from message where destination_caller_id <> ''")}


def from_messages(a, after=0):
    """The videos in the messages after ROWID `after` (listen.py's cheap look)."""
    con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
    own = own_chats(con)
    since = 0
    if a.since:
        t = datetime.datetime.strptime(a.since, "%Y-%m-%d").timestamp()
        since = int((t - APPLE_EPOCH) * 1e9)

    rows = con.execute("""
        select m.ROWID, m.date, m.is_from_me, m.text, m.attributedBody, c.chat_identifier,
          (select group_concat(a.filename || char(9) || ifnull(a.mime_type, ''), char(10))
             from message_attachment_join maj join attachment a on a.ROWID = maj.attachment_id
             where maj.message_id = m.ROWID)
        from message m join chat_message_join j on j.message_id = m.ROWID
        join chat c on c.ROWID = j.chat_id
        where m.date >= ? and m.ROWID > ? order by m.date""", (since, after))

    out = []
    for rid, date, me, text, ab, chat, atts in rows:
        if not a.all_chats and chat not in own:
            continue
        when = datetime.datetime.fromtimestamp(date / 1e9 + APPLE_EPOCH).isoformat(timespec="seconds")
        body = text or decode_body(ab) or ""
        for kind, rx in PATTERNS:
            for m in rx.finditer(body):
                vid = next(g for g in m.groups() if g)
                out.append({"id": f"{kind}-{vid}", "kind": kind, "url": m.group(0),
                            "sent": when, "chat": chat, "message": rid})
        for att in (atts or "").splitlines():
            path, _, mime = att.partition("\t")
            if mime.startswith("video/"):
                full = os.path.expanduser(path)
                out.append({"id": f"file-{rid}-{os.path.basename(full)}", "kind": "file",
                            "url": full, "sent": when, "chat": chat, "message": rid})
    return out


if __name__ == "__main__":
    sys.exit(main())
