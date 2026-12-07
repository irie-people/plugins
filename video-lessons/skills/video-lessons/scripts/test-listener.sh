#!/bin/sh
# test-listener.sh: check listen.py and process.sh end to end, with stand-ins for
# Messages (a small chat.db), the downloads, Tesseract and Irie, in a new temp folder. Spends
# no tokens, fetches nothing, starts no session; leaves the temp folder for a look.
# Prints "all passed", or the first check that failed (exit 1).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d -t vl-test)
mkdir -p "$T/reels" "$T/reports" "$T/state" "$T/scripts"
for f in process.sh find_links.py packet.py settings.py; do cp "$here/$f" "$T/scripts/"; done
printf '## Irie\n\n## Garden planner\n' >"$T/reports/Projects.md"

cat >"$T/scripts/fetch.sh" <<'EOF'
#!/bin/sh
case $1 in *FAIL3*) exit 3 ;; *FAILX*) exit 1 ;; /*) mkdir -p "$2"; cp "$1" "$2/video.mov"; exit 0 ;; esac
case $1 in */p/*) # an image post: a carousel of two pictures, no video
	mkdir -p "$2"; : >"$2/post1.jpg"; : >"$2/post2.jpg"
	printf '{"uploader": "Stub Poster", "channel": "stubposter", "title": "Post by stubposter", "description": "A stub caption"}\n' >"$2/video.info.json"; exit 0 ;;
esac
mkdir -p "$2"; : >"$2/video.mp4"
printf '{"uploader": "stub.creator", "title": "stub", "duration": 30}\n' >"$2/video.info.json"
sleep "${STUB_SLEEP:-0}"
EOF
printf '#!/bin/sh\nprintf "1\\n00:00:00,000 --> 00:00:02,000\\nhello\\n\\n" >"$2/transcript.srt"\n' >"$T/scripts/transcribe.sh"
printf '#!/bin/sh\n: >"$2/ocr.txt"\n' >"$T/scripts/frames.sh"
mkdir -p "$T/bin"
printf '#!/bin/sh\necho "Text read from $(basename "$1")" >"$2.txt"\n' >"$T/bin/tesseract"
chmod +x "$T/bin/tesseract"
PATH="$T/bin:$PATH"
cat >"$T/irie" <<'EOF'
#!/bin/sh
T=$(dirname "$0")
case "$1 $2" in
"ctl spawn")
	# An Irie from before --space refuses it, as Go's flag package does.
	if [ -f "$T/old-irie" ]; then case " $* " in *" --space "*) echo "flag provided but not defined: -space" >&2; exit 2 ;; esac; fi
	mkdir -p "$T/spawns" "$T/names"; n=$(($(ls "$T/spawns" | wc -l) + 1))
	name=""; prev=""
	for a in "$@"; do [ "$prev" = "--name" ] && name=$a; prev=$a; done
	printf '%s' "$name" >"$T/names/$n"
	{ echo "ARGS: $*"; cat; } >"$T/spawns/$n.txt"; echo "s38test0000$n" ;;
"ctl list")
	# A session named in $T/closed/ is closed: it isn't listed.
	printf '{"sessions": ['; sep=""
	for f in "$T"/spawns/*.txt; do [ -f "$f" ] || continue
		n=$(basename "$f" .txt); [ -f "$T/closed/$n" ] && continue
		st=$(cat "$T/state-of/$n" 2>/dev/null || echo working); sh=false; [ -f "$T/shown/$n" ] && sh=true
		printf '%s{"id": "s38test0000%s", "name": "%s", "state": "%s", "shown": %s}' "$sep" "$n" "$(cat "$T/names/$n" 2>/dev/null)" "$st" "$sh"; sep=", "; done
	printf ']}\n' ;;
"ctl close")
	mkdir -p "$T/closed"; : >"$T/closed/${3#s38test0000}" ;;
away*) ;;
*) exit 2 ;;
esac
EOF
chmod +x "$T"/scripts/*.sh "$T/irie"
cat >"$T/mkdb.py" <<'EOF'
import sqlite3, sys, time
con = sqlite3.connect(sys.argv[1])
con.executescript("""
create table if not exists message (ROWID integer primary key autoincrement, date integer, is_from_me integer, text text, attributedBody blob, destination_caller_id text);
create table if not exists chat (ROWID integer primary key, chat_identifier text);
create table if not exists chat_message_join (chat_id integer, message_id integer);
create table if not exists message_attachment_join (message_id integer, attachment_id integer);
create table if not exists attachment (ROWID integer primary key, filename text, mime_type text);
insert or ignore into chat values (1, 'alice@example.com'), (2, 'bob@example.com');
""")
for spec in sys.argv[2:]:
    chat, text = spec.split(":", 1)
    path = text[5:] if text.startswith("file:") else None
    d = int((time.time() - 978307200) * 1e9)
    cur = con.execute("insert into message (date, is_from_me, text, destination_caller_id) values (?, 1, ?, 'alice@example.com')", (d, None if path else text))
    con.execute("insert into chat_message_join values (?, ?)", (int(chat), cur.lastrowid))
    if path:
        a = con.execute("insert into attachment (filename, mime_type) values (?, 'video/quicktime')", (path,))
        con.execute("insert into message_attachment_join values (?, ?)", (cur.lastrowid, a.lastrowid))
con.commit()
EOF
# A stand-in Chrome that notes how it was started, on a profile of the test's
# own: the real one must never start from a test, least of all on your
# Instagram profile.
printf '#!/bin/sh\necho "$*" >>"%s/chrome.log"\n' "$T" >"$T/bin/chrome"
chmod +x "$T/bin/chrome"
printf '{"poll": 1, "quiet": 0, "irie": "%s/irie", "pipeline": ["sh", "%s/scripts/process.sh"], "cwd": "%s", "ig_port": 1, "ig_wait": 0, "chrome": "%s/bin/chrome", "ig_profile": "%s/ig-profile", "skills_dir": "%s/skills", "ig_account": "alice"}\n' "$T" "$T" "$T" "$T" "$T" "$T" >"$T/config.json"
export REELS_DIR="$T/reels" VL_REPORTS="$T/reports" VL_STATE_DIR="$T/state" VL_CONFIG="$T/config.json" VL_CHAT_DB="$T/chat.db"
unset IRIE_SESSION
L() { python3 -I "$here/listen.py" "$@"; }
db() { python3 -I "$T/mkdb.py" "$T/chat.db" "$@"; }
spawns() { ls "$T/spawns" 2>/dev/null | wc -l | tr -d ' '; }
fail() { echo "FAILED: $1 (see $T)" >&2; exit 1; }
check() { if ! eval "$2"; then fail "$1"; fi; }
state() { python3 -I -c "import json,sys; s=json.load(open(sys.argv[1])); print($1)" "$T/state/state.json"; }

db "1:before https://www.instagram.com/reel/PRE1/"
L once >/dev/null
check "the first pass sets the baseline" '[ "$(state "s[\"baseline_rowid\"]")" = 1 ]'

db "1:look https://youtu.be/AAAAAAAAAA1 ok" "1:https://youtu.be/BBBBBBBBBB2" "2:https://youtu.be/OTHERPERSON" "1:just a note"
L once >/dev/null
check "two new self-thread videos go to two sessions" '[ "$(spawns)" = 2 ]'
check "other people's threads are left alone" '! grep -q OTHERPERSON "$T/reels/index.jsonl"'
check "a video from before the baseline is processed but not handed off" '! grep -q PRE1 "$T"/spawns/*.txt && grep -q PRE1 "$T/reels/index.jsonl"'
check "the brief names the packet and the report folder" 'grep -q "reels/youtube-AAAAAAAAAA1/packet.md" "$T/spawns/1.txt" && grep -q "reports/20" "$T/spawns/1.txt"'
check "the brief writes the skill in the skills folder the settings name" 'grep -q -F "$T/skills/<lesson-slug>/SKILL.md" "$T/spawns/1.txt"'
check "sessions go in the Video Lessons space, in no group" 'grep -q -- "--space Video Lessons" "$T/spawns/1.txt" && ! grep -q -- "--group" "$T/spawns/1.txt"'
check "the README says where they go" 'grep -q "in Irie.s Video Lessons space" "$T/reports/README.md"'

db "1:https://youtu.be/CCCCCCCCCC3"
L once >/dev/null
check "a third waits while two sessions work" '[ "$(spawns)" = 2 ] && L status | grep -q "ready, waits for a free session: youtube-CCCCCCCCCC3"'
check "Irie's Helpers tab gets a status: two at work with their sessions, one waiting" 'python3 -I -c "import json,sys; s=json.load(open(sys.argv[1])); i=s[\"items\"]; assert s[\"state\"]==\"working\", s; assert [x[\"state\"] for x in i]==[\"waiting\",\"working\",\"working\"], i; assert i[1][\"session\"].startswith(\"s38test\"), i" "$T/state/status.json"'

printf '{"title": "Stub lesson", "report": "%s/reports/x.md", "skill": "stub-skill", "sent": "2026-11-15", "relates": {"Garden planner": "seed lists", "Irie": "nothing to build"}, "plan": [{"do": "Fix the frame times", "project": "Video lessons", "size": "30 minutes", "minutes": 30, "key": "frames"}, {"do": "Play the drill", "project": "Learning", "size": "15 minutes", "minutes": 15, "who": "you"}, {"do": "Tag the reels", "project": "Website", "size": "5 minutes", "minutes": 5, "status": "done", "where": "abc1234"}]}\n' "$T" >"$T/reels/youtube-AAAAAAAAAA1/lesson.json"
L once >/dev/null
check "a finished lesson frees its slot" '[ "$(spawns)" = 3 ]'
check "the README lists the report" 'grep -q "Stub lesson" "$T/reports/README.md" && grep -q "### Garden planner" "$T/reports/README.md"'
check "the README leaves out nothing-to-build lines" '! grep -q "### Irie" "$T/reports/README.md"'
# under HEADING TEXT: the line holding TEXT sits under that ## heading of Plan.md.
under() { awk -v pat="$2" '/^## /{s=$0} index($0, pat){print s; exit}' "$T/reports/Plan.md" | grep -q -F "$1"; }
check "Plan.md holds each step where it belongs: yours to say yes to, to try, or done" 'under "## Say yes" "1. **Video lessons** · 30 minutes: Fix the frame times." && under "## Try it yourself" "**Learning** · 15 minutes: Play the drill." && under "## Done" "**Website**: Tag the reels — abc1234."'
check "the README links the plan" 'grep -q "(<Plan.md>)" "$T/reports/README.md"'

printf '{"title": "B", "report": "b.md", "sent": "2026-11-15"}\n' >"$T/reels/youtube-BBBBBBBBBB2/lesson.json"
db "1:https://www.instagram.com/p/IMAGEPOST1/"
L once >/dev/null
p="$T/reels/instagram-IMAGEPOST1"
check "an image post goes in the index as a video does" '[ "$(grep IMAGEPOST1 "$T/reels/index.jsonl")" = "$(grep IMAGEPOST1 "$T/reels/links.jsonl")" ]'
check "an image post gets no transcript or frames; each picture is read" '[ ! -e "$p/transcript.srt" ] && [ ! -e "$p/ocr.txt" ] && [ -s "$p/post1.txt" ] && [ -s "$p/post2.txt" ]'
check "its packet says it's an image post, with the caption and each picture's text and name" 'grep -q "Kind:.* an image post" "$p/packet.md" && grep -q "None: an image post" "$p/packet.md" && grep -q "A stub caption" "$p/packet.md" && grep -q "Text read from post1.jpg" "$p/packet.md" && grep -q "Text read from post2.jpg" "$p/packet.md" && grep -q "$p/post2.jpg" "$p/packet.md"'
check "an image post goes to a session as a video does" 'grep -q "reels/instagram-IMAGEPOST1/packet.md" "$T"/spawns/*.txt'
printf '{"title": "P", "report": "p.md", "sent": "2026-11-16", "plan": [{"do": "Fix frame times, said again", "project": "Video lessons", "minutes": 30, "key": "frames", "status": "done", "where": "def5678"}]}\n' >"$p/lesson.json"

db "1:https://www.instagram.com/reel/FAIL3one/" "1:https://www.instagram.com/reel/GOOD111/" "1:https://youtu.be/FAILXFAILX1" "1:https://youtu.be/GOODGOODGO2"
printf '{"title": "B", "report": "b.md", "sent": "2026-11-15"}\n' >"$T/reels/youtube-BBBBBBBBBB2/lesson.json"
L once >/dev/null
check "a step two lessons share shows once, in the first one's words, as far along as either says" '[ "$(grep -c "frame times" "$T/reports/Plan.md")" = 1 ] && under "## Done" "Fix the frame times — def5678." && grep "Fix the frame times" "$T/reports/Plan.md" | grep -q "\[Stub lesson\].*\[P\](<p.md>)"'
check "a lesson whose lesson.json has no plan is listed as not in the plan yet" 'under "## Not in the plan yet" "[B](<b.md>)"'
check "signed out of Instagram, the other links still go through" 'grep -q GOODGOODGO2 "$T/reels/index.jsonl" && ! grep -q GOOD111 "$T/reels/index.jsonl"'
check "signed out, one sign-in card starts" '[ "$(grep -l "Instagram needs you" "$T"/spawns/*.txt | wc -l | tr -d " ")" = 1 ]'
check "the sign-in card names the account the settings name" 'grep -l "Instagram needs you" "$T"/spawns/*.txt | xargs grep -q -F "(ig_account): alice."'
check "with its profile down, Chrome starts headless, with no window, on that profile" 'grep -q -- "--headless=new --user-data-dir=$T/ig-profile " "$T/chrome.log"'
check "a failed fetch counts a try" '[ "$(state "s[\"pending\"][\"youtube-FAILXFAILX1\"][\"tries\"]")" = 1 ]'
L once >/dev/null
check "no second sign-in card the same day" '[ "$(grep -l "Instagram needs you" "$T"/spawns/*.txt | wc -l | tr -d " ")" = 1 ]'
dayon() { python3 -I -c 'import json,sys; p=sys.argv[1]; s=json.load(open(p)); s["signin_card_ts"]=0; json.dump(s, open(p, "w"))' "$T/state/state.json"; }
dayon
L once >/dev/null
check "a day on, no second sign-in card while the first is still open" '[ "$(grep -l "Instagram needs you" "$T"/spawns/*.txt | wc -l | tr -d " ")" = 1 ]'
mkdir -p "$T/closed"
: >"$T/closed/$(basename "$(grep -l "Instagram needs you" "$T"/spawns/*.txt)" .txt)"
dayon
L once >/dev/null
check "a day on, once the first card is closed, a new one starts" '[ "$(grep -l "Instagram needs you" "$T"/spawns/*.txt | wc -l | tr -d " ")" = 2 ]'

python3 -I -c 'import json,sys; p=sys.argv[1]; s=json.load(open(p)); s["pending"]["youtube-FAILXFAILX1"].update(tries=4, next=0); json.dump(s, open(p, "w"))' "$T/state/state.json"
L once >/dev/null
check "it gives up after the last try" 'L status | grep -q "gave up: youtube-FAILXFAILX1"'
L retry >/dev/null
check "retry brings it back" 'L status | grep -q "to fetch: youtube-FAILXFAILX1"'

L backfill instagram-PRE1 >/dev/null
for f in "$T"/reels/*/; do [ -f "$f/lesson.json" ] || [ ! -f "$f/handoff.json" ] || printf '{"title": "x", "report": "x.md", "sent": "2026-11-15"}\n' >"$f/lesson.json"; done
L once >/dev/null
check "backfill hands an earlier video off" 'grep -q "reels/instagram-PRE1/packet.md" "$T"/spawns/*.txt'

