---
name: draw
description: Draw in Excalidraw on this computer - make a drawing, add shapes, arrows, words or a Mermaid diagram to one, read what one holds, and show it beside the session. Use for "draw", "diagram", "sketch", "excalidraw", "whiteboard", or a .excalidraw file.
---

# Draw in Excalidraw

Drawings are `.excalidraw` files, kept where they are; new ones go in
`~/Documents/Excalidraw`. The tool is
`~/.local/share/irie-plugins/excalidraw/target/release/excalidraw-local`: each
command below sets `XL` to it first, as a shell keeps nothing between
commands. Its server, which the Excalidraw plugin's helper runs, serves the
editor at http://127.0.0.1:8686/ and saves every change back to the file;
`"$XL" url FILE` prints the address that opens FILE in a browser.

## Show a drawing

```sh
"$IRIE_BIN" ctl open ~/Documents/Excalidraw/Plan.excalidraw
```

It opens on the Excalidraw card beside your session, where the person draws
too. While it is open, changes on disk show at once, and theirs save to the
file as they draw.

## Make one and draw in it

```sh
XL=~/.local/share/irie-plugins/excalidraw/target/release/excalidraw-local
"$XL" new ~/Documents/Excalidraw/Plan.excalidraw
"$XL" add ~/Documents/Excalidraw/Plan.excalidraw - <<'JSON'
[
  {"type": "rectangle", "id": "api", "x": 0, "y": 0, "width": 200, "height": 80, "label": {"text": "API"}},
  {"type": "ellipse", "id": "db", "x": 360, "y": 0, "width": 180, "height": 80, "label": {"text": "Database"}},
  {"type": "arrow", "x": 200, "y": 40, "start": {"id": "api"}, "end": {"id": "db"}, "label": {"text": "reads"}},
  {"type": "text", "x": 0, "y": 140, "text": "A note on its own"}
]
JSON
"$XL" mermaid ~/Documents/Excalidraw/Plan.excalidraw - <<'MMD'
flowchart LR
  A[Plan] --> B{Good?}
  B -->|yes| C[Ship]
  B -->|no| A
MMD
```

- Elements in short are Excalidraw's element skeletons: `type` (rectangle,
  ellipse, diamond, text, arrow, line), `x`, `y` (y grows down), `width`,
  `height`, a `label` with `text` inside a shape or on an arrow, `text` for
  text on its own, and an arrow's `start` and `end`, each `{"id": ...}` of a
  shape in the batch or already in the drawing. Styles take Excalidraw's
  names: `strokeColor`, `backgroundColor`, `fillStyle` (solid, hachure,
  cross-hatch), `strokeWidth`, `strokeStyle` (solid, dashed, dotted),
  `roughness` (0 neat to 2 sketchy), `fontSize`.
- Give a shape an `id` when an arrow names it.
- An open page draws what you add in full and saves it. Until a page opens
  the drawing, what you added waits in the file in short, so open it.
- A Mermaid diagram goes to the right of what is there.

## Read one

```sh
XL=~/.local/share/irie-plugins/excalidraw/target/release/excalidraw-local
"$XL" summary ~/Documents/Excalidraw/Plan.excalidraw
```

It prints what the drawing holds in a few lines: its span, each shape's
words, id, place and size, the arrows between them, and text on its own.
`--all` gives long text whole. Read a drawing this way, not its JSON, which
is long.

## Change what is there

To move, restyle or delete an element, edit it in the file's JSON, keep its
`id`, and add 1 to its `version`; set `isDeleted` to `true` to delete it. An
open page takes the change in. Without the higher version the page's copy
may win.

## When it isn't running

`curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8686/` says 200
while it runs. If it doesn't, the Excalidraw plugin may be off: only the
person turns it on, in Settings › Plugins. Ask them; don't start a second
server.
