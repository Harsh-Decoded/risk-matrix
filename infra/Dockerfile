# One image for core, intake, web and migrate. Build from the repository root: docker build -f infra/Dockerfile .
FROM node:26.15.1-trixie-slim AS screens
WORKDIR /src/ui
COPY ui/package.json ui/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY brand /src/brand
COPY ui ./
RUN npm run build

FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY brand brand
COPY crates crates
COPY migrations migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin app && cp target/release/app /app
# Folders that become volumes belong to the program's user, or it could not write to them.
RUN mkdir -p /volumes/run/app /volumes/state /volumes/files

FROM debian:trixie-slim
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /app /usr/local/bin/app
COPY --from=screens /src/ui/dist /ui
COPY --from=build --chown=10001:10001 /volumes/ /
USER 10001:10001
ENTRYPOINT ["app"]