: >"$T/clip.mov"
db "1:file:$T/clip.mov"
L once >/dev/null
check "a texted video file goes to a session under a plain name" 'grep -l "a video file you texted" "$T"/spawns/*.txt | xargs grep -q -- "--name Video lesson: a texted file"'

for f in "$T"/reels/*/; do [ -f "$f/lesson.json" ] || [ ! -f "$f/handoff.json" ] || printf '{"title": "x", "report": "x.md", "sent": "2026-11-15"}\n' >"$f/lesson.json"; done
: >"$T/old-irie"
db "1:https://youtu.be/OLDIRIEOLD1"
L once >/dev/null
rm -f "$T/old-irie"
check "an Irie without --space puts them in the Video lessons group instead" 'f=$(grep -l "youtube-OLDIRIEOLD1/packet.md" "$T"/spawns/*.txt) && grep -q -- "--group Video lessons" "$f" && ! grep -q -- "--space" "$f"'
check "the log and status say when Irie refused --space" 'grep -q "Irie refused --space" "$T/state/listener.log" && L status | grep -q "Irie refused --space at"'
for f in "$T"/reels/*/; do [ -f "$f/lesson.json" ] || [ ! -f "$f/handoff.json" ] || printf '{"title": "x", "report": "x.md", "sent": "2026-11-15"}\n' >"$f/lesson.json"; done
db "1:https://youtu.be/NEWIRIENEW1"
L once >/dev/null
check "a spawn in the space again clears that from status" '! L status | grep -q "Irie refused --space"'

