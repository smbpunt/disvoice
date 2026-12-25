# Image of the T203 trial kit. No `yt-dlp` inside: the program fetches it,
# checks its signature and its sum, and keeps it in the volume.
ARG TARGETARCH
FROM rust:1.100-alpine AS build
ARG FEATURES=
RUN apk add --no-cache musl-dev cmake make g++
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY lists ./lists
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=t203-target,target=/src/target \
    cargo build --release --locked ${FEATURES} && cp target/release/proto-t203 /proto-t203
RUN mkdir /data && chown 10001:10001 /data

# QuickJS-NG, official static binaries, sums taken from the release of 2026-12-23.
FROM scratch AS qjs-amd64
ADD --chmod=755 --checksum=sha256:a3ccc5e977de30b9441a9100fa07479f2e307330d9df6cd62dec0ea7e14393cb \
    https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-linux-x86_64 /qjs
FROM scratch AS qjs-arm64
ADD --chmod=755 --checksum=sha256:c2169b136a273bd2663285eced4f6a192ed2d1786bc29e3e24b723dbd4ddbf12 \
    https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-linux-aarch64 /qjs
FROM qjs-${TARGETARCH} AS qjs

FROM alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
# Alpine builds Deno for musl.
RUN apk add --no-cache deno
COPY --from=qjs /qjs /usr/bin/qjs
COPY --from=build /proto-t203 /proto-t203
COPY --from=build --chown=10001:10001 /data /data
USER 10001:10001
VOLUME ["/data"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["/proto-t203"]
CMD ["kit"]
