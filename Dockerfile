# syntax=docker/dockerfile:1

FROM node:24-alpine AS web
WORKDIR /src
RUN corepack enable
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/web/package.json apps/web/
RUN --mount=type=cache,target=/root/.local/share/pnpm/store pnpm install --frozen-lockfile
COPY apps/web apps/web
RUN pnpm --filter @flux/web build

# rust-toolchain.toml is left out: it asks for rustfmt and clippy, which a build does not need.
FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY apps/server apps/server
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked && cp target/release/flux /flux

FROM alpine:3.22
RUN apk add --no-cache ffmpeg && mkdir /data && chown 99:100 /data
COPY --from=server /flux /usr/local/bin/flux
COPY --from=web /src/apps/web/dist /app/web
ENV FLUX_DATA=/data FLUX_WEB_DIST=/app/web FLUX_PORT=4680
# nobody:users, the owner of shares on Unraid. Override with --user elsewhere.
USER 99:100
VOLUME /data
EXPOSE 4680
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s \
    CMD wget -q -O /dev/null http://127.0.0.1:4680/api/auth/state || exit 1
ENTRYPOINT ["flux"]
