#!/bin/sh
# test-frames.sh: check how the pipeline reads a video's screen, in a new temp
# folder, on videos it makes itself: frames.sh (every 0.5 s under 20 s, every
# 2 s from 20 s, a mirrored screen read flipped), frame-at.sh, packet.py's
# counts and papers, pdftext.sh on a PDF it writes, and repo_check.py against a
# stand-in for gh (no token read, no network). Real ffmpeg and Tesseract on
# small frames: a minute or two on a busy Mac. pdftext.sh needs uv and, the
# first time, PyPI. Prints "all passed", or the first check that failed (exit 1).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d -t vl-framestest)
# Settings of the test's own, never yours.
echo '{}' >"$T/config.json"
export VL_CONFIG="$T/config.json"
check() { if eval "$2"; then echo "ok: $1"; else echo "FAILED: $1 (see $T)"; exit 1; fi; }
F=/System/Library/Fonts/Supplemental/Arial.ttf

# A 12 s silent demo, 360x640: for its first second a mirrored screen (a laptop
# filmed in a selfie view) under a caption that isn't mirrored, and from 2.6 to
# 3.4 s only, its result.
line() { printf "drawtext=fontfile=%s:text='%s':x=14:y=%d:fontsize=22:fontcolor=0x202020:enable='lt(t,1)'," "$F" "$1" "$2"; }
screen="$(line 'SATELLITE TRACKER' 40)$(line 'Low Earth orbit' 76)$(line 'Network intel feed' 112)$(line 'Live malware alerts' 148)$(line 'Earthquake near coast' 184)$(line 'Shipping lanes watched' 220)"
mkdir -p "$T/reel" "$T/long"
ffmpeg -nostdin -loglevel error -y -f lavfi -i "color=c=0xf4f4f0:s=360x640:d=12:r=10" \
	-vf "${screen}gblur=sigma=0.6,hflip,drawtext=fontfile=$F:text='here is the caption':x=(w-text_w)/2:y=560:fontsize=26:fontcolor=black:enable='lt(t,1)',drawtext=fontfile=$F:text='RESULT ONE':x=(w-text_w)/2:y=300:fontsize=44:fontcolor=black:enable='between(t,2.6,3.4)'" \
	-pix_fmt yuv420p "$T/reel/video.mp4"
# A 21 s video with nothing on it.
ffmpeg -nostdin -loglevel error -y -f lavfi -i "color=c=black:s=160x90:d=21:r=5" -pix_fmt yuv420p "$T/long/video.mp4"

sh "$here/frames.sh" "$T/reel/video.mp4" "$T/reel" >"$T/reel.log" 2>&1
r=$T/reel
check "a video under 20 s is sampled every 0.5 s" \
	'[ "$(cat "$r/frames/every.txt")" = 0.5 ] && [ -f "$r/frames/t024.jpg" ] && [ ! -f "$r/frames/t026.jpg" ]'
# (ffmpeg's fps filter takes a frame within a quarter second of each time)
check "a result shown for under a second, between two 2 s frames, is read at its time" \
	'grep -q -E "^00:0(2\.5|3\.0)  RESULT ONE" "$r/ocr.txt"'
check "the mirrored screen is read flipped and marked (mirrored)" \
	'grep "^00:00.0  (mirrored) " "$r/ocr.txt" | grep -q -i -e "low earth orbit" -e "malware alerts" -e "satellite tracker"'
check "the caption that isn't mirrored is kept, on a row of its own" \
	'grep "^00:00.0  " "$r/ocr.txt" | grep -v "(mirrored)" | grep -q -i "the caption"'
check "only frames that read as junk are read again flipped" \
	'[ -f "$r/frames/m001.tsv" ] && [ -z "$(ls "$r"/frames/m*.tsv | grep -v -e m001 -e m002)" ]'

sh "$here/frames.sh" "$T/long/video.mp4" "$T/long" >"$T/long.log" 2>&1
check "a video of 20 s or more is sampled every 2 s" \
	'[ "$(cat "$T/long/frames/every.txt")" = 2 ] && [ -f "$T/long/frames/t011.jpg" ] && [ ! -f "$T/long/frames/t012.jpg" ]'

