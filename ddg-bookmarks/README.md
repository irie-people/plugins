# DuckDuckGo bookmarks

Read, add and remove bookmarks in **DuckDuckGo for Mac** while the browser
runs, with a backup before every change. It's an Irie plugin around one
small Python script that you can also run by hand.

> An independent project, not made or endorsed by DuckDuckGo. "DuckDuckGo"
> is used only to say which browser it works with.

## What you get

| | What it does |
|---|---|
| The `bookmarks` skill | Agents' sessions get it as `/irie:bookmarks`: how the store works, so an agent can do whatever you ask of your bookmarks. |
| `:bookmark` | In a task bar, starts a session on the skill: `:bookmark https://example.com into Reading`. |
| `ddg-bookmarks` | The command the skill uses, in `bin/`: `tree`, `find`, `add`, `remove` and `where`. |

## Install in Irie

1. Clone Irie People's plugin library to `~/.local/share/irie-plugins`.
2. Copy [`ddg-bookmarks.toml`](ddg-bookmarks.toml) to `~/.config/irie/plugins/`.
   If you cloned the library somewhere else, set the manifest's `path` to
   this folder's `skills/bookmarks`.
3. Turn the plugin on in Settings › Plugins. A plugin that gives agents a
   skill stays off until you turn it on.

It needs macOS, DuckDuckGo for Mac (the direct download or the Mac App
Store build), and Python 3, which macOS's command line tools include.
On macOS 14 and later, the first read asks you to let your terminal access
data from other apps. A terminal with Full Disk Access isn't asked.

## Examples

```
ddg-bookmarks tree                                   # the bookmarks bar
ddg-bookmarks tree "Work" --json > work.json         # a folder, as a spec
ddg-bookmarks find example.com                       # what's bookmarked with that in it
ddg-bookmarks add --title "Docs" --url https://example.com/docs --into "Work" --merge
ddg-bookmarks add work.json --into "Archive" --merge --dry-run
ddg-bookmarks remove "Work > Old link"
```

Without `bin/` on the PATH, run the script itself:
`python3 -I skills/bookmarks/scripts/ddg_bookmarks.py tree`.

A **spec** is a JSON list: `{"title": "T", "url": "U"}` for a bookmark, and
`{"title": "T", "children": [...]}` for a folder. A **path** is titles from
the bar down, joined by ` > `.

`--merge` makes `add` safe to repeat. A folder that's already there takes
only the children it lacks, and a bookmark that's already there, by title
or by link, is skipped.

## When changes show

DuckDuckGo reads its bookmarks again the next time you bookmark, edit or
move something in it, or when it next starts. Until then, new bookmarks are
saved but don't show yet. Nothing here restarts the browser.

## How it stays safe

- **A backup first.** Every write first saves a one-file copy beside the
  store, `Bookmarks.sqlite.bak-<UTC time>`. A refused command, a
  `--dry-run`, or an add with nothing to add writes nothing and leaves no
  backup.
- **Written as the app writes.** DuckDuckGo keeps bookmarks in a Core Data
  SQLite store and reads it afresh each time.
  - New rows get what the app's own `BookmarkEntity` gives them: an
    upper-case UUID, `Z_OPT` 1 and a modified time.
  - The folder that changes gets its `Z_OPT` bumped, and Core Data's
    `Z_MAX` moves on.
  - A removal marks rows for deletion, as the app's own removal does, and
    the app clears them itself.
- **All or nothing.** Each change is one `BEGIN IMMEDIATE` transaction that
  ends with an integrity check.
- **Strict about what it opens.**
  - It opens only a store that already exists, checks that it's
    DuckDuckGo's (its tables, WAL mode), and refuses anything else.
  - It never creates a database where a path was mistyped.
  - An empty `--db` or `DDG_BOOKMARKS_DB` is refused, rather than read as
    "use the browser's own".
- **Only web links.** `javascript:`, `data:` and other links that run code
  are refused.

To undo an add, `remove` what it added. Don't copy a backup over the store
while DuckDuckGo runs.

## Limits

- macOS only, and DuckDuckGo only.
- With DuckDuckGo Sync on, adds and removals are written the way the app
  writes its own, but that's untested. The script prints a note when the
  store shows Sync has run.
- A future DuckDuckGo could change its store. The script refuses a store
  whose tables it doesn't know rather than guess.

## Development

```
python3 -m unittest discover -s tests     # against stores built with DuckDuckGo's schema
```

[PROVENANCE.md](PROVENANCE.md) lists every source this was built from. It's
under the Apache License 2.0, as the rest of the library
([LICENSE](../LICENSE)).
