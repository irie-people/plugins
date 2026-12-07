---
name: grants
description: Find, weigh and track grants with Kindling, the grant app on this computer, through its mcp__kindling__ tools - Grants.gov search, the funders list, go/no-go, the pipeline, deadlines and checklists. Use for "find grants for", "any funding for", "what's due", "track this grant", "where does the application stand", "move it to writing".
---

# Grants, with Kindling

Kindling keeps this organization's grants on this computer: its profile, the pipeline of every grant it pursues, each one's deadlines and checklists, and a go/no-go scorecard. The person sees it in Irie's Grants tab, and its deadlines in the Helpers tab. You work with it through the `mcp__kindling__` tools. Search for them with ToolSearch if they aren't loaded yet. If no Kindling tools are there at all, the Kindling plugin is off: say so, and don't fall back to scraping sites.

## The tools

- Read: `profile`, `pipeline`, `grant {id}`, `deadlines {days}`, `funders {q}`.
- Find: `search {q, category, agency, eligibility, forecasts, start}` searches Grants.gov with the profile's defaults. `opportunity {id}` returns one opportunity in full, with a may-you-apply check against the profile.
- Change: `track`, `set_stage`, `add_note`, `check_task`, `add_deadline`. Each change goes into the grant's history as an agent's, and nothing you can do deletes a grant or changes the profile.

Every grant has a page at `http://127.0.0.1:8585/grants/ID`. Give the person that link: it opens in the Grants tab.

## Started with no task

If the session starts on this skill alone, as `:grants` does in Irie, say where things stand in a few lines, then ask what the person wants to do:

- the open deadlines of the next 30 days, late ones first (`deadlines`);
- how many grants sit at each stage (`pipeline`);
- whether the profile is filled in and the SAM.gov registration is current, if they pursue federal money (`profile`).

## Finding grants

1. Read the `profile` first. Its organization type sets which Grants.gov eligibility codes count, and its state, keywords and categories set the defaults.
2. Search by category before keywords. Grants.gov's keyword search is loose ("arts education" brings wildlife grants), and its categories narrow far better. Run a few narrow searches rather than one broad one.
3. Open the promising ones with `opportunity`. Its may-you-apply check, the eligibility, the award range, the match required and the closing date decide fit, not the title.
4. Also look in `funders`, the curated list for open source and public-interest tech. Each entry has the date it was checked; say so when that date is more than a month old, and check the funder's own page before relying on a deadline.
5. Answer with a short list, best fit first: for each, why it fits, the money, the deadline with days left, and what would rule it out. Track only what the person picks, or everything that fits if they asked you to track.

Grants.gov's quirks, which Kindling already allows for:
- 01/01/2099 means there is no fixed closing date.
- An award floor of 1 means none was given.
- Forecasts from years ago still read "forecasted"; Kindling dims those over a year old.

Federal money needs a SAM.gov registration, with a UEI, that hasn't lapsed. A new registration takes weeks, so check the profile's SAM expiry against any federal deadline and say if it's tight.

## Go or no-go

A grant's scorecard weighs fit, eligibility, the odds, the effort and the money, and eligibility is a gate. Explain what the scorecard shows, and what you'd check before deciding, but the decision is the person's: never set a grant to Passed, or past Qualify, on your own judgment alone.

## Through its life

The stages are Prospect, Qualify, Loi (a letter of inquiry or concept paper), Write, Submitted, Awarded, Closed, and Declined or Passed. Each has a checklist, public money's or private money's. `grant {id}` shows them with task ids. Tick a task with `check_task` only when it is really done, and record what happened with `add_note`. A federal award's closeout is due 120 days after its period ends, and Kindling dates it.

For "what's due", call `deadlines`, late ones first, and give each one's grant, its name, its date and its days left.

## Writing, and what you never do

- Never submit an application, sign anything, or contact a funder. A person does all three.
- Never write a whole application, or a section of one, for the person. Funders are drawing lines. As of November 2026:
  - NIH treats text "substantially developed by AI" as not the applicant's own, and can treat it as misconduct.
  - NEH wants AI-written text marked.
  - NLnet bars generative AI from writing the proposal or any of the funded work.
  - The Prototype Fund excludes vibe-coded projects.
  - Most foundations haven't decided.

  Help the way the funders allow: outline from the funder's own headings and scoring criteria, check a draft against those criteria, find gaps, tighten the person's own prose, and list what's missing. Never invent a number, a result, a partner or a citation.
- Keep confidential material, such as budgets, partners' letters and data about the people served, out of any tool or site outside this computer.
- Facts about funders change. Give each with the date it was checked, and the funder's page.
