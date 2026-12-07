#!/bin/sh
# pdftext.sh PDF|URL — a paper's text, page by page, on stdout, for when the
# Read tool can't open a PDF (it needs poppler) and WebFetch hands one back as binary.
# pypdf, pinned, through uv: nothing to compile or install. An https URL is
# fetched into a new temp folder first (deleted on exit); the PDF is only read.
# Before a PDF, try arxiv.org/html/ID or PubMed Central's full text with
# WebFetch: they read as plain pages. Test: sh scripts/test-frames.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
[ $# -eq 1 ] || {
	echo "usage: pdftext.sh PDF|URL" >&2
	exit 2
}
src=$1
tmp=$(mktemp -d -t vl-pdf)
trap 'rm -rf "$tmp"' EXIT INT TERM
case $src in
https://*)
	curl -fsSL --proto '=https' --proto-redir '=https' --max-time 120 --max-filesize 104857600 \
		-o "$tmp/paper.pdf" "$src"
	;;
*://*)
	echo "pdftext: only https links" >&2
	exit 2
	;;
*) cp "$src" "$tmp/paper.pdf" ;;
esac
if ! head -c 1024 "$tmp/paper.pdf" | grep -a -q '%PDF-'; then
	echo "pdftext: $1 is not a PDF (a login or cookie page instead?)" >&2
	exit 1
fi
# pypdf is pinned; bump it when it can't read a paper. uv runs in the temp
# folder with --no-config, so a uv.toml where the session stands (a cloned
# repo, say) can't point it at another package index.
cd "$tmp"
uv run --quiet --no-project --no-config --with "pypdf==${PYPDF_VERSION:-7.0.0}" python -I "$here/pdftext.py" paper.pdf
