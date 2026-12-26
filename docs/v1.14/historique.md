# Disvoice V1.14 — Tâches terminées

Partie V1.14 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.14 — tâches terminées

### Étape 116

- [x] **T204** — Protocole 14 (dev senior, sensible).
  - **Fait le 26/12/2026** : types et messages des vidéos et de la musique, connexion du programme de musique (`crates/protocol/src/companion/`), `MessageContent` et `QuotedContent` à deux cas, `PROTOCOL_VERSION` à 14, `docs/PROTOCOL.md`. Les demandes de lecture répondent `invalid_state` jusqu'à leur tâche.
  - **Exigences** (types et messages) : F514 à F523, F539, F540, F545, F546 : `types/tests_v14*`, `messages/tests_v14*`, `companion/tests*`, `crates/server/tests/protocol_v14.rs`.
  - **À reprendre** : titre d'une note lu comme du Markdown, note qui compte comme non lue et sonne côté client (T207, T214) ; `welcome` pourrait dépasser 64 Kio vers 70 lectures en même temps (estimé, T209).
  - **Revue** : types, messages et code du serveur lus par l'orchestrateur ; `code-review medium`, six remarques, trois corrigées, trois reportées.
