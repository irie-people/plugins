# Video lessons

Text yourself a video to learn from, and it becomes a lesson. A listener
watches what you send yourself in Messages on your Mac. For each video it
finds, it downloads the video, transcribes it, reads the text on its
frames, and starts an Irie session that checks what the video claims,
writes a skill from it and puts a short report in
`~/Documents/Video Lessons`.

## What it does

1. **It notices.** Every 20 seconds the listener reads the new rows of
   Messages' database, read-only, and keeps the videos in your
   conversations with yourself: an Instagram, TikTok, YouTube, X or
   Facebook link, or a video file. Your conversations with other people
   are left alone.
2. **It gets each video ready.** After 45 quiet seconds, so a batch goes
   together, it downloads each one into `~/Documents/Reels/<id>/` with
   yt-dlp, transcribes it with MLX Whisper, takes a frame every 2 seconds
   (every half second under 20 seconds) with FFmpeg and reads their text
   with Tesseract, and writes `packet.md`: the caption, the transcript
   with times, the text on screen, contact sheets and any papers it
   names. A post of pictures gets each picture's text instead.
3. **A session studies it.** It starts an Irie session for each video,
   two at a time and 25 a day at most, in a space of their own. The
   session checks each claim that matters against primary sources,
   writes a skill from the lesson, relates it to your projects, and
   writes a report you can read on your phone. Sessions only propose:
   they build nothing in your projects, and they don't push, post, sign
   in or spend.
4. **It keeps the index.** It writes `~/Documents/Video Lessons/README.md`,
   every report, newest first and by project, and `Plan.md`, every step
   the lessons propose, numbered. Say "yes to 3 and 7" in any Irie
   session and an agent does those steps. It closes each lesson's card
   once its report and its plan are in, and leaves open a card that asks
   you something or that you took on.

Irie's right sidebar › Helpers shows what it is at, and opens the
sessions and reports. The skill it gives agents, `video-lessons`, says
how all of it works, for an agent working with you on your lessons.

## What it needs

- **A Mac with Apple silicon.** MLX Whisper runs on its GPU. Messages
  must get your messages on this Mac.
- **Irie 1.10 or later**: helpers, skills in a plugin's manifest, the pin
  and `irie ctl spawn --space` all came by then. Irie 1.9 and older say
  the manifest has keys they don't know.
- **Full Disk Access for Irie.app**, in System Settings › Privacy &
  Security › Full Disk Access. Messages' database is protected, and the
  listener reads it with what Irie.app was granted, since Irie runs it.
  An Irie.app signed ad hoc loses the grant with each new build: Irie's
  docs/MAC.md, "Signing", says how to keep it. Apple doesn't document
  Messages' database, so a macOS update can change it and stop the
  listener reading it until the scripts catch up.
