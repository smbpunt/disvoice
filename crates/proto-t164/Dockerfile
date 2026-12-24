# T164 prototype in the conditions of the shipped server: static musl
# binary, same release options.
#   docker build -t disvoice-proto-t164 -f crates/proto-t164/Dockerfile .
FROM rust:1.100-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
ENV CARGO_PROFILE_RELEASE_STRIP=true \
    CARGO_PROFILE_RELEASE_LTO=true \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,id=t164-target \
    cargo build --release --locked -p disvoice-proto-t164 \
    && cp target/release/t164-relay target/release/t164-load /

FROM alpine:3.22
COPY --from=build /t164-relay /t164-load /usr/local/bin/
