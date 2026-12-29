# Disvoice V1 — Recette

Partie V1 de [ACCEPTANCE.md](../ACCEPTANCE.md).

## Recette V1

Passe T6, mesures du 27/11/2026 sur macOS (Apple Silicon), binaires `--release` sauf mention.

### Traçabilité exigence → test

Tests d'intégration serveur dans `crates/server/tests/`, moteur complet du client (modèle + gestionnaire + audio sur périphériques simulés, vrai serveur) dans `crates/client-core/src/app/runtime/tests/`, modèle d'écran dans `crates/client-core/src/app/model/tests/`.

| Exigence | Tests |
| --- | --- |
| F01 ajout d'un serveur | `form.rs` (validation), `model/tests/servers.rs`, `client-core/tests/app.rs` |
| F02 identité locale | `identity.rs` `created_once_then_loaded`, `connection.rs` `same_identity_gets_same_user_id` |
| F03 export / import | `identity.rs`, `connection.rs` `imported_identity_keeps_its_user`, `runtime/tests/admin.rs` `exported_identity_imported_elsewhere_is_the_same_user` (pseudo de l'ancienne identité refusé et expliqué) |
| F04 pseudo unique | `auth/login.rs`, `connection.rs` `nickname_of_another_identity_is_refused` |
| F05 liste des serveurs | `server_list.rs`, `model/tests/servers.rs` |
| F06 plusieurs serveurs | `manager.rs` `stays_connected_to_two_servers_and_reads_both_chats`, `model/tests/servers.rs` |
| F07 un seul canal vocal | `manager.rs`, `runtime/tests/voice.rs` `one_voice_channel_across_two_servers` |
| F08 reconnexion | `reconnect.rs`, `runtime/tests/voice.rs` `back_in_the_voice_channel_after_a_cut` |
| F10–F13 canaux, catégories, admins seuls | `channels.rs`, `roles.rs`, `layout/plan/tests.rs`, `voice_presence.rs`, `model/tests/chat.rs` |
| F20–F24 audio | `audio/*` (VAD, gain, bruit, écho, volume, périphériques), `audio/worker/tests.rs`, `model/tests/settings.rs`, `model/tests/voice.rs` |
| F25 qui parle | `voice_presence.rs` `speaking_changes_are_broadcast`, `runtime/tests/voice.rs` |
| F26 débit 32–128 | `values.rs`, `channels.rs`, `voice_admin.rs`, `audio/codec.rs`, `runtime/tests/admin.rs` |
| F30–F35 chat | `chat.rs` (dont < 500 ms et redémarrage), `chat/store/tests.rs`, `state/tests.rs`, `model/tests/chat.rs`, `client-core/tests/app.rs` |
| F40 administration dans le client | `model/tests/admin.rs`, `runtime/tests/admin.rs`, `runtime/tests/moderation.rs` |
| F41 bannissement | `moderation.rs`, `reconnect.rs` `a_banned_client_does_not_reconnect`, `runtime/tests/admin.rs` |
| F42 jeton admin | `admin.rs`, `auth/admin_token.rs`, `runtime/tests/admin.rs` |
| F50–F52 configuration | `config.rs` (dont `default_file_is_fully_commented`), `seeding.rs` |
| Tableau des rôles | `rights.rs` `roles_table`, `roles.rs` `member_is_forbidden_every_admin_action`, `chat.rs`, `moderation.rs`, `runtime/tests/moderation.rs` (promotion, rétrogradation, nom, mot de passe, expulsion vus depuis l'application) |
| Sécurité : TLS épinglé | `connection.rs` `changed_certificate_is_detected`, `client-core/tests/app.rs` |
| Sécurité : Argon2, limite par IP | `auth/password.rs`, `limits.rs` |
| Entrées réseau | types validés à la désérialisation (`messages/tests.rs`), trame ≤ 64 Kio (`net/transport.rs`, réglage vérifié, pas de test d'envoi réel), cadence par session (`limits.rs` `a_flooding_session_is_slowed_down_not_refused`, `throttle.rs`), audio ≤ 60 trames/s et ≤ 1275 octets, 16 candidats ICE (`voice_presence.rs` `ice_candidates_are_validated_and_bounded`) |
| Mauvais mot de passe sans reconnexion | `policy.rs`, `runtime/tests/moderation.rs` |

### Critères de validation

| Critère | Résultat | Test |
| --- | --- | --- |
| Deux clients ou plus s'entendent | oui : 3 clients synthétiques, et 2 moteurs complets avec son généré (hauteur et niveau vérifiés) | `voice_relay.rs`, `runtime/tests/voice.rs` |
| Latence < 80 ms (réseau local) | délai **logiciel** de bout en bout (micro simulé → activation vocale → Opus → serveur → tampon de gigue → mixage → haut-parleur simulé, boucle locale, build de test) : médiane **66–68 ms** sur 7 attaques, contre 86–88 ms avant T6. Critère bouche-oreille **non démontré** : avec 10 à 20 ms de tampons matériels par sens, le total dépasserait probablement 80 ms | `runtime/tests/voice.rs` `software_delay_of_the_voice_chain_stays_under_80_ms` |
| Message affiché en < 500 ms | **0,3–0,5 ms** entre l'envoi et la réception chez l'autre client | `chat.rs` `message_reaches_others_within_500_ms` |
| Historique après redémarrage | oui | `chat.rs` `history_survives_restart_and_pages_by_fifty` |
| Connecté à deux serveurs | oui | `manager.rs`, `model/tests/servers.rs` |
| 50 utilisateurs en vocal | 50 clients, 5 canaux, 25 locuteurs, 30 s : **0 perte** sur 337 500 trames, relais médiane 0,79 ms, p95 2,24 ms, max 22,65 ms | `disvoice-cli loadtest` (natif) ; 8 clients en test automatique (`client-cli/tests/loadtest.rs`) |

Latence : la composition mesurée est trame Opus 20 ms + anticipation de l'encodeur 6,5 ms + réseau et serveur ~3 ms + attente du mixage 0–20 ms + avance du haut-parleur (plus gros appel du périphérique + 10 ms). T6 a remplacé l'avance fixe de 30 ms par cette avance adaptée au périphérique. Les deux clients du test tournent au même rythme, ce qui place toujours l'attente du mixage près de 20 ms : en conditions réelles, elle est en moyenne de 10 ms.

### Exigences non fonctionnelles mesurées

| Exigence | Cible | Mesure |
| --- | --- | --- |
| Mémoire serveur à 50 utilisateurs | < 256 Mo | pic **43,7 Mio** (natif, test de charge) |
| Image Docker | < 50 Mo | **15,9 Mo** (arm64) |
| Mémoire client | < 150 Mo | **89 Mio** au lancement, **93 Mio** connecté à un serveur (hors vocal) |
| Démarrage du client | < 2 s | fenêtre ouverte **130–180 ms** après le lancement |
| Ports ouverts | 1 TCP + 1 UDP | `lsof` : 1 TCP en écoute, 1 UDP |
| Tampon de gigue | 20 à 60 ms | `audio/jitter/tests.rs` |
| 5 locuteurs par canal | sans dégradation | test de charge : 5 locuteurs par canal, 0 perte |

### Non vérifiable automatiquement

- Latence bouche-oreille réelle (cartes son, pilotes, acoustique) et latence « Internet France » : seul le délai logiciel est mesuré ; avec le matériel, compter en plus les tampons des périphériques (typiquement 10 à 20 ms par sens).
- Qualité audio à l'oreille, annulation d'écho et réduction de bruit en situation réelle, absence de craquements avec la nouvelle avance du haut-parleur sur de vrais périphériques.
- Rendu de l'interface GPUI (aucune capture d'écran ni clic automatisé) ; mémoire du client en vocal (rejoindre un canal demande un clic).
- Client sous Windows (et Linux).
