#!/bin/sh
# process.sh [--since YYYY-MM-DD] [--all-chats] — fetch, transcribe and frame every
# video you texted yourself that ~/Documents/Reels/index.jsonl doesn't list
# (an image post: fetch its pictures and read their text). Each lands in
# ~/Documents/Reels/<id>/ with packet.md to read first. REELS_DIR names another
# folder for them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=${REELS_DIR:-$HOME/Documents/Reels}
index=$root/index.jsonl
mkdir -p "$root"
# One run at a time: the listener's (listen.py) and any started by hand wait
# for each other on this lock (macOS has no flock(1), so Python holds it).
if [ -z "${VL_LOCKED:-}" ]; then
	VL_LOCKED=1 exec python3 -I -c 'import fcntl,os,sys; f=open(sys.argv[1],"a"); fcntl.flock(f,fcntl.LOCK_EX); os.set_inheritable(f.fileno(),True); os.execvp("sh",["sh"]+sys.argv[2:])' "$root/.process.lock" "$0" "$@"
fi
python3 -I "$here/find_links.py" --new "$index" "$@" >"$root/.queue"
signin=0
while IFS= read -r link; do
	id=$(printf '%s' "$link" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["id"])')
	url=$(printf '%s' "$link" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["url"])')
	dir=$root/$id
	echo "== $id"
	case $url in
	*instagram.com*)
		if [ "$signin" -eq 1 ]; then
			echo "   waits for the Instagram sign-in" >&2
			continue
		fi
		;;
	esac
	rc=0
	"$here/fetch.sh" "$url" "$dir" </dev/null || rc=$?
	if [ "$rc" -eq 3 ]; then
		# Instagram wants a login and its profile is signed out: no more Instagram
		# fetches this run (they'd meet the same wall), but the other links go on.
		echo "   Instagram wants a login and its Chrome profile is signed out: its links wait; sign in there (iglogin.mjs)" >&2
		signin=1
		continue
	elif [ "$rc" -ne 0 ]; then
		echo "   fetch failed; left for the next run" >&2
		continue
	fi
	v=$(ls "$dir"/video.* 2>/dev/null | grep -v '\.json$' | head -1)
	if [ -n "$v" ]; then
		"$here/transcribe.sh" "$v" "$dir" </dev/null
		"$here/frames.sh" "$v" "$dir" </dev/null
	fi
	# An image post has pictures instead (fetch.sh: post.jpg, or post1.jpg... for a
	# carousel): Tesseract reads each one's text into post.txt, post1.txt...
	pics=0
	for p in "$dir"/post*.*; do
		case $p in *.txt | *.json) continue ;; esac
		[ -f "$p" ] || continue
		tesseract "$p" "${p%.*}" </dev/null >/dev/null 2>&1 || : >"${p%.*}.txt"
		pics=$((pics + 1))
	done
	if [ -z "$v" ] && [ "$pics" -eq 0 ]; then
		echo "   neither a video nor pictures came; left for the next run" >&2
		continue
	fi
	python3 -I "$here/packet.py" "$dir" "$link" </dev/null
	printf '%s\n' "$link" >>"$index"
	sleep 3
done <"$root/.queue"
rm -f "$root/.queue"
[ "$signin" -eq 0 ] || exit 3
