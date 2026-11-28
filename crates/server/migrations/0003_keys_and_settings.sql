-- Migration 0003 (V1.1) : admins et bannissements par clé publique (F76,
-- F90), maximum d'utilisateurs et débit par défaut modifiables à chaud.

-- Clés publiques des admins. Une clé peut être déclarée avant la première
-- connexion de son identité.
CREATE TABLE admin_keys (
    public_key  BLOB PRIMARY KEY CHECK (length(public_key) = 32),
    added_at    INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

INSERT INTO admin_keys (public_key, added_at)
    SELECT public_key, created_at FROM users WHERE role = 'admin';

-- Le rôle ne vit plus dans `users` : il vient de `admin_keys`.
ALTER TABLE users DROP COLUMN role;

-- Bannissements par clé publique : on peut bannir une identité jamais vue.
-- expires_at NULL : définitif ; banned_by NULL : bannissement sans auteur
-- connu (fichier de configuration, auteur supprimé).
CREATE TABLE bans_by_key (
    public_key  BLOB PRIMARY KEY CHECK (length(public_key) = 32),
    banned_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER
) STRICT, WITHOUT ROWID;

INSERT INTO bans_by_key (public_key, banned_by, created_at, expires_at)
    SELECT users.public_key, bans.banned_by, bans.created_at, bans.expires_at
    FROM bans JOIN users ON users.id = bans.user_id;

DROP TABLE bans;
ALTER TABLE bans_by_key RENAME TO bans;

-- Réglages modifiables à chaud (auparavant relus dans le fichier à chaque
-- démarrage).
ALTER TABLE settings ADD COLUMN max_users INTEGER NOT NULL DEFAULT 50
    CHECK (max_users BETWEEN 1 AND 1000);
ALTER TABLE settings ADD COLUMN default_bitrate_kbps INTEGER NOT NULL DEFAULT 64
    CHECK (default_bitrate_kbps BETWEEN 32 AND 128);
