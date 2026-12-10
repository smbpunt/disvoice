# Disvoice server image: static binary (musl) in an empty image.
#
#   docker build -t disvoice-server .
#   docker run -d --name disvoice -p 7443:7443/tcp -p 7444:7444/udp \
#     -e DISVOICE_PUBLIC_AUDIO_ADDRESS=<public IP or host name> -v disvoice-data:/data disvoice-server
#
# On first start, the default configuration is written to
# /data/disvoice.toml and the admin token is shown in `docker logs`. That
# file is then the mirror of the state: when edited, it is applied live
# (except [network], at restart); a change made from a client is written
# back to it. The password of a new server comes from DISVOICE_INITIAL_PASSWORD.

# --- Build -------------------------------------------------------------
FROM rust:1.100-alpine AS build
# C compiler and musl headers: SQLite (rusqlite "bundled") and ring.
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# On Alpine, the target is musl and linking is static.
ENV CARGO_PROFILE_RELEASE_STRIP=true \
    CARGO_PROFILE_RELEASE_LTO=true \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p disvoice-server \
    && cp target/release/disvoice-server /disvoice-server
# Empty data folder, owned by the server's non-root user.
RUN mkdir /data && chown 10001:10001 /data

# --- Final image ------------------------------------------------------------
FROM scratch
LABEL org.opencontainers.image.title="Disvoice server" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later" \
      org.opencontainers.image.source="https://github.com/smbpunt/disvoice"
COPY --from=build /disvoice-server /disvoice-server
COPY --from=build --chown=10001:10001 /data /data
USER 10001:10001
# Watched configuration, SQLite database, backups and TLS certificate in
# the volume.
ENV DISVOICE_CONFIG=/data/disvoice.toml \
    DISVOICE_DATA_DIR=/data
VOLUME ["/data"]
# 1 TCP port (WebSocket TLS) + 1 UDP port (audio).
EXPOSE 7443/tcp 7444/udp
# `docker stop` sends SIGTERM: the server stops cleanly.
STOPSIGNAL SIGTERM
ENTRYPOINT ["/disvoice-server"]
