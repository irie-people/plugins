# Irie People's plugin library

Plugins for [Irie](https://github.com/irie-people/irie). Each one is a
folder with everything it brings: its Irie manifest, the program it runs,
and the skills it gives agents.

| Plugin | What it brings |
|---|---|
| [Excalidraw](excalidraw/) | Excalidraw on your own computer. Drawings save to their `.excalidraw` files as you draw. They show on a card beside a session or in the right sidebar, and agents draw in them too (`:draw`). |

## Adding a plugin to Irie

1. Clone the library:

   ```sh
   git clone https://github.com/irie-people/plugins ~/.local/share/irie-plugins
   ```

2. Build the plugin as its README says. For Excalidraw, that is
   `./build.sh` in its folder.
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
