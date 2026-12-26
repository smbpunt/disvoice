# Disvoice V1.14 — Tâches terminées

Partie V1.14 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.14 — tâches terminées

### Étape 116

- [x] **T204** — Protocole 14 (dev senior, sensible).
  - **Fait le 26/12/2026** : types et messages des vidéos et de la musique, connexion du programme de musique (`crates/protocol/src/companion/`), `MessageContent` et `QuotedContent` à deux cas, `PROTOCOL_VERSION` à 14, `docs/PROTOCOL.md`. Les demandes de lecture répondent `invalid_state` jusqu'à leur tâche.
  - **Exigences** (types et messages) : F514 à F523, F539, F540, F545, F546 : `types/tests_v14*`, `messages/tests_v14*`, `companion/tests*`, `crates/server/tests/protocol_v14.rs`.
  - **À reprendre** : titre d'une note lu comme du Markdown, note qui compte comme non lue et sonne côté client (T207, T214) ; `welcome` pourrait dépasser 64 Kio vers 70 lectures en même temps (estimé, T209).
  - **Revue** : types, messages et code du serveur lus par l'orchestrateur ; `code-review medium`, six remarques, trois corrigées, trois reportées.

### Étape 117

- [x] **T205** — Serveur : droits et configuration (dev senior, sensible).
  - **Fait le 26/12/2026** : migration `0026`, `rights/playback.rs`, droit de lancer par canal, interrupteur du serveur, `companion_key`, `playback_status` aux admins, section `[playback]` du fichier, plan, miroir, premier démarrage, textes de `read_config`.
  - **Exigences** : F541, F542 (`rights/playback.rs`, `tests/playback_settings.rs`, `playback_settings_file.rs`, `config/engine_tests/playback.rs`, `storage/migrations/tests_0026.rs`) ; F545, F546 en partie (clé, état).
  - **Au passage** : `server_features_changed` est relu à son tour d'annonce ; deux interrupteurs changés en même temps pouvaient laisser les clients sur un état périmé.
  - **À brancher** : arrêt de ce qui n'est plus permis dans `view::clear_unseen`, `view::change_role` et `playback::admin::publish` (T209) ; état et clé du programme dans `playback/admin.rs` (T220).
  - **Limite antérieure relevée** : `link_preview_settings` part hors du tour d'annonce ; deux changements rapprochés peuvent laisser les admins sur l'ancien état.
  - **Revue** : droits, migration, stockage et annonces lus par l'orchestrateur ; `code-review medium`, aucun défaut bloquant.
