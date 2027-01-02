# bloopfeed

bloopfeed is an ad-free RSS proxy for podcasts. Add a podcast RSS URL. bloopfeed
fetches the feed, transcribes new episodes, finds advertisement segments with an
LLM, removes them with FFmpeg, and serves a new RSS feed with the clean audio.

It uses SQLite, a SvelteKit SSR UI, and OpenAI-compatible LLM and transcription
endpoints. Any local `llama.cpp`, Ollama, or `whisper.cpp` server that speaks the
OpenAI API works.

## Current state

- Rust service: Axum API, RSS renderer, audio serving with range requests, and
  a durable SQLite job worker.
- Processing pipeline: download, OpenAI-compatible transcription, chunked LLM ad
  detection with strict JSON repair, ad merge and cut planning, FFmpeg MP3 cut.
- Feed sync: conditional GET, ETag and Last-Modified support, episode title
  filters, backfill selection, and per-feed job enqueue.
- Auth: optional local admin login with Argon2id, hashed sessions, feed tokens,
  and native OIDC SSO with PKCE.
- UI: SvelteKit 2 with Svelte 5, adapter-node, server-side rendering, and a
  streaming proxy to the Rust API.
- Clients: one service layer behind the HTTP API, a registry-driven CLI, and
  an MCP stdio server.

See `docs/DESIGN.md` for the architecture and `docs/UI.md` for the visual
system.

## Quick start

Build the UI and run the Rust service:

```bash
npm --prefix web install
npm --prefix web run build
cargo run -p bloopfeed-server --bin bloopfeed -- serve
```

The Rust service listens on `0.0.0.0:8080` by default. It serves the API, RSS
output, audio, and the built static UI from `web/build` on one port. Set
`BLOOPFEED_WEB_DIR` to serve the UI from another directory.

Run the SvelteKit UI with hot reload in development:

```bash
BLOOPFEED_API_URL=http://127.0.0.1:8080 npm --prefix web run dev
```

The development server uses port 5173 and proxies `/api`, `/feeds`, and
`/audio` to the Rust service.

FFmpeg and ffprobe must be on `PATH`.

## CLI and MCP clients

The Rust binary has three client modes over one service layer:

```bash
# List service methods and their arguments
bloopfeed help
bloopfeed help add_feed

# Call any service method (the same code the HTTP API uses)
bloopfeed list_feeds
bloopfeed add_feed --rss_url https://example.com/feed.xml
bloopfeed process_episode --episode_id 3

# Run an MCP server on stdio (one tool per service method)
bloopfeed mcp
```

Method arguments are `--key value` pairs or `--json '<object>'`. Values that
parse as JSON keep their type; other values are strings. `--data-dir` selects
the database directory (default: `BLOOPFEED_DATA_DIR` or `./data`).

MCP client configuration:

```json
{
  "mcpServers": {
    "bloopfeed": {
      "command": "bloopfeed",
      "args": ["mcp"]
    }
  }
}
```

The CLI and the stdio MCP server work on the local database and do not need a
running server process. `process_episode` queues a job; the server worker runs
it when the server is up.

The `search_podcasts` tool searches the catalog by name and returns each show's
id and RSS feed URL, which `add_feed` accepts.

When `bloopfeed serve` runs, it also serves the same tools as a streamable HTTP
MCP endpoint at `/mcp`. Set `BLOOPFEED_MCP_TOKEN` to require the bearer
`Authorization: Bearer <token>` on every request. When the variable is absent
or empty, the endpoint refuses every request.

```json
{
  "mcpServers": {
    "bloopfeed": {
      "url": "http://localhost:8080/mcp",
      "headers": { "Authorization": "Bearer <token>" }
    }
  }
}
```

## Configuration

Defaults load first. A JSON patch stored in SQLite under the `config` key loads
second. Environment variables with the `BLOOPFEED_` prefix load last. The API
reports environment-locked fields to the UI.

Common settings:

