#!/usr/bin/env python3
"""packet.py DIR [LINK_JSON] — write DIR/packet.md: everything known about one video,
for reading in one go: link, sender time, creator, views, likes and comments,
the papers it names (DOIs and arXiv ids in the caption and on screen), caption,
length, the transcript with times, the on-screen text, and the contact sheets.
An image post (fetch.sh: post.jpg, or post1.jpg... for a carousel, and no video)
gets the text Tesseract read in each picture (post.txt...) and the pictures instead.
Test: sh scripts/test-frames.sh"""
import glob, json, os, re, sys

PIC_TEXT = 3000  # characters of one picture's text in the packet; the rest stays in its .txt
# A DOI, as Crossref's own pattern has it, and an arXiv id: with "arXiv" before
# it (read as arxlv too), or a bare new one, YYMM.NNNNN (2015 on).
DOI = re.compile(r"\b10\.\d{4,9}/[^\s\"'<>]+")
ARXIV = re.compile(r"(?i)\bar[x×][il1]v(?:\.org)?[\s:./]*(?:abs/|pdf/|html/)?(\d{4}\.\d{4,5}|[a-z-]+(?:\.[a-z]{2})?/\d{7})")
ARXIV_NEW = re.compile(r"(?<![\d.])((?:1[5-9]|[2-9]\d)(?:0[1-9]|1[0-2])\.\d{5})(?![\d.])")

d = sys.argv[1]
link = json.loads(sys.argv[2]) if len(sys.argv) > 2 else {}
info = {}
for p in glob.glob(os.path.join(d, "*.info.json")):
    info = json.load(open(p))
def read(name):
    p = os.path.join(d, name)
    return open(p).read().strip() if os.path.exists(p) else ""
def count(key):
    n = info.get(key)
    return f"{n:,}" if isinstance(n, int) else None
every = float(read("frames/every.txt") or 2)  # frames.sh's seconds between frames
def stamp(t):
    m, s = divmod(t, 60)
    return f"{int(m):02d}:{int(s):02d}" if every == int(every) else f"{int(m):02d}:{s:04.1f}"

def papers():
    """The DOIs and arXiv ids in the caption, each frame's raw OCR and each
    picture's text, each once with where it shows: the most often read first,
    since OCR misreads a digit now and then."""
    found = {}
    def scan(text, place):
        for m in DOI.finditer(text):
            doi = m.group(0)
            while True:  # trailing punctuation, and a bracket the DOI didn't open
                cut = doi.rstrip(".,;:'\"’”»")
                for o, c in ("()", "[]"):
                    if cut.endswith(c) and cut.count(c) > cut.count(o):
                        cut = cut[:-1]
                if cut == doi:
                    break
                doi = cut
            found.setdefault(("DOI", doi.lower()), [doi, []])[1].append(place)
        ids = [m.group(1) for m in ARXIV.finditer(text)] + [m.group(1) for m in ARXIV_NEW.finditer(text)]
        for a in dict.fromkeys(ids):
            found.setdefault(("arXiv", a.lower()), [a, []])[1].append(place)
    scan(info.get("description") or "", "caption")
    for f in sorted(glob.glob(os.path.join(d, "frames", "t*.txt"))):
        n = int(re.sub(r"\D", "", os.path.basename(f)) or 1)
        scan(open(f, encoding="utf-8", errors="replace").read(), (n - 1) * every)
    for f in sorted(glob.glob(os.path.join(d, "post*.txt"))):
        scan(open(f, encoding="utf-8", errors="replace").read(), os.path.basename(f)[:-4] + ".jpg")
    out = []
    for (kind, _), (shown, places) in sorted(found.items(), key=lambda kv: -len(set(kv[1][1]))):
        where = []
        if "caption" in places:
            where.append("in the caption")
        times = sorted({p for p in places if isinstance(p, float)})
        if times:
            where.append(f"on screen at {stamp(times[0])}" + (f", in {len(times)} frames" if len(times) > 1 else ""))
        where += [f"in {p}" for p in dict.fromkeys(p for p in places if isinstance(p, str) and p != "caption")]
        url = f"https://doi.org/{shown}" if kind == "DOI" else f"https://arxiv.org/abs/{shown} (text: https://arxiv.org/html/{shown})"
        out.append(f"- {kind} {shown}: {', '.join(where)} · {url}")
    return out

