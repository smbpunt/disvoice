-- Migration 0001 : schéma complet de la V1.
-- Les instants sont en millisecondes depuis l'époque Unix (UTC).

-- Réglages du serveur : une seule ligne (id = 1), créée au premier démarrage.
CREATE TABLE settings (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    -- Nom du serveur, modifiable par les admins.
    name          TEXT NOT NULL,
    -- Mot de passe serveur haché (chaîne PHC Argon2) ; NULL : serveur public.
    password_hash TEXT,
    -- Jeton admin du premier démarrage (hex), NULL une fois utilisé (F42).
    admin_token   TEXT,
    created_at    INTEGER NOT NULL
) STRICT;

-- Identités connues : une clé publique Ed25519 = un utilisateur (F02, F04).
CREATE TABLE users (
    id            INTEGER PRIMARY KEY,
    public_key    BLOB NOT NULL UNIQUE CHECK (length(public_key) = 32),
    nickname      TEXT NOT NULL,
    -- Pseudo en minuscules : l'unicité ignore la casse.
    nickname_key  TEXT NOT NULL UNIQUE,
    role          TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('member', 'admin')),
    created_at    INTEGER NOT NULL,
    last_seen_at  INTEGER NOT NULL
) STRICT;

-- Catégories de canaux (F10).
CREATE TABLE categories (
    id        INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    position  INTEGER NOT NULL CHECK (position >= 0)
) STRICT;

-- Canaux vocaux et texte (F10, F11, F26). Un canal vocal a un débit, un
-- canal texte n'en a pas. Supprimer une catégorie sort ses canaux de toute
-- catégorie.
CREATE TABLE channels (
    id            INTEGER PRIMARY KEY,
    category_id   INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('text', 'voice')),
    bitrate_kbps  INTEGER CHECK (bitrate_kbps BETWEEN 32 AND 128),
    position      INTEGER NOT NULL CHECK (position >= 0),
    CHECK ((kind = 'voice') = (bitrate_kbps IS NOT NULL))
) STRICT;
CREATE INDEX channels_by_category ON channels (category_id, position);

-- Messages de chat (F30–F34). AUTOINCREMENT : un identifiant n'est jamais
-- réutilisé, l'ordre des identifiants suit l'ordre d'envoi.
CREATE TABLE messages (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id  INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    author_id   INTEGER NOT NULL REFERENCES users(id),
    body        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    -- NULL : jamais modifié (F33).
    edited_at   INTEGER
) STRICT;
CREATE INDEX messages_by_channel ON messages (channel_id, id);

-- Dernier message lu par utilisateur et par canal, pour les non-lus (F35).
CREATE TABLE read_states (
    user_id               INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    channel_id            INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    last_read_message_id  INTEGER NOT NULL,
    PRIMARY KEY (user_id, channel_id)
) STRICT, WITHOUT ROWID;

-- Bannissements par identité (F41). expires_at NULL : définitif.
CREATE TABLE bans (
    user_id     INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    banned_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER
) STRICT;
