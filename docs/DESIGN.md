# bloopfeed design

## Purpose

bloopfeed is an ad-free RSS proxy for podcasts. A user adds a podcast RSS URL.
bloopfeed fetches the feed, transcribes episodes, finds advertisement segments with
an LLM, cuts the audio, and serves a new RSS feed with the clean audio.

This project is a fresh rewrite of `podly_pure_podcasts`. It keeps the core
product and replaces the Python stack with Rust, SQLite, and a SvelteKit SSR UI.

## Goals

- One Rust service process owns the API, RSS output, and audio serving.
- One durable background worker processes jobs from the same SQLite database.
- The processing pipeline is explicit and resumable across restarts.
- All advertisement detection rules are pure functions with full unit tests.
- The UI is server-rendered with SvelteKit so the first paint works without
  client JavaScript.
- Local-first: works with local OpenAI-compatible LLM and Whisper servers.

## Non-goals for v0

- Stripe billing, credits, and paid plans.
- Discord login and team accounts.
- Multi-user shared feeds and per-user feed allowances.
- The "Wrapped" statistics pages.
- Chapter-based ad detection and LLM boundary refinement. The schema keeps the
  transcript and ad ranges so these can become later features.
- Podcast app push notifications.

## What we do better than the Python version

1. **One process, one SQLite connection, no writer IPC.**
   The old app has a Flask web process, a separate writer process on port
   50001, and an APScheduler store in `/tmp`. bloopfeed uses one async runtime, one
   SQLite database in WAL mode, and a single connection pool. All writes go
   through the store. No process boundary and no lost scheduler state.

2. **Durable jobs with leases instead of in-memory thread locks.**
   Jobs live in SQLite. A worker claims a job with a lease. If the process
   crashes, the lease expires and the next claim retries the job. Progress and
   failure live on the job row. Cancellation is a database state.

3. **Pure domain core with ports.**
   Chunking, prompt building, LLM output parsing, ad merging, cut planning, feed
   sync, RSS rendering, config precedence, and job transitions are pure code in
   `bloopfeed-core`. Tests run without network, FFmpeg, or a database. Media and
   HTTP adapters sit behind traits and use fakes in tests.

4. **A failed chunk fails the job.**
   If one transcript chunk has no usable LLM answer, the job fails and retries.
   bloopfeed never publishes an episode with a silent hole where an ad should
   have been cut.

5. **Stable URLs by UUID, not by title or arbitrary GUID.**
   Audio paths and feed paths use generated UUIDs. Upstream GUIDs with `/` or
   `tag:` values stay as RSS `guid` values only. File paths never use the
   podcast title, so unsafe characters and collisions cannot break storage.

6. **Cached intermediate work.**
   The transcript and the detected ad ranges are stored on the episode.
   Re-running the cut step or re-rendering the feed does not call Whisper or the
   LLM again. A `reprocess` option clears these fields.

7. **No Python ML stack.**
   Transcription uses any OpenAI-compatible `/audio/transcriptions` endpoint,
   including a local `whisper.cpp` server or a hosted API. LLM detection uses an
   OpenAI-compatible `/chat/completions` endpoint, including Ollama and
   `llama.cpp`. The Rust binary needs only FFmpeg at runtime.

8. **Conditional feed refresh.**
   Feed refreshes send `If-None-Match` and `If-Modified-Since`. A 304 response
   keeps the current episodes and does not touch timestamps. Feed output has a
   strong ETag based on `last_changed_at`.

9. **One port for UI and API.**
   SvelteKit builds a static single-page app. The Rust service serves the UI,
   API, RSS output, and audio on one port. Client code loads data from the
   same-origin API.

10. **Native SSO.**
    bloopfeed speaks OpenID Connect directly. It discovers the provider, uses the
    authorization code flow with PKCE, validates the ID token, and creates the
    same session cookie as a local password login. Any compliant provider works
    without a reverse proxy or a separate auth service.

## Architecture

