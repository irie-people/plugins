#!/bin/sh
# fetch.sh URL OUTDIR — download one video, its caption and details into OUTDIR.
# An Instagram post (/p/) with no video is a picture, or a carousel of them: then
# OUTDIR gets its caption and details (video.info.json) and the pictures, post.jpg,
# or post1.jpg, post2.jpg... in the carousel's order. Untrusted: read, never run.
# Instagram is asked with no login first: it often shows a public post to anyone
# (caption, sound and video), and a fetch with no login can't get your account
# checked. Only a call it refuses for want of a login runs again with yours: the
# cookies of the separate Chrome profile you signed in to (the settings' ig_profile,
# its debugging port ig_port; IG_CDP_PORT overrides the port), exported to a
# private temp file that is deleted on exit. Exit 3: Instagram wants a login, and
# that profile isn't signed in. Test: sh scripts/test-fetch.sh
set -eu
url=$1 out=$2
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"
case $url in
/*) cp "$url" "$out/video.${url##*.}"; exit 0 ;;
esac
tmp=$(mktemp -d -t vl-fetch)
trap 'rm -rf "$tmp"' EXIT INT TERM
cookies=""
# yt-dlp is pinned; bump it when a site's extractor breaks.
ytdlp() {
	# shellcheck disable=SC2086
	uvx "yt-dlp@${YTDLP_VERSION:-2026.10.26}" --no-progress --no-playlist --write-info-json \
		--sleep-requests 2 $cookies "$@"
}
# Instagram refused for want of a login: yt-dlp's login errors all name
# --cookies, and its other logged-out answers are a rate limit or an HTTP 400,
# 401, 403 or 429. A post with no video is not that.
walled() {
	grep '^ERROR:' "$tmp/err" | grep -v -e 'No video formats found' -e 'There is no video in this post' |
		grep -q -i -e login -e cookies -e rate-limit -e 'HTTP Error 40[013]' -e 'HTTP Error 429'
}
# yt: yt-dlp, its errors kept in $tmp/err too; for Instagram, once more with
# your login when it wants one, and the calls after it keep the login.
yt() {
	rc=0
	ytdlp "$@" 2>"$tmp/err" || rc=$?
	cat "$tmp/err" >&2
	case $url in *instagram.com*) ;; *) return "$rc" ;; esac
	if [ "$rc" -eq 0 ] || [ -n "$cookies" ] || ! walled; then
		return "$rc"
	fi
	port=${IG_CDP_PORT:-$(python3 -I "$here/settings.py" ig_port)}
	if ! node "$here/igcookies.mjs" "$port" --export "$tmp/cookies.txt" >/dev/null; then
		echo "fetch: Instagram wants a login for this, and the separate Chrome profile isn't signed in" >&2
		exit 3
	fi
	echo "fetch: Instagram wants a login for this: again with the separate Chrome profile's" >&2
	cookies="--cookies $tmp/cookies.txt"
	rc=0
	ytdlp "$@" 2>"$tmp/err" || rc=$?
	cat "$tmp/err" >&2
	return "$rc"
}
rc=0
yt -f "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b" --merge-output-format mp4 \
	-o "$out/video.%(ext)s" "$url" || rc=$?
[ "$rc" -ne 0 ] || exit 0

# It failed. When the only errors were "no video", the post is pictures: take
# them. Any other error stays a failure, to be tried again later.
case $url in *instagram.com/p/*) ;; *) exit "$rc" ;; esac
if grep '^ERROR:' "$tmp/err" | grep -q -v -e 'No video formats found' -e 'There is no video in this post' ||
	! grep -q -e 'No video formats found' -e 'There is no video in this post' "$tmp/err"; then
	exit "$rc"
fi
echo "fetch: no video in this post: getting its caption and pictures instead" >&2
yt --ignore-no-formats-error --skip-download --write-thumbnail \
	-o "$out/post%(playlist_index|)s.%(ext)s" -o "infojson:$tmp/post%(playlist_index|)s.%(ext)s" \
	-o "pl_infojson:$out/video.%(ext)s" "$url"
# Every slide's picture must be there (yt-dlp only warns when one fails), and a
# slide with a length is a video it couldn't get, not a picture.
n=0
for j in "$tmp"/post*.info.json; do
	[ -f "$j" ] || continue
	p=${j##*/}
	p=${p%.info.json}
	if ! ls "$out/$p".* 2>/dev/null | grep -q -v '\.txt$'; then
		echo "fetch: the picture $p didn't come; left for the next run" >&2
		exit 1
	fi
	n=$((n + 1))
done
if [ "$n" -eq 0 ]; then
	echo "fetch: no pictures came either" >&2
	exit 1
fi
if ! python3 -I -c 'import json,sys; js=[json.load(open(p)) for p in sys.argv[1:]]; sys.exit(any(j.get("duration") and not j.get("formats") for j in js))' "$tmp"/post*.info.json; then
	echo "fetch: a video in this post had nothing to download; left for the next run" >&2
	rm -f "$out"/post*.*
	exit 1
fi
# A single picture's details come as its own; a carousel's are the post's.
[ ! -f "$tmp/post.info.json" ] || mv -f "$tmp/post.info.json" "$out/video.info.json"
[ -f "$out/video.info.json" ] || { echo "fetch: no caption or details came" >&2; exit 1; }