for f in "$T"/reels/*/; do [ -f "$f/lesson.json" ] || [ ! -f "$f/handoff.json" ] || printf '{"title": "x", "report": "x.md", "sent": "2026-11-15"}\n' >"$f/lesson.json"; done
# Auto-close: what close_verdict must get right. Each card is its own reel.
card() { basename "$(grep -l "youtube-$1/packet.md" "$T"/spawns/*.txt)" .txt; }
report() { printf '{"title": "x", "report": "x.md", "sent": "2026-11-21", "plan": []}\n' >"$T/reels/youtube-$1/lesson.json"
	python3 -I -c 'import os,sys,time; t=time.time()-float(sys.argv[2]); os.utime(sys.argv[1], (t, t))' "$T/reels/youtube-$1/lesson.json" "${2:-0}"; }
mkdir -p "$T/state-of" "$T/shown"
db "1:https://youtu.be/AUTOCLOSE01" "1:https://youtu.be/AUTOCLOSE02"
L once >/dev/null; L once >/dev/null
a=$(card AUTOCLOSE01); b=$(card AUTOCLOSE02)
report AUTOCLOSE01; report AUTOCLOSE02
L once >/dev/null
check "a lesson's card stays open while its turn goes on" '[ -n "$a" ] && [ ! -f "$T/closed/$a" ]'
echo needs_you >"$T/state-of/$b"
L once >/dev/null
check "and while it waits on you" '[ -n "$b" ] && [ ! -f "$T/closed/$b" ]'
echo done >"$T/state-of/$a"; : >"$T/shown/$a"
L once >/dev/null
check "and while it is on your screen" '[ ! -f "$T/closed/$a" ]'
rm -f "$T/shown/$a"
L once >/dev/null
check "its card closes once its report is written and its turn is over" '[ -f "$T/closed/$a" ] && grep -q "closed s38test0000$a" "$T/state/listener.log"'
rm -f "$T/closed/$a"
L once >/dev/null
check "a card you reopen stays open" '[ ! -f "$T/closed/$a" ]'

for f in "$T"/reels/*/; do [ -f "$f/lesson.json" ] || [ ! -f "$f/handoff.json" ] || printf '{"title": "x", "report": "x.md", "sent": "2026-11-15"}\n' >"$f/lesson.json"; done
db "1:https://youtu.be/AUTOCLOSE03" "1:https://youtu.be/AUTOCLOSE04"
L once >/dev/null; L once >/dev/null
c=$(card AUTOCLOSE03); d=$(card AUTOCLOSE04)
report AUTOCLOSE03 7200; echo done >"$T/state-of/$c"
L once >/dev/null; L once >/dev/null
check "a card whose report is two hours old stays open: it went on past its lesson" '[ -n "$c" ] && [ ! -f "$T/closed/$c" ]'
report AUTOCLOSE04; echo done >"$T/state-of/$d"; : >"$T/shown/$d"
L once >/dev/null
echo working >"$T/state-of/$d"; rm -f "$T/shown/$d"
L once >/dev/null
echo done >"$T/state-of/$d"
L once >/dev/null
check "a card you took on after its turn ended stays open" '[ -n "$d" ] && [ ! -f "$T/closed/$d" ]'

