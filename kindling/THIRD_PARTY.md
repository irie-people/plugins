# Third-party code and sources

Every crate Kindling depends on directly, and every public source that shaped the code. All crates are MIT, Apache-2.0 or both.

## Crates

| Crate | Where | Licence | Used for |
|---|---|---|---|
| askama 0.16 | https://github.com/askama-rs/askama | MIT OR Apache-2.0 | Server-rendered HTML templates, escaped by default |
| axum 0.8 | https://github.com/tokio-rs/axum | MIT | HTTP server and routing |
| jiff 0.2 | https://github.com/BurntSushi/jiff | MIT OR Unlicense | Dates, time zones, date arithmetic |
| reqwest 0.13 | https://github.com/seanmonstar/reqwest | MIT OR Apache-2.0 | Requests to Grants.gov's API |
| rustls 0.23 (ring) | https://github.com/rustls/rustls | MIT OR Apache-2.0 OR ISC | TLS for those requests |
| rusqlite 0.41 (bundled SQLite) | https://github.com/rusqlite/rusqlite | MIT | The database; SQLite itself is public domain |
| serde, serde_json | https://github.com/serde-rs | MIT OR Apache-2.0 | JSON in and out |
| tokio 1 | https://github.com/tokio-rs/tokio | MIT | Async runtime |
| tracing, tracing-subscriber | https://github.com/tokio-rs/tracing | MIT | Logs |
| http-body-util, tower (tests) | https://github.com/hyperium/http-body, https://github.com/tower-rs/tower | MIT | Calling the router in tests |

## Sources

See [docs/SOURCES.md](docs/SOURCES.md) for the public documentation behind the Grants.gov client, the eligibility codes, the lifecycle checklists and the funders list.
