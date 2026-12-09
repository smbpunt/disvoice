-- Migration 0007 (V1.5) : réactions (F206 à F210) et messages épinglés
-- (F217 à F219). Supprimer un message, ou son canal, supprime ses
-- réactions et son épingle (ON DELETE CASCADE).

-- Une réaction : un emoji mis par une personne sur un message, une fois au
-- plus (F207). L'emoji est écrit dans la forme exacte de la table du
-- protocole. Les identifiants croissent avec les ajouts : ils rangent les
-- pastilles (plus ancienne réaction encore présente) et ceux qui ont réagi
-- (F208).
CREATE TABLE reactions (
    id          INTEGER PRIMARY KEY,
    message_id  INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    emoji       TEXT NOT NULL CHECK (length(emoji) > 0),
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE (message_id, emoji, user_id)
) STRICT;

-- Messages épinglés. Ni l'admin qui a épinglé ni la date ne sont gardés :
-- la liste se range par identifiant de message (F218).
CREATE TABLE pins (
    message_id  INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE
) STRICT;
