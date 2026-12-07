# Working on Irie People's plugin library

These rules apply to every agent and every contributor.

## Public sources only

- Build from public documentation, the tools' own `--help`, and public
  open-source code whose licence allows it.
- In the same change, record every source that shapes the code: the date,
  the URL and what it was used for. Record it in
  [PROVENANCE.md](PROVENANCE.md), or in the plugin's own sources file,
  which PROVENANCE.md names. Third-party code also gets its origin and
  licence listed, in its plugin's THIRD_PARTY.md.
- Never open, search or copy from private codebases or private notes. If a
  local guard blocks something, stop and say what you needed. Don't work
  around it.

## No personal data

Nothing in the repository should identify a person: no names, usernames,
emails, home paths, hostnames or employers in code, tests, docs or
screenshots. Use `alice`, `/home/alice` and `example.com`.

## Commits

- Commit in UTC (`TZ=UTC git commit`) and sign off every commit
  (`git commit -s`, the DCO).
- Write each subject as a
  [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/):
  `type(scope): description`. `type` is one of `feat`, `fix`, `docs`,
  `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore` or `revert`,
  and the scope is the plugin's folder.
- Say when an agent wrote part of a change.

## A plugin

- **Its folder.** A folder named for the plugin, holding its manifest as
  `NAME/NAME.toml`. Irie reads the manifest from
  `~/.config/irie/plugins/NAME.toml`, and the manifest names the plugin's
  files under `~/.local/share/irie-plugins/NAME`.
- **Its README.** It says:
  - what the plugin does and how to build it;
  - what it needs, including which Irie;
  - how it keeps people safe.
- **Its THIRD_PARTY.md.** It lists what the plugin is built from, with
  each licence.
- **Its checks.** They pass before a commit. For Excalidraw, run these in
  its folder: `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings` and `cargo test`.
- **A page it serves.** It listens only on this computer (127.0.0.1), and
  checks every request it takes, as excalidraw-local's README describes.
- **What its helper writes.** The helper keeps its status in the file its
  manifest's `status` names. Keep every other file it writes, such as a
  database or a log, out of its `run`. Irie pins each file that `run`
  names, so a file the program changes there would stop the helper until
  its plugin is turned on again.
- **A changed manifest or program.** Whoever turned the plugin on must
  turn it on again before the change runs. Say so in the change.

## Windows stay out of sight

Try a plugin's page in a headless browser. Never open a window in front of
what the person you work for is looking at.
