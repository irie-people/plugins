# Third-party software

Video lessons is under the Apache License 2.0, as the rest of Irie People's
plugin library is (../LICENSE). It bundles no one else's code: its scripts
are its own, written in Python, POSIX shell and JavaScript, and use only
the standard libraries of Python and Node.js. The programs below are ones
it runs, which you install yourself, or which `uv` fetches, at the pinned
version, when they first run. Each is under its own licence, as its
project says, and brings its own dependencies, such as MLX Whisper's
Python packages, under theirs.

## Programs it runs

| Program | Version | Licence | What for |
|---|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | 2026.10.26, pinned (`uvx yt-dlp@2026.10.26`) | Unlicense | Downloading each video, its caption and details, or a post's pictures |
| [uv](https://github.com/astral-sh/uv) (`uv`, `uvx`) | any | MIT OR Apache-2.0 | Running the pinned yt-dlp and pypdf without installing them |
| [pypdf](https://github.com/py-pdf/pypdf) | 7.0.0, pinned (`uv run --with pypdf==7.0.0`) | BSD-3-Clause | A paper's text, page by page (`pdftext.sh`) |
| [FFmpeg](https://ffmpeg.org/) (`ffmpeg`, `ffprobe`) | any recent | LGPL-2.1-or-later; builds with its GPL parts, such as Homebrew's, GPL-2.0-or-later or GPL-3.0-or-later | Frames, scene cuts, contact sheets, a frame at a time |
| [Tesseract OCR](https://github.com/tesseract-ocr/tesseract) (`tesseract`, with its English `eng.traineddata`) | 5 | Apache-2.0 | The text on each frame and picture |
| [MLX Whisper](https://pypi.org/project/mlx-whisper/) (`mlx_whisper`), from [ml-explore/mlx-examples](https://github.com/ml-explore/mlx-examples), on [MLX](https://github.com/ml-explore/mlx) | 0.4 | MIT (MLX: MIT) | The transcript |
| [Node.js](https://nodejs.org/) | 22 or later | MIT | `igcookies.mjs`, `igclose.mjs`, `iglogin.mjs`, which speak the Chrome DevTools Protocol |
| [Google Chrome](https://www.google.com/chrome/) | any recent | Proprietary: Google Chrome's Terms of Service | The separate profile you sign in to Instagram in |
| [GitHub CLI](https://github.com/cli/cli) (`gh`) | any recent | MIT | `repo_check.py`'s calls to GitHub's REST API |
| [Python](https://www.python.org/) (`/usr/bin/python3`) | 3.9 or later | PSF-2.0 | The listener and the scripts, with its standard library only |
| [curl](https://curl.se/) | macOS's own | curl (an MIT-style licence) | Fetching a paper's PDF (`pdftext.sh`) |
| [Irie](https://github.com/irie-people/irie) (`irie`) | 1.10 or later | Apache-2.0 | Running the listener, starting and closing sessions (`irie ctl`), keeping windows out of sight (`irie away`) |

## The speech model

| Model | Licence | What for |
|---|---|---|
| [mlx-community/whisper-large-v3-turbo-q4](https://huggingface.co/mlx-community/whisper-large-v3-turbo-q4), downloaded by MLX Whisper on first use | Converted to MLX, and to 4 bits, from [openai/whisper-large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo), which is under the MIT licence; the conversion's model card names no licence of its own | The transcript (`WHISPER_MODEL` names another) |

## Parts of macOS it reads

| Part | Licence | What for |
|---|---|---|
| Messages' database, `~/Library/Messages/chat.db`, read-only | Apple's, part of macOS; only its rows are read, never its code | Finding the videos you texted yourself |
| `/usr/share/dict/words`, Webster's Second International (1934), whose copyright has lapsed, as the file's README says | Public domain | Telling a real word from OCR junk (`ocr_lines.py`) |
| `/System/Library/Fonts/Supplemental/Arial.ttf` and `Arial Bold.ttf` | Licensed with macOS | The times drawn on contact sheets (`frames.sh`), and the test videos (`test-frames.sh`), on your own computer only |
