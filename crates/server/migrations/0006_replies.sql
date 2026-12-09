-- Migration 0006 (V1.5) : réponses (F211 à F215).

-- Message auquel celui-ci répond ; NULL : ce n'est pas une réponse. Pas de
-- clé étrangère : le message cité peut être supprimé, la réponse garde son
-- identifiant (jamais réutilisé, AUTOINCREMENT) et s'affiche alors
-- « Message supprimé ». Les messages existants ne sont pas des réponses.
ALTER TABLE messages ADD COLUMN reply_to INTEGER CHECK (reply_to > 0);