rc=0
sh "$here/frame-at.sh" "$r" 3 >"$T/at1.log" 2>&1 || rc=$?
check "frame-at.sh gives the frame at full size" \
	'[ $rc = 0 ] && grep -q "look/at-3s.png (360x640 px)" "$T/at1.log" && [ -s "$r/look/at-3s.png" ]'
rc=0
sh "$here/frame-at.sh" "$r" 0:03 0,40,100,20 --ocr >"$T/at2.log" 2>&1 || rc=$?
check "frame-at.sh crops a part at twice its size, and --ocr reads it" \
	'[ $rc = 0 ] && grep -q "look/at-3s-0-40-100-20.png (720x256 px)" "$T/at2.log" && grep -q "RESULT ONE" "$T/at2.log"'
rc=0
sh "$here/frame-at.sh" "$r" soon >"$T/at3.log" 2>&1 || rc=$?
rc2=0
sh "$here/frame-at.sh" "$r" 3 0,90,100,20 >>"$T/at3.log" 2>&1 || rc2=$?
check "frame-at.sh refuses a time that isn't one, and a part outside the frame" '[ $rc = 2 ] && [ $rc2 = 2 ]'

# packet.py: the counts apart, the papers named, the frames' interval.
p=$T/packet
mkdir -p "$p/frames"
cat >"$p/video.info.json" <<'EOF'
{"title": "Video by someone", "description": "The paper: arXiv:2601.01234v2, and doi:10.1234/abc.5678.", "duration": 12, "like_count": 54757, "comment_count": 14044}
EOF
echo 0.5 >"$p/frames/every.txt"
echo "nothing here" >"$p/frames/t001.txt"
echo "https://doi.org/10.5555/test.paper.1983-.w" >"$p/frames/t004.txt"
echo "https://dol.org/10.5555/test.paper.1993-w" >"$p/frames/t005.txt"
echo "https://doi.org/10.5555/test.paper.1993-w" >"$p/frames/t006.txt"
printf '00:00.0  a caption\n00:00.0  (mirrored) Low Earth orbit\n' >"$p/ocr.txt"
python3 -I "$here/packet.py" "$p" '{"id": "test-1", "url": "https://example.com/r/1", "sent": "2026-11-21 20:00"}' >/dev/null
m=$p/packet.md
check "packet.md labels likes and comments apart, and shows no views it wasn't given" \
	'grep -q -F -x -- "- **Likes:** 54,757" "$m" && grep -q -F -x -- "- **Comments:** 14,044" "$m" && ! grep -q -e "Views/likes" -e "Views:" "$m"'
check "packet.md lists the papers named, the one read most often first" \
	'grep -q -F -- "- DOI 10.5555/test.paper.1993-w: on screen at 00:02.0, in 2 frames" "$m" && [ "$(grep -n -F paper.1993-w "$m" | head -1 | cut -d: -f1)" -lt "$(grep -n -F paper.1983 "$m" | head -1 | cut -d: -f1)" ] && grep -q -F -- "- arXiv 2601.01234: in the caption" "$m" && grep -q -F -- "- DOI 10.1234/abc.5678: in the caption" "$m"'
check "packet.md gives the frames' interval and explains (mirrored)" \
	'grep -q "OCR, every 0.5 s" "$m" && grep -q "marked (mirrored)" "$m"'

# pdftext.sh on a two-page PDF written here, its offsets right.
python3 -I - "$T/paper.pdf" <<'EOF'
import sys
pages = ["Hello pipeline, page one", "Second page"]
n = len(pages)
objs = ["<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [%s] /Count %d >>" % (" ".join("%d 0 R" % (3 + 2 * i) for i in range(n)), n)]
for i, t in enumerate(pages):
    s = "BT /F1 18 Tf 72 720 Td (%s) Tj ET" % t
    objs.append("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents %d 0 R"
                " /Resources << /Font << /F1 %d 0 R >> >> >>" % (4 + 2 * i, 3 + 2 * n))
    objs.append("<< /Length %d >>\nstream\n%s\nendstream" % (len(s), s))
