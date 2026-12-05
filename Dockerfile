# Image du serveur Disvoice : binaire statique (musl) dans une image vide.
#
#   docker build -t disvoice-server .
#   docker run -d --name disvoice -p 7443:7443/tcp -p 7444:7444/udp \
#     -e DISVOICE_PUBLIC_AUDIO_ADDRESS=<IP publique ou nom d'hôte> -v disvoice-data:/data disvoice-server
#
# Au premier démarrage, la configuration par défaut est écrite dans
# /data/disvoice.toml et le jeton admin s'affiche dans `docker logs`. Ce
# fichier est ensuite le miroir de l'état : modifié, il est appliqué à chaud
# (sauf [network], au redémarrage) ; un changement fait depuis un client y est
# réécrit. Le mot de passe d'un serveur neuf vient de DISVOICE_INITIAL_PASSWORD.

# --- Compilation -------------------------------------------------------------
FROM rust:1.100-alpine AS build
# Compilateur C et en-têtes musl : SQLite (rusqlite « bundled ») et ring.
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Sous Alpine, la cible est musl et l'édition de liens statique.
ENV CARGO_PROFILE_RELEASE_STRIP=true \
    CARGO_PROFILE_RELEASE_LTO=true \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p disvoice-server \
    && cp target/release/disvoice-server /disvoice-server
# Dossier de données vide, propriété de l'utilisateur non root du serveur.
RUN mkdir /data && chown 10001:10001 /data

# --- Image finale ------------------------------------------------------------
FROM scratch
LABEL org.opencontainers.image.title="Disvoice server" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later" \
      org.opencontainers.image.source="https://github.com/smbpunt/disvoice"
COPY --from=build /disvoice-server /disvoice-server
COPY --from=build --chown=10001:10001 /data /data
USER 10001:10001
# Configuration surveillée, base SQLite, sauvegardes et certificat TLS dans
# le volume.
ENV DISVOICE_CONFIG=/data/disvoice.toml \
    DISVOICE_DATA_DIR=/data
VOLUME ["/data"]
# 1 port TCP (WebSocket TLS) + 1 port UDP (audio).
EXPOSE 7443/tcp 7444/udp
# `docker stop` envoie SIGTERM : le serveur s'arrête proprement.
STOPSIGNAL SIGTERM
ENTRYPOINT ["/disvoice-server"]
