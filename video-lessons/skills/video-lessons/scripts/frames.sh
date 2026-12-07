#!/bin/sh
# frames.sh VIDEO OUTDIR [EVERY] — what is on screen, for reading the graphics.
#   frames/tNNN.jpg  one frame every EVERY seconds, 720 px wide: by default every
#                    2 s, or every 0.5 s for a video under 20 s, where a silent demo
#                    can show its result for a second (frames/every.txt says which)
#   frames/scenes.txt  the times of scene cuts
#   sheetNN.jpg  contact sheets, 5x2 frames (portrait) or 3x3, with their times
#   frames/tNNN.txt  the text Tesseract finds in each frame, as it found it, and
#                    tNNN.tsv, each word of it with Tesseract's confidence
#   frames/mNNN.tsv  the same for the mirror image, at twice the size, of each
#                    frame whose text reads as junk (a mirrored screen, such as a
#                    laptop filmed in a selfie view); only those, as OCR is most
#                    of a reel's time
#   ocr.txt  that text with each line once, at the first frame it shows in
#            (ocr_lines.py: a scrolling page no longer repeats in every frame;
#            a row read from a mirror image is marked "(mirrored)")
# A full-size frame, or a 2x crop of one, at any time: frame-at.sh.
# Test: sh scripts/test-frames.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
v=$1 out=$2
if [ $# -ge 3 ]; then
	every=$3
else
	len=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$v" 2>/dev/null || :)
	every=$(awk -v d="$len" 'BEGIN { print (d + 0 > 0 && d + 0 < 20) ? 0.5 : 2 }')
fi
# The sheets' times: whole seconds, or tenths when the frames are closer.
case $every in
*.*) label='%{eif\:floor(t)\:d}.%{eif\:round(t*10)-floor(t)*10\:d}s' ;;
*) label='%{eif\:t\:d}s' ;;
esac
font=/System/Library/Fonts/Supplemental/Arial\ Bold.ttf
mkdir -p "$out/frames"
rm -f "$out"/frames/t*.jpg "$out"/frames/t*.txt "$out"/frames/t*.tsv "$out"/frames/m*.tsv "$out"/frames/m*.png "$out"/sheet*.jpg
printf '%s\n' "$every" >"$out/frames/every.txt"
ffmpeg -loglevel error -y -i "$v" -vf "fps=1/$every,scale=720:-2" -q:v 3 "$out/frames/t%03d.jpg"
ffmpeg -hide_banner -nostats -i "$v" -vf "select='gt(scene,0.3)',showinfo" -f null - 2>&1 |
	grep -o 'pts_time:[0-9.]*' | cut -d: -f2 >"$out/frames/scenes.txt" || true
# portrait (reels): 5x2 frames 300 px wide; landscape: 3x3 frames 480 px wide
wh=$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 "$v")
if [ "${wh%,*}" -lt "${wh#*,}" ]; then w=300 grid=5x2; else w=480 grid=3x3; fi
ffmpeg -loglevel error -y -i "$v" -vf "fps=1/$every,scale=$w:-2,drawtext=fontfile='$font':text='$label':x=8:y=8:fontsize=24:fontcolor=white:box=1:boxcolor=black@0.6:boxborderw=5,tile=$grid:padding=4:color=white" -q:v 3 "$out/sheet%02d.jpg"
for f in "$out"/frames/t*.jpg; do
	tesseract "$f" "${f%.jpg}" --psm 11 txt tsv >/dev/null 2>&1 || : >"${f%.jpg}.txt"
done
# A mirrored screen reads as junk: read those frames again, flipped and at twice
# the size (small screen text reads better so).
# Nothing in the loop may read stdin: it holds the list (ffmpeg would eat it).
python3 -I "$here/ocr_lines.py" --junk "$out" | while IFS= read -r n; do
	m=$out/frames/m$n
	if ffmpeg -nostdin -loglevel error -y -i "$out/frames/t$n.jpg" -vf "hflip,scale=iw*2:-2:flags=lanczos" "$m.png" </dev/null; then
		tesseract "$m.png" "$m" --psm 11 tsv </dev/null >/dev/null 2>&1 || :
	fi
	rm -f "$m.png"
done
python3 -I "$here/ocr_lines.py" "$out" "$every" >"$out/ocr.txt"