# The rule: close once the documents are written and the plan is made.
db "1:https://youtu.be/AUTOCLOSE05"
L once >/dev/null; L once >/dev/null
e=$(card AUTOCLOSE05)
printf '{"title": "E lesson", "report": "e.md", "sent": "2026-11-22"}\n' >"$T/reels/youtube-AUTOCLOSE05/lesson.json"; echo done >"$T/state-of/$e"
L once >/dev/null; L once >/dev/null
check "a card whose lesson.json has no plan stays open, its report written and its turn over" '[ -n "$e" ] && [ ! -f "$T/closed/$e" ]'
printf '{"title": "E lesson", "report": "e.md", "sent": "2026-11-22", "plan": []}\n' >"$T/reels/youtube-AUTOCLOSE05/lesson.json"
L once >/dev/null
check "and closes in the pass that puts its plan in Plan.md" '[ -f "$T/closed/$e" ] && under "## Nothing to put into practice" "[E lesson](<e.md>)"'

db "1:https://youtu.be/LOCKLOCKLO1"
(STUB_SLEEP=2 sh "$T/scripts/process.sh" >"$T/p1.log" 2>&1 &)
sleep 0.5
sh "$T/scripts/process.sh" >"$T/p2.log" 2>&1 || true
wait
check "two process.sh runs never do a video twice" '[ "$(grep -c LOCKLOCKLO1 "$T/reels/index.jsonl")" = 1 ]'

