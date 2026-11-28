-- Migration 0002 (V1.1) : historique et accès de chaque canal (F53, F73),
-- plancher d'historique de chaque utilisateur (F54, F56).

-- Historique : complet, ou depuis l'arrivée (par défaut, y compris pour les
-- canaux existants).
ALTER TABLE channels ADD COLUMN history TEXT NOT NULL DEFAULT 'since_join'
    CHECK (history IN ('full', 'since_join'));

-- Accès : tous, ou réservé aux admins.
ALTER TABLE channels ADD COLUMN audience TEXT NOT NULL DEFAULT 'everyone'
    CHECK (audience IN ('everyone', 'admins'));

-- Dernier message qui existait à la création de l'utilisateur (0 : aucun).
-- Les messages au-dessus sont postérieurs à son arrivée.
ALTER TABLE users ADD COLUMN history_floor INTEGER NOT NULL DEFAULT 0
    CHECK (history_floor >= 0);

-- Utilisateurs existants : plancher calculé depuis leur date de création.
UPDATE users SET history_floor = COALESCE(
    (SELECT MAX(m.id) FROM messages m WHERE m.created_at < users.created_at),
    0
);
