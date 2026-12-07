#!/bin/sh
# frame-at.sh REEL_DIR|VIDEO TIME [X,Y,W,H] [--ocr] — the frame at TIME at the
# video's full size, to read numbers, charts, maps and app screens from. The
# packet's frames are 720 px wide and its OCR misreads small text and numbers
# (a map's $1.4B came out as $14B), so look at this picture instead.
#   TIME     seconds (8, 8.5) or m:ss (0:08, 1:02.5), as packet.md shows them
#   X,Y,W,H  only this part of the frame, in percent of its width and height from
#            the top left (0,85,100,15 is the bottom 15%), at twice its size: small
#            text, such as an app's status line, reads best so (the Read tool
#            shrinks a big picture, so crop rather than look at a whole frame)
#   --ocr    also print the text Tesseract reads in it (fine for words; for
#            numbers, trust the picture)
# Writes REEL_DIR/look/at-<seconds>s[-X-Y-W-H].png and prints its path and size.
# Test: sh scripts/test-frames.sh
set -eu
usage() {
	echo "usage: frame-at.sh REEL_DIR|VIDEO TIME [X,Y,W,H] [--ocr]" >&2
	exit 2
}
ocr=0 src="" at="" region=""
for a; do
	case $a in
	--ocr) ocr=1 ;;
	-*) usage ;;
	*)
		if [ -z "$src" ]; then
			src=$a
		elif [ -z "$at" ]; then
			at=$a
		elif [ -z "$region" ]; then
			region=$a
		else
			usage
		fi
		;;
	esac
done
[ -n "$src" ] && [ -n "$at" ] || usage
if [ -d "$src" ]; then
	dir=$src
	v=$(ls "$src"/video.* 2>/dev/null | grep -v '\.json$' | head -1)
else
	dir=$(dirname "$src") v=$src
fi
[ -n "$v" ] && [ -f "$v" ] || {
	echo "frame-at: no video in $src" >&2
	exit 1
}
secs=$(printf '%s\n' "$at" | awk -F: '
	/^[0-9]+(\.[0-9]+)?$/ { print $1 + 0; exit }
	/^[0-9]+:[0-9]+(\.[0-9]+)?$/ { print $1 * 60 + $2; exit }
	/^[0-9]+:[0-9]+:[0-9]+(\.[0-9]+)?$/ { print $1 * 3600 + $2 * 60 + $3; exit }')
[ -n "$secs" ] || {
	echo "frame-at: TIME is seconds (8.5) or m:ss (0:08), not $at" >&2
	exit 2
}
name=at-${secs}s
vf=""
if [ -n "$region" ]; then
	vf=$(printf '%s\n' "$region" | awk -F, '
		NF == 4 && /^[0-9.]+,[0-9.]+,[0-9.]+,[0-9.]+$/ && $3 > 0 && $4 > 0 && $1 + $3 <= 100 && $2 + $4 <= 100 {
			printf "crop=iw*%s/100:ih*%s/100:iw*%s/100:ih*%s/100,scale=iw*2:ih*2:flags=lanczos", $3, $4, $1, $2 }')
	[ -n "$vf" ] || {
		echo "frame-at: X,Y,W,H is four numbers, in percent, inside the frame (0,85,100,15 is the bottom 15%), not $region" >&2
		exit 2
	}
	name=$name-$(printf '%s' "$region" | tr , -)
fi
mkdir -p "$dir/look"
o=$dir/look/$name.png
rm -f "$o"
if [ -n "$vf" ]; then
	ffmpeg -nostdin -loglevel error -y -ss "$secs" -i "$v" -frames:v 1 -vf "$vf" "$o"
else
	ffmpeg -nostdin -loglevel error -y -ss "$secs" -i "$v" -frames:v 1 "$o"
fi
[ -s "$o" ] || {
	echo "frame-at: no frame at ${secs}s (is the video that long?)" >&2
	exit 1
}
echo "$o ($(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=s=x:p=0 "$o") px)"
if [ "$ocr" -eq 1 ]; then
	tesseract "$o" - --psm 11 2>/dev/null | grep -v '^[[:space:]]*$' || :
fi