| Variable | Meaning |
| --- | --- |
| `BLOOPFEED_BASE_URL` | Public URL used in RSS links and audio URLs |
| `BLOOPFEED_BIND` | Rust listen address, default `0.0.0.0:8080` |
| `BLOOPFEED_DATA_DIR` | SQLite and audio directory, default `./data` |
| `BLOOPFEED_WEB_DIR` | Built UI directory served by Rust, default `web/build` |
| `BLOOPFEED_LLM_BASE_URL` | OpenAI-compatible base URL for the LLM |
| `BLOOPFEED_LLM_MODEL` | Classification model name |
| `BLOOPFEED_LLM_API_KEY` | LLM API key, if the endpoint needs one |
| `BLOOPFEED_TRANSCRIBE_BASE_URL` | OpenAI-compatible base URL for speech to text |
| `BLOOPFEED_TRANSCRIBE_MODEL` | Transcription model name |
| `BLOOPFEED_TRANSCRIBE_API_KEY` | Transcription API key, if needed |
| `BLOOPFEED_CHUNK_SEGMENTS` | Transcript segments per LLM call |
| `BLOOPFEED_OVERLAP_SEGMENTS` | Overlap between consecutive calls |
| `BLOOPFEED_MIN_CONFIDENCE` | Minimum ad confidence to keep |
| `BLOOPFEED_MIN_AD_LENGTH_SECS` | Minimum ad length after merge |
| `BLOOPFEED_MERGE_GAP_SECS` | Maximum gap between ads before merge |
| `BLOOPFEED_FADE_MS` | Fade length at cut points |
| `BLOOPFEED_INCLUDE_UNPROCESSED` | Show unprocessed episodes in the RSS feed |
| `BLOOPFEED_AUTO_CLEAN_NEW_EPISODES` | Queue new episodes automatically |
| `BLOOPFEED_FEED_REFRESH_MINUTES` | Background refresh period |
| `BLOOPFEED_CLEANUP_RETENTION_DAYS` | Delete cleaned audio after this many days, default keep |
| `BLOOPFEED_REQUIRE_AUTH` | Require login for API, RSS, and audio |
| `BLOOPFEED_ADMIN_USERNAME` | Local admin username |
| `BLOOPFEED_ADMIN_PASSWORD` | Bootstrap password for the first admin account |
| `BLOOPFEED_LOCAL_LOGIN_ENABLED` | Keep the local password form active |

### Native SSO

bloopfeed supports OpenID Connect directly through discovery and the
authorization code flow with PKCE.

```bash
BLOOPFEED_REQUIRE_AUTH=true
BLOOPFEED_LOCAL_LOGIN_ENABLED=false
BLOOPFEED_SSO_ENABLED=true
BLOOPFEED_SSO_ISSUER_URL=https://auth.example.com/application/o/bloopfeed/
BLOOPFEED_SSO_CLIENT_ID=bloopfeed
BLOOPFEED_SSO_CLIENT_SECRET=secret
BLOOPFEED_BASE_URL=https://podcasts.example.com
BLOOPFEED_SSO_ALLOWED_EMAIL_DOMAINS=example.com
BLOOPFEED_SSO_ADMIN_EMAIL=me@example.com
```

The redirect URL defaults to `${BLOOPFEED_BASE_URL}/api/auth/oidc/callback`.
Set `BLOOPFEED_SSO_REDIRECT_URL` to override it. Set `BLOOPFEED_SSO_BUTTON_LABEL`
to change the login button text. The provider must allow the redirect URL.

## Development

Validation gates:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix web run check
npm --prefix web run test
npm --prefix web run build
```

Live model tests are ignored by default. They call an OpenAI-compatible endpoint
and use `https://inference.thebloud.org/v1` with `qwen4-35b-a3b` for the LLM
and `whisper-large-v3-turbo` for speech to text unless you set
`BLOOPFEED_LIVE_BASE_URL`, `BLOOPFEED_LIVE_API_KEY`, `BLOOPFEED_LIVE_LLM_MODEL`,
or `BLOOPFEED_LIVE_STT_MODEL`.

```bash
cargo test -p bloopfeed-media --test live_models -- --ignored --nocapture
```

## Layout

- `crates/bloopfeed-core`: pure domain logic with no I/O.
- `crates/bloopfeed-store`: SQLite schema and repositories.
- `crates/bloopfeed-media`: FFmpeg and OpenAI-compatible HTTP adapters.
- `crates/bloopfeed-server`: Axum API, RSS, OIDC, worker, and binary.
- `web`: SvelteKit SSR frontend.
- `docs`: design and UI documents.
