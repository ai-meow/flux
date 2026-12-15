# Flux

A fast, self-hosted media server and player. Films today; shows, music and an
Android TV app next.

- **Double subtitles**: any two languages at once, with size and timing controls.
- **Picture-in-picture with subtitles**: the whole player moves into the floating window.
- **Direct play first**: video is never re-encoded; only unsupported audio is converted on the fly.
- **No scanning**: the library, metadata and artwork come from Radarr.

## Layout

| Path              | What                                                             |
| ----------------- | ---------------------------------------------------------------- |
| `apps/server`     | Rust server (axum, SQLite, ffmpeg as a subprocess)               |
| `apps/web`        | Web app (React, Vite), served by the server in production        |
| `packages/tokens` | Design tokens, the single source of the look for every front end |

## Develop

Needs Rust (stable), Node 24, pnpm and ffmpeg.

```sh
cp .env.example .env   # then fill in the Radarr address and key
pnpm install
pnpm dev:server        # http://localhost:4680 (API, and the built web app)
pnpm dev:web           # http://localhost:5173 with hot reload
pnpm check             # everything CI runs
```

## Design

The look is "Signal": near-black, one chartreuse accent, Space Grotesk and Inter.
Colours, fonts and radii are defined once in `packages/tokens/tokens.json` and
generated for each front end with `pnpm tokens`. App styles may not contain raw
colours; `pnpm check` enforces it.
