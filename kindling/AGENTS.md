# Working on Kindling

The library's [AGENTS.md](../AGENTS.md) applies here too. This file adds
Kindling's own decisions and rules.

Kindling finds grants that fit an organization and tracks each one through
its whole life, from go/no-go to closeout. It is a local web app on
127.0.0.1:8585, and a full Irie plugin with no Irie code here:

- `kindling.toml` is the manifest. It brings the Grants tab, the app kept
  running by Irie with `--status` for its Helpers tab, the skill, and
  `kindling mcp` for every agent session.
- `skills/grants/` is the skill agents get as `/irie:grants`.

See [docs/PLAN.md](docs/PLAN.md), "The Irie plugin". The skill names the
tools, so change the two together.

## Decisions

- **A separate app first, then an Irie plugin**, through its manifest only.
- **Rust**: tokio and axum, askama templates, rusqlite (bundled), and
  reqwest over rustls with ring. Server-rendered HTML with a little vanilla
  JS, and no build step.
- **Public APIs only, and no keys to start.** Grants.gov's search2 and
  fetchOpportunity need none. Anything that needs a key or an account
  (Simpler.Grants.gov, SAM.gov, Candid) waits until someone needs it. Its
  key then comes from a file under `~/.config/kindling/`, never the repo.
- **This computer only.**
  - It listens on loopback, answers only this computer's host names, and
    refuses state changes from other sites.
  - It has no sign-in. Until it has one, it must not listen on the network
    or go on the phone through Irie's gateway.
- **Never show another site's HTML.** Funders' descriptions become plain
  text (`text::from_html`), and the templates escape everything.
- **Apache-2.0**, as the rest of the library.

## Rules

- **No real people's data in the repo.**
  - Sample organizations are made up (Riverbend Youth Arts).
  - Emails are at example.com.
  - Fixtures are made by hand in the shape of real replies.
- **Sources.** Record every crate in `THIRD_PARTY.md`, and every public
  source that shaped the code in `docs/SOURCES.md`, which the library's
  PROVENANCE.md names: the date, the URL and what it was used for.
- **Dates on facts that change.** Funders' programs, amounts and deadlines
  each carry the date they were checked. Check the funders list
  (`data/funders.json`) again before each release.
- **Money** is integer cents (`money::Cents`), never floats.
- **Gates before each commit:** `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- **Keep builds gentle** while someone uses the computer:
  `CARGO_BUILD_JOBS=4 nice -n 10 cargo ...`.
- **No windows.** Don't launch the app for anyone, and never open a window
  where they work: check pages headless.

## Commands

- `cargo run --release` serves http://127.0.0.1:8585, with the database in
  `~/.local/share/kindling/kindling.db`.
- `cargo run -- --offline --db /tmp/kindling-try.db --addr 127.0.0.1:8599`
  runs a scratch copy that makes no requests.