# Waits with deadlines, not fixed sleeps: on a busy Mac a listener can take seconds to
# start (fixed 2 s and 3 s waits fail while agent sessions start).
upto() { i=0; until eval "$2" || [ $i -ge $(($1 * 2)) ]; do sleep 0.5; i=$((i + 1)); done; }
(L run </dev/null >/dev/null 2>&1 &)
upto 20 'L status | grep -q "listener: running"'
check "status sees the running one" 'L status | grep -q "listener: running"'
python3 -I "$here/listen.py" run </dev/null >/dev/null 2>&1 &
second=$!
upto 20 '! kill -0 "$second" 2>/dev/null'
if kill -0 "$second" 2>/dev/null; then
	kill "$second"
	fail "a second listener exits at once"
fi
L stop >/dev/null
upto 10 '[ ! -f "$T/state/listener.pid" ]'
check "stop ends it and removes its pid file" 'L status | grep -q "listener: not running" && [ ! -f "$T/state/listener.pid" ]'

# The setting self_chats picks the conversations that count as texted to yourself.
printf '{"self_chats": ["bob@example.com"]}\n' >"$T/bob.json"
db "2:https://youtu.be/BOBSCHATBO1"
REELS_DIR="$T/bobs" VL_CONFIG="$T/bob.json" python3 -I "$here/find_links.py" >"$T/bob.log"
check "self_chats names the conversations it reads, and only those" 'grep -q BOBSCHATBO1 "$T/bob.log" && ! grep -q AAAAAAAAAA1 "$T/bob.log"'
REELS_DIR="$T/bobs" python3 -I "$here/find_links.py" >"$T/auto.log"
check "with none named, it finds your own: other people's threads are left out" 'grep -q AAAAAAAAAA1 "$T/auto.log" && ! grep -q BOBSCHATBO1 "$T/auto.log"'
echo "all passed ($T)"
