#!/usr/bin/env python3
"""ocr_lines.py DIR [EVERY] — print the on-screen text of DIR/frames/tNNN.txt
(Tesseract's output for each frame, EVERY seconds apart, default 2) with each
line once, at the first frame it shows in.

A line counts as seen when most of its word pairs were in earlier frames, or,
for a line of one or two words, when the same words were. So a page that
scrolls gives each of its lines once, even when OCR reads a word differently
from frame to frame, and a caption that stays up for three frames gives it
once. Lines with too few letters to be text are dropped.

ocr_lines.py --junk DIR — print the number (NNN) of each frame whose text reads
as junk: most of its letters are in guessed words (frames/tNNN.tsv), as a
mirrored screen's are (a laptop filmed in a selfie view). A word is a guess
when Tesseract's confidence in it is low, or when it isn't in the dictionary
and the confidence isn't high: crisp mirrored text reads as confident nonsense.
frames.sh reads those frames' mirror images into frames/mNNN.tsv. When
the mirror image reads well, that frame gives the lines of both reads that read
well, the mirror image's on a row of their own marked "(mirrored)" (captions
added in an editing app aren't mirrored), and its junk is left out. Otherwise
the frame gives its text as before.
"""
import csv
import glob
import os
import re
import sys

SEEN_SHARE = 0.6  # a line whose word pairs were this much seen before is a repeat
LOW_CONF = 50  # Tesseract's confidence (0-100) under which a word is a guess
NONWORD_CONF = 85  # ... and under which a word of 4+ letters not in the dictionary is
JUNK_LETTERS = 60  # a frame with this many letters in guessed words, ...
JUNK_SHARE = 0.6  # ... this share of all its letters, reads as junk
GOOD_CONF = 70  # a line read this confidently (by letters) reads well
GOOD_WORDS = 0.75  # so does one of 2+ longer words, this share of them in the dictionary
MIRROR_LETTERS = 20  # the mirror image must give this many letters that read well
DICT = "/usr/share/dict/words"


def words(line):
    return re.findall(r"[a-z0-9]+", line.lower())


def is_text(line):
    letters = sum(c.isalnum() for c in line)
    return letters >= 3 and letters >= 0.5 * len(line.replace(" ", ""))


def tsv_lines(path):
    """Each line Tesseract found in a frame, in its order: [(confidence, word)...]."""
    lines = {}
    try:
        fh = open(path, encoding="utf-8", errors="replace", newline="")
    except OSError:
        return []
    with fh:
        for r in csv.DictReader(fh, delimiter="\t", quoting=csv.QUOTE_NONE):
            word = (r.get("text") or "").strip()
            try:
                conf = float(r.get("conf") or -1)
            except ValueError:
                continue
            if r.get("level") == "5" and conf >= 0 and word:
                key = tuple(r.get(k) for k in ("page_num", "block_num", "par_num", "line_num"))
                lines.setdefault(key, []).append((conf, word))
    return list(lines.values())


def is_junk(lines):
    """Measured on reels: a mirrored laptop screen filmed with a phone read
    at 20-28% mean confidence, clean frames at 70-93%, and crisp mirrored text
    as words like "siswism" at 91%."""
    total = guessed = 0
    for line in lines:
        for conf, word in line:
            n = sum(c.isalpha() for c in word)
            total += n
            alpha = re.sub(r"[^a-z]", "", word.lower())
            if conf < LOW_CONF or (conf < NONWORD_CONF and len(alpha) >= 4 and not known(alpha)):
                guessed += n
    return guessed >= JUNK_LETTERS and guessed >= JUNK_SHARE * total


_known = None


def known(w):
    global _known
    if _known is None:
        try:
            with open(DICT, encoding="utf-8", errors="replace") as fh:
                _known = {ln.strip().lower() for ln in fh}
        except OSError:
            _known = set()
    if w in _known:
        return True
    return any(w.endswith(s) and len(w) - len(s) >= 3 and w[: -len(s)] in _known
               for s in ("s", "es", "ed", "d", "ing", "ly", "er", "ers"))


def reads_well(line):
    """A line read confidently, or a run of dictionary words read with less
    confidence (a caption in a fancy font). A mirrored screen read as it is, or
    a normal one read flipped, is neither."""
    text = " ".join(w for _, w in line)
    if not is_text(text):
        return False
    weight = [max(1, sum(c.isalnum() for c in w)) for _, w in line]
    if sum(c * n for (c, _), n in zip(line, weight)) >= GOOD_CONF * sum(weight):
        return True
    long_words = [w for w in re.findall(r"[a-z]+", text.lower()) if len(w) >= 3]
    return len(long_words) >= 2 and sum(map(known, long_words)) >= GOOD_WORDS * len(long_words)


def mirrored_rows(tsv, mtsv):
    """The rows of a junk frame whose mirror image reads well: [(lines, mark)],
    or None to keep the frame's text as it was read."""
    plain = [" ".join(w for _, w in ln) for ln in tsv_lines(tsv) if reads_well(ln)]
    flipped = [" ".join(w for _, w in ln) for ln in tsv_lines(mtsv) if reads_well(ln)]
    plain_n, flipped_n = (sum(sum(c.isalpha() for c in ln) for ln in x) for x in (plain, flipped))
    if flipped_n < max(MIRROR_LETTERS, plain_n / 2):
        return None
    return [(plain, ""), (flipped, " (mirrored)")]


def stamp(t, every):
    m, s = divmod(t, 60)
    if every == int(every):
        return f"{int(m):02d}:{int(s):02d}"
    return f"{int(m):02d}:{s:04.1f}"


def frame_no(path):
    return re.sub(r"\D", "", os.path.basename(path)) or "1"


def junk(d):
    for f in sorted(glob.glob(os.path.join(d, "frames", "t*.tsv"))):
        if is_junk(tsv_lines(f)):
            print(frame_no(f))


def main():
    d = sys.argv[1]
    every = float(sys.argv[2]) if len(sys.argv) > 2 else 2
    seen_pairs, seen_short = set(), set()
    for f in sorted(glob.glob(os.path.join(d, "frames", "t*.txt"))):
        no = frame_no(f)
        t = (int(no) - 1) * every
        rows = None
        mtsv = os.path.join(d, "frames", f"m{no}.tsv")
        if os.path.exists(mtsv):
            rows = mirrored_rows(os.path.join(d, "frames", f"t{no}.tsv"), mtsv)
        if rows is None:
            with open(f, encoding="utf-8", errors="replace") as fh:
                rows = [([re.sub(r"\s+", " ", ln).strip() for ln in fh], "")]
        for lines, mark in rows:
            new = []
            for ln in lines:
                if not ln or not is_text(ln):
                    continue
                w = words(ln)
                pairs = set(zip(w, w[1:]))
                if len(w) <= 2 or not pairs:
                    key = " ".join(w)
                    if key in seen_short:
                        continue
                    seen_short.add(key)
                else:
                    if len(pairs & seen_pairs) >= SEEN_SHARE * len(pairs):
                        seen_pairs |= pairs
                        continue
                    seen_pairs |= pairs
                new.append(ln)
            if new:
                print(f"{stamp(t, every)}  " + mark.strip() + (" " if mark else "") + " / ".join(new))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--junk"]:
        junk(sys.argv[2])
    else:
        main()
