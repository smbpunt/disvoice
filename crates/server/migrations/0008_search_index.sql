-- Migration 0008 (V1.5) : index de recherche (F221, F224), piste retenue par
-- le prototype T57.

-- Mots pliés de chaque message : `rowid` est l'identifiant du message,
-- `words` le texte rendu par `text::index_text` (mots pliés sans doublon,
-- séparés par une espace). Pas de ligne pour un message sans mot. Le
-- tokenizer `ascii` redécoupe ces mots à l'identique ; la table ne garde
-- pas le texte (`content=''`) et accepte les suppressions
-- (`contentless_delete`). L'envoi et la modification tiennent l'index à
-- jour dans leur transaction ; les messages existants sont indexés par une
-- étape en Rust juste après ce script (`fold` n'existe pas en SQL).
CREATE VIRTUAL TABLE message_words USING fts5(
    words,
    content = '',
    contentless_delete = 1,
    tokenize = 'ascii',
    detail = none,
    prefix = '2'
);

-- La ligne d'index part avec le message, y compris par la cascade d'une
-- suppression de canal (mesuré par T57 : aucune ligne orpheline).
CREATE TRIGGER message_words_after_delete AFTER DELETE ON messages
BEGIN
    DELETE FROM message_words WHERE rowid = old.id;
END;