```
Browser / podcast app
        |
        v
SvelteKit node server (public port 3000)
  - SSR pages
  - /api/*, /feeds/*, /audio/* proxy to Rust
        |
        v
Rust service (internal port 8080)
  - Axum API
  - RSS renderer
  - audio file serving with range support
  - worker loop
        |
        +--> SQLite (WAL, one connection)
        +--> FFmpeg / ffprobe
        +--> upstream RSS (reqwest)
        +--> OpenAI-compatible LLM and transcription endpoints
        +--> episode audio storage (DATA_DIR/audio)
```

In development, SvelteKit runs on 5173 and proxies API, feed, and audio
requests to Rust on 8080 through `web/src/hooks.server.ts`. In production, the
Rust service serves the static UI build from `web/build` together with the API
on one port.

## Crates

### `bloopfeed-core`

Pure domain. No I/O. Modules:

- `time`: `TimeRange`, cut planning, ad merge, keep ranges.
- `transcript`: transcript types, chunk ranges, prompt excerpt formatting.
- `detection`: LLM JSON parsing, repair, validation, prediction to time ranges.
- `prompt`: system prompt and user prompt building.
- `config`: defaults, persisted patch, environment overrides, validation.
- `feed`: title filters, feed sync planning, and backfill selection.
- `rss`: upstream feed parsing model and rewritten RSS 2.0 rendering.
- `jobs`: job states, transition rules, retry backoff.
- `auth`: password hashing, opaque token creation and verification.
- `pipeline`: async pipeline orchestration against an I/O trait.
- `config` also defines the OIDC settings, local login toggle, and environment
  bindings. Secrets are redacted in API responses.

### `bloopfeed-store`

SQLite. Migrations run at startup. One connection pool. Tables:

- `feeds`: upstream RSS source and refresh metadata.
- `episodes`: one row per upstream episode, processing paths, transcript and ad
  ranges as JSON.
- `jobs`: durable job queue with leases and retry schedule.
- `settings`: key/value JSON, including the config patch.
- `sessions`: hashed login session tokens.
- `feed_tokens`: hashed private feed tokens per feed.
- `oidc_flows`: short-lived OIDC state, nonce, and PKCE verifier rows. A row is
  deleted on first use and expires after 10 minutes.

Episode states: `idle`, `queued`, `processing`, `ready`, `failed`.

Job states: `queued`, `running`, `succeeded`, `failed`, `cancelled`.

### `bloopfeed-media`

Adapters with real I/O:

- `ffmpeg`: probe duration and cut audio from keep ranges.
- `transcriber`: OpenAI-compatible multipart transcription.
- `classifier`: OpenAI-compatible chat completion for one transcript chunk.
- `download`: streaming episode audio download.
- `feed_fetch`: conditional GET and parse for upstream RSS.
- `runtime`: implements the core pipeline I/O trait with the adapters above.

### `bloopfeed-server`

- `service`: one service layer with all business operations: feeds, episodes,
  jobs, feed tokens, and config. `method_registry` lists every method with a
  name, description, JSON schema, and dispatcher.
- `api`: Axum routes. Handlers authenticate, call the service layer, and map
  results to status codes.
- `cli`: registry-driven commands. `bloopfeed <method> --key value` dispatches
  through the same registry, so a new service method becomes a CLI command
  with no extra code.
- `mcp`: an MCP server on stdio (`bloopfeed mcp`) and on streamable HTTP at
  `/mcp` when `serve` runs. The HTTP endpoint requires the bearer in
  `BLOOPFEED_MCP_TOKEN`. Tools are generated from the same registry.
- `sync`: the `FeedFetcher` port and conditional GET types.
- `worker`: claims jobs, runs the pipeline, writes results, handles retries.
- `oidc`: OpenID Connect discovery, authorization URL, code exchange, ID token
  verification, and claim checks.
- `runtime`: adapters that connect the worker to FFmpeg, HTTP, Whisper, and LLM
  clients in `bloopfeed-media`.
- `main`: subcommands `serve` (API, worker, and scheduled feed refresh),
  `migrate`, `mcp`, `help`, and one command per service method.

