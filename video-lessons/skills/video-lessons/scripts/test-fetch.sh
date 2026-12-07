#!/bin/sh
# test-fetch.sh: check when fetch.sh takes your Instagram login, with
# stand-ins for yt-dlp (uvx) and the Chrome profile's cookies (node), in a new
# temp folder, with settings of its own. Fetches nothing and reads no cookies;
# takes a second or two.
# Prints "all passed", or the first check that failed (exit 1).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d -t vl-fetchtest)
mkdir -p "$T/bin"
# yt-dlp, by the link: OPEN comes for anyone, WALL only with a login, NET never,
# and NOVID is a post with a picture and no video. calls.log notes each call,
# with or without cookies.
cat >"$T/bin/uvx" <<'EOF'
#!/bin/sh
T=$(cd "$(dirname "$0")/.." && pwd)
url="" cookies=no skip=no prev="" outs=""
for a in "$@"; do
	[ "$prev" = -o ] && outs="$outs $a"
	case $a in --cookies) cookies=yes ;; --skip-download) skip=yes ;; https://*) url=$a ;; esac
	prev=$a
done
id=${url##*/}
echo "$id cookies=$cookies" >>"$T/calls.log"
case $id in
*WALL*)
	if [ "$cookies" = no ]; then
		echo "ERROR: [Instagram] $id: Requested content is not available, rate-limit reached or login required. Use --cookies, --cookies-from-browser, --username and --password, --netrc-cmd, or --netrc (instagram) to provide account credentials" >&2
		exit 1
	fi ;;
*NET*)
	echo "ERROR: [Instagram] $id: Unable to download webpage: <urlopen error [Errno 8] nodename nor servname provided, or not known>" >&2
	exit 1 ;;
*NOVID*)
	if [ "$skip" = no ]; then
		echo "ERROR: [Instagram] $id: There is no video in this post" >&2
		exit 1
	fi
	for o in $outs; do
		case $o in
		infojson:*) f=$(printf '%s' "${o#infojson:}" | sed 's/%(playlist_index|)s//; s/%(ext)s/info.json/'); printf '{"id": "%s"}\n' "$id" >"$f" ;;
		pl_infojson:*) ;;
		*) f=$(printf '%s' "$o" | sed 's/%(playlist_index|)s//; s/%(ext)s/jpg/'); : >"$f" ;;
		esac
	done
	exit 0 ;;
esac
for o in $outs; do
	f=$(printf '%s' "$o" | sed 's/%(ext)s/mp4/')
	: >"$f"
	printf '{"id": "%s"}\n' "$id" >"${f%.mp4}.info.json"
done
EOF
# The profile's cookies: exported only while $T/signed-in is there.
cat >"$T/bin/node" <<'EOF'
#!/bin/sh
T=$(cd "$(dirname "$0")/.." && pwd)
echo "node $*" >>"$T/node.log"
[ -f "$T/signed-in" ] || exit 3
prev=""
for a in "$@"; do [ "$prev" = --export ] && echo "# Netscape HTTP Cookie File" >"$a"; prev=$a; done
EOF
chmod +x "$T/bin/uvx" "$T/bin/node"
PATH="$T/bin:$PATH"
# Settings of the test's own, never yours: the profile's port comes from them.
printf '{"ig_port": 9444}\n' >"$T/config.json"
export VL_CONFIG="$T/config.json"
unset IG_CDP_PORT
check() { if eval "$2"; then echo "ok: $1"; else echo "FAILED: $1 (see $T)"; exit 1; fi; }
run() { rc=0; sh "$here/fetch.sh" "$1" "$T/out/$2" >"$T/$2.log" 2>&1 || rc=$?; }
called() { grep -q -F -x "$1 cookies=$2" "$T/calls.log"; }

run https://www.instagram.com/reel/OPEN1 open1
check "a reel anyone can see comes with no login, and the profile's cookies are never read" \
	'[ $rc = 0 ] && [ -f "$T/out/open1/video.mp4" ] && called OPEN1 no && ! called OPEN1 yes && [ ! -f "$T/node.log" ]'
run https://www.instagram.com/reel/WALL1 wall1
check "one Instagram shows only with a login, while the profile is signed out: exit 3" \
	'[ $rc = 3 ] && called WALL1 no && ! called WALL1 yes && grep -q "signed in" "$T/wall1.log"'
touch "$T/signed-in"
run https://www.instagram.com/reel/WALL2 wall2
check "signed in, it is asked again with the login, and it comes" \
	'[ $rc = 0 ] && [ -f "$T/out/wall2/video.mp4" ] && called WALL2 no && called WALL2 yes'
check "the cookies come from the profile on the port the settings name" \
	'grep -q "igcookies.mjs 9444 --export" "$T/node.log" && ! grep -v -q "igcookies.mjs 9444 " "$T/node.log"'
run https://www.instagram.com/reel/NET1 net1
check "a fetch that fails for another reason isn't tried again with the login" \
	'[ $rc = 1 ] && called NET1 no && ! called NET1 yes'
run https://www.instagram.com/p/NOVID1 novid1
check "a post with no video isn't taken for a login wall: its picture comes, with no login" \
	'[ $rc = 0 ] && [ -f "$T/out/novid1/post.jpg" ] && [ -f "$T/out/novid1/video.info.json" ] && ! called NOVID1 yes'
run "https://www.youtube.com/watch?v=WALL3" yt1
check "a link that isn't Instagram never takes Instagram's login" \
	'[ $rc = 1 ] && called "watch?v=WALL3" no && ! called "watch?v=WALL3" yes'
rm -rf "$T"
echo "all passed"
