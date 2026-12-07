# excalidraw-local

Excalidraw on your own computer. It serves Excalidraw's own editor at
http://127.0.0.1:8686/, opens `.excalidraw` files where they are, saves
each change back to them as you draw, and takes in changes made on disk
while a drawing is open, so an agent can draw in the drawing you are
looking at. The page asks nothing of the internet: its fonts come from
this server too.

## Build

```sh
./build.sh
```

It needs npm and Rust 1.89 or later. The page builds into `web/dist`,
and the server embeds it, so `target/release/excalidraw-local` is all
that runs.

## Run

```sh
target/release/excalidraw-local serve
```

- `/?file=PATH` opens a drawing; `/` lists those opened lately and those
  in the drawings folder, and makes new ones there.
- `--folder DIR` is where new drawings go (`~/Documents/Excalidraw`),
  `--addr` where it listens (`127.0.0.1:8686`), `--status FILE` a status
  file for Irie's Helpers tab, and `--allow DIR` another folder drawings
  may open from, besides your home folder, the temporary folders and
  `/Volumes`.

## For agents

```sh
excalidraw-local new FILE              # an empty drawing
excalidraw-local add FILE [JSON|-]     # elements in short: Excalidraw's element skeletons
excalidraw-local mermaid FILE [MMD|-]  # a Mermaid diagram, turned into shapes
excalidraw-local summary FILE [--all]  # what a drawing holds, in a few lines
excalidraw-local url FILE              # the address that opens it
```

What an agent adds waits in the file in short until a page with the
drawing open draws it in full and saves it. `skills/draw/SKILL.md` says
how an agent draws, with the elements it takes.

## Safety

- It listens only on this computer, answers only to its own host name,
  so a web page can't reach it through DNS rebinding, and refuses a
  request from another site's page or without its own header.
- It opens only drawings, only from the folders above, and writes each
  save whole to a temporary file that then takes the drawing's place,
  keeping a copy each hour (20 a drawing) in
  `~/.local/state/excalidraw-local/backups`.
- A save made on an older copy than the file's is refused, and the page
  merges the file's changes with its own and saves again.

## In Irie

`excalidraw.toml` is its plugin. With the library cloned to
`~/.local/share/irie-plugins` and this folder built, copy it to
`~/.config/irie/plugins/excalidraw.toml` and turn the plugin on in
Settings › Plugins:

- its helper runs the server;
- its pane shows the drawings in the right sidebar, or on a card beside a
  session, and `irie ctl open FILE.excalidraw` opens a drawing on that
  card;
- its `draw` skill goes to agents' sessions, and `:draw` starts a session
  on it.

Cloned somewhere else, change the paths in `excalidraw.toml` and
`skills/draw/SKILL.md` to match. Irie pins the binary when you turn the
plugin on: after a rebuild, turn it on again to let the new one run.

It needs an Irie newer than 1.13, one whose plugins open files on a card
(a pane's `opens` and `open`). Irie 1.13 and older say the manifest has
keys they don't know.

## Licence

The Apache License 2.0, as the rest of the library ([LICENSE](../LICENSE)).
Excalidraw and the other packages it is built from keep their own
licences: [THIRD_PARTY.md](THIRD_PARTY.md).
