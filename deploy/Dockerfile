# One image for core, intake, web and migrate. Build from the repository root: docker build -f deploy/Dockerfile .
FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin riskmatrix && cp target/release/riskmatrix /riskmatrix
# Folders that become volumes belong to the program's user, or it could not write to them.
RUN mkdir -p /volumes/run/riskmatrix /volumes/state /volumes/files

FROM debian:trixie-slim
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /riskmatrix /usr/local/bin/riskmatrix
COPY --from=build --chown=10001:10001 /volumes/ /
USER 10001:10001
ENTRYPOINT ["riskmatrix"]