# An image post's pictures, in the carousel's order (post2 before post10).
pics = sorted((p for p in glob.glob(os.path.join(d, "post*.*")) if not p.endswith((".txt", ".json"))),
              key=lambda p: [int(x) if x.isdigit() else x for x in re.split(r"(\d+)", os.path.basename(p))])
image_post = bool(pics) and not [p for p in glob.glob(os.path.join(d, "video.*")) if not p.endswith(".json")]
title = str(info.get("title") or link.get("id") or os.path.basename(d))
if image_post and title.startswith("Video by "):
    title = "Post by " + title[len("Video by "):]
kind = None
if image_post:
    many = "one picture" if len(pics) == 1 else f"a carousel of {len(pics)} pictures"
    kind = f"an image post ({many}), no video"
elif pics:
    kind = f"a carousel of {len(pics)} slides with a video; the transcript and frames are its first video's"

lines = [f"# {title}", ""]
for k, v in [("Link", info.get("webpage_url") or link.get("url")),
             ("Sent", link.get("sent")),
             ("Creator", " · ".join(x for x in [info.get("uploader"), info.get("channel")] if x)),
             ("Posted", info.get("upload_date")),
             ("Kind", kind),
             ("Length", f"{info['duration']:.0f} s" if info.get("duration") else None),
             ("Views", count("view_count")),
             ("Likes", count("like_count")),
             ("Comments", count("comment_count"))]:
    if v:
        lines.append(f"- **{k}:** {v}")
named = papers()
if named:
    lines += ["", "## Papers named (DOIs and arXiv ids in the caption and on screen)", "",
              "As read: OCR misreads a digit now and then, so the one read most often comes first. "
              "Read a paper through arxiv.org/html/ID or PubMed Central before its PDF (the skill's step 3).", ""] + named
cap = (info.get("description") or "").strip()
if cap:
    lines += ["", "## Caption", "", cap]
srt = read("transcript.srt")
if image_post:
    lines += ["", "## Transcript", "", "None: an image post."]
elif srt:
    rows, block = [], []
    for ln in srt.splitlines() + [""]:
        if ln.strip():
            block.append(ln)
        elif block:
            if len(block) >= 3:
                rows.append(f"[{block[1].split(',')[0][3:]}] {' '.join(block[2:])}")
            block = []
    lines += ["", "## Transcript", ""] + rows
ocr = read("ocr.txt")
if ocr:
    lines += ["", f"## On-screen text (OCR, every {every:g} s, each line once, at its first frame)", ""]
    if "(mirrored)" in ocr:
        lines += ["A row marked (mirrored) was read from the frame's mirror image: a screen filmed in a selfie view.", ""]
    lines += ["```", ocr, "```"]
if pics:
    # Each line once, at the first picture it shows in; lines with too few letters
    # to be text are dropped (as ocr_lines.py does for a video's frames).
    lines += ["", "## Text in the pictures (OCR, each line once)"]
    seen = set()
    for p in pics:
        txt = os.path.splitext(p)[0] + ".txt"
        raw = open(txt, encoding="utf-8", errors="replace").read() if os.path.exists(txt) else ""
        keep = []
        for ln in raw.splitlines():
            ln = re.sub(r"\s+", " ", ln).strip()
            letters = sum(c.isalnum() for c in ln)
            key = " ".join(re.findall(r"\w+", ln.lower())) or ln
            if letters < 3 or letters < 0.5 * len(ln.replace(" ", "")) or key in seen:
                continue
            seen.add(key)
            keep.append(ln)
        body = "\n".join(keep)
        if len(body) > PIC_TEXT:
            body = body[:PIC_TEXT].rsplit("\n", 1)[0] + f"\n... (the rest: {txt})"
        lines += ["", f"### {os.path.basename(p)}", ""] + (["```", body, "```"] if body else ["No new text read."])
    lines += ["", "## Pictures (the post itself: look at each)", ""] + [f"- {p}" for p in pics]
sheets = sorted(glob.glob(os.path.join(d, "sheet*.jpg")))
if sheets:
    lines += ["", "## Contact sheets", ""] + [f"- {s}" for s in sheets]
scenes = read("frames/scenes.txt")
if scenes:
    lines += ["", f"Scene cuts at: {', '.join(f'{float(t):.1f}s' for t in scenes.split())}"]
open(os.path.join(d, "packet.md"), "w").write("\n".join(lines) + "\n")
print(os.path.join(d, "packet.md"))