The HTTP API, the CLI, and the MCP server are thin wrappers over the service
layer. The CLI and the MCP server run against the local database and do not
need the server process.

## Processing pipeline

For one episode job:

1. Download the episode audio to `DATA_DIR/audio/<episode_uuid>/source.*`.
2. Probe the duration.
3. Reuse the stored transcript if it exists. Otherwise transcribe, then store
   the transcript.
4. Split the transcript into chunks with overlap. For each chunk, build the
   prompt, call the LLM, and parse the strict JSON response. Match prediction
   offsets to transcript segments and keep predictions at or above
   `min_confidence`.
5. Merge ad ranges across chunks, merge gaps within the merge window, extend a
   trailing ad near the end to the end of the episode, and drop ads shorter
   than the minimum length.
6. Build keep ranges as the complement of ad ranges.
7. If no ad range survives, keep the source audio unchanged. Otherwise cut the
   audio from the keep ranges with short fades at cut points, using FFmpeg.
8. Write the processed file path, processed duration, transcript, and ad ranges
   to the episode. Set the episode state to `ready`.

Audio files live under `DATA_DIR/audio/<episode_uuid>/`. The source file keeps
the upstream format. The cut file is MP3. If no ad is removed, the source file
serves as the processed audio.

Cancellation is checked before each stage. A cancelled job stops and the
episode state returns to its previous state. A failed stage records the error.
The job retries with exponential backoff until `max_attempts`.

A recovered episode uses the same stored transcript. Ad ranges are persisted
only after the full classification succeeds, so a retry never cuts with partial
results. If the audio is missing, the worker downloads it again.

## Feed sync

- Adding a feed inserts its episodes. `backfill` picks past episodes to clean
  now: none (default), a count, or `all`. Selection is newest first and skips
  title-excluded episodes, episodes with processed audio, and episodes with an
  active job.
- A refresh inserts new episodes and queues jobs for those at or after the
  newest known release date when `auto_clean_new_episodes` is on (default).
- Any episode can be queued with the process action.

## RSS behavior

- Channel title: `[bloopfeed] <feed title>`.
- Channel link and item audio URLs use `base_url` and UUID paths.
- Item `guid` is the upstream GUID so podcast apps keep stable episode identity
  when the user switches from the upstream feed to bloopfeed.
- Items include `itunes:duration`, `itunes:image`, `content:encoded`, and the
  enclosure length in bytes.
- The feed includes episodes with processed audio. When `include_unprocessed`
  is true, it also includes non-excluded episodes. The audio route serves the
  processed file when it exists. When `include_unprocessed` is true and an
  episode has no processed audio, the audio route redirects to the upstream
  audio URL. An episode that is still processing returns 404 until the worker
  writes the result.
- `Last-Modified` uses `last_changed_at`. `ETag` uses a hash of feed metadata
  and item fields. Conditional GET returns 304.

## Configuration precedence

1. Built-in defaults.
2. JSON patch stored in `settings` under key `config`.
3. Environment variables with prefix `BLOOPFEED_`.

Environment variables cannot be overridden by the UI. The API reports which
fields are environment-locked. Invalid configuration fails at startup or on
save with all errors listed.

## Authentication

Auth is optional. `require_auth` protects the API, RSS routes, and audio routes.
bloopfeed supports two native login methods:

### Local password

- One admin account is bootstrapped from `BLOOPFEED_ADMIN_USERNAME` and
  `BLOOPFEED_ADMIN_PASSWORD` when no account exists.
- Passwords use Argon2id.
- `local_login_enabled` can disable the password form and the login endpoint.
  Keep it on as a break-glass path unless SSO is fully managed.

### Native SSO with OpenID Connect

- Set `auth.sso.enabled` and give the issuer URL, client ID, and optional client
  secret. bloopfeed discovers the endpoints from
  `<issuer>/.well-known/openid-configuration`.
- The flow uses authorization code with PKCE, CSRF state, and nonce. Flow
  secrets live in SQLite for 10 minutes and are deleted on first use.
- State and nonce prevent CSRF and ID token replay. bloopfeed verifies the ID
  token signature, issuer, audience, expiry, and nonce.
