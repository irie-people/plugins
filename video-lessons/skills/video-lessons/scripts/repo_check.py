#!/usr/bin/env python3
"""repo_check.py OWNER/REPO|URL... — what tells a real repo from a lookalike, a
reused one or a renamed one, from GitHub's API: its current name (the API
follows a rename or a move, so a changed name shows), its owner and how old the
owner's account is, stars, when it was made and last pushed, its releases,
whether it's a fork and of what, its licence, homepage and description.
A repo made long before its project (reused and renamed) shows as an old repo
whose releases are all new. Through gh api, with your gh login, or the login
of the gh config folder the setting gh_config_dir names (settings.py). Exit 1
when a repo isn't there.
Test: sh scripts/test-frames.sh
"""
import json
import os
import re
import subprocess
import sys
from datetime import datetime, timezone

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python3 -I leaves this folder out
import settings  # noqa: E402


_env = None


def gh_env():
    """The environment for gh: with gh_config_dir set, that folder's login,
    whatever token the caller's environment holds; else gh's own. gh reads its
    token from the keychain on every call, which can take seconds a call on a
    busy Mac, so read it once and hand it on to each call."""
    global _env
    if _env is None:
        _env = dict(os.environ)
        login = settings.load().get("gh_config_dir") or ""
        if login:
            for k in ("GH_TOKEN", "GITHUB_TOKEN", "GH_HOST"):
                _env.pop(k, None)
            _env["GH_CONFIG_DIR"] = login
        if not (_env.get("GH_TOKEN") or _env.get("GITHUB_TOKEN")):
            t = subprocess.run(["gh", "auth", "token"], capture_output=True, text=True, env=_env, stdin=subprocess.DEVNULL)
            if t.returncode == 0 and t.stdout.strip():
                _env["GH_TOKEN"] = t.stdout.strip()
    return _env


def api(path):
    p = subprocess.run(["gh", "api", path], capture_output=True, text=True, env=gh_env(), stdin=subprocess.DEVNULL)
    if p.returncode != 0:
        return None, (p.stderr or p.stdout).strip().splitlines()[-1:] or ["gh api failed"]
    return json.loads(p.stdout), None


def parse(arg):
    s = re.sub(r"^(https?://)?(www\.)?github\.com/", "", arg.strip(), flags=re.I)
    parts = [x for x in re.split(r"[/?#]", s) if x][:2]
    if len(parts) < 2:
        return None
    owner, repo = parts[0], re.sub(r"\.git$", "", parts[1])
    if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9-]{0,38}", owner) and re.fullmatch(r"[A-Za-z0-9._-]{1,100}", repo):
        return f"{owner}/{repo}"
    return None


def when(iso):
    if not iso:
        return "unknown"
    d = datetime.strptime(iso, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    days = (datetime.now(timezone.utc) - d).days
    if days < 1:
        ago = "today"
    elif days == 1:
        ago = "yesterday"
    elif days < 60:
        ago = f"{days} days ago"
    elif days < 730:
        ago = f"{days // 30} months ago"
    else:
        ago = f"{days / 365.25:.1f} years ago"
    return f"{iso[:10]} ({ago})"


def check(asked):
    r, err = api(f"repos/{asked}")
    if r is None:
        print(f"{asked}: not found or not readable ({err[0]}): deleted, private, or never there")
        return False
    name = r.get("full_name") or asked
    rows = [("asked for", asked)]
    if name.lower() != asked.lower():
        rows.append(("name now", f"{name}  (renamed or moved: GitHub sends the old name on)"))
    else:
        rows.append(("name now", name))
    owner = r.get("owner") or {}
    u, _ = api(f"users/{owner.get('login')}") if owner.get("login") else (None, None)
    rows.append(("owner", f"{owner.get('login')} ({owner.get('type', '?')}), on GitHub since {when((u or {}).get('created_at'))}"))
    rows.append(("stars", f"{r.get('stargazers_count', 0):,} · forks {r.get('forks_count', 0):,} · open issues {r.get('open_issues_count', 0):,}"))
    rows.append(("made", when(r.get("created_at"))))
    rows.append(("last push", when(r.get("pushed_at"))))
    if r.get("fork"):
        p = r.get("parent") or {}
        rows.append(("fork", f"yes, of {p.get('full_name', '?')} ({p.get('stargazers_count', 0):,} stars)"))
    else:
        rows.append(("fork", "no"))
    rel, err = api(f"repos/{name}/releases?per_page=100")
    if rel is None:
        rows.append(("releases", f"couldn't read them ({err[0]})"))
    elif not rel:
        rows.append(("releases", "none (versions may still be tags)"))
    else:
        n = f"{len(rel)}" if len(rel) < 100 else "100 or more"
        new, old = rel[0], rel[-1]
        rows.append(("releases", f"{n}; newest {new.get('tag_name')} on {when(new.get('published_at') or new.get('created_at'))}"
                                 f"; oldest {'listed ' if len(rel) >= 100 else ''}{old.get('tag_name')} on {when(old.get('published_at') or old.get('created_at'))}"))
    lic = (r.get("license") or {}).get("spdx_id")
    rows.append(("licence", lic if lic and lic != "NOASSERTION" else ("none" if not lic else "not one GitHub recognises: read it")))
    if r.get("archived"):
        rows.append(("archived", "yes: read-only"))
    if r.get("homepage"):
        rows.append(("homepage", r["homepage"]))
    if r.get("description"):
        rows.append(("about", " ".join(r["description"].split())))
    for k, v in rows:
        print(f"{k + ':':11s}{v}")
    return True


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit("usage: repo_check.py OWNER/REPO|URL...")
    ok = True
    for i, a in enumerate(args):
        if i:
            print()
        asked = parse(a)
        if not asked:
            print(f"{a}: not a GitHub repo (OWNER/REPO or a github.com link)")
            ok = False
            continue
        ok = check(asked) and ok
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
