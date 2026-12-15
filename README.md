# Flux

A fast, self-hosted media server and player. Films and shows today; music and an
Android TV app next.

- **Double subtitles**: any two languages at once, with size and timing controls.
- **Picture-in-picture with subtitles**: the whole player moves into the floating window.
- **Direct play first**: video is never re-encoded; only unsupported audio is converted on the fly.
- **Next episode by itself**: a show picks up at the right episode and plays on.
- **No scanning**: the library, metadata and artwork come from Radarr and Sonarr.

## Layout

| Path              | What                                                             |
| ----------------- | ---------------------------------------------------------------- |
| `apps/server`     | Rust server (axum, SQLite, ffmpeg as a subprocess)               |
| `apps/web`        | Web app (React, Vite), served by the server in production        |
| `packages/tokens` | Design tokens, the single source of the look for every front end |
| `deploy/unraid`   | Unraid container template                                        |

## Develop

Needs Rust (stable), Node 24, pnpm and ffmpeg.

```sh
pnpm install
pnpm dev:server        # http://localhost:4680 (API, and the built web app)
pnpm dev:web           # http://localhost:5173 with hot reload
pnpm check             # everything CI runs
```

The first visit creates the admin account. Radarr, Sonarr and the optional TMDB key are
then set in **Settings › Server**; `.env` (see `.env.example`) can provide their
first values.

## Run with Docker

Every push to `main` publishes `ghcr.io/ai-meow/flux:latest` (linux/amd64); a `v*` tag publishes that version.

```sh
docker run -d --name flux --restart unless-stopped -p 4680:4680 \
  -v /path/to/flux-data:/data \
  -v /path/to/movies:/media/movies:ro -v /path/to/tvshows:/media/tvshows:ro \
  ghcr.io/ai-meow/flux:latest
```

- The server runs as `99:100` (Unraid's `nobody:users`): `/data` must be writable by it, or pass `--user`.
- Media is only read. Mount each folder at the path Radarr and Sonarr report, and no path mapping is needed.
- ffmpeg is in the image. Nothing else to install.

On Unraid, copy `deploy/unraid/flux.xml` to `/boot/config/plugins/dockerMan/templates-user/my-flux.xml`,
then **Docker › Add Container** and pick the `flux` template.

## Accounts and security

- Two roles: admins manage the server settings and the accounts; members only their own preferences.
- Passwords are stored as Argon2id hashes. Sessions are random tokens in an `HttpOnly`, `SameSite=Lax` cookie; the database keeps only their SHA-256.
- Every API route needs a session unless listed as public in `apps/server/src/api.rs`; admin routes also check the role.
- Requests that change something are refused when they come from another site. Sign-in is locked for a minute after five failures.
- API keys are write-only: the app can replace them but never reads them back.
- Flux does not terminate TLS. Outside a trusted network, put it behind an HTTPS reverse proxy that sets `X-Forwarded-Proto`.

## Design

The look is "Signal": near-black, one chartreuse accent, Space Grotesk and Inter.
Colours, fonts and radii are defined once in `packages/tokens/tokens.json` and
generated for each front end with `pnpm tokens`. App styles may not contain raw
colours; `pnpm check` enforces it.