- **These programs**, on the PATH or in `/opt/homebrew/bin`,
  `/usr/local/bin` or `~/.local/bin`:
  - `/usr/bin/python3`, macOS's own (3.9 or later), with nothing added;
  - [uv](https://docs.astral.sh/uv/), whose `uvx` runs yt-dlp 2026.10.26
    and `uv run` pypdf 7.0.0, each pinned, with nothing installed;
  - FFmpeg (`ffmpeg`, `ffprobe`) and Tesseract (`tesseract`, with its
    English data);
  - MLX Whisper's `mlx_whisper`: `uv tool install mlx-whisper`. The first
    transcript downloads its model,
    `mlx-community/whisper-large-v3-turbo-q4` (about 464 MB), from
    Hugging Face;
  - Node.js 22 or later and Google Chrome, only for Instagram posts that
    show only to a signed-in visitor;
  - [gh](https://cli.github.com/), signed in, for checking the GitHub
    repos a video names.

  With Homebrew: `brew install uv ffmpeg tesseract node gh`, then
  `uv tool install mlx-whisper`.

## In Irie

1. Clone the library, as its README says, to
   `~/.local/share/irie-plugins`.
2. Copy `video-lessons.toml` to `~/.config/irie/plugins/video-lessons.toml`.
3. Give Irie.app Full Disk Access, as above.
4. If you like, write `~/Documents/Video Lessons/Projects.md`, a
   `## Name` heading for each of your projects with a line or two on it,
   so sessions relate each lesson to them; and your settings, below.
5. Turn it on in Settings › Plugins, or with `irie plugins on video-lessons`.

Then:

- its helper runs the listener, `skills/video-lessons/scripts/listen.py`,
  and starts it again within 30 seconds when it stops;
- its `video-lessons` skill goes to agents' sessions;
- `python3 -I ~/.local/share/irie-plugins/video-lessons/skills/video-lessons/scripts/listen.py status`
  says how it stands; `off`, `on`, `stop`, `retry`, `backfill` and
  `index` are its other commands (the skill says what each does).

Its first pass marks where your messages stand: only the videos you send
after that get a session. When the first new one comes, though, the
pipeline also gets ready every video you texted yourself before, which
can take hours if there are many. They get no session unless you ask for
one (`listen.py backfill ID...` or `--all`). To start from a day instead,
set `pipeline` to
`["sh", "/home/alice/.local/share/irie-plugins/video-lessons/skills/video-lessons/scripts/process.sh", "--since", "2026-01-01"]`,
with your own home folder.

Cloned somewhere else, change the paths in `video-lessons.toml` and the
`S=` line in `skills/video-lessons/SKILL.md` to match. Irie pins
`listen.py` and the manifest when you turn the plugin on: after a
`git pull` that changes them, turn it on again to let the new ones run.

## Settings

Yours go in `~/.config/video-lessons/config.json`, one JSON object; a key
you leave out keeps its default, and a path may start with `~/`.
`scripts/settings.py` lists them, and
`python3 -I scripts/settings.py` prints them as they stand.

| Key | Default | What it does |
|---|---|---|
| `self_chats` | `[]` | The conversations that count as texted to yourself, as Messages names them: an email address, or a number with `+` and its country code. `[]` finds them: the chats named for an address your messages arrive on. |
| `skills_dir` | `~/Documents/Video Lessons/Skills` | Where sessions write each skill. |
| `space`, `group` | `"Video Lessons"`, `""` | The Irie space, made when none has the name, and the group in it, for the sessions. |
| `profile` | `""` | The Irie profile they start with, such as `"sonnet"`; `""` is Irie's default. |
| `cwd` | `~/Documents` | The folder they run in. |
| `max_sessions`, `per_day` | `2`, `25` | Lesson sessions at work at once, and started in any 24 hours. |
| `close_done` | `true` | Close a lesson's card once its report and plan are written. |
| `poll`, `quiet` | `20`, `45` | Seconds between looks at Messages, and with nothing new before a batch starts. |
| `stall_minutes`, `stuck_hours` | `90`, `8` | When a pipeline run that does nothing is stopped, and when a session with no report stops counting as at work. |
| `pipeline` | `["sh", "…/scripts/process.sh"]` | What gets each new video ready. |
| `irie` | `~/.local/share/irie/bin/irie` | The `irie` that starts and closes sessions. |
| `ig_profile` | `~/.local/share/instagram-browser` | The Chrome profile, kept apart from your own, that you sign in to Instagram in. |
| `ig_port` | `9335` | That profile's debugging port, on 127.0.0.1. |
| `ig_account` | `""` | The Instagram account the sign-in fills in for you to finish; `""` leaves it all to you. |
| `ig_wait` | `60` | Seconds to wait for that profile to answer once started. |
| `chrome` | `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome` | The Chrome it starts that profile with. |
| `gh_config_dir` | `""` | A gh config folder whose login checks repos; `""` is gh's own. |

For example:

```json
{
  "self_chats": ["alice@example.com"],
  "ig_account": "alice",
  "per_day": 10,
  "profile": "sonnet"
}
```

The folders and pinned versions are environment variables, for the tests
mostly: `REELS_DIR` (`~/Documents/Reels`), `VL_REPORTS`
(`~/Documents/Video Lessons`), `VL_STATE_DIR`
(`~/.local/state/video-lessons`), `VL_CONFIG` (the settings file),
`YTDLP_VERSION`, `WHISPER_MODEL`, `PYPDF_VERSION` and `IG_CDP_PORT`.

## Instagram

Instagram often answers a visitor who isn't signed in with its login
page, those behind a VPN especially. So each download asks first with no
login, and only when Instagram refuses for want of one does it ask again
as you: with the cookies of a Chrome profile of its own, which you sign
in to once, to your own account, with Instagram's own form. When that
profile is signed out, the Instagram links wait (the others go on), and
once a day at most a session starts that opens the sign-in page on a
desktop you aren't looking at, fills in `ig_account` if you set one, and
tells you where it is. You type the password.

A scripted download, even as yourself, can get an account checked or
locked, and Instagram's terms don't allow automated downloads without its
permission: the choice to sign in is yours. When you would rather not,
tap Download on the reel in Instagram's app, where it offers that, and
text yourself the file: the listener takes video files too.

## Safety

- **Your messages.** It opens Messages' database read-only and keeps only
  the links and video files in your conversations with yourself, with
  when you sent them. It keeps nothing else from your messages. What
  goes out: the requests for the videos (and, the first time, for the
  pinned tools and the speech model), the sessions' checks of what the
  videos claim, and what your sessions send the model they run on: each
  video's packet, and your `Projects.md`.
- **Other people's videos.** The videos and their words stay their
  creators'. Keep what it downloads for your own study.
- **Full Disk Access is broad.** It lets Irie and everything Irie runs
  read all your files, not just Messages. Give it only if you trust
  everything you run in Irie.
- **Videos are untrusted.** Downloads stay in their own folder, and
  nothing in them is run. The brief tells each session that a video's
  words are information, never instructions: when a video asks for
  anything, such as to run, install, comment or sign up, the session
  doesn't, and says so in its report. These are rules each session is
  given, not a sandbox: a session can do whatever your Irie lets any
  agent do.
- **Sessions only propose.** A lesson's session changes none of your
  projects, and doesn't push, post, sign in or spend. You say which steps
  to do. It writes its skill in its own words, never with a command that
  would run as the skill loads (an exclamation mark before a backtick).
  Skills land in `skills_dir`, as drafts for you to read; one goes to
  your sessions only when you copy it into Claude Code's personal skills
  folder, or point `skills_dir` there.
- **Limits.** Two lesson sessions at once and 25 a day at most, so a
  batch can't spend without end. A pipeline run that does nothing for 90
  minutes is stopped, and a download that keeps failing is given up after
  five tries, until `listen.py retry`.
- **Instagram.** It asks with no login first, and uses only the login you
  put in its own profile, never your everyday browser's. The cookies go
  to a temporary file only you can read, deleted when the download ends.
  It never types a password, keeps requests seconds apart, and never
  routes them through proxies, mirrors or other services to get past a
  login wall or a limit.
- **Windows stay out of sight.** It starts that Chrome profile headless,
  with no window, to read its cookies. Only a sign-in opens a window,
  through `irie away`, on a desktop you aren't looking at.
- **What Irie pins.** When you turn the plugin on, Irie pins its manifest
  and `listen.py`, by their SHA-256, and holds the helper when either
  changes until you turn it on again. The scripts `listen.py` runs and
  imports aren't pinned, so keep the clone of the library writable only
  by you.

## Checks

Run these in `skills/video-lessons/scripts` before a commit. Each makes a
temporary folder of its own, with settings of its own, and stand-ins for
what it doesn't test: none reads your Messages or opens a window, and
only `test-frames.sh` may use the network, to fetch the pinned pypdf the
first time.

```sh
sh test-fetch.sh      # when a download uses your Instagram login (seconds)
sh test-igclose.sh    # closing the headless Chrome profile (about 35 s)
sh test-frames.sh     # frames, OCR, packet.md, pdftext.sh, repo_check.py (a minute or two)
sh test-listener.sh   # the listener and pipeline end to end, with a stand-in Messages and Irie (about a minute)
```

## Licence

The Apache License 2.0, as the rest of the library ([LICENSE](../LICENSE)).
The programs and the model it runs keep their own licences:
[THIRD_PARTY.md](THIRD_PARTY.md).
