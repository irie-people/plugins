# Kindling: the plan

## M1: find and track (built 2026-11-15)

- Profile: organization type and its Grants.gov eligibility codes, state, budget, keywords, starting categories, EIN, UEI, SAM.gov expiry, fiscal sponsor, ready documents.
- Find: Grants.gov search2 with the profile's defaults and forecasts; fetchOpportunity in full with a may-you-apply check; tracking into the pipeline; saved searches rerun every 12 hours with what's new marked; the funders list for open source and tech; where else to look.
- Pipeline and the grant page: stages, a checklist for each (public money's or private money's), dates, money, the award period with a federal closeout date, the go/no-go scorecard, notes, history.
- The calendar feed, CSV export, the JSON API, the guide.

## M2: know the funder

Checked 2026-11-15:

- **Foundations.** No free API returns a foundation's grant list, so build it:
  - Find foundations with ProPublica's Nonprofit Explorer API (`/api/v2/search.json` with `q`, `state[id]`, `ntee[id]`, `c_code[id]`; `/api/v2/organizations/{ein}.json` for totals, `foundation_code` and the returns' PDFs). Its terms: credit ProPublica, no redistribution or resale.
  - Read the grants from the 990-PF itself: Part XIV lines 3a and 3b since tax year 2021 (Part XV before), in the IRS's monthly e-file XML ZIPs (`apps.irs.gov/pub/epostcard/990/xml/YYYY/`), at `IRS990PF/SupplementaryInformationGrp/GrantOrContributionPdDurYrGrp`. Or use GivingTuesday's "990PF Current Grants" data mart (ODbL).
  - Flag `OnlyContriToPreselectedInd`: 73% of a sample of 690 returns give only to groups they choose, and say so on the form.
- **Past awards.** USAspending's `POST /api/v2/search/spending_by_award/` with `program_numbers` (the assistance listing) and award types 02–05, and `spending_by_category/recipient/`, to show who won a program before and for how much.
- **California.** The Grants Portal's public-domain daily dataset: `https://data.ca.gov/api/3/action/datastore_search?resource_id=111c8c88-21f6-453c-ae2c-b4785a0624f5` (Status, ApplicationDeadline, EstAmounts, ApplicantType, GrantURL, LOI). It was the only statewide open feed confirmed.
- **Simpler.Grants.gov, before 2027.** Its roadmap says it replaces legacy Grants.gov in 2027 (no sunset date yet), which may retire the search2 API Kindling uses. Its API needs a key you make at simpler.grants.gov/developer (Login.gov sign-in, then Create API Key), kept in `~/.config/kindling/`. Grants.gov's daily XML extract (about 78 MB, no key) is the fallback for search without either.
- Strip people's names and emails from anything stored (NSF's award API returns investigators' contact details).

## M3: write it

- A library of reusable text (mission, history, programs, people, numbers served), kept current and pulled into drafts.
- An outline for each application from the funder's own headings and scoring criteria, with word or page limits.
- A budget sheet with personnel, fringe, the rest of the direct costs, and indirect costs at the negotiated rate or the de minimis 15%, and its justification.

## The Irie plugin

Kindling comes into Irie as a plugin of your own: a manifest in Irie's plugins folder, with no Irie code here (Irie's DESIGN §4.17, "Panes, plugins of your own and bundles"; on 2026-11-21 Irie's manifests gained `[skills.<id>]` and `[tools.<id>]` for this). The manifest is `kindling.toml`, copied into `~/.config/irie/plugins/`; the skill an agent gets is `skills/grants/`, read where it is. From Kindling's release build, `target/release/kindling`, Irie gets five things (built 2026-11-21):

1. **A pane**: the app at http://127.0.0.1:8585/ in Irie's right sidebar.
2. **A helper** Irie keeps running: the app, as `kindling --status ~/.local/state/kindling/status.json`. The status file is what the Helpers tab shows: `{"state", "line", "items"}`, with `state` `needs_you` when an open deadline is late or due within three days, else `ok`, and `error` with the reason when the database can't be read; a `line` such as "3 deadlines in the next 14 days; next: Letter of inquiry due for Riverbend arts, Fri 4 Dec"; and up to 20 `items`, the open deadlines of the next 30 days, late ones first, then each saved search with new results. Kindling writes it whole (a temp file, then a rename) at start, within a minute of any change, from its pages or an agent, and at least every ten minutes, so days left stay true.
3. **Tools for every agent session**: `kindling mcp`, an MCP server on stdin and stdout (revision 2025-11-25; it also speaks 2025-06-18, 2025-03-26 and 2024-11-05) over the same database. Its tools: `pipeline`, `grant`, `deadlines`, `search`, `opportunity`, `funders` and `profile` read; `track`, `set_stage`, `add_note`, `check_task` and `add_deadline` change. None deletes anything or changes the profile, and each change goes into the grant's history as an agent's ("An agent moved it from Prospect to Writing"). Each agent session runs one, so it is small while idle: two threads, and the database opened by the first call that needs it.

4. **A skill for every agent session**, `/irie:grants`: how to find grants with these tools (profile first, categories before keywords, the opportunity's may-you-apply check), go/no-go left to the person, the stages, and what an agent never does: submit, sign, contact a funder, or write an application or a section of one. It names funders' rules on AI with their date.
5. **A word for the task bar**, `:grants`: alone it starts a session on the skill that says where things stand (also the Plugins menu's Start Grant work…), and `:grants TASK` hands the skill the task, which names the session.

The app and the agents' processes share the SQLite file: WAL, a five-second wait for another's write, and migrations under the write lock, so any of them can be the first to open a new file.

A manifest that runs a program and speaks to agents stays off until you turn it on in Irie's Plugins menu or Settings › Plugins (`irie plugins on kindling`). A bundle of yours can hold it too: add `"kindling"` to its `plugins`.

Next for the plugin:
- Deadline reminders as notices or texts through Irie, beyond the Helpers tab.
- A wider view than the sidebar: a pane of its own window (Irie's plugin-panes "Not yet").

Before it goes on the phone through Irie's gateway (`remote.panes`), Kindling needs a sign-in of its own: the gateway passes every request on from 127.0.0.1, so an app that trusts loopback would trust the whole local network.

## Not planned

- Submitting applications for anyone. Federal applications go through Grants.gov's system-to-system interface only for registered systems, and a human signs every submission.
- Writing whole applications with AI. Funders are drawing lines (the guide's "Writing with AI"); Kindling helps people write theirs.