objs.append("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
out, offs = b"%PDF-1.4\n", []
for k, o in enumerate(objs, 1):
    offs.append(len(out))
    out += ("%d 0 obj\n%s\nendobj\n" % (k, o)).encode()
x = len(out)
out += ("xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)).encode()
out += b"".join(("%010d 00000 n \n" % o).encode() for o in offs)
out += ("trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)).encode()
open(sys.argv[1], "wb").write(out)
EOF
rc=0
sh "$here/pdftext.sh" "$T/paper.pdf" >"$T/pdf.log" 2>&1 || rc=$?
check "pdftext.sh prints a PDF's text, page by page" \
	'[ $rc = 0 ] && grep -q "^2 pages" "$T/pdf.log" && grep -q "Hello pipeline, page one" "$T/pdf.log" && grep -q "=== page 2 ===" "$T/pdf.log"'
echo "<html>sign in</html>" >"$T/page.pdf"
rc=0
sh "$here/pdftext.sh" "$T/page.pdf" >"$T/pdf2.log" 2>&1 || rc=$?
check "pdftext.sh refuses what isn't a PDF" '[ $rc = 1 ] && grep -q "not a PDF" "$T/pdf2.log"'

# repo_check.py against a stand-in gh: oldowner/thing is now newowner/thing, a
# fork; every other repo is a 404. gh.log notes each call and its login.
mkdir -p "$T/ghbin"
cat >"$T/ghbin/gh" <<'EOF'
#!/bin/sh
T=$(cd "$(dirname "$0")/.." && pwd)
echo "gh $* config=${GH_CONFIG_DIR##*/} token=${GH_TOKEN:-none}" >>"$T/gh.log"
case "$*" in
"auth token") echo test-token ;;
"api repos/oldowner/thing") echo '{"full_name": "newowner/thing", "owner": {"login": "newowner", "type": "User"}, "stargazers_count": 1200, "forks_count": 3, "open_issues_count": 1, "created_at": "2019-05-01T00:00:00Z", "pushed_at": "2026-11-01T00:00:00Z", "fork": true, "parent": {"full_name": "upstream/thing", "stargazers_count": 90000}, "license": {"spdx_id": "MIT"}, "description": "A thing"}' ;;
"api users/newowner") echo '{"created_at": "2026-10-01T00:00:00Z"}' ;;
"api repos/newowner/thing/releases?per_page=100") echo '[{"tag_name": "v2.0", "published_at": "2026-11-01T00:00:00Z"}, {"tag_name": "v1.0", "published_at": "2026-10-20T00:00:00Z"}]' ;;
*) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
EOF
chmod +x "$T/ghbin/gh"
# With gh_config_dir set, that folder's login, whatever token the caller holds.
printf '{"gh_config_dir": "%s/gh-login"}\n' "$T" >"$T/gh.json"
rc=0
GH_TOKEN=someone-elses VL_CONFIG="$T/gh.json" PATH="$T/ghbin:$PATH" python3 -I "$here/repo_check.py" https://github.com/oldowner/thing/tree/main >"$T/repo.log" 2>&1 || rc=$?
check "repo_check.py shows a renamed repo's name now, its fork and its releases" \
	'[ $rc = 0 ] && grep -q "^name now:  newowner/thing  (renamed or moved" "$T/repo.log" && grep -q "^fork: *yes, of upstream/thing" "$T/repo.log" && grep -q "^releases:  2; newest v2.0" "$T/repo.log"'
check "repo_check.py reads the login gh_config_dir names once and uses it for every call" \
	'[ "$(grep -c "auth token config=gh-login token=none" "$T/gh.log")" = 1 ] && [ -z "$(grep "gh api" "$T/gh.log" | grep -v "config=gh-login token=test-token")" ]'
# With none set, gh's own: a token the caller holds goes on as it is.
: >"$T/gh.log"
rc=0
(unset GH_CONFIG_DIR GITHUB_TOKEN; GH_TOKEN=the-callers PATH="$T/ghbin:$PATH" python3 -I "$here/repo_check.py" oldowner/thing >"$T/repo3.log" 2>&1) || rc=$?
check "repo_check.py with no gh_config_dir uses the caller's own gh login" \
	'[ $rc = 0 ] && ! grep -q "auth token" "$T/gh.log" && [ -z "$(grep "gh api" "$T/gh.log" | grep -v "config= token=the-callers")" ]'
rc=0
PATH="$T/ghbin:$PATH" python3 -I "$here/repo_check.py" nobody/gone >"$T/repo2.log" 2>&1 || rc=$?
check "repo_check.py says when a repo isn't there, and exits 1" '[ $rc = 1 ] && grep -q "nobody/gone: not found" "$T/repo2.log"'

rm -rf "$T"
echo "all passed"
