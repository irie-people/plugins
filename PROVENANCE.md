# Provenance

The library's plugins are written from public documentation, the tools'
own `--help`, and public open-source packages. Every source that shaped
the code is listed here, with when it was read and what it was used for.
The packages a plugin is built from, with their licences, are in its
THIRD_PARTY.md.

A plugin may keep its sources in a file of its own, named here:

- Kindling: [kindling/docs/SOURCES.md](kindling/docs/SOURCES.md), with its
  crates in [kindling/THIRD_PARTY.md](kindling/THIRD_PARTY.md).
- DuckDuckGo bookmarks:
  [ddg-bookmarks/PROVENANCE.md](ddg-bookmarks/PROVENANCE.md).

## Sources

| Date | Source | Used for |
|---|---|---|
| 2026-12-06 | Irie, https://github.com/irie-people/irie (Apache-2.0): docs/DESIGN.md §4.17, docs/proposals/plugin-panes.md and internal/plugins (the manifest's keys, the helper's status file, the pin) | `excalidraw/excalidraw.toml`, the helper's `--status` file, the READMEs' install steps |
| 2026-12-06 | @excalidraw/excalidraw 0.18.1, https://www.npmjs.com/package/@excalidraw/excalidraw (MIT; repository https://github.com/excalidraw/excalidraw): its README (`EXCALIDRAW_ASSET_PATH`), its type definitions in `dist/types` (the `Excalidraw` component's props, `convertToExcalidrawElements`, `serializeAsJSON`, `restore`), its `dist/prod/fonts` | `excalidraw/web/src` (the editor page, elements in short, saving), `excalidraw/web/public/asset-path.js` (fonts served locally) |
| 2026-12-06 | @excalidraw/mermaid-to-excalidraw 2.2.2, https://www.npmjs.com/package/@excalidraw/mermaid-to-excalidraw (MIT) | `excalidraw-local mermaid` and its drawing in the page |
| 2026-12-06 | https://registry.npmjs.org/ (`npm view`: versions, publish dates, peer dependencies) | Choosing the pinned versions in `excalidraw/web/package.json` |
| 2026-12-06 | https://crates.io/api/v1/crates/ (versions and publish dates) | Choosing the pinned versions in `excalidraw/Cargo.toml` |
| 2026-12-06 | axum 0.8.9, tokio 1.54.1, serde 1.0.229, serde_json and futures-util 0.3.34: their docs and sources in Cargo's registry copies (MIT or Apache-2.0, as each crate says) | `excalidraw/src/serve.rs` (routes, the event stream, shutdown), `excalidraw/src/files.rs` |
| 2026-12-06 | https://github.com/excalidraw/excalidraw (the fonts' licences) | `excalidraw/THIRD_PARTY.md` |
| 2026-12-06 | Irie, https://github.com/irie-people/irie (Apache-2.0): internal/plugins (each built-in plugin's title, summary and order) and docs/proposals | README.md, "Plugins that come with Irie" |

## Video lessons

Video lessons began as a personal pipeline, written without a record of
its sources, and was made general for the library on 2026-12-06. Each row
below names the public documentation of a tool or format it uses. Each
link was checked on that day. Where a row says "checked against", the
code was compared with that source and nothing was taken from it.

