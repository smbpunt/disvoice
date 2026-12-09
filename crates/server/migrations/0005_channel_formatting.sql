-- Migration 0005 (V1.5) : mise en forme du chat de chaque canal (F199).

-- Activée par défaut, y compris pour les canaux existants. Le réglage ne
-- touche aucun message : le client affiche le texte brut ou mis en forme.
ALTER TABLE channels ADD COLUMN formatting TEXT NOT NULL DEFAULT 'enabled'
    CHECK (formatting IN ('enabled', 'disabled'));
