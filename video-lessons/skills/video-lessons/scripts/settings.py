#!/usr/bin/env python3
"""settings.py: the video-lessons settings, which every script reads.

Yours go in ~/.config/video-lessons/config.json (VL_CONFIG names another
file): one JSON object whose keys take the place of the defaults below. A
path may start with ~/. A key you leave out keeps its default.

usage: settings.py [KEY]   one setting (a list prints an item a line), or all as JSON
"""
import json
import os
import sys

HOME = os.path.expanduser("~")
HERE = os.path.dirname(os.path.abspath(__file__))
CONFIG = os.environ.get("VL_CONFIG") or os.path.join(HOME, ".config", "video-lessons", "config.json")

DEFAULTS = {
    # Messages
    "self_chats": [],      # the conversations that count as texted to yourself, as Messages names
                           # them: an email address, or a number with + and its country code. []
                           # finds them: the chats named for an address your messages arrive on
    # the listener
    "poll": 20,            # seconds between looks at Messages
    "quiet": 45,           # seconds with nothing new before a batch starts, so a batch goes together
    "max_sessions": 2,     # lesson sessions at work at once
    "per_day": 25,         # lesson sessions started in any 24 hours, at most
    "pipeline": ["sh", os.path.join(HERE, "process.sh")],  # what gets each new video ready
    "stall_minutes": 90,   # a pipeline run whose index hasn't grown this long is stopped
    "stuck_hours": 8,      # a session this old with no lesson.json stops counting as at work
    "close_done": True,    # close a lesson's card once its documents and its plan are written
    # the sessions
    "irie": os.path.join(HOME, ".local", "share", "irie", "bin", "irie"),
    "profile": "",         # Irie profile for them, such as "sonnet"; "" is Irie's default
    "space": "Video Lessons",  # the Irie space they go in, made when none has the name; "" is the first
    "group": "",           # a group in that space for them; "" is none (an Irie without --space: "Video lessons")
    "cwd": os.path.join(HOME, "Documents"),  # the folder they run in
    "skills_dir": os.path.join(HOME, "Documents", "Video Lessons", "Skills"),  # where they write each skill
    # Instagram, when a post shows only to a signed-in visitor
    "ig_account": "",      # the account to sign in to the profile below; "" leaves it to you
    "ig_profile": os.path.join(HOME, ".local", "share", "instagram-browser"),  # a Chrome profile of its own
    "ig_port": 9335,       # that profile's debugging port, on 127.0.0.1
    "ig_wait": 60,         # seconds to wait for that profile to answer once started
    "chrome": "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",  # started headless
    # checking claims
    "gh_config_dir": "",   # a gh config folder whose login repo_check.py uses; "" is gh's own
}
PATHS = ("irie", "cwd", "skills_dir", "ig_profile", "chrome", "gh_config_dir")


def load():
    """The defaults, with config.json's keys over them and its ~/ paths made full."""
    c = dict(DEFAULTS)
    try:
        with open(CONFIG) as f:
            mine = json.load(f)
    except (OSError, ValueError):
        mine = {}
    if isinstance(mine, dict):
        c.update(mine)
    for k in PATHS:
        if isinstance(c.get(k), str) and c[k].startswith("~"):
            c[k] = os.path.expanduser(c[k])
    return c


def main(argv):
    c = load()
    if not argv:
        print(json.dumps(c, indent=1, sort_keys=True))
        return 0
    if argv[0] not in c:
        print(f"settings: no setting {argv[0]!r}; the settings are {', '.join(sorted(c))}", file=sys.stderr)
        return 2
    v = c[argv[0]]
    for item in v if isinstance(v, list) else [v]:
        print(json.dumps(item) if isinstance(item, bool) else item)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
