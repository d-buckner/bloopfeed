# bloopfeed

Ad removal for podcasts. Rust backend plus SvelteKit SSR frontend.

## Rules

- Read `docs/DESIGN.md` before you change architecture.
- Use TDD. Write or update the test first, see it fail, then implement.
- Keep domain rules in `bloopfeed-core`. Keep I/O in adapters.
- Use SQLite for all state. Use one connection per process to avoid write contention.
- Use Simplified Technical English in docs, UI copy, commits, and PRs.
- Never commit secrets. Never store raw feed tokens or session tokens.
- Run `cargo test --workspace` before you report a result.
- Run `cargo clippy --workspace --all-targets -- -D warnings` before you report a result.

## Layout

- `crates/bloopfeed-core`: pure domain logic, no network, no filesystem, no database.
- `crates/bloopfeed-store`: SQLite schema, migrations, repositories.
- `crates/bloopfeed-media`: FFmpeg, HTTP downloads, OpenAI-compatible transcription and LLM calls.
- `crates/bloopfeed-server`: Axum HTTP API, RSS, audio serving, background worker, binary.
- `web`: SvelteKit frontend with server-side rendering.
