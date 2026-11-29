-- Migration 0004 (V1.2) : droit de partager son écran par canal (F119),
-- micros coupés par un admin (F108, F109), mentions (F112, F114, F116),
-- plafond de débit d'un partage (F125).

-- Droit de partager d'un canal vocal : tout le monde (par défaut, y compris
-- pour les canaux existants), admins seulement, ou personne. Sans effet
-- pour un canal texte, qui garde la valeur par défaut.
ALTER TABLE channels ADD COLUMN share TEXT NOT NULL DEFAULT 'everyone'
    CHECK (share IN ('everyone', 'admins', 'nobody'));

-- Micros coupés par un admin, par clé publique : ni une reconnexion ni un
-- redémarrage ne les lèvent. Hors du fichier de configuration.
CREATE TABLE voice_mutes (
    public_key  BLOB PRIMARY KEY CHECK (length(public_key) = 32),
    muted_at    INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Utilisateurs mentionnés par un message, résolus par le serveur.
CREATE TABLE message_mentions (
    message_id  INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (message_id, user_id)
) STRICT, WITHOUT ROWID;
-- Compteur de mentions non lues d'un utilisateur.
CREATE INDEX message_mentions_by_user ON message_mentions (user_id, message_id);

-- 1 : le message mentionne tous ceux qui peuvent lire le canal (@tous).
ALTER TABLE messages ADD COLUMN mentions_everyone INTEGER NOT NULL DEFAULT 0
    CHECK (mentions_everyone IN (0, 1));

-- Plafond de débit d'un partage d'écran, en kbit/s.
ALTER TABLE settings ADD COLUMN share_max_bitrate_kbps INTEGER NOT NULL DEFAULT 8000
    CHECK (share_max_bitrate_kbps BETWEEN 1000 AND 20000);
