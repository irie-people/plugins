# Kindling

Find grants that fit, and see each one through. Kindling is a small app that runs on your own computer. It searches Grants.gov's federal opportunities, keeps a list of funders for open source and public-interest technology, and tracks each grant you pursue through its whole life: go/no-go, letter of inquiry, writing, submission, award, reports and closeout.

Everything stays in one SQLite file on your computer. The only requests it makes are searches to Grants.gov's public API, carrying the words and filters you search with.

## Run it

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo run --release
```

Then open http://127.0.0.1:8585. `kindling --help` lists the options: `--addr`, `--db`, `--offline`, `--refresh-hours`, `--status`.

## What it does

- **Profile.** Your organization type (which decides the Grants.gov eligibility codes it searches with), state, keywords, the categories you start from, your SAM.gov registration's expiry, and the documents funders ask for again and again.
- **Find.** Grants.gov search with your profile's defaults, forecasts included; each opportunity in full, with a "may you apply" check against your profile; saved searches rerun twice a day that mark what's new; a curated list of funders for open source and tech; where else to look.
- **Pipeline.** Every grant by stage, with its next deadline, its go/no-go verdict and its checklist progress.
- **A grant.** A checklist for each stage (public money's or private money's), dates, money, the award period (a federal award gets its closeout date, 120 days after the end), a go/no-go scorecard, notes and history.
- **Calendar.** Subscribe to `webcal://127.0.0.1:8585/calendar.ics` and every deadline is on your calendar, with reminders a week and a day before.
- **Guide.** The lifecycle of a grant, stage by stage, with public and private checklists side by side.
- **API.** `GET /api` lists a small JSON API for scripts and agents on this computer: the pipeline, the deadlines, search, and adding a grant.

## Agents and Irie

- **`kindling mcp`** serves Kindling's tools to an agent over MCP, on stdin and stdout, with the app's database (`--db` and `--offline` as for the app; `--addr` only shapes the links it gives). Agents read the pipeline, a grant, the deadlines, the funders list and the profile, search Grants.gov and read an opportunity, and track a grant, move it to a stage, add a note, tick a task or add a deadline. No tool deletes anything or changes the profile, and every change shows in the grant's history as an agent's. Kindling tells each agent never to submit an application, nor write one whole for a person.
- **`--status FILE`** has the app keep FILE current for Irie's Helpers tab: `needs_you` when a deadline is late or due within three days, a line saying what's next, and as items the deadlines of the next 30 days and the saved searches with new results. It is written whole at start, within a minute of any change, and every ten minutes.
- **`kindling.toml`** makes Kindling a plugin of Irie's. It is the manifest: the app in a tab of Irie's right sidebar, the app kept running with its status in the Helpers tab, the agents' skill, `kindling mcp` for every agent session, and `:grants [TASK]` in Irie's task bar, which starts a session on the skill. `skills/grants/` is the skill, which sessions run as `/irie:grants`. To use it, clone Irie People's plugin library to `~/.local/share/irie-plugins` (cloned somewhere else, change the manifest's paths to match), build the release there (`cargo build --release` in this folder) and copy the manifest into Irie's plugins folder, `~/.config/irie/plugins/`. Then turn the plugin on in Irie's Plugins menu or Settings › Plugins: a plugin that runs a program and speaks to agents stays off until you do. It needs an Irie newer than 1.13: Irie 1.13 stops the helper as soon as the helper writes its status.

## Safety

Kindling listens on 127.0.0.1 only and refuses any other address, since it has no sign-in yet. It answers only requests addressed to 127.0.0.1 or localhost, which stops DNS rebinding, and refuses changes that come from other sites' pages. Funders' descriptions are shown as plain text, never as HTML.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

Apache-2.0, as the rest of the library. See [LICENSE](../LICENSE) and [THIRD_PARTY.md](THIRD_PARTY.md).
