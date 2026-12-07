# Irie People's plugin library

Plugins for [Irie](https://github.com/irie-people/irie). Each one is a
folder with everything it brings: its Irie manifest, the program it runs,
and the skills it gives agents.

| Plugin | What it brings |
|---|---|
| [Excalidraw](excalidraw/) | Excalidraw on your own computer. Drawings save to their `.excalidraw` files as you draw. They show on a card beside a session or in the right sidebar, and agents draw in them too (`:draw`). |
| [Kindling](kindling/) | Grants that fit, and each one's deadlines, beside your sessions. It searches Grants.gov and keeps a list of funders for open source and public-interest technology. It tracks each grant from go/no-go to closeout, and agents find and track grants too (`:grants`). |
| [DuckDuckGo bookmarks](ddg-bookmarks/) | Agents read and add to DuckDuckGo for Mac's bookmarks while it runs, with a backup before every change. `:bookmark` adds links from a task bar. |
| [Video lessons](video-lessons/) | Videos you text yourself in Messages become lessons. A listener downloads, transcribes and reads each one. Then an Irie session checks its claims, writes a skill and a short report, and proposes steps for your projects. Needs a Mac with Apple silicon. |

## Plugins that come with Irie

These are built into Irie, so they need no folder here. Turn each one on
in Settings › Plugins, or with `irie plugins on NAME`, using the name in
brackets.

| Plugin | What it brings |
|---|---|
| VPN (`vpn`) | Your VPN in every client, connected or disconnected from any task bar or the menu ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Privacy (`privacy`) | Anonymous research over Mullvad and Tor, Mullvad Browser for agents, and a dead man's switch ([extensions.md](https://github.com/irie-people/irie/blob/main/docs/proposals/extensions.md)). |
| Writing (`writing`) | Agents that help with your writing in Variorum, a Mac writing app. Their notes and other versions sit beside your words, never over them ([writers.md](https://github.com/irie-people/irie/blob/main/docs/proposals/writers.md)). |
| Markets (`markets`) | Your market research as a map, in a window beside your sessions: a page you keep in a folder of your own ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Mail (`mail`) | Your Gmail and Proton Mail inboxes in one list. What it reads stays in memory, and agents can't reach it ([mail.md](https://github.com/irie-people/irie/blob/main/docs/proposals/mail.md)). |
| Bitwarden (`bitwarden`) | Your Bitwarden logins fill the sign-in pages of your panes. No agent can ask for one ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Terms in short (`terms`) | What a site's terms of service mean for you, in plain words. They're read on your computer, with no tokens spent ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Browser extension (`extension`) | The plugins' tools, such as Terms in short, in a side panel of your own browser ([browser-extension.md](https://github.com/irie-people/irie/blob/main/docs/proposals/browser-extension.md)). |
| Yoink (`yoink`) | A video, or its sound as an mp3, from a link to a site yt-dlp knows, saved to your Downloads folder ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Chat (`chat`) | Your Discord servers and Slack workspaces beside your sessions, through bots of your own. Agents write drafts, and you send them ([chat.md](https://github.com/irie-people/irie/blob/main/docs/proposals/chat.md)). |
| Obsidian (`obsidian`) | Your Obsidian vault on a card beside your sessions, with your notepad kept in it as a note ([DESIGN.md §4.17](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)). |
| Charters (`founding`) | Thirty-eight texts of rights, word for word, as a map to explore ([founding-documents.md](https://github.com/irie-people/irie/blob/main/docs/proposals/founding-documents.md)). It also holds Common Schools: America's public schools as pies that open into smaller ones ([common-schools.md](https://github.com/irie-people/irie/blob/main/docs/proposals/common-schools.md)). |
| Jammin (`jammin`) | Your music beside your sessions, from Spotify, the Music app or your own files ([jammin.md](https://github.com/irie-people/irie/blob/main/docs/proposals/jammin.md)). |

## Adding a plugin to Irie

1. Clone the library:

   ```sh
   git clone https://github.com/irie-people/plugins ~/.local/share/irie-plugins
   ```

2. Build the plugin as its README says. For Excalidraw, that is
   `./build.sh` in its folder; for Kindling, `cargo build --release`.
   DuckDuckGo bookmarks needs no build, and Video lessons only the
   programs its README lists.
3. Copy its manifest, `NAME/NAME.toml`, into `~/.config/irie/plugins/`.
4. Turn it on in Irie's Settings › Plugins, or with `irie plugins on NAME`.

A plugin that runs a program or gives agents a skill stays off until you
turn it on, and only you can turn it on: an agent can't. When you do, Irie
pins what it runs, each file by its SHA-256, so a changed file doesn't run
until you say so. After a `git pull` and a rebuild, turn the plugin on
again to run the new version.

Each manifest names its files under `~/.local/share/irie-plugins`. If you
clone the library somewhere else, change those paths to match.

## How a plugin is made

A plugin is a manifest that Irie reads. It can hold web panes, helpers Irie
keeps running, skills for agents' sessions, tools, and task-bar words.
Irie's [DESIGN.md](https://github.com/irie-people/irie/blob/main/docs/DESIGN.md)
§4.17 and
[plugin-panes.md](https://github.com/irie-people/irie/blob/main/docs/proposals/plugin-panes.md)
say what each part may hold. Here, each plugin's folder is named for its
manifest and holds:

- the manifest;
- the code it runs;
- a README that says how to build the plugin, what it needs and how it
  keeps you safe.

[AGENTS.md](AGENTS.md) has the rules for adding one.

## Terms

Apache License 2.0 ([LICENSE](LICENSE)). What a plugin is built from
keeps its own licence, as the plugin's THIRD_PARTY.md says.