- Optional `admin_email` restricts login to one account. Optional
  `allowed_email_domains` restricts login to a set of domains.
- On success, bloopfeed creates the same session cookie as a local login. The
  username is the email claim, the preferred username claim, or the subject.
- Providers such as Authentik, Authelia, Keycloak, Pocket ID, Entra ID, and
  Google work with the default scopes `openid profile email`.
- The login page shows the SSO button from the `/api/me` provider metadata when
  SSO is enabled.

### Sessions and feed tokens

- Sessions use a random token in an HTTP-only cookie. The database stores only
  the SHA-256 hash. Sessions last 30 days.
- Private feeds use a random feed token in the query string. The database
  stores only the hash. A feed token can be scoped to one feed or to all feeds.

## UI

SvelteKit 2 with Svelte 5 and adapter-static. The Rust service hosts the built
single-page app from `web/build`.

Routes:

- `/login`: login form.
- `/`: feed list and selected feed episode list. Two-pane layout above 1024px.
  The load fetches feeds and the selected feed's episodes from the API.
- `/discover`: catalog directory. It loads `/api/podcasts/discover` and lets
  the user filter by genre, studio, language, episode length, episode count,
  last updated, explicit, and library state. It also has genre, studio, and
  show pages and adds a show through the normal backfill dialog.
- `/feeds/[id]`: same detail view for deep links.
- `/jobs`: active and recent jobs, auto-refreshed with a small client interval.
- `/settings`: configuration form grouped by named endpoints, ad detection,
  transcription, and processing. LLM and transcription model pickers load
  models from the selected endpoint. Environment-locked fields are disabled
  and labeled. Server-level settings stay in the config patch and environment
  variables.

The catalog uses Apple top charts and genre search queries. The backend merges
and caches the results, then reads RSS feeds to add language, average episode
length, and the last episode date. Ratings and format tags are not available
from these sources yet.

The visual system follows the original Podly design direction, renamed for
bloopfeed: quiet neutral surfaces, one signal accent, status chips with tints,
system fonts, tabular numerals, and motion that respects
`prefers-reduced-motion`. See `docs/UI.md`.

## Testing strategy

All unit tests run offline. Network and process work sits behind traits or
local mock servers.

- `bloopfeed-core` tests cover cut planning, transcript chunking, LLM JSON
  parsing and repair, prediction matching, prompts, config precedence and
  validation, feed sync, title filters, RSS parse and render, job transitions,
  auth tokens, and the pipeline with a fake I/O adapter.
- `bloopfeed-store` tests use a real SQLite file and cover feed and episode
  repositories, job leases, retries, cancellation, settings, sessions, feed
  tokens, and OIDC flows.
- `bloopfeed-media` tests use local axum mock servers for HTTP providers and real
  FFmpeg for cut and probe behavior. Ignored live tests call an
  OpenAI-compatible endpoint for LLM classification and transcription. The
  default live target is `https://inference.thebloud.org/v1` with
  `qwen4-35b-a3b` for the LLM and `whisper-large-v3-turbo` for speech to text.
- `bloopfeed-server` tests use in-memory SQLite, a fake feed fetcher, a fixed
  clock, tower `oneshot` requests, a mock OIDC provider, and a fake pipeline
  I/O adapter for the worker.
- `web` tests use Vitest for formatting helpers, SSR load behavior, the proxy
  hook, and rendered components. `npm run check` and `npm run build` verify the
  SvelteKit types and the adapter-node output.

Run all gates with:

- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `npm --prefix web run check`
- `npm --prefix web run test`
- `npm --prefix web run build`

Run the live model tests with:

- `cargo test -p bloopfeed-media --test live_models -- --ignored --nocapture`

## Milestones

1. Design and red tests for core, store, media, server. (done)
2. Green core and store implementation. (done)
3. Green media adapters and worker. (done)
4. Green API and RSS routes. (done)
5. SvelteKit SSR UI with tests. (done)
6. Native OIDC SSO. (done)
7. Docker image and deployment docs. (next)