| Date | Source | Used for |
|---|---|---|
| 2026-12-06 | Irie, https://github.com/irie-people/irie (Apache-2.0): docs/DESIGN.md §4.17 (helpers, the status file, skills, the pin), docs/MAC.md "Signing", `irie ctl spawn`, `list`, `close`, `space` and `ctx show`, `irie away` | `video-lessons/video-lessons.toml`, listen.py's sessions and status file, the sign-in brief, the README's install steps |
| 2026-12-06 | yt-dlp 2026.10.26, https://github.com/yt-dlp/yt-dlp (Unlicense): its README's options and output templates | `fetch.sh` |
| 2026-12-06 | uv, https://docs.astral.sh/uv/ (MIT or Apache-2.0): `uvx tool@version`, `uv run --no-project --no-config --with`, `uv tool install` | `fetch.sh`, `pdftext.sh`, the README |
| 2026-12-06 | FFmpeg, https://ffmpeg.org/ffmpeg-filters.html and https://ffmpeg.org/ffprobe.html (LGPL-2.1-or-later; GPL builds) | `frames.sh`, `frame-at.sh`, `test-frames.sh` |
| 2026-12-06 | Tesseract, https://tesseract-ocr.github.io/tessdoc/ (Apache-2.0): `--psm 11`, txt and tsv output | `frames.sh`, `ocr_lines.py`, `process.sh`, `frame-at.sh` |
| 2026-12-06 | mlx-whisper 0.4.3, https://pypi.org/project/mlx-whisper/ (MIT; https://github.com/ml-explore/mlx-examples) | `transcribe.sh` |
| 2026-12-06 | https://huggingface.co/mlx-community/whisper-large-v3-turbo-q4, converted from https://huggingface.co/openai/whisper-large-v3-turbo (MIT) | `transcribe.sh`'s default model, THIRD_PARTY.md |
| 2026-12-06 | Chrome DevTools Protocol, https://chromedevtools.github.io/devtools-protocol/ | `igcookies.mjs`, `igclose.mjs`, `iglogin.mjs`, listen.py's `cdp_up`, `test-igclose.sh` |
| 2026-12-06 | https://developer.chrome.com/docs/chromium/headless | listen.py's `ensure_instagram`, the sign-in brief |
| 2026-12-06 | https://curl.se/docs/http-cookies.html (the Netscape cookie file format) | `igcookies.mjs --export` |
| 2026-12-06 | RFC 6455, https://www.rfc-editor.org/rfc/rfc6455 | `test-igclose.sh`'s stand-in debugging port |
| 2026-12-06 | GitHub's REST API, https://docs.github.com/en/rest/repos/repos, and gh (MIT), https://cli.github.com/manual/gh_api | `repo_check.py` |
| 2026-12-06 | https://www.crossref.org/blog/dois-and-matching-regular-expressions/ | `packet.py`'s DOI pattern |
| 2026-12-06 | https://info.arxiv.org/help/arxiv_identifier.html | `packet.py`'s arXiv patterns |
| 2026-12-06 | pypdf 7.0.0, https://pypdf.readthedocs.io/ (BSD-3-Clause) | `pdftext.py` |
| 2026-12-06 | https://docs.python.org/3/library/sqlite3.html and https://www.sqlite.org/uri.html | `find_links.py` opening Messages' database read-only, the locks in listen.py and process.sh |
| 2026-12-06 | Messages' database, which Apple doesn't document: checked against imessage-exporter's table names, https://github.com/ReagentX/imessage-exporter (GPL-3.0; nothing taken), and Apple's reference date, https://developer.apple.com/documentation/corefoundation/cfabsolutetime | `find_links.py`'s query (`message`, `chat`, `chat_message_join`, `attachment`, `message_attachment_join`) and its dates (nanoseconds from 2001-01-01) |
| 2026-12-06 | The typedstream format's integer tags, checked against python-typedstream, https://github.com/dgelessus/python-typedstream (LGPL-3.0-or-later; nothing taken): -127 (0x81) is followed by two bytes, -126 (0x82) by four | `find_links.py`'s `decode_body` |
| 2026-12-06 | PDF Reference 1.4, https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.4.pdf | The two-page PDF `test-frames.sh` writes |
| 2026-12-06 | Node.js 22, https://nodejs.org/docs/latest-v22.x/api/ (MIT) | The `.mjs` scripts |
| 2026-12-06 | https://code.claude.com/docs/en/skills | SKILL.md, skill-template.md, and the briefs' rule against commands that run when a skill loads |
| 2026-12-06 | Instagram's Terms of Use, https://help.instagram.com/581066165581870 | The README's Instagram section |
| 2026-12-06 | https://cgit.freebsd.org/src/tree/share/dict/README (web2, the word list macOS ships) | `ocr_lines.py`'s dictionary, THIRD_PARTY.md |
