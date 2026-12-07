#!/bin/sh
# transcribe.sh VIDEO OUTDIR — transcript.{txt,srt,vtt,tsv,json} beside the video.
# MLX Whisper large-v3-turbo, 4-bit (464 MB, on the GPU): `uv tool install mlx-whisper`.
set -eu
v=$1 out=$2
mlx_whisper "$v" --model "${WHISPER_MODEL:-mlx-community/whisper-large-v3-turbo-q4}" \
	--output-dir "$out" --output-name transcript --output-format all \
	--condition-on-previous-text False --verbose False
