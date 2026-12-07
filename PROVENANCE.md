# Provenance

The library's plugins are written from public documentation, the tools'
own `--help`, and public open-source packages. Every source that shaped
the code is listed here, with when it was read and what it was used for.
The packages a plugin is built from, with their licences, are in its
THIRD_PARTY.md.

A plugin may keep its sources in a file of its own, named here:

- Kindling: [kindling/docs/SOURCES.md](kindling/docs/SOURCES.md), with its
  crates in [kindling/THIRD_PARTY.md](kindling/THIRD_PARTY.md).
- DuckDuckGo bookmarks:
  [ddg-bookmarks/PROVENANCE.md](ddg-bookmarks/PROVENANCE.md).

## Sources

| Date | Source | Used for |
|---|---|---|
| 2026-12-06 | Irie, https://github.com/irie-people/irie (Apache-2.0): docs/DESIGN.md §4.17, docs/proposals/plugin-panes.md and internal/plugins (the manifest's keys, the helper's status file, the pin) | `excalidraw/excalidraw.toml`, the helper's `--status` file, the READMEs' install steps |
| 2026-12-06 | @excalidraw/excalidraw 0.18.1, https://www.npmjs.com/package/@excalidraw/excalidraw (MIT; repository https://github.com/excalidraw/excalidraw): its README (`EXCALIDRAW_ASSET_PATH`), its type definitions in `dist/types` (the `Excalidraw` component's props, `convertToExcalidrawElements`, `serializeAsJSON`, `restore`), its `dist/prod/fonts` | `excalidraw/web/src` (the editor page, elements in short, saving), `excalidraw/web/public/asset-path.js` (fonts served locally) |
| 2026-12-06 | @excalidraw/mermaid-to-excalidraw 2.2.2, https://www.npmjs.com/package/@excalidraw/mermaid-to-excalidraw (MIT) | `excalidraw-local mermaid` and its drawing in the page |
| 2026-12-06 | https://registry.npmjs.org/ (`npm view`: versions, publish dates, peer dependencies) | Choosing the pinned versions in `excalidraw/web/package.json` |
| 2026-12-06 | https://crates.io/api/v1/crates/ (versions and publish dates) | Choosing the pinned versions in `excalidraw/Cargo.toml` |
| 2026-12-06 | axum 0.8.9, tokio 1.54.1, serde 1.0.229, serde_json and futures-util 0.3.34: their docs and sources in Cargo's registry copies (MIT or Apache-2.0, as each crate says) | `excalidraw/src/serve.rs` (routes, the event stream, shutdown), `excalidraw/src/files.rs` |
| 2026-12-06 | https://github.com/excalidraw/excalidraw (the fonts' licences) | `excalidraw/THIRD_PARTY.md` |
| 2026-12-06 | Irie, https://github.com/irie-people/irie (Apache-2.0): internal/plugins (each built-in plugin's title, summary and order) and docs/proposals | README.md, "Plugins that come with Irie" |
