# Third-party software

excalidraw-local is under the Apache License 2.0, as the rest of
Irie People's plugin library is (../LICENSE). The binary embeds the page
built in `web/dist`, which bundles the npm packages below, and links the
Rust crates below. Each is under its own licence, as its package says;
their notices come with each package in `web/node_modules` and in Cargo's
registry copies.

The fonts in `web/dist/fonts` come with `@excalidraw/excalidraw` 0.18.1,
from its `dist/prod/fonts`: Assistant, Cascadia, Comic Shanns, Excalifont,
Liberation, Lilita, Nunito, Virgil and Xiaolai. Each is under its own
font licence, as Excalidraw's repository says
(https://github.com/excalidraw/excalidraw).

## npm packages bundled in the page (production dependencies)

| Package | Version | Licence |
|---|---|---|
| @babel/runtime | 7.29.17 | MIT |
| @braintree/sanitize-url | 6.0.2 | MIT |
| @excalidraw/excalidraw | 0.18.1 | MIT |
| @excalidraw/laser-pointer | 1.3.1 | MIT |
| @excalidraw/mermaid-to-excalidraw | 2.2.2 | MIT |
| @excalidraw/random-username | 1.1.0 | MIT |
| @floating-ui/core | 1.8.0 | MIT |
| @floating-ui/dom | 1.8.0 | MIT |
| @floating-ui/react-dom | 2.1.9 | MIT |
| @floating-ui/utils | 0.2.12 | MIT |
| @radix-ui/primitive | 1.0.0 | MIT |
| @radix-ui/primitive | 1.1.1 | MIT |
| @radix-ui/react-arrow | 1.1.2 | MIT |
| @radix-ui/react-collection | 1.0.1 | MIT |
| @radix-ui/react-compose-refs | 1.0.0 | MIT |
| @radix-ui/react-compose-refs | 1.1.1 | MIT |
| @radix-ui/react-context | 1.0.0 | MIT |
| @radix-ui/react-context | 1.1.1 | MIT |
| @radix-ui/react-direction | 1.0.0 | MIT |
| @radix-ui/react-dismissable-layer | 1.1.5 | MIT |
| @radix-ui/react-focus-guards | 1.1.1 | MIT |
| @radix-ui/react-focus-scope | 1.1.2 | MIT |
| @radix-ui/react-id | 1.0.0 | MIT |
| @radix-ui/react-id | 1.1.0 | MIT |
| @radix-ui/react-popover | 1.1.6 | MIT |
| @radix-ui/react-popper | 1.2.2 | MIT |
| @radix-ui/react-portal | 1.1.4 | MIT |
| @radix-ui/react-presence | 1.0.0 | MIT |
| @radix-ui/react-presence | 1.1.2 | MIT |
| @radix-ui/react-primitive | 1.0.1 | MIT |
| @radix-ui/react-primitive | 2.0.2 | MIT |
| @radix-ui/react-roving-focus | 1.0.2 | MIT |
| @radix-ui/react-slot | 1.0.1 | MIT |
| @radix-ui/react-slot | 1.1.2 | MIT |
| @radix-ui/react-tabs | 1.0.2 | MIT |
| @radix-ui/react-use-callback-ref | 1.0.0 | MIT |
| @radix-ui/react-use-callback-ref | 1.1.0 | MIT |
| @radix-ui/react-use-controllable-state | 1.0.0 | MIT |
| @radix-ui/react-use-controllable-state | 1.1.0 | MIT |
| @radix-ui/react-use-escape-keydown | 1.1.0 | MIT |
| @radix-ui/react-use-layout-effect | 1.0.0 | MIT |
| @radix-ui/react-use-layout-effect | 1.1.0 | MIT |
| @radix-ui/react-use-rect | 1.1.0 | MIT |
| @radix-ui/react-use-size | 1.1.0 | MIT |
| @radix-ui/rect | 1.1.0 | MIT |
| anymatch | 3.1.3 | ISC |
| aria-hidden | 1.2.6 | MIT |
| binary-extensions | 2.3.0 | MIT |
| braces | 3.0.3 | MIT |
| browser-fs-access | 0.29.1 | Apache-2.0 |
| canvas-roundrect-polyfill | 0.0.1 | MIT |
| chokidar | 3.6.0 | MIT |
| clsx | 1.1.1 | MIT |
| crc-32 | 0.3.0 | Apache-2.0 |
| cross-env | 7.0.3 | MIT |
| cross-spawn | 7.1.2 | MIT |
| detect-node-es | 1.1.0 | MIT |
| es6-promise-pool | 2.5.0 | MIT |
| fill-range | 7.1.1 | MIT |
| fractional-indexing | 3.2.0 | CC0-1.0 |
| fsevents | 2.3.3 | MIT |
| fuzzy | 0.1.3 | MIT |
| glob-parent | 5.1.2 | ISC |
| hachure-fill | 0.5.2 | MIT |
| image-blob-reduce | 3.0.1 | MIT |
| immutable | 4.3.9 | MIT |
| is-binary-path | 2.1.0 | MIT |
| is-glob | 4.0.3 | MIT |
| is-number | 7.0.0 | MIT |
| isexe | 2.0.0 | ISC |
| jotai | 2.11.0 | MIT |
| jotai-scope | 0.7.2 | MIT |
| lodash.debounce | 4.0.8 | MIT |
| lodash.throttle | 4.1.1 | MIT |
| nanoid | 3.3.3 | MIT |
| normalize-path | 3.0.0 | MIT |
| open-color | 1.9.1 | MIT |
| pako | 2.0.3 | (MIT AND Zlib) |
| path-data-parser | 0.1.0 | MIT |
| path-key | 3.1.1 | MIT |
| perfect-freehand | 1.2.0 | MIT |
| pica | 7.1.1 | MIT |
| picomatch | 2.3.2 | MIT |
| png-chunk-text | 1.0.0 | MIT |
| png-chunks-encode | 1.0.0 | MIT |
| png-chunks-extract | 1.0.0 | MIT |
| points-on-curve | 0.2.0 | MIT |
| points-on-curve | 1.0.1 | MIT |
| points-on-path | 0.2.1 | MIT |
| pwacompat | 2.0.17 | Apache-2.0 |
| react | 19.3.1 | MIT |
| react-dom | 19.3.1 | MIT |
| react-remove-scroll | 2.7.2 | MIT |
| react-remove-scroll-bar | 2.3.8 | MIT |
| react-style-singleton | 2.2.3 | MIT |
| readdirp | 3.6.0 | MIT |
| roughjs | 4.6.4 | MIT |
| sass | 1.51.0 | MIT |
| shebang-command | 2.0.0 | MIT |
| shebang-regex | 3.0.0 | MIT |
| sliced | 1.0.1 | MIT |
| source-map-js | 1.3.0 | BSD-3-Clause |
| to-regex-range | 5.0.1 | MIT |
| tslib | 2.9.1 | 0BSD |
| tunnel-rat | 0.1.2 | MIT |
| use-callback-ref | 1.3.3 | MIT |
| use-sidecar | 1.1.3 | MIT |
| use-sync-external-store | 1.7.0 | MIT |
| which | 2.0.2 | ISC |
| zustand | 4.5.7 | MIT |

## Rust crates linked in the binary (aarch64-apple-darwin)

| Crate | Version | Licence |
|---|---|---|
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| axum | 0.8.9 | MIT |
| axum-core | 0.5.6 | MIT |
| bytes | 1.12.2 | MIT |
| errno | 0.3.15 | MIT OR Apache-2.0 |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 |
| futures-task | 0.3.34 | MIT OR Apache-2.0 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 |
| http | 1.6.0 | MIT OR Apache-2.0 |
| http-body | 1.1.0 | MIT |
| http-body-util | 0.1.5 | MIT |
| httparse | 1.10.1 | MIT OR Apache-2.0 |
| httpdate | 1.0.3 | MIT OR Apache-2.0 |
| hyper | 1.13.0 | MIT |
| hyper-util | 0.1.21 | MIT |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| matchit | 0.8.4 | MIT AND BSD-3-Clause |
| memchr | 2.8.4 | Unlicense OR MIT |
| mime | 0.3.18 | MIT OR Apache-2.0 |
| mio | 1.2.5 | MIT |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| serde_path_to_error | 0.1.20 | MIT OR Apache-2.0 |
| serde_urlencoded | 0.7.1 | MIT/Apache-2.0 |
| signal-hook-registry | 1.4.9 | MIT OR Apache-2.0 |
| slab | 0.4.12 | MIT |
| smallvec | 1.16.6 | MIT OR Apache-2.0 |
| socket2 | 0.6.5 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| sync_wrapper | 1.0.3 | Apache-2.0 |
| tokio | 1.54.1 | MIT |
| tokio-macros | 2.7.2 | MIT |
| tower | 0.5.3 | MIT |
| tower-layer | 0.3.3 | MIT |
| tower-service | 0.3.3 | MIT |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zmij | 1.0.23 | MIT |

Build tools not shipped in the binary: Vite 8.3.8 and @vitejs/plugin-react
6.3.0 (MIT), and Cargo's build dependencies.
