# Disvoice — Recettes

Recettes de la V1, de la V1.1 et de la V1.2, et ce qui ne se vérifie pas automatiquement. Les essais à la main en attente sont dans [ESSAIS.md](ESSAIS.md), numérotés ; la recette V1.2 y renvoie pour chacun.

## Ce qui ne pourra pas être vérifié automatiquement

- La qualité audio à l'oreille et la latence bouche-oreille réelle (seul le délai logiciel est mesuré).
- Le client sous Windows (développement et tests sur macOS uniquement).
- La latence « Internet France ».

V1.1 :

- Le rendu de l'interface : engrenage, page de réglages et onglets, menu sur le nom du serveur, voile des popups. Les tests couvrent le modèle, pas l'affichage.
- Tab, Maj+Tab et le clic extérieur dans la vraie fenêtre (liaisons clavier et propagation des clics de GPUI).
- « Copier » (presse-papiers) et « Ouvrir le fichier » (application du système).
- Les sons à l'oreille : agrément, niveau par rapport aux voix, absence de clic, et le fait qu'ils ne repartent pas dans un vrai micro.
- Les réponses d'un vrai LLM : qualité, choix des outils, compréhension du fichier commenté, résistance à l'injection de prompt.
- La compatibilité réelle avec chaque fournisseur (Anthropic, OpenAI, Mistral, Ollama) : les tests jouent des flux scénarisés.
- L'installation et l'usage du MCP dans un vrai client LLM (Claude Code) : essai à la main, non fait en T17.
- La surveillance du fichier sur un vrai volume Docker (Docker Desktop, montage réseau) et avec chaque éditeur.
- Le bot en conteneur : image musl, certificats, accès réseau sortant.
- La durée de la sauvegarde sur une base réelle : mesurée une fois en T17 sur une base synthétique (100 000 et 1 000 000 de messages), pas en continu.
- L'écho d'un son d'interface dans un vrai micro sur haut-parleurs.
- Le code d'erreur `internal` (panne de la base) : aucun test ne la provoque.

V1.2, à tester à la main (essais de [ESSAIS.md](ESSAIS.md) entre parenthèses) :

- Tout le client sous Windows, sur la machine de Bastien : capture d'un écran et d'une fenêtre, son de la seule application, affichage, touche globale, lien cliqué. La CI ne prouve que la compilation et les tests sans matériel (T21, T26.7 à T26.14, T30, T31).
- Le partage sous Windows 10 (sans son) et sur une seconde marque de carte graphique : non couverts par une seule machine (T21.I, T30.8, R6).
- La qualité du partage à l'œil : texte lisible, fluidité à 30 et 60 images par seconde, décalage entre l'image et le son, plein écran (T29.2, T30.2, T31.3, M3, M4).
- Ce que le partage coûte au jeu partagé, en images par seconde (T21.F, T30.5).
- Le son du partage : bonne application capturée, voix de Disvoice absente, pas d'écho chez un spectateur sur haut-parleurs (T20.2, T21.C à E, T29.4, T29.5, T30.6, R4).
- La touche de push-to-talk dans de vrais jeux en plein écran, avec un jeu lancé en administrateur et sous anti-triche (Vanguard, EAC, BattlEye) ; les boutons latéraux de plusieurs souris (T20.3, T21.G, T26.2, T26.11, R1, R2).
- Les autorisations macOS (partage, surveillance des saisies) : première demande, refus, et tenue après une mise à jour avec la signature ad hoc (T20.5, T26.1, T29.1).
- Le lien d'invitation cliqué depuis un navigateur et une messagerie, application ouverte ou fermée, sur les deux systèmes (T20.4, T21.H, T26.4, T26.8, R3).
- DeepFilterNet à l'oreille, et le ressenti de sa latence ; « Tester mon micro » avec un vrai micro (T33.1 à T33.6).
- Le débit sortant d'un vrai serveur sur une connexion domestique, avec plusieurs spectateurs par Internet (M7, R5).
- La lecture du flux H.264 par un vrai navigateur (client web V2) : non vérifiée en V1.2, sans essai prévu.
- Le rendu GPUI des nouveaux écrans : sélecteur, vidéo, autocomplétion, menu de modération, pastilles (T28, T29, T30, T31).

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

## Recette V1.1

Passe T17, mesures du 28/11/2026 sur macOS (Apple Silicon), binaires `--release` sauf mention. Mêmes emplacements de tests que la recette V1 ; en plus : `crates/client-core/tests/admin_tools.rs` (outils contre un vrai serveur), `crates/mcp/tests/stdio.rs` (binaire MCP par ses tubes), `crates/bot/tests/` (bot contre un vrai serveur, fournisseur scénarisé ou faux serveur HTTP local).

### Traçabilité exigence → test

| Exigence | Tests |
| --- | --- |
| F50 fichier lu au démarrage (sans mot de passe) | `config/engine_tests/roundtrip.rs`, `config/mod.rs` `default_file_parses_with_expected_values`, `seeding.rs` `admins_bans_and_channel_settings_are_seeded`, `startup.rs` |
| F51 fichiers entièrement commentés | `config/mod.rs` `default_file_is_fully_commented`, `engine_tests/roundtrip.rs` `generated_file_is_fully_commented`, `engine_tests/patch.rs` `added_blocks_are_commented`, `mirror.rs` (commentaires du fichier réécrit) |
| F52 miroir vivant | `startup.rs` (quatre cas de démarrage, fichier invalide gardé), `mirror/startup/tests.rs`, `mirror.rs`, `provisioning/tests/seeding.rs` (base créée et fichier appliqué ensemble ou pas du tout) |
| F53 réglage d'historique, « depuis l'arrivée » par défaut | `history_mode.rs` `existing_channels_are_since_join_after_migration`, `newcomer_pages_stop_at_his_arrival`, `channels.rs` `admin_manages_layout_and_everyone_sees_it` (canal créé depuis le client) |
| F54 toutes les pages | `history_mode.rs` `newcomer_pages_stop_at_his_arrival`, `rights/tests.rs` `messages_before_arrival_are_hidden_in_since_join_only` |
| F55 modification, suppression, lecture d'un vieux message | `history_mode.rs` `changes_to_an_old_message_never_reach_the_newcomer` |
| F56 jamais non-lus | `unread.rs` `a_newcomer_has_no_unread_whatever_the_setting`, `chat/store/tests.rs` |
| F57 réglage par un admin, membre refusé | `history_mode.rs` `full_history_is_set_by_an_admin_and_shows_everything`, `roles.rs`, `runtime/tests/admin.rs` `channel_history_and_audience_set_from_the_app`, `model/tests/admin.rs` `channel_history_and_audience` |
| F58 sons d'entrée et de sortie | `audio/cue.rs`, `model/tests/voice.rs` `cue_rule_table`, `cues_follow_my_voice_channel`, `runtime/tests/voice.rs` `arrival_and_departure_cues_are_played_locally_in_full` |
| F59 générés, locaux, jamais envoyés | `audio/cue.rs` `waveforms_are_bounded_short_and_distinct`, `audio/worker/tests.rs` `a_cue_is_played_locally_and_never_sent` ; « aucune allocation ni verrou dans les rappels » : par conception (son mixé par le thread de traitement), relu, pas testé |
| F60 case, volume, casque coupé | `audio/worker/tests.rs` `no_cue_when_cues_are_off_or_deafened`, `model/tests/settings.rs` `interface_sounds_are_kept_across_launches`, `audio_prefs.rs` |
| F61–F64 page de réglages, onglets, journaux | `model/tests/settings_page.rs`, `log_view.rs`, `runtime/tests/logs.rs` `logs_tab_follows_the_growing_file` |
| F65 menu sur le nom du serveur | `model/tests/settings_page.rs` `server_menu_follows_the_role`, `model/tests/admin.rs` `admin_menu_only_for_admins` |
| F66 mot de passe absent | `connection.rs` `password_protected_server_checks_password`, `model/tests/servers.rs` `password_window_says_whether_it_was_missing_or_wrong`, `runtime/tests/moderation.rs`, `startup.rs` |
| F67 hors limite par IP | `limits.rs` `auth_without_password_does_not_block_the_ip` |
| F68, F69 clic extérieur, alerte d'empreinte | `dismiss.rs`, `model/tests/popups.rs` |
| F70 retrait confirmé | `model/tests/servers.rs` `removing_a_server_is_confirmed_then_forgets_it`, `model/tests/popups.rs` `outside_click_cancels_a_removal` |
| F71, F72 Tab, Maj+Tab, Entrée | `focus.rs`, `model/tests/popups.rs` |
| F73 canal réservé, réglé par un admin, membre refusé | `admin_channels.rs`, `roles.rs`, `seeding.rs` (dans le fichier), `runtime/tests/admin.rs` `channel_history_and_audience_set_from_the_app` |
| F74 invisible et inaccessible pour un membre | `admin_channels.rs` `a_member_receives_nothing_from_a_reserved_channel` (welcome, événements, non-lus, vocal, qui parle, requêtes `not_found`), `rights/tests.rs`, `hub/scope.rs`, `hub/roster/tests.rs` |
| F75 changements à chaud | `admin_channels.rs` `promotion_and_demotion_are_followed_at_runtime`, `a_channel_made_reserved_then_public_at_runtime`, `state/tests.rs` `view_refreshed_replaces_the_whole_state` |
| F76 contenu du fichier | `config/engine_tests/roundtrip.rs`, `diff.rs`, `seeding.rs`, `config_requests.rs` |
| F77 identifiants stables | `engine_tests/diff.rs`, `engine_tests/rules.rs`, `config_requests.rs` `renamed_channel_keeps_its_history`, `invalid_configs_are_explained`, `password_duplicate_id_and_last_admin_are_refused`, `mirror.rs` `an_edit_of_the_file_is_applied_live` (identifiant écrit) |
| F78 mot de passe hors du fichier | `engine_tests/rules.rs` `password_is_refused_with_the_environment_variable_named`, `config_requests.rs` `password_duplicate_id_and_last_admin_are_refused`, `startup.rs` `empty_base_is_created_from_the_file_with_the_initial_password` |
| F79 réseau au redémarrage | `mirror.rs` `a_port_change_has_no_live_effect` (ligne de log vérifiée), `config_requests.rs` `invalid_configs_are_explained` (`[network]` refusé par le protocole), `mirror/sync/tests.rs` |
| F80 réécriture avec commentaires | `mirror.rs` `a_client_change_is_written_back_with_comments_kept`, `engine_tests/patch.rs`, `mirror/sync/tests.rs` |
| F81 fichier appliqué à chaud | `mirror.rs` `an_edit_of_the_file_is_applied_live`, `mirror/watch.rs` |
| F82 fichier invalide ignoré | `mirror.rs` `an_invalid_file_is_ignored_and_left_intact` (ligne et raison vérifiées dans les logs), `a_client_change_made_while_the_file_was_invalid_survives`, `startup.rs` `invalid_file_on_an_existing_base_is_kept` |
| F83 absent = supprimé | `mirror.rs` `a_removed_channel_is_deleted_after_a_backup`, `config_requests.rs` `application_is_seen_by_another_client` |
| F84 sauvegarde, 10 gardées, logs | `provisioning/backup.rs`, `provisioning/tests/`, `config_requests.rs`, `mirror.rs` `a_removed_channel_is_deleted_after_a_backup` (ligne de log vérifiée) |
| F85 MCP, droits par le serveur | `client-core/tests/admin_tools.rs` `non_admin_identity_is_refused_and_told_why`, `mcp/tests/stdio.rs` `serve_speaks_mcp_over_stdio` |
| F86 `init` | `mcp/tests/stdio.rs` `init_creates_the_identity_and_pins_the_certificate`, `serve_requires_init` |
| F87 lire la configuration | `config_requests.rs` `plan_changes_nothing_and_counts_messages`, `admin_tools.rs` `configuration_tools_read_plan_and_apply`, `mirror.rs` |
| F88 plan en clair | `engine_tests/plan.rs` `deletion_text_counts_the_lost_messages`, `config_requests.rs` `plan_changes_nothing_and_counts_messages` |
| F89 `allow_deletions`, révision | `config_requests.rs` `deletions_are_refused_without_allow`, `stale_revision_is_a_conflict`, `admin_tools.rs` `deletions_are_refused_without_allow`, `stale_revision_is_refused` |
| F90 connectés, expulser, bannir, débannir | `admin_tools.rs` `moderation_tools_act_on_users`, `moderation.rs` `unban_lets_the_identity_back_and_is_refused_to_members`, `keys_and_settings.rs` `never_seen_key_can_be_banned` |
| F91 processus séparé, identité propre | `bot/tests/support` (bot lancé à part avec son identité, déclarée admin), `bot/src/config/tests.rs` |
| F92 un seul canal réservé, admins seuls | `bot/tests/scenario.rs` `other_channels_and_members_are_ignored`, `unreserved_channel_is_refused_and_explained`, `run/tests.rs` |
| F93 mêmes outils que le MCP | `scenario.rs` `reply_is_edited_as_it_streams_with_the_mcp_tools`, `admin_tools/spec.rs` |
| F94 confirmation | `bot/tests/confirmation.rs`, `confirm.rs` |
| F95 deux fournisseurs, clé hors fichiers et logs | `bot/tests/providers.rs`, `llm/anthropic/tests.rs`, `llm/openai/tests.rs`, `config/tests.rs` `api_key_is_never_displayed`, `scenario.rs` `api_key_never_reaches_the_channel_or_the_logs` |
| F96 contexte borné | `conversation.rs` `context_is_bounded_by_messages_and_characters` |
| F97 réponse au fil de l'eau, découpée à 2 000 | `scenario.rs` `reply_is_edited_as_it_streams_with_the_mcp_tools`, `long_reply_is_split_into_messages`, `reply.rs` |
| F98 requêtes par minute, erreur expliquée | `scenario.rs` `requests_per_minute_are_limited`, `api_error_is_explained_in_the_channel`, `limiter.rs`, `errors.rs` |
| Rôles V1.1 | `rights/tests.rs` `roles_table`, `roles.rs` `member_is_forbidden_every_admin_action` (22 actions, dont historique, accès, configuration et débannissement) |

Tests ajoutés par T17 : `handshake.rs` (refus de la poignée de main et trames illisibles, par un client brut), `connection.rs` `arrivals_departures_and_shutdown_are_announced`, `roles.rs` (actions V1.1), `config_requests.rs` `password_duplicate_id_and_last_admin_are_refused`, `channels.rs` (réglages d'un canal créé), journaux vérifiés dans `mirror.rs` (F79, F82, F84), `provisioning/tests/seeding.rs`.

### Messages du protocole → test d'intégration

Tous contre un vrai serveur. Requêtes du client :

| Message | Tests |
| --- | --- |
| `auth` | toute connexion ; `connection.rs`, `handshake.rs` |
| `redeem_admin_token` | `admin.rs` |
| `create_category`, `rename_category`, `move_category`, `delete_category` | `channels.rs`, `roles.rs` |
| `create_channel`, `rename_channel`, `move_channel`, `delete_channel` | `channels.rs`, `roles.rs`, `voice_admin.rs`, `manager.rs` |
| `set_channel_bitrate` | `channels.rs`, `voice_admin.rs`, `roles.rs` |
| `set_channel_history` | `history_mode.rs`, `unread.rs`, `roles.rs`, `runtime/tests/admin.rs` |
| `set_channel_audience` | `admin_channels.rs`, `roles.rs`, `runtime/tests/admin.rs` |
| `join_voice`, `leave_voice` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs`, `manager.rs` |
| `sdp_offer`, `sdp_answer` | `voice_presence.rs`, `voice_relay.rs` |
| `ice_candidate` | `voice_presence.rs` `ice_candidates_are_validated_and_bounded` |
| `set_speaking` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs` |
| `send_message`, `edit_message`, `delete_message` | `chat.rs`, `history_mode.rs`, `admin_channels.rs`, `roles.rs` |
| `fetch_history`, `mark_read` | `chat.rs`, `history_mode.rs`, `unread.rs`, `admin_channels.rs` |
| `kick`, `ban`, `set_role`, `set_server_name`, `set_server_password` | `moderation.rs`, `roles.rs`, `voice_admin.rs`, `reconnect.rs` |
| `unban` | `moderation.rs`, `roles.rs`, `admin_tools.rs` |
| `get_config`, `plan_config`, `apply_config` | `config_requests.rs`, `roles.rs`, `admin_tools.rs`, `mcp/tests/stdio.rs` |

Messages du serveur :

| Message | Tests |
| --- | --- |
| `hello`, `welcome` | toute connexion ; `connection.rs`, `handshake.rs` |
| `ack`, `error` | toute requête ; `handshake.rs` (numéro de requête vérifié) |
| `disconnected` | `moderation.rs` (`kicked`, `banned`), `connection.rs` (`session_replaced`, `server_shutdown`), `config_requests.rs` (banni par le TOML) |
| `user_connected`, `user_disconnected` | `connection.rs` `arrivals_departures_and_shutdown_are_announced`, `moderation.rs` |
| `role_changed`, `view_refreshed` | `admin.rs`, `admin_channels.rs`, `moderation.rs`, `config_requests.rs` |
| `server_renamed` | `moderation.rs`, `config_requests.rs` |
| `server_access_changed` | `moderation.rs` |
| `default_bitrate_changed` | `config_requests.rs` |
| `layout_changed` | `channels.rs`, `admin_channels.rs`, `config_requests.rs`, `mirror.rs` |
| `voice_joined`, `voice_left`, `speaking_changed` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs`, `voice_admin.rs` |
| `sdp_offer`, `sdp_answer`, `voice_track` | `voice_relay.rs` |
| `ice_candidate` | **aucun** : le serveur ne l'envoie jamais (ICE-lite, candidat annoncé dans le SDP) |
| `message_created`, `message_edited`, `message_deleted`, `history` | `chat.rs`, `history_mode.rs`, `admin_channels.rs` |
| `config`, `config_plan`, `config_applied` | `config_requests.rs`, `admin_tools.rs` |

Codes d'erreur :

| Code | Tests |
| --- | --- |
| `unsupported_version`, `auth_required`, `authentication_failed`, `handshake_timeout`, `already_authenticated` | `handshake.rs` |
| `malformed_message` | `handshake.rs` (JSON illisible, trame binaire, type inconnu, valeur hors bornes, avant et après `welcome`), `voice_presence.rs` (SDP illisible) |
| `wrong_password`, `password_required` | `connection.rs`, `limits.rs`, `startup.rs` |
| `nickname_taken` | `connection.rs` |
| `banned` | `moderation.rs`, `keys_and_settings.rs`, `config_requests.rs`, `seeding.rs` |
| `server_full` | `limits.rs`, `keys_and_settings.rs`, `config_requests.rs` |
| `too_many_attempts` | `limits.rs` |
| `forbidden` | `roles.rs`, `chat.rs`, `history_mode.rs`, `moderation.rs`, `config_requests.rs` |
| `not_found` | `admin_channels.rs`, `channels.rs`, `chat.rs`, `history_mode.rs`, `moderation.rs`, `config_requests.rs` |
| `invalid_state` | `channels.rs`, `moderation.rs`, `voice_admin.rs`, `voice_presence.rs` |
| `invalid_admin_token` | `admin.rs` |
| `invalid_config`, `config_conflict`, `deletions_not_allowed`, `config_too_large` | `config_requests.rs` |
| `internal` | **aucun** : seulement sur une panne de la base ou du registre, non provoquée en test |

### Mesures

| Mesure | Cible | V1 (27/11) | V1.1 (28/11) |
| --- | --- | --- | --- |
| Test de charge : 50 clients, 5 canaux, 25 locuteurs, 30 s | 0 perte | 0 perte sur 337 500 trames | **0 perte** sur 337 500 trames |
| Délai de relais (médiane / p95 / max) | p95 < 40 ms | 0,79 / 2,24 / 22,65 ms | **0,81 / 1,98 / 7,10 ms** |
| Mémoire serveur à 50 utilisateurs (pic) | < 256 Mo | 43,7 Mio | **44,0 Mio** |
| Image Docker du serveur | < 50 Mo | 15,9 Mo (arm64) | **16,9 Mo** (arm64, mesurée par le chef d'orchestre) |
| Image Docker du bot | — | — | **16 Mo** (arm64, mesurée par le chef d'orchestre ; `--help` répond dans le conteneur) |
| Sauvegarde `VACUUM INTO`, 100 000 messages (base de 19,5 Mo) | — | — | **40 à 50 ms** |
| Sauvegarde `VACUUM INTO`, 1 000 000 de messages (base de 195 Mo) | — | — | **0,45 s** |

Test de charge : `disvoice-cli loadtest --server-bin target/release/disvoice-server --seconds 30`, sur une machine chargée par ailleurs (moyenne de charge 9 à 14). Pas de régression.

Sauvegarde : base créée par le vrai serveur release (fichier miroir, deux canaux texte, un utilisateur), puis peuplée par `sqlite3` d'un seul `INSERT … WITH RECURSIVE` : messages de 120 à 200 caractères, moitié dans chaque canal, puis `wal_checkpoint(TRUNCATE)`. `VACUUM INTO` mesuré trois fois par `sqlite3` (40, 40 et 50 ms ; 0,45 à 0,46 s pour un million). Bout en bout par le serveur : `disvoice-cli config apply --allow-deletions` qui supprime le canal de 50 000 messages prend 0,15 s (connexion TLS, plan, sauvegarde, suppression), dont environ 50 ms entre le début de la requête et la ligne « base sauvegardée » des logs ; avec un million de messages, dont 500 000 supprimés, 1,2 s, dont 0,35 s jusqu'à la sauvegarde. Pendant la copie, les autres requêtes qui touchent la base attendent : la pause reste sous la demi-seconde jusqu'au million de messages.

### Écarts et limites connus

- **Premier démarrage non transactionnel (T14), corrigé** : la base vide était initialisée, puis le fichier appliqué dans une seconde transaction. Un échec entre les deux laissait une base initialisée mais vide ; au démarrage suivant, faute de version synchronisée, la base faisait foi et le fichier de l'admin était réécrit d'après elle, ses canaux et ses admins effacés. Initialisation et application se font maintenant dans une seule transaction (`provisioning/seed.rs`, test `provisioning/tests/seeding.rs` en mémoire et en SQLite).
- **Écho d'un son d'interface (T8), gardé et documenté** : sur haut-parleurs, l'annulation d'écho n'efface pas toujours un son court, qui peut ouvrir l'activation vocale et repartir par le micro. Le son est mixé avant la référence de l'annulation d'écho, comme prévu ; le retirer de l'activation vocale couperait aussi la voix de l'utilisateur pendant le son. Non vérifiable sans vrai micro ni vrais haut-parleurs ; avec un casque, aucun effet. Noté dans les limites du README.
- **Maximum d'utilisateurs relu à chaque connexion (T11), gardé** : une lecture en base par connexion, sans effet mesurable ; c'est ce qui permet de le changer à chaud sans déconnecter personne.
- **Réécriture différée (T14), gardée et documentée** : si un client change la configuration pendant que l'admin modifie le fichier, la réécriture est reportée pour ne pas écraser sa saisie ; si l'admin revient alors exactement à la version synchronisée, le fichier reste en retard jusqu'au prochain changement, d'un côté ou de l'autre. Rien n'est perdu : la base garde le changement, la différence suivante ne le défait pas, et la réécriture suivante l'inclut.
- **`toml` dans le `Cargo.toml` racine, gardé** : il sert au bot (`crates/bot/src/config.rs`, lecture de sa configuration) ; le serveur utilise `toml_edit`.
- **`release.yml` ne publie pas l'image du bot**, ni les binaires `disvoice-mcp` et `disvoice-bot` : ils se compilent depuis les sources, ou `docker compose --profile bot up -d --build`. Publication non modifiée ; c'est dit dans le README, `MCP.md` et `BOT.md`.
- **Fichier réenregistré sans ses `id` (T14)** : suppression puis recréation, historique perdu, base sauvegardée avant.
- **Le serveur n'envoie jamais `ice_candidate`**, et `internal` n'a pas de test d'intégration (voir les tables ci-dessus).
- Limites du protocole déjà notées : un admin reçoit les événements de tous les canaux (le bot filtre lui-même), MCP et bot comptent dans le maximum d'utilisateurs, chaque message du bot affiche « modifié ».

### Non vérifié ou non vérifiable

- **Non vérifié, essais à la main non faits en T17** : le MCP installé dans un vrai Claude Code ; le bot avec un vrai fournisseur (Anthropic, OpenAI, Mistral, Ollama). Aucun appel à un vrai LLM, aucune clé API utilisée : les tests jouent des flux scénarisés.
- Le bot en conteneur (certificats, accès sortant) : l'image musl se construit et le binaire y démarre, mais le bot n'y est pas lancé contre un serveur ni un fournisseur.
- Rendu GPUI de la page de réglages, du menu du serveur et du voile des popups ; Tab, Maj+Tab et clic extérieur dans la vraie fenêtre ; « Copier » et « Ouvrir le fichier ».
- Sons à l'oreille (agrément, niveau, clics) et leur écho dans un vrai micro.
- Surveillance du fichier sur un vrai volume Docker et avec chaque éditeur.
- « Aucune allocation ni verrou dans les rappels audio » (F59) : vérifié à la relecture, pas par un test.

## Recette V1.2

Passe T32, mesures du 05/12/2026 sur macOS 27.2 (Apple M3 Pro), binaires `--release` sauf mention, `main` à `16aa570` plus les tests de T32 et la correction du banc DeepFilterNet (`deepfilter_bench`), sans autre code du serveur ni du client changé. Charge de la machine relevée avant chaque mesure (`uptime`, moyenne sur 1 min), aucune compilation pendant les mesures. Mêmes emplacements de tests que les recettes précédentes ; en plus : `crates/server/tests/` (`mentions.rs`, `voice_moderation.rs`, `share_signaling.rs`, `screen_relay.rs`, `screen_cap.rs`, `config_share.rs`), `crates/client-core/tests/invite.rs`, `crates/client-core/src/media/tests/` (chaîne de partage contre un vrai serveur, codec OpenH264 de test), `crates/platform/src/` (testé avec `--features share`, hors de `cargo test --workspace` : jobs macOS, Windows et Linux de la CI).

Rien de ce qui demande un écran, un clic, une autorisation du système, un vrai micro ou Windows n'est vérifié ici : ces essais sont dans [ESSAIS.md](ESSAIS.md), cités par leur numéro.

### Traçabilité exigence → test

Chaque test cité a été relu : il prouve ce qui est écrit en face. « Moteur » = moteur complet du client (`app/runtime/tests/`) contre un vrai serveur, avec les faux périphériques et codecs.

| Exigence | Tests | À la main |
| --- | --- | --- |
| F01 serveur ajouté par un lien | `client-core/tests/invite.rs` `an_invite_link_adds_the_server_pinned_and_never_replaces_the_pin` (vrai serveur), `app/form.rs` `a_pasted_link_fills_the_address_and_pins_its_fingerprint`, `model/tests/invite.rs` `a_clicked_link_prefills_the_form_and_pins_on_confirmation` | T20.4, T26.4 |
| F20 deux modes d'activation | `audio/settings/tests.rs` `voice_activation_and_standard_noise_reduction_by_default`, `audio/gate.rs` `voice_activation_ignores_the_key`, `model/tests/settings.rs` `the_activation_mode_is_chosen_and_saved`, `threshold_and_live_level` | — |
| F23 bruit à trois niveaux, gain et écho inchangés | `model/tests/settings.rs` `gain_and_processing`, `audio/settings/tests.rs` `advanced_is_offered_and_kept_with_the_feature`, `audio/denoise/tests.rs` `the_level_chooses_whether_the_denoiser_runs` | T33.1 |
| F99 mode choisi et conservé | `model/tests/settings.rs` `the_activation_mode_is_chosen_and_saved`, `app/audio_prefs.rs` `activation_and_key_survive_a_restart` | — |
| F100 touche par « appuyez sur une touche », sans combinaison ni clic gauche | `model/tests/settings.rs` `the_key_is_captured_by_pressing_it`, `a_lone_modifier_is_kept_on_release_and_chords_are_refused`, `panels/settings.rs` `a_lone_modifier_is_chosen_on_release_and_a_chord_is_refused`, `input.rs` `key_names_are_single_keys`, `bindings_round_trip_and_reject_invalid_names` (clic gauche refusé) | T26.2 |
| F101 touche globale, non avalée | `platform/src/input/macos/tests.rs` (9 tests, dont `modifiers_and_mouse_buttons`, `the_check_releases_a_key_no_longer_down`), `input/windows/tests.rs` (5 tests) ; « non avalée » : écoute seule par construction (`CGEventTapOptions::ListenOnly`, Raw Input), relu, pas testé | T20.3, T21.G, T26.2, T26.11 |
| F102 ouverture à l'appui, fermeture 200 ms après ; coupures prioritaires | `audio/gate.rs` `push_to_talk_opens_on_press_and_closes_200_ms_after_release`, `a_new_press_during_the_hold_restarts_it`, `mutes_and_the_mic_test_take_priority_over_the_key` ; `worker/tests/activation.rs` `push_to_talk_sends_no_frame_without_the_key`, `an_admin_mute_overrides_the_key`, `losing_the_listener_while_pressed_closes_the_microphone` ; moteur : `push_to_talk.rs` `push_to_talk_sends_nothing_without_the_key`, `admin_mute.rs` `a_server_muted_user_sends_no_frame_even_with_the_key_down` | T26.3, T28.5 |
| F103 autorisation expliquée, réglages proposés, voix restante | `model/tests/settings.rs` `a_missing_permission_offers_the_system_settings`, `the_key_is_watched_only_in_push_to_talk_and_a_refusal_is_explained`, `runtime/input.rs` `a_refused_watch_is_reported_once_per_attempt`, `platform/src/input/macos/tests.rs` `watching_a_mouse_button_creates_a_tap_or_reports_the_refusal` | T26.1 |
| F104 « Copier le lien », sans secret | `model/tests/invite.rs` `the_server_menu_copies_the_invite_link` (membre), `invite.rs` `a_made_link_reads_back`, `anything_else_in_the_link_is_refused` | — |
| F105 lien cliqué, prérempli, rien sans validation ; lien invalide refusé | `model/tests/invite.rs` `a_clicked_link_prefills_the_form_and_pins_on_confirmation`, `a_cancelled_link_adds_nothing`, `an_invalid_link_is_refused_clearly`, `a_link_does_not_overwrite_a_typed_form` ; `invite.rs` (10 tests : tronqué, trop long, empreinte fausse, schéma étranger, hôte trompeur) ; `platform/src/url/mod.rs` `the_instance_follows_the_data_directory`, `url/unavailable.rs` `links_are_unavailable_but_the_client_starts`. « Lancé ou non » : à la main | T20.4, T21.H, T26.4, T26.8, R3 |
| F106 lien collé | `app/form.rs` `a_pasted_link_fills_the_address_and_pins_its_fingerprint`, `an_invalid_pasted_link_is_explained`, `editing_the_address_forgets_the_link`, `model/tests/invite.rs` `a_pasted_link_to_a_listed_server_opens_it` | T26.6 |
| F107 empreinte épinglée, jamais remplacée | `client-core/tests/invite.rs` `an_invite_link_adds_the_server_pinned_and_never_replaces_the_pin`, `an_invite_link_with_the_wrong_fingerprint_raises_the_alert` (vrai serveur), `model/tests/invite.rs` `a_link_with_another_fingerprint_raises_the_alert_and_keeps_the_known_one`, `a_pasted_link_with_another_fingerprint_raises_the_alert` | T26.6 |
| F108 coupure par le serveur, admin compris, cible impuissante, membre refusé | `voice_moderation.rs` `muted_user_is_not_heard_even_after_reconnection_and_restart`, `removal_keeps_the_user_connected_and_members_are_refused`, `impossible_moderation_targets_are_refused`, `an_admin_can_mute_another_admin` (admin compris) et `an_offline_user_is_muted_and_comes_back_muted` (T32) ; `voice/peer.rs` `muted_frames_are_dropped_before_relay`, `voice/mutes.rs` `an_older_order_arriving_late_is_ignored`, `rights/tests.rs` `roles_table` ; moteur : `mentions.rs` `voice_moderation_is_done_from_the_app` | T28.5 |
| F109 visible de tous, cible prévenue, survit à reconnexion et redémarrage | `voice_moderation.rs` `muted_user_is_not_heard_even_after_reconnection_and_restart`, `an_offline_user_is_muted_and_comes_back_muted` (coupé hors ligne, revenu coupé) ; `moderation/store/tests.rs` `mutes_in_sqlite` ; `model/tests/moderation.rs` `a_server_mute_is_shown_and_closes_my_microphone`. L'« icône » est un texte « micro coupé » (écart ci-dessous) | T28.5 |
| F110 déplacement, invité d'un canal réservé | `voice_moderation.rs` `member_moved_into_a_reserved_channel_is_a_guest_until_leaving`, `voice/tests/moderation.rs` `guest_receives_its_reserved_channel_until_it_leaves`, `a_refused_move_changes_no_invitation`, `rights/tests.rs` `guest_sees_the_voice_of_a_reserved_channel_but_not_its_chat`, `hub/roster/tests.rs` `guest_receives_the_voice_of_its_channel_and_loses_it_on_leaving`, `model/tests/moderation.rs` `a_moved_user_is_told_where` | T28.6 |
| F111 sortie du vocal, reste connecté | `voice_moderation.rs` `removal_keeps_the_user_connected_and_members_are_refused`, `model/tests/moderation.rs` `an_admin_moderates_a_participant_from_his_card` | T28.6 |
| F112 `@pseudo` résolu par le serveur, mis en évidence | `server/tests/mentions.rs` `mentions_reach_their_target_now_or_later_and_follow_edits`, `chat/mentions.rs` (6 tests), `chat/store/tests/mentions.rs` `mentions_are_stored_counted_and_recomputed_in_sqlite`, `app/view/mentions.rs` `mentions_are_cut_out_of_the_text` ; moteur : `mentions.rs` `a_mention_typed_in_the_app_is_seen_by_the_other_client` | T28.3 |
| F113 autocomplétion | `app/composer/mention.rs` (6 tests, dont `candidates_are_filtered_as_you_type`, `arrows_wrap_around_the_list`), `model/tests/mentions.rs` `typing_at_proposes_nicknames_and_enter_picks_one`, `tab_completes_a_nickname_with_spaces`, `escape_closes_the_list`, `the_caret_decides_which_mention_is_completed` | T28.1, T28.2 |
| F114 `@tous` réservé aux admins | `server/tests/mentions.rs` `everyone_is_for_admins_and_reserved_channels_mention_only_readers`, `chat/mentions.rs` `everyone_is_reserved_to_admins_and_beats_a_user_named_tous`, `chat/store/tests/mentions.rs` `everyone_is_reserved_to_admins_in_sqlite`, `model/tests/mentions.rs` `everyone_is_proposed_to_admins_only` | — |
| F115 surlignage, pastille distincte, son | `model/tests/mentions.rs` `a_message_that_mentions_me_is_highlighted`, `mention_badge_is_distinct_from_the_unread_counter`, `the_mention_cue_follows_the_interface_sounds_setting`, `state/tests.rs` `mutes_shares_and_mentions_follow_the_server` ; moteur : `mentions.rs` `a_mention_typed_in_the_app_is_seen_by_the_other_client` (son joué sur la sortie simulée) | T28.3, T28.4 |
| F116 hors ligne, lecteurs seulement, pas soi-même | `server/tests/mentions.rs` (les deux tests : absent compté à sa connexion, canal réservé), `chat/mentions.rs` `author_and_unreadable_users_are_excluded`, `chat/store/tests/mentions.rs` `only_readers_are_mentioned_in_sqlite` | — |
| F117 partage d'un écran ou d'une fenêtre, relayé | `screen_relay.rs` (7 tests), `media/tests/chain.rs` `a_viewer_sees_the_shared_screen_and_hears_it_in_stereo` (image comparée, PSNR > 30 dB), moteur : `share.rs` `alice_shares_bob_watches_and_an_admin_stops_it`, `client_drawn_picker_and_unavailable_system` ; `model/tests/share_picker.rs` (4 tests), `platform/src/share/macos/picker.rs` `a_window_filter_is_announced_as_a_window`, `share/windows/picker.rs` (4 tests). Capture réelle : à la main | T29.1, T30.1, T31.1 |
| F118 3 par canal, un par utilisateur | `share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced`, `voice/shares.rs` `three_shares_per_channel_and_one_per_user`, moteur : `share_faults.rs` `a_fourth_share_in_a_channel_is_refused_by_the_server`, `model/tests/share.rs` `refusals_are_readable` | T31.8 |
| F119 droit de partager par canal, à chaud | `share_signaling.rs` `channel_right_is_enforced_and_its_change_stops_shares`, `share_right_is_refused_on_a_text_or_unknown_channel`, `a_demoted_sharer_loses_a_share_reserved_to_admins`, `config_share.rs` `share_right_and_share_bitrate_are_configured`, `mirror.rs` `the_share_right_follows_between_the_file_and_the_clients`, `rights/tests.rs` `voice_and_share_refusals_are_forbidden`, `view.rs` `shares_no_longer_allowed_are_listed`, `config/describe.rs` `share_right_is_spelled_out`, `model/tests/moderation.rs` `an_admin_sets_the_share_right_of_a_voice_channel` | T28.8, T31.8 |
| F120 partages signalés, « Regarder », envoi aux seuls spectateurs, un à la fois | `screen_relay.rs` `nothing_is_received_without_watch_share`, `switching_shares_needs_no_renegotiation`, `a_keyframe_is_requested_when_a_spectator_arrives`, `share_signaling.rs` `spectators_watch_shares_of_their_channel`, `voice/shares.rs` `spectators_watch_one_share_of_their_channel`, `server_info.rs` `hidden_channels_vanish_with_their_presences_shares_and_unread`, `model/tests/share_watch.rs` `one_share_is_watched_at_a_time`, `media/tests/chain.rs` `a_viewer_switches_from_one_share_to_another` | T31.2, T31.4 |
| F121 1080p30, « Source » 1440p, « Fluide » 60 ; images par seconde qui baissent, pas la résolution ; curseur | `media/pacing/tests.rs` `a_weak_network_lowers_the_frame_rate_not_the_bitrate_floor`, `nominal_bitrates_under_the_default_cap`, `media/frame.rs` `a_source_is_fitted_without_upscaling`, `sizes_are_even_and_bounded`, `model/tests/share_picker.rs` `quality_is_chosen_before_the_system_picker_opens`. La résolution ne descend pas sous 1080p : vrai par construction, pas testé à part : la taille vient de la qualité choisie et de la source (`FrameSize::fit_within`, `media/frame.rs`), et la cible que la régulation donne à l'encodeur (`EncoderTarget`) n'a pas de champ de taille, seulement le débit et les images par seconde, que le réseau fait baisser. Curseur : posé dans la capture (`with_shows_cursor(true)`, `SetIsCursorCaptureEnabled(true)`), relu, pas testé. 60 images par seconde en capture : non démontré (T20 : 52,5) | T29.2, T30.2, T30.9, M3 |
| F122 son du partage, sinon « sans son » visible | `media/tests/chain.rs` `a_viewer_sees_the_shared_screen_and_hears_it_in_stereo`, `voice/screen/relay/tests.rs` `a_silent_share_relays_no_sound`, `media/share/tests.rs` `audio_is_announced_only_if_its_capture_started`, `model/tests/share.rs` `a_silent_share_is_announced_and_shown`, moteur : `share.rs` `switching_silent_share_source_end_and_leaving_voice`, `share/windows/version.rs` `windows_10_shares_without_sound_and_windows_11_with_it`. Voix de Disvoice absente, son de la seule fenêtre : à la main (prototype T20 mesuré pour un écran) | T20.2, T21.C à E, T29.4, T29.5, T30.6 à T30.8 |
| F123 volume du partage à part, casque coupé, plein écran | `worker/tests/share.rs` `the_share_is_played_in_stereo_at_its_own_volume_and_cut_when_deafened`, `media/tests/audio.rs` `the_watched_share_is_played_by_the_engine_at_its_own_volume`, `model/tests/share_watch.rs` `the_share_volume_is_saved`, `an_admin_stop_is_seen_by_the_viewer` (plein écran quitté avec le partage) | T31.3, T31.5 |
| F124 indicateur permanent, arrêts | `share_signaling.rs` `shares_stop_by_their_owner_an_admin_or_leaving_voice`, `screen_relay.rs` `the_screen_session_closes_when_leaving_voice`, `voice/tests/moderation.rs` `moved_and_removed_users_leave_with_their_share`, `model/tests/share.rs` `sharing_goes_from_the_button_to_the_permanent_indicator`, `leaving_voice_closes_everything`, `an_admin_stop_is_announced_to_the_sharer`, `a_source_that_ends_stops_and_announces_the_share`, `model/tests/share_watch.rs` `an_admin_can_stop_another_share` | T31.2, T31.7, T31.8 |
| F125 chiffré, non décodé, plafond du serveur | `screen_cap.rs` `bitrate_above_the_cap_is_ignored`, `a_cap_changed_by_the_configuration_applies_live`, `voice/screen/budget.rs` (6 tests), `config_share.rs` `share_right_and_share_bitrate_are_configured`, `media/pacing/tests.rs` `the_server_cap_bounds_everything_and_follows_its_changes`, `keyframes_stay_under_half_a_second_of_cap`, moteur : `share_faults.rs` `a_share_too_large_for_the_cap_is_reported_to_the_sharer`. Chiffrement : session str0m DTLS-SRTP (sans mode en clair), établie dans chaque test de `screen_relay.rs` ; « ne décode rien » : par construction (str0m réassemble les images en mode par trames et dit si c'est une image clé d'après le type des unités H.264 ; le serveur n'a aucun décodeur vidéo), relu | M7 |
| F126 trois niveaux, mention de latence, ancien réglage repris | `audio/settings/tests.rs` `old_noise_settings_are_taken_over`, `advanced_is_offered_and_kept_with_the_feature` (seul « Avancée » porte la mention de latence), `app/audio_prefs.rs` `old_files_and_the_advanced_level_are_taken_over`, `denoise/deepfilter.rs` `advanced_reduces_generated_noise_by_more_than_10_db`, `silence_and_overload_give_no_invalid_sample`, `denoise/tests/advanced.rs` (7 tests), moteur : `noise.rs` `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine` | T33.1 à T33.6 |
| F127 « Tester mon micro », 20 s, rien d'envoyé | `audio/mic_test.rs` (4 tests, dont `the_recording_is_bounded_to_20_seconds`), `audio/capture/tests.rs` `the_mic_test_records_the_processed_voice_and_sends_nothing`, `worker/tests/cues.rs` `the_mic_test_is_replayed_locally_and_never_sent`, `model/tests/settings.rs` `the_mic_test_button_follows_the_phase`, `model/tests/voice.rs` `leaving_the_audio_tab_stops_the_mic_test_while_in_voice` | T33.4 |
| F128 « Avancée » retirable | `audio/settings/tests.rs` `advanced_falls_back_to_standard_without_the_feature` : compilé seulement sans la feature, donc absent de `cargo test --workspace` (le client l'active) ; lancé par le job Linux de la CI (workspace sans le client) et par T32 (`cargo test -p disvoice-client-core --lib advanced_falls_back`, réussi). Compilation sans la feature : clippy du client en `--no-default-features` (CI) et client construit sans elle par T32 | — |
| F129 code système derrière un trait, indisponible ailleurs | `platform/src/share/unavailable.rs` `everything_is_reported_unavailable_without_panicking`, `input/unavailable.rs` `every_key_is_unavailable`, `url/unavailable.rs` `links_are_unavailable_but_the_client_starts`, `share/macos/version.rs` `sharing_needs_macos_14`, `share/mod.rs` `every_unavailable_reason_reads_as_a_sentence`, `model/tests/share.rs` `unavailability_is_shown_with_its_reason`, moteur : `share.rs` `client_drawn_picker_and_unavailable_system` | T29.8, T30.11, T31.12 |
| Rôles V1.2 | `rights/tests.rs` `roles_table`, `voice_and_share_refusals_are_forbidden`, `roles.rs` `member_is_forbidden_every_admin_action` (dont `server_mute`, `move_voice`, `remove_from_voice`, `set_channel_share`, `stop_share` d'un autre) | T28.7 |
| Migration de la base | `storage/migrations/tests_0004.rs` `migration_0004_on_a_populated_v1_1_database` | — |

Aucune exigence F99 à F129 n'est sans test. Ne sont prouvés qu'à la main (ou par relecture) : la touche vue par un jeu et non avalée (F101), le lien cliqué application fermée (F105), la capture réelle, le curseur et le son réellement capturé (F117, F121, F122), le plein écran affiché (F123), le chiffrement et l'absence de décodage (F125, par construction).

Tests ajoutés par T32 :

- `voice_moderation.rs` `an_offline_user_is_muted_and_comes_back_muted` : `server_mute` d'un utilisateur hors ligne (accepté, annoncé, revenu coupé dans `voice_joined`, `set_speaking` refusé).
- `voice_moderation.rs` `an_admin_can_mute_another_admin` : un admin coupe un autre admin, la coupure lui est annoncée et `set_speaking` lui est refusé (F108, « admin compris »).
- `voice_moderation.rs` `impossible_moderation_targets_are_refused` : `server_mute` d'un utilisateur inconnu (`not_found`), déplacement vers son propre canal (`invalid_state`).
- `screen_relay.rs` `screen_ice_candidates_are_validated_and_bounded` : `ice_candidate` de la session `screen` sur une session ouverte (accepté, illisible : `malformed_message`, 17ᵉ : `invalid_state`).
- `share_signaling.rs` `share_right_is_refused_on_a_text_or_unknown_channel` (sorti de `channel_right_is_enforced_and_its_change_stops_shares`) : `set_channel_share` sur un canal texte répond exactement `invalid_state`, sur un canal inconnu `not_found` (avant : « une erreur »).

### Messages du protocole V1.2 → test d'intégration

Tous contre un vrai serveur. Messages ajoutés ou modifiés par la version 3 (les autres : recette V1.1, inchangée). Requêtes du client :

| Message | Tests |
| --- | --- |
| `auth` (version 3) | toute connexion ; `handshake.rs` (`unsupported_version`) |
| `server_mute` | `voice_moderation.rs` `muted_user_is_not_heard_even_after_reconnection_and_restart`, `removal_keeps_the_user_connected_and_members_are_refused` (membre refusé), `impossible_moderation_targets_are_refused`, `an_admin_can_mute_another_admin`, `an_offline_user_is_muted_and_comes_back_muted`, `roles.rs`, moteur `admin_mute.rs` |
| `move_voice` | `voice_moderation.rs`, `share_signaling.rs`, `roles.rs`, `manager.rs` |
| `remove_from_voice` | `voice_moderation.rs`, `roles.rs`, moteur `mentions.rs` |
| `set_channel_share` | `share_signaling.rs`, `mirror.rs`, `roles.rs` |
| `start_share` | `share_signaling.rs`, `screen_relay.rs`, `screen_cap.rs`, `media/tests/` |
| `stop_share` | `share_signaling.rs`, `roles.rs`, `media/tests/chain.rs` |
| `watch_share`, `unwatch_share` | `share_signaling.rs`, `screen_relay.rs` |
| `sdp_offer` (`session: "screen"`) | `screen_relay.rs` (acceptée, refusée hors partage, contenu refusé), `share_signaling.rs` |
| `sdp_answer` (`session: "screen"`) | `share_signaling.rs` `spectators_watch_shares_of_their_channel` (`invalid_state` : le serveur n'offre jamais dans cette session) |
| `ice_candidate` (`session: "screen"`) | `screen_relay.rs` `screen_ice_candidates_are_validated_and_bounded` (T32), `share_signaling.rs` (sans session) |
| `send_message`, `edit_message` (mentions) | `mentions.rs` |

Messages du serveur :

| Message | Tests |
| --- | --- |
| `server_mute_changed` | `voice_moderation.rs` |
| `voice_moved` | `voice_moderation.rs` `member_moved_into_a_reserved_channel_is_a_guest_until_leaving` |
| `voice_joined` (`server_mute`), `VoiceState` | `voice_moderation.rs` |
| `share_started`, `share_stopped` (quatre raisons) | `share_signaling.rs`, `media/tests/chain.rs` |
| `share_bitrate_changed`, `share_max_bitrate` de `welcome` | `config_share.rs` |
| `shares` de `welcome` | `share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced` |
| `sdp_answer` (`session: "screen"`) | `screen_relay.rs` (toute ouverture de session) |
| `message_created`, `message_edited` (`mentions`), `unread.mentions` | `mentions.rs` |
| `view_refreshed` d'un invité | `voice_moderation.rs` |
| `sdp_offer` (`session: "screen"`) | **aucun** : le serveur ne fait jamais d'offre dans cette session (règle du protocole) |
| `ice_candidate` (`session: "screen"`) | **aucun** : comme pour la voix, ICE-lite, candidat annoncé dans le SDP |

Codes d'erreur :

| Code | Tests |
| --- | --- |
| `share_limit_reached` | `share_signaling.rs`, moteur `share_faults.rs` |
| `forbidden` (droit de partager, se modérer soi-même, membre qui modère, chat de l'invité) | `share_signaling.rs`, `voice_moderation.rs`, `roles.rs` |
| `not_found` (partage, utilisateur, canal) | `share_signaling.rs`, `voice_moderation.rs` |
| `invalid_state` (partage hors vocal, session `screen`, canal texte, même canal) | `share_signaling.rs`, `screen_relay.rs`, `voice_moderation.rs` |

Avant T32, trois points n'avaient pas de test d'intégration : `ice_candidate` sur une session `screen` ouverte, `server_mute` d'un utilisateur hors ligne ou inconnu, `move_voice` vers son propre canal ; `set_channel_share` sur un canal texte n'était vérifié qu'en « erreur quelconque ». Ils en ont un.

### Mesures

| Mesure | Cible | V1.1 (28/11) | V1.2 (05/12) | Charge avant |
| --- | --- | --- | --- | --- |
| Test de charge audio : 50 clients, 5 canaux, 25 locuteurs, 30 s | 0 perte | 0 / 337 500 | **0 / 337 500** | 2,17 |
| Délai de relais (médiane / p95 / max) | p95 < 40 ms | 0,81 / 1,98 / 7,10 ms | **0,60 / 1,73 / 8,85 ms** | 2,17 |
| Mémoire serveur à 50 utilisateurs (pic) | < 256 Mo | 44,0 Mio | **44,8 Mio** | 2,17 |
| Test de charge avec vidéo (`--seconds 60 --screen`) : perte audio | 0 | — | **0 / 675 000** | 2,54 |
| Même charge : p95 du relais audio | < 5 ms | — | **2,23 ms** (médiane 0,41, max 10,41) | 2,54 |
| Même charge : mémoire du serveur (pic) | < 256 Mo | — | **109,3 Mio** | 2,54 |
| Même charge : première image après `watch_share` (médiane / p95 / max) | p95 < 1 s | — | **515 / 536 / 539 ms** | 2,54 |
| Même charge : images perdues, débit relayé | — | — | **0 / 53 725**, 180,4 Mbit/s | 2,54 |
| Image Docker du serveur | < 50 Mo | 16,9 Mo | **non mesuré** (Docker ne tournait pas ; aucune dépendance ajoutée au serveur) | — |
| Ports ouverts | 1 TCP + 1 UDP | — | **1 TCP + 1 UDP** (`lsof`, partages compris dans le même port UDP) | — |
| Client au repos, sans serveur (mémoire) | < 150 Mo | 89 Mio (V1) | **96,0 à 96,2 Mio** (trois lancements) | 3,18 / 2,27 / 2,37 |
| Client connecté à un serveur, hors vocal | < 150 Mo | 93 Mio (V1) | **102,6 Mio** | 2,50 |
| Démarrage du client (fenêtre ouverte) | < 2 s | 130–180 ms (V1) | **443 ms** au premier lancement, puis **139 et 135 ms** | 3,18 / 2,27 / 2,37 |
| Client en vocal, en partageant, en regardant | < 150 / < 300 Mo | — | **non mesuré** (demande un clic : M6, M1, T31.10) | — |
| Chaîne du spectateur, 1440p, 180 s (`the_viewer_memory_stays_stable_at_1440p`) | stable | — | **5 401 images ; 189 664 Kio au début, 189 872 Kio à la fin et au pic** (processus de test entier : serveur et encodeur compris) | 2,28 |
| Binaire `disvoice` (client), avec / sans « Avancée » | écart ≤ 30 Mo | — | **52 530 416 / 27 275 168 octets**, soit 25,3 Mo de plus (`cargo build --release -p disvoice-client`, puis la même avec `--no-default-features`, 05/12/2026 vers 01 h 30, `ls -l`). Une construction antérieure du même jour (00 h 50) donnait 52 533 520 octets avec « Avancée » : 3 104 octets d'écart, sans effet sur le critère | — |
| Binaires `disvoice-server`, `disvoice-cli`, `disvoice-mcp`, `disvoice-bot` | — | — | 17 325 664, 13 158 784, 17 452 288, 18 187 056 octets | — |

- Test de charge avec vidéo : passe de contrôle sur le commit final. Les quatre passes machine au repos du 04/12/2026 (entrée T25 de [DECISIONS.md](DECISIONS.md), `c6d9b83`, charge 3,1 à 3,3) donnaient un p95 de 1,36 à 1,58 ms et 108,1 à 109,9 Mio : la passe de contrôle reste sous le critère, avec un p95 un peu plus haut (2,23 ms, une passe).
- Critère de délai du relais audio sous la charge avec partages : vérifié par ces mesures à la main, pas par le test automatique `screen_shares_run_alongside_the_audio_load` (`crates/client-cli/tests/loadtest.rs`), qui tolère un p95 de 250 ms (écart ci-dessous). Les autres seuils de ce test, et tous ceux de `eight_clients_on_two_channels_pass_the_load_test`, restent ceux de l'outil.
- Client : le binaire a gagné 4,7 Mo depuis la mesure de T33 (47 847 664 octets) : le partage d'écran (feature `share` de `disvoice-platform`, T31). L'écart dû à DeepFilterNet est inchangé (25,3 Mo).
- Mémoire du client au repos : 96 Mio contre 89 en V1 (partage, DeepFilterNet non chargé tant qu'« Avancée » n'est pas choisie). Mémoire relevée par `ps` (RSS) 10 et 30 s après le lancement, identique aux deux instants ; connecté : `servers.json` préparé à la main vers un serveur local, connexion vue dans les logs du serveur.

**DeepFilterNet** (`deepfilter_bench`, release, charge 1,60 avant et 1,69 après) :

| Mesure | Critère | T33 (04/12) | T32 (05/12) |
| --- | --- | --- | --- |
| Temps par bloc de 10 ms, appel direct (médiane / p95 / p99 / max) | médiane < 2 ms, p99 < 4 ms | 0,205 / 0,935 / 0,947 / 1,302 ms | **0,206 / 0,948 / 0,963 / 1,167 ms** |
| Aller-retour par le thread du réducteur (médiane / p95 / p99 / max) | pas de critère | 1,11 / 3,506 / 4,324 / 5,036 ms | **1,219 / 3,501 / 4,433 / 4,95 ms**, aucun abandon |
| Latence ajoutée, annoncée et retrouvée | ≤ 40 ms | 30,0 ms | **30,0 / 30,0 ms** (corrélation 0,946) |
| Échantillons invalides (300 s de silence, puis voix) | 0 | 0 | **0** |
| Chargement du modèle | — | 218,9 ms | **220,0 ms** (191,2 ms sur son thread) |

Le banc affichait « 213,984 dB » de baisse d'un bruit blanc : c'était le rapport entre la valeur efficace du bruit d'entrée (0,05) et un plancher de 10⁻¹² mis au dénominateur, la sortie de DeepFilterNet étant nulle (valeur efficace 0,0 relevée par T32) : 20 log₁₀(0,05 / 10⁻¹²) ≈ 214 dB, pas une mesure. **Corrigé** dans le banc : la baisse n'est chiffrée que si la sortie dépasse -180 dBFS, sinon le banc dit « non chiffrable, sortie nulle » et donne la valeur efficace de sortie (`white_noise_output_rms`).

### Critères des prototypes refaits sur le produit

| Prototype | Critère | Mesuré (prototype, date) | Sur le produit |
| --- | --- | --- | --- |
| T18 macOS | 60 images par seconde, < 15 % d'un cœur | 60,00 ; 14,9 % en fenêtre, 17,5 % en plein écran (29/11) | **non mesuré**, essai M3 |
| T18 Windows | 30 images par seconde, p95 < 40 ms, < 30 % d'un cœur, mémoire à 20 Mo près | non mesuré | **non mesuré**, essais T18.1 et T31.3, T31.11 sous Windows |
| T19 | 0 perte audio, p95 < 5 ms, mémoire < 200 Mio, première image < 1 s, SDP < 10 Kio | voir T19 (29/11) | **mesuré** (tableau ci-dessus) : 0 perte, 2,23 ms, 109,3 Mio, p95 536 ms ; SDP non remesuré |
| T20 | 1080p30 5 min sans perte ; < 15 % d'un cœur (M1) ; capture → affichage < 150 ms ; voix de Disvoice absente ; son d'une seule application ; touche 200/200 < 20 ms ; lien < 2 s | sans geste humain : 0 perte, délai médian 22 ms, voix absente 300/300, partageur 12,3 % (régulation normale), touche 200/200 en 0,55 ms au plus, lien 108 à 887 ms (29/11) | **non mesuré** : M1, M2, M4 (capture et affichage), T29.4, T29.5 (son), T26.2 (touche), T26.4 (lien) |
| T21 | encodage 1080p30 < 10 % ; jeu ≤ 10 % d'images perdues ; son d'une application ; touche 200/200 < 20 ms ; lien < 2 s | non mesuré | **non mesuré** : T21.A à I, puis T30.4 à T30.6, T26.8, T26.11 |
| T22 | médiane < 2 ms, p99 < 4 ms ; latence ≤ 40 ms ; 0 invalide ; binaire ≤ 30 Mo de plus | mesurés le 29/11 ; tous tenus depuis la limite de 30 Mo (04/12) | **mesuré** sur macOS (tableaux ci-dessus) ; Windows : **non mesuré**, essai T22.1 |
| Mémoire du client | < 150 Mo hors partage, < 300 Mo en partageant ou en regardant | — | au repos et connecté : mesuré (tableau) ; en vocal, en partageant, en regardant : **non mesuré**, essais M6, M1, T31.10 |

### Essais à la main

Aucun essai à la main n'est fait par T32. Ils sont tous dans [ESSAIS.md](ESSAIS.md), dans l'ordre de la séance : prototypes macOS (T20.1 à T20.5), prototypes et banc Windows (T18, T21.A à I, T22.1), produit à deux postes (T26.1 à T26.14, T28.1 à T28.8, T29.1 à T29.8, T30.1 à T30.11, T31.1 à T31.12, T33.1 à T33.7), mesures du produit (M1 à M7), restes de la recette (R1 à R7), puis les choix à valider. T18, T20 et T21 restent non cochés tant que ces essais ne sont pas faits.

### Écarts et limites connus

- **Bascule d'un partage regardé (T27), gardé** : un paquet de l'ancien partage encore en vol peut s'afficher sous l'étiquette du nouveau ; le client vide sa socket au changement, vu une fois sous charge avant ce correctif, plus depuis. Une correction complète demande un marqueur du serveur ou du protocole, hors V1.2. Essai T31.4.
- **Estimation de bande passante (T27), à décider** : elle part de 6 Mbit/s et `rtc.bwe()` n'est pas appelé ; remonter au-dessus de 6 Mbit/s n'est pas prouvé. Le mode « Fluide » (6 visés, 8 au plus, 6,7 environ sous le plafond par défaut) peut donc rester sous sa cible ; à 30 images par seconde (4 visés, 6 au plus) l'effet est nul. Essais T30.9, M3.
- **Niveau H.264 (T29, T30), gardé** : VideoToolbox sort un SPS de niveau 4.0 en 1080p (Media Foundation choisit aussi le sien) alors que le SDP annonce `42e01f` (niveau 3.1). Le serveur ne lit que le SDP ; le décodage croisé est à vérifier, essais T29.7, T30.10.
- **Couleurs de l'affichage Metal (T31), gardé** : GPUI applique les coefficients BT.601 à une image BT.709, léger écart de couleurs sous macOS. Essai T31.3.
- **Code Windows jamais lancé hors CI (T26, T30, T31), à décider après les essais** : capture, son, encodeur matériel, affichage BGRA, liste des sources, touche et lien sous Windows ne sont prouvés que par la compilation et les tests sans matériel de la CI. Si un essai échoue, le repli du tableau de [PLAN.md](PLAN.md) s'applique (F129 : partage signalé indisponible). Essais §2 et §3 de [ESSAIS.md](ESSAIS.md).
- **Combinaison de features `audio` sans `share` (T31), à décider** : le module `app` dépend de `share` ; aucun paquet n'utilise `audio` seul, qui n'est plus vérifié (7 éléments du moteur audio y sont du code mort).
- **p99 de DeepFilterNet par son thread (T33), à décider** : 4,43 ms (T32) et 4,32 ms (T33) au p99 de l'aller-retour, au-dessus des 4 ms du critère, qui ne porte que sur l'appel direct (0,96 ms). Au-delà de 30 ms d'attente, « Standard » prend le relais. Windows non mesuré (T22.1).
- **Choix « à valider par Bastien » (T25, T27, T31, T33), à décider** : listés en fin de [ESSAIS.md](ESSAIS.md) (§6), une ligne chacun.
- **Coupure d'un utilisateur hors vocal (T23), gardé** : un client qui se connecte ne sait pas qu'un utilisateur hors vocal est coupé, jusqu'à ce qu'il rejoigne un canal. Écrit dans `PROTOCOL.md`. Le test de T32 montre seulement qu'une coupure hors ligne est annoncée aux clients déjà connectés et portée par `voice_joined` au retour ; le cas d'un client qui se connecte après la coupure n'est pas testé.
- **« Icône » de coupure (F109, T28), à décider** : la spec demande une icône, le client affiche le texte « micro coupé » à côté du participant.
- **Autocomplétion (F113, T28), gardé** : seuls les pseudos que le client connaît (connectés, auteurs des messages chargés) sont proposés ; le serveur accepte aussi un pseudo hors ligne tapé en entier.
- **60 images par seconde en capture (F121, T20), à décider** : le prototype macOS n'a rendu que 52,5 images par seconde pour 60 demandées ; « Fluide » est proposé sans preuve. Essai M3.
- **Notices des dépendances tierces (T33), à décider** : libDF et son modèle, `tract`, et les autres dépendances sous MIT, Apache-2.0 ou BSD sont nommés dans le README ; les textes de leurs licences ne sont pas joints au client distribué (le `.zip` Windows et le `.app` ne contiennent que `LICENSE`). Rien n'est changé à la publication par T32.
- **Seuil de délai du test de charge automatique avec partages (T25), gardé** : `screen_shares_run_alongside_the_audio_load` tolère un p95 de relais de 250 ms au lieu de 40. Sur la CI Linux de `16aa570`, il était tombé sur « délai p95 48,20 ms > 40 ms » (première image à 398 ms dans le même passage) sans aucune trame ni image perdue : le runner est lent, pas le relais. Le critère de 40 ms est vérifié par le test de charge lancé à la main (mesures ci-dessus) ; les autres seuils de l'outil restent appliqués.
- **macOS 11 à 13 (T29, T31), gardé** : le client n'y a jamais été lancé. Il lie `libswift_Concurrency` par `/usr/lib/swift` (`crates/client/build.rs`) : la présence de cette bibliothèque sous macOS 11 à 13 n'est pas vérifiée, le lancement peut y échouer. Le README dit « macOS 14 ou plus (essayé) ; macOS 11 à 13 : lancement non vérifié ». Essais T29.8, T31.12.
- **OpenH264 (T27, T30), gardé** : dépendance de test seulement (absente des binaires, vérifié par `cargo tree` en T27) ; le repli Windows par le binaire de Cisco n'est pas écrit.
- **Tests faibles connus (T27, T31), gardé** : la bascule passerait aussi sans `request_watch` ; `BeginFailed` et l'offre refusée ne sont couverts qu'au niveau du modèle et de la chaîne (`a_share_that_cannot_begin_is_withdrawn_and_explained`, `a_refused_offer_does_not_block_the_next_watch`), pas depuis l'application.
- **Messages sans test d'intégration, gardé** : le serveur n'envoie jamais `sdp_offer` ni `ice_candidate` dans la session `screen`, il n'y a donc rien à tester ; `internal` ne se produit que sur une panne de la base. Écrit dans `PROTOCOL.md`.
- **Spec, plan et code, à décider** : le « Refusé si » de T29 dans [HISTORIQUE.md](HISTORIQUE.md) dit « le partage est proposé sous macOS 14 au lieu d'être signalé indisponible » ; la spec et le code donnent macOS 14 comme minimum pour partager (sans doute « sous macOS 13 »). Aucun écart trouvé entre `PROTOCOL.md` et le code sur les règles vérifiées par les tests.

### Non vérifié ou non vérifiable

- Tout ce qui est listé plus haut sous « V1.2, à tester à la main », avec le numéro de l'essai.
- Image Docker du serveur : non mesurée en T32 (Docker ne tournait pas). Aucune dépendance n'a été ajoutée au serveur en V1.2.
- Mémoire du vrai client graphique en vocal, en partageant et en regardant (essais M6, M1, T31.10) ; seule la chaîne du spectateur est mesurée, sans interface.
- Délai de la touche de push-to-talk et capture → affichage sur le produit : seuls les prototypes ont des chiffres (T20), aucun instrument dans le produit.
- Lecture du flux H.264 par un navigateur (client web V2).
- Tampon de renvoi réduit, mode RTP, plafond de spectateurs, serveur sur une petite machine (T19) : non mesurés.
- « Aucune allocation ni verrou » dans les rappels du son du partage (macOS) : vérifié à la relecture (T29), pas par un test ; la crate `screencapturekit` alloue avant d'appeler le rappel, sur une file qui n'est pas temps réel.

## Recette V1.3

Passe T42, mesures du 05/12/2026 sur macOS 27.2.1 (Apple M3 Pro), binaires `--release` sauf mention, `main` à `0169b81` plus le passage de version (`0.3.0-beta.1`), sans autre code changé. Charge de la machine relevée avant chaque mesure (`uptime`, moyenne sur 1 min) ; aucune compilation pendant les tests de charge (pas pendant `cargo test`, qui compile). Mêmes emplacements de tests que les recettes précédentes ; en plus : `crates/server/tests/` (`self_voice.rs`, `voice_reasons.rs`), `crates/client-core/tests/passwords.rs` (mots de passe gardés, vrai serveur), `crates/client-core/src/app/runtime/tests/` (`alerts.rs`, `alert_moderation.rs`, `self_voice.rs`, `shortcuts.rs`, `home.rs`), `crates/platform/src/input/` (testé avec `--features share`, hors de `cargo test --workspace` : jobs de la CI).

Rien de ce qui demande un écran, un clic, une autorisation du système, une oreille ou Windows n'est vérifié ici : le client graphique n'a pas été lancé pendant la V1.3. Ces essais sont dans [ESSAIS.md](ESSAIS.md) § 7, cités par leur numéro ; T35 et T37 n'ont pas de numéros, leurs points sont cités « point n » dans l'ordre de leur liste.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le code (vérifié par `grep -rn "fn <nom>"`). « Moteur » = moteur complet du client (`app/runtime/tests/`) contre un vrai serveur, avec les faux périphériques et codecs. « Modèle » = `app/model/tests/`. Aucun essai à la main n'est fait.

| Exigence | Tests | À la main (non fait) |
| --- | --- | --- |
| F130 mot de passe gardé, envoyé sans rien demander, fichier privé | `client-core/tests/passwords.rs` `kept_password_survives_relaunch_and_is_replaced_after_a_change` (vrai serveur, relance sans saisie), `kept_password_survives_an_identity_import`, `passwords/tests.rs` `file_survives_save_and_load_and_is_private` (droits `0600` sous Unix) | T35 points 1, 2, 5 |
| F131 refusé → effacé et redemandé (messages de F66), jamais gardé refusé | `servers/passwords/tests.rs` `only_a_password_refusal_forgets_it`, `a_refusal_survives_an_interrupted_read`, `client-core/tests/passwords.rs` `kept_password_survives_relaunch_and_is_replaced_after_a_change`, `unreadable_password_file_asks_again` | T35 point 3 |
| F132 retrait, serveur devenu public ; jamais dans `servers.json`, les journaux, l'export | `client-core/tests/passwords.rs` `kept_password_is_forgotten_when_public_or_removed`, `connect_request_debug_hides_the_password`, et le contrôle `servers.json` et journaux de ses parcours ; `servers/passwords/tests.rs` `a_public_server_no_longer_receives_the_old_password` ; `passwords/tests.rs` `password_never_shown_by_debug_or_errors` ; moteur : `logs.rs` `the_export_holds_logs_and_summary_without_secrets` | T35 point 4, T39.7 |
| F133 changement par l'admin gardé, retrait effacé | `servers/passwords/tests.rs` `access_changes_and_own_changes_are_followed`, `a_refused_password_change_keeps_everything` | T35 point 3 |
| F134 bandeau rouge de chaque action d'un admin sur moi | modèle : `alerts.rs` `row_mic_muted_and_restored_by_an_admin`, `row_moved_by_an_admin`, `row_removed_from_voice`, `row_share_stopped_by_an_admin`, `row_kicked`, `row_banned_permanently_or_until_a_date`, `row_promoted_but_not_by_my_own_token`, `row_demoted_even_when_leaving_a_reserved_channel`, `row_channel_became_reserved`, `one_banner_at_a_time_whatever_the_shown_server` ; `alert_memory.rs` `a_role_announced_again_raises_nothing`, `my_own_departures_raise_nothing` ; moteur : `alerts.rs` `moves_and_removal_are_heard_and_shown`, `kick_and_ban_are_heard_and_shown`, `a_reserved_channel_and_roles_are_heard_and_shown`, `alert_moderation.rs` `admin_mute_is_heard_and_shown`, `share_stopped_by_an_admin_is_heard_and_shown` | T37 point 2 |
| F135 son de chaque action de F134 | les mêmes tests du modèle (`alerts.rs`, son vérifié à chaque ligne) et du moteur (son joué sur la sortie simulée, aucun second son ensuite) | T37 point 1 |
| F136 sons des témoins de mon canal vocal, un son précis remplace arrivée ou départ | modèle : `alert_cues.rs` `row_arrival`, `row_departure`, `row_moved_into_my_channel`, `row_moved_out_of_my_channel`, `row_mic_muted_and_restored_witnessed`, `rows_removed_kicked_banned_witnessed`, `row_share_started`, `row_share_stopped_by_an_admin_witnessed`, `rows_promoted_demoted_not_witnessed`, `nothing_outside_my_voice_channel` ; serveur (raisons) : `voice_reasons.rs` `joining_leaving_and_disconnecting_carry_their_reasons`, `moved_and_removed_users_carry_their_reasons`, `losing_access_to_the_channel_is_restricted`, `voice_admin.rs` `kicked_or_banned_users_leave_voice`, `deleting_an_occupied_voice_channel_empties_it` | T37 point 1 |
| F137 sons de mes bascules, au clic et au raccourci ; « Casque coupé » en entier | `alert_cues.rs` `my_toggles_play_their_cue` (clic), modèle `shortcuts.rs` `a_shortcut_does_what_the_button_does_even_under_a_modal` (son au raccourci), `audio/playback/tests.rs` `the_deafened_cue_is_played_in_full` | T37 point 3, T36.2 |
| F138 un son par événement, tous distincts ; « Sons d'interface », casque coupé | `audio/cue/tests.rs` `every_cue_is_distinct_from_every_other`, `alert_cues.rs` `no_cue_when_interface_sounds_are_off`, `only_the_deafened_cue_when_deafened`. « Distinct » est prouvé sur les échantillons, pas à l'oreille | T37 points 1, 3, 4 |
| F139 icônes micro et casque, barrées sur fond rouge, bouton inactif sous coupure admin | `app/view/voice.rs` `control_icons_for_every_combination`, modèle `voice_icons.rs` `my_buttons_show_crossed_icons`, `my_microphone_is_crossed_when_an_admin_mutes_it`, `client/src/icons.rs` `every_embedded_icon_loads_from_the_binary`. Rendu : à la main | T38.1, T38.2, T38.3 |
| F140 état micro/casque des autres, gris ou rouge, en direct et dès l'arrivée | `app/view/voice.rs` `participant_icons_for_every_combination`, modèle `voice_icons.rs` `participant_icons_follow_each_case_live`, `participant_icons_are_shown_on_arrival` ; `servers/link/online/self_voice.rs` `two_toggles_while_changing_channel_converge`, `a_move_by_an_admin_keeps_or_catches_up_the_state`, `nothing_is_sent_outside_the_voice` ; serveur : `self_voice.rs` `self_voice_is_known_on_arrival_and_followed_live`, `set_self_voice_outside_voice_is_refused`, `self_voice_follows_channel_visibility` ; moteur : `self_voice.rs` `self_voice_is_seen_on_arrival_and_live`, `self_voice_is_sent_again_after_a_reconnection`, `a_shortcut_toggle_is_seen_by_the_others` | T38.4, T38.5 |
| F141 plus de volume à côté du nom | modèle `voice_icons.rs` `participant_label_has_no_volume` | T38.6 |
| F142 onglet « Raccourcis », trois lignes ; « Changer la touche » | modèle `about.rs` `the_tabs_come_in_the_spec_order`, `change_the_key_opens_the_shortcuts_tab`, `a_conflict_is_shown_in_the_shortcuts_tab`, `a_refused_watch_is_explained_in_the_shortcuts_tab`, `a_refused_push_to_talk_key_is_explained_in_the_shortcuts_tab` ; `app/panels/mod.rs` `each_tab_accepts_its_own_actions` ; modèle `settings.rs` `the_key_is_captured_by_pressing_it`, `a_lone_modifier_is_kept_on_release_and_chords_are_refused` | T39.1, T39.3, T39.4 |
| F143 touche ou bouton, 0 à 3 modificateurs, ni clic gauche ni modificateur seul | `input/shortcut/tests.rs` `a_shortcut_is_a_key_or_button_with_up_to_three_modifiers`, `the_left_click_and_a_lone_modifier_are_refused_when_reloaded`, modèle `shortcuts.rs` `a_shortcut_is_captured_with_its_modifiers` ; `platform/src/input/macos/tests.rs` `control_and_option_on_a_letter_work_on_the_first_press`, `platform/src/input/layer.rs` `shift_and_a_digit_in_qwerty`, `shift_and_a_digit_in_azerty` | T36.4, T36.5, T36.14, T36.15, T36.17, T36.18 |
| F144 valeurs par défaut par système, gardées | `input/shortcut/tests.rs` `defaults_follow_the_system`, `missing_shortcuts_take_the_defaults_and_cleared_ones_stay_cleared`, `app/audio_prefs/tests.rs` `shortcuts_survive_a_restart` | T36.2, T36.8 |
| F145 globaux, non avalés ; conflit refusé ; comme le bouton ; rien sous coupure admin | modèle `shortcuts.rs` `a_shortcut_taken_by_another_line_is_refused_both_ways`, `a_shortcut_does_what_the_button_does_even_under_a_modal`, `the_mic_shortcut_does_nothing_while_muted_by_an_admin` ; `input/watch.rs` `a_held_shortcut_counts_once_per_press` ; moteur : `shortcuts.rs` `a_held_shortcut_toggles_once_alongside_the_push_to_talk_key`. « Globaux, non avalés » : même écoute que le push-to-talk (écoute seule par construction, F101), relu, pas testé | T36.1 à T36.3, T36.6 à T36.13, T36.16, T36.19 |
| F146 réglages simples et avancés, repliés par défaut, état gardé | modèle `about.rs` `the_advanced_audio_settings_are_collapsed_and_their_state_is_saved`, `collapsing_the_advanced_settings_stops_the_mic_test` ; `app/audio_prefs/tests.rs` `the_advanced_settings_state_survives_a_restart`, `an_invalid_advanced_state_keeps_the_other_settings` | T39.2 |
| F147 « À propos » : version, commit, date, licence, lien, système, dossier | modèle `about.rs` `the_about_tab_shows_build_system_and_data_dir`, `app/about.rs` `the_system_line_names_the_system_its_version_and_architecture`, `platform/src/share/windows/version.rs` `the_version_label_tells_windows_10_from_11`. Commit et date de `crates/client/build.rs`, lien et « Ouvrir le dossier » : à la main | T39.5, T39.6 |
| F148 « Exporter les journaux » : `.zip` daté, journaux et `resume.txt`, sans secret | `app/debug_export/tests.rs` `the_archive_name_has_the_date_and_time`, `the_summary_describes_build_system_audio_and_servers`, `the_archive_holds_the_logs_and_the_summary`, `app/time.rs` `file_stamp_has_date_and_second`, modèle `about.rs` `an_export_is_requested_once_and_its_outcome_is_shown`, moteur : `logs.rs` `the_export_holds_logs_and_summary_without_secrets`. Sélecteur de dossier : à la main | T39.7 |
| F149 triple clic sur la version → journaux | modèle `about.rs` `a_triple_click_reveals_the_logs_until_the_settings_close`, moteur : `logs.rs` `the_hidden_logs_view_follows_the_growing_file` | T39.8 |
| F150 icône « Accueil », ouverture sur l'accueil, invitation sans serveur | modèle `home.rs` `the_client_opens_on_home`, `the_home_icon_opens_home`, `home_without_server_invites_to_add_one`, `servers.rs` `saved_servers_are_connected_and_listed_at_startup`, `home_limits.rs` `voice_stays_at_hand_on_home`, `the_draft_survives_a_visit_home`, `home_and_cards_wait_for_a_modal` | T40.1, T40.2, T40.8 |
| F151 récap « À lire », « Tout est lu », injoignables hors des chiffres | `app/home/tests.rs` `summary_adds_up_connected_servers_only`, `unreachable_servers_never_count_in_the_figures`, `everything_at_zero_is_all_read` ; modèle `home.rs` `unreachable_servers_are_left_out_of_the_figures`, `all_read_shows_no_card` ; moteur : `home.rs` `home_counts_mentions_apart_and_follows_reading` | T40.3, T40.4 |
| F152 `@tous` et `@pseudo` comptés à part ; pastilles au total | serveur : `unread.rs` `personal_and_everyone_mentions_are_counted_apart` ; `state/tests.rs` `personal_and_everyone_mentions_are_counted_apart` ; modèle `home.rs` `mention_pills_keep_the_total` ; moteur : `home.rs` `home_counts_mentions_apart_and_follows_reading` | T40.3 |
| F153 « Serveurs les plus actifs » : tri, 5 cartes, « en vocal », canal ouvert | `app/home/tests.rs` `cards_rank_personal_then_everyone_then_unread`, `full_ties_keep_the_bar_order`, `cards_need_an_unread_message_and_stop_at_five`, `best_channel_ranks_like_the_cards`, `best_channel_ties_go_to_the_first_in_the_list` ; modèle `home.rs` `cards_are_ranked_and_show_their_figures`, `a_card_opens_the_most_active_channel`, `a_card_breaks_channel_ties_by_list_order`, `a_card_with_nothing_left_opens_like_the_bar`, `home_limits.rs` `home_shows_five_cards_at_most`, `a_card_to_a_removed_or_unsynced_server` ; moteur : `home.rs` `a_card_tells_who_is_in_voice` | T40.4, T40.5, T40.7 |
| F154 partage dans une fenêtre à part, « Ramener », fermeture, place gardée | modèle `share_window.rs` `opening_the_window_moves_the_share_out_of_the_panel`, `bringing_back_keeps_watching_in_the_panel`, `closing_the_window_by_the_system_brings_the_share_back`, `fullscreen_from_the_window_returns_to_it`, `fullscreen_from_the_panel_returns_to_the_panel`, `a_window_closed_behind_the_fullscreen_leaves_the_panel`, `another_share_replaces_the_video_in_the_window`, `stopping_watching_closes_the_window`, `the_share_ending_closes_the_window`, `leaving_voice_closes_the_window`, `a_disconnection_closes_the_window`, `the_window_place_survives_a_restart`, `the_window_place_is_kept_when_watching_ends`, `the_reminder_follows_the_window_only` ; `app/viewer_window.rs` `a_missing_screen_brings_the_window_to_the_primary_center`, `a_saved_size_never_exceeds_its_screen` ; `app/audio_prefs/tests.rs` `an_invalid_window_place_keeps_the_audio_settings`. Fenêtre réelle, second écran, une seule image décodée : à la main | T41.1 à T41.9, T40.6 |
| F155 curseurs à cases : la case cliquée est la dernière allumée, avec sa valeur | modèle `sliders.rs` `every_share_volume_cell`, `every_user_volume_cell`, `every_cue_volume_cell`, `every_gain_cell`, `every_threshold_cell` | T41.10 |
| F01 (étendue) mot de passe saisi une fois | voir F130 à F133 | T35 points 1 à 5 |
| F21 (étendue) icônes, sons de bascule, raccourcis | voir F137, F139, F143 à F145 | T36.1 à T36.19, T37 points 1 et 3, T38.1, T38.2 |
| F24 (modifiée) volume plus affiché à côté du nom | voir F141 | T38.6 |
| F61, F64 (modifiées) « À propos » au lieu de « Journaux », onglet « Raccourcis » | modèle `about.rs` `the_tabs_come_in_the_spec_order`, `a_triple_click_reveals_the_logs_until_the_settings_close`, `app/panels/mod.rs` `each_tab_accepts_its_own_actions`, moteur : `logs.rs` `the_hidden_logs_view_follows_the_growing_file` (la vue de F64 suit toujours le fichier) | T39.1, T39.8 |
| F62 (modifiée) simple et avancé | voir F146 | T39.2 |
| F109 (modifiée) coupure par un admin en icône | `app/view/voice.rs` `participant_icons_for_every_combination` (micro barré rouge), modèle `voice_icons.rs` `my_microphone_is_crossed_when_an_admin_mutes_it` | T38.3, T38.4 |
| Rôles V1.3 (aucun droit nouveau) | `rights/tests.rs` `roles_table`, `roles.rs` `member_is_forbidden_every_admin_action` (inchangés) ; `set_self_voice` envoyé par des membres dans `self_voice.rs` | — |

Aucune exigence F130 à F155, ni aucune exigence modifiée, n'est sans test. Ne sont prouvés qu'à la main (ou par relecture) : le rendu de tout ce qui est nouveau à l'écran (icônes, accueil, onglets, fenêtre du partage), les sons à l'oreille (F135 à F138), les raccourcis vus dans un jeu et non avalés (F145), la vraie fenêtre système et le second écran (F154), le sélecteur de dossier, le lien et « Ouvrir le dossier » (F147, F148), Windows en entier.

### Messages du protocole 4 → test d'intégration

Tous contre un vrai serveur, fichiers de `crates/server/tests/` sauf mention. Messages et champs ajoutés ou modifiés par la version 4 (les autres : recettes V1.1 et V1.2, inchangées). Table reprise de T34 ([HISTORIQUE.md](HISTORIQUE.md)), chaque test vérifié présent.

Requêtes du client :

| Message / champ | Tests |
| --- | --- |
| `auth` (version 4) | toute connexion ; `handshake.rs` (`unsupported_version` pour `PROTOCOL_VERSION - 1`) |
| `join_voice.self_voice` | `self_voice.rs` `self_voice_is_known_on_arrival_and_followed_live` ; moteur `self_voice.rs` `self_voice_is_seen_on_arrival_and_live`, `self_voice_is_sent_again_after_a_reconnection` |
| `set_self_voice` | `self_voice.rs` `self_voice_is_known_on_arrival_and_followed_live` (accepté, état inchangé sans annonce), `set_self_voice_outside_voice_is_refused` (`invalid_state`) ; moteur `self_voice.rs` `a_shortcut_toggle_is_seen_by_the_others` |

Messages du serveur :

| Message / champ | Tests |
| --- | --- |
| `self_voice_changed` | `self_voice.rs` `self_voice_is_known_on_arrival_and_followed_live`, `self_voice_follows_channel_visibility` (filtré par la visibilité) |
| `voice_joined.self_voice`, `VoiceState.self_voice` (`welcome`) | `self_voice.rs` `self_voice_is_known_on_arrival_and_followed_live` |
| `VoiceState.self_voice` (`view_refreshed`) | `self_voice.rs` `self_voice_follows_channel_visibility` |
| `voice_joined.reason` : `joined` ; `voice_left.reason` : `left`, `disconnected` | `voice_reasons.rs` `joining_leaving_and_disconnecting_carry_their_reasons` |
| `voice_joined.reason` et `voice_left.reason` : `moved` ; `voice_left.reason` : `removed` | `voice_reasons.rs` `moved_and_removed_users_carry_their_reasons` |
| `voice_left.reason` : `restricted` | `voice_reasons.rs` `losing_access_to_the_channel_is_restricted` (canal devenu réservé, admin rétrogradé) |
| `voice_left.reason` : `kicked`, `banned`, puis `user_disconnected` | `voice_admin.rs` `kicked_or_banned_users_leave_voice` (ordre vérifié) |
| `voice_left.reason` : `deleted` | `voice_admin.rs` `deleting_an_occupied_voice_channel_empties_it` |
| `UnreadCount.mentions` (sans `@tous`) et `UnreadCount.everyone_mentions` (`welcome`, `view_refreshed`) | `unread.rs` `personal_and_everyone_mentions_are_counted_apart` ; moteur `home.rs` `home_counts_mentions_apart_and_follows_reading` |

Codes d'erreur : aucun nouveau. `invalid_state` de `set_self_voice` hors vocal : `self_voice.rs` `set_self_voice_outside_voice_is_refused`. Chaque `VoiceJoinReason` (2) et chaque `VoiceLeaveReason` (8) a son test.

### Mesures

| Mesure | Cible | V1.2 (05/12, recette V1.2) | V1.3 (05/12, T42) | Charge avant (V1.3) |
| --- | --- | --- | --- | --- |
| Test de charge audio : 50 clients, 5 canaux, 25 locuteurs, 30 s | 0 perte | 0 / 337 500 | **0 / 337 500** | 2,78 |
| Délai de relais (médiane / p95 / max) | p95 < 40 ms | 0,60 / 1,73 / 8,85 ms | **0,80 / 2,05 / 6,16 ms** | 2,78 |
| Mémoire serveur à 50 utilisateurs (pic) | < 256 Mo | 44,8 Mio | **44,6 Mio** | 2,78 |
| Test de charge avec vidéo (`--seconds 60 --screen`) : perte audio | 0 | 0 / 675 000 | **0 / 675 000** | 2,62 |
| Même charge : relais audio (médiane / p95 / max) | p95 < 5 ms | 0,41 / 2,23 / 10,41 ms | **0,39 / 1,69 / 9,58 ms** | 2,62 |
| Même charge : mémoire du serveur (pic) | < 256 Mo | 109,3 Mio | **108,3 Mio** | 2,62 |
| Même charge : première image après `watch_share` (médiane / p95 / max) | p95 < 1 s | 515 / 536 / 539 ms | **43 / 537 / 546 ms** | 2,62 |
| Même charge : images perdues, débit relayé | — | 0 / 53 725, 180,4 Mbit/s | **0 / 53 800**, 180,4 Mbit/s | 2,62 |
| Même charge : délai des images (médiane / p95 / max) | — | — | 2,27 / 3,80 / 13,75 ms | 2,62 |
| Ports ouverts | 1 TCP + 1 UDP | 1 TCP + 1 UDP | **non mesuré** (aucun port ajouté par le protocole 4) | — |
| Binaire `disvoice` (client), avec / sans « Avancée » | écart ≤ 30 Mo | 52 530 416 / 27 275 168 octets | **non mesuré** (client non construit en `--release` par T42) | — |
| Image Docker du serveur | < 50 Mo | non mesuré | **non mesuré** (démon Docker injoignable) | — |
| Mémoire et démarrage du client graphique | < 150 Mo, < 2 s | voir recette V1.2 | **non mesuré** (client non lancé en V1.3) | — |
| `cargo test --workspace --no-fail-fast` | tout réussi | — | **1 264 réussis, 0 échoué, 1 ignoré** (`the_viewer_memory_stays_stable_at_1440p`, banc lancé à la main) ; charge 12,47 avant, 2,39 après | 12,47 |
| `cargo test -p disvoice-platform --features share` | tout réussi | — | **105 réussis, 0 échoué** | — |

- Commandes : `./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest --server-bin ./target/release/disvoice-server --seconds 30`, puis la même avec `--seconds 60 --screen` (README, recettes V1.1 et V1.2), binaires `cargo build --release -p disvoice-server -p disvoice-client-cli`, aucune compilation pendant les tests de charge (`pgrep`).
- Test audio : passe retenue lancée à 20 h 21, charge 2,78 (aucune compilation, `pgrep`). Une première passe, lancée à 20 h 15 machine non au repos (charge 3,83, juste après la compilation release), donnait 0 / 337 500, 0,79 / 1,95 / 6,16 ms et 44,1 Mio. Le test avec vidéo est parti à 2,62 (2,75 à la fin).
- Aucun critère n'est dépassé. Une seule passe par test : ni régression ni absence de régression n'est démontrée. En audio seul, médiane et p95 sont au-dessus de la passe de la V1.2 ; avec vidéo, en dessous. Chiffres audio côte à côte (médiane / p95 / max, pic de mémoire) : V1.1 0,81 / 1,98 / 7,10 ms, 44,0 Mio (recette V1.1, charge 9 à 14) ; V1.2 0,60 / 1,73 / 8,85 ms, 44,8 Mio (recette V1.2, charge 2,17) ; T34 0,25 / 0,46 / 4,13 ms, 44,3 Mio (HISTORIQUE, charge 4,71) ; T42 0,80 / 2,05 / 6,16 ms, 44,6 Mio (charge 2,78). La médiane de la première image avec vidéo (43 ms contre 515 ms en V1.2) vient d'une seule passe et n'est pas expliquée ; le p95 (537 ms) est proche de celui de la V1.2 (536 ms).
- `software_delay_of_the_voice_chain_stays_under_80_ms` a réussi au premier passage, sans relance.

### Essais à la main

Aucun essai à la main n'est fait : ni par T42, ni par les tâches T34 à T41. Ils sont tous dans [ESSAIS.md](ESSAIS.md) § 7 (T35 points 1 à 5, T36.1 à T36.19, T37 points 1 à 5, T38.1 à T38.6, T39.1 à T39.8, T40.1 à T40.8, T41.1 à T41.10), avec en tête le déroulé d'une seule séance. Les essais de la V1.2 (§ 1 à § 6) restent eux aussi à faire.

### Écarts et limites connus

- **Image Docker du README (T42), à changer au tag** : `README.md` cite toujours `smbpunt/disvoice-server:0.2.0-beta.3`. `release.yml` ne publie l'image qu'au push du tag `v0.3.0-beta.1`, que T42 ne crée pas ; la V1.2 avait changé cette ligne dans le commit tagué (« Version 0.2.0-beta.3 »). À changer dans le commit qui sera tagué `v0.3.0-beta.1`. D'ici là, un client 0.3 (protocole 4) reçoit `unsupported_version` de cette image.
- **Noms de tests périmés dans les recettes précédentes (T36, T39), signalé** : la recette V1.1 (F61–F64) cite `logs_tab_follows_the_growing_file`, renommé `the_hidden_logs_view_follows_the_growing_file` par T39 ; la recette V1.2 (F129) cite `input/unavailable.rs` `every_key_is_unavailable`, renommé `every_line_is_unavailable` par T36. Recettes V1.1 et V1.2 non modifiées.
- **Écarts de HISTORIQUE (T37, T39), signalé** : `a_role_announced_again_raises_nothing` et `my_own_departures_raise_nothing` sont dans `model/tests/alert_memory.rs`, pas dans `alerts.rs` ; `the_version_label_tells_windows_10_from_11` n'est pas « Windows seulement » : il tourne sous macOS avec `--features share` (réussi en T42) et dans les jobs de la CI. `personal_and_everyone_mentions_are_counted_apart` existe deux fois (`server/tests/unread.rs`, `client-core/src/state/tests.rs`).
- **Essais sans numéros (T35, T37), gardé** : leurs points sont cités « point n » ; les essais T36 sont numérotés hors d'ordre (T36.12 à T36.16 avant T36.8).
- **Mot de passe en clair sous Windows (F130, T35), gardé** : `passwords.json` est en clair ; lisible par le seul propriétaire sous macOS (`0600`), mais `client-core/src/files.rs` ne restreint les droits que sous Unix : sous Windows, les droits du fichier ne sont pas restreints (comme la clé d'identité). Essai T35 point 5.
- **Mot de passe (T35), à valider** : gardé par le seul client graphique (pas `disvoice-cli`, ni le MCP ni le bot) ; un `passwords.json` illisible est remplacé à la prochaine écriture ; une entrée d'un serveur absent de `servers.json` n'est pas nettoyée ; changé par un autre admin, l'ancien n'est refusé qu'à la reconnexion suivante.
- **`Debug` de `ServerPassword` (T35), gardé** : il montre la valeur (`crates/protocol`) ; rien ne le journalise aujourd'hui. L'enregistrement de l'empreinte au premier `welcome` attend une écriture pendant la lecture d'un événement, que le `select!` du moteur peut abandonner : antérieur à la V1.3, non corrigé.
- **Ordres et courses du vocal (T34), gardé** : `voice_left` avant `user_disconnected` n'est garanti que pour l'expulsion, le bannissement et la fin normale d'une session ; à l'arrêt du serveur, aucun `voice_left`. Écrit dans `PROTOCOL.md`. Choix à valider : propre `voice_left` (`restricted`) reçu par celui qui sort, `set_self_voice` permis à tous les rôles hors de `rights`, `@pseudo` et `@tous` dans un même message comptés en `@tous` seulement.
- **Raccourcis (T36), à valider** : écoutés seulement en vocal (ou onglets audio et « Raccourcis » ouverts) ; hors vocal, le raccourci ne fait rien alors que le bouton bascule. Ils basculent même sous une fenêtre modale. La touche de push-to-talk est prise pour tout raccourci sur la même touche. Un raccourci invalide dans `audio.json` fait rejeter tout le fichier.
- **Raccourcis, limites (T36), gardé** : un push-to-talk sur un caractère de la couche Maj (« ! ») réagit aussi sans Maj ; « Ctrl+Maj+1 » et « Ctrl+! » ne sont pas vus en conflit ; disposition changée en plein vocal relue à l'écoute suivante ; Cmd ou AltGr sur une touche hors lettres non vérifié. `dispatch2 = "=0.3.1"` ajoutée à `crates/platform` (macOS) : la disposition se lit sur le fil principal, attendu 2 s au plus ; non essayé dans l'application (T36.5, T36.14).
- **Refus d'écoute (T39), à valider** : l'onglet « Raccourcis » reprend le texte F103 (« Push-to-talk indisponible… ») même quand seuls les raccourcis micro et casque sont refusés.
- **Sons (T37), à valider** : « Casque coupé » coupe les voix dès la bascule et joue seul ; hors du vocal, deux sons presque simultanés : le second est perdu. Textes retirés : « Un admin a arrêté le partage de {pseudo} », « Vous n'êtes plus admin de ce serveur ». « Sorti du vocal », « Déplacé (départ) » et « Départ » sont proches : essai T37 point 1.
- **Icônes (T38), à valider** : micro coupé à la fois par soi et par un admin : seul le rouge s'affiche ; ma ligne montre l'état renvoyé par le serveur. `mute_button` (`views/user_panel.rs`) recopie le style de `chip` : à factoriser.
- **Curseurs (T41), à valider** : le minimum (0 %, −20 dB, −70 dBFS) n'est plus sur aucune case, il s'obtient par « − » ; « Volume des sons » passe de 20 à 10 cases ; les cases du seuil avancent de 4 dB.
- **Fenêtre du partage (T41), gardé** : sa place est écrite à la fermeture, pas pendant le glisser : quitter le client fenêtre ouverte perd les déplacements faits depuis l'ouverture. Sous Windows, une fenêtre à cheval sur deux écrans peut se rouvrir ailleurs (non vérifié).
- **Accueil (T40), à valider** : libellés des cartes (« 3 Messages non lus »…), « {n} en vocal » me compte, connecté = état reçu, retrait du serveur affiché → accueil, motif d'un serveur arrêté lu en cliquant dessus (essai T40.7).
- **À propos et export (T39), non fait** : pas de test du moteur pour l'export « en cours » (modèle seulement) ; `zip` absent du serveur, du MCP et du bot vérifié par `cargo tree` à la main, pas dans la CI ; `SOURCE_DATE_EPOCH` non lu, la date de construction est celle du dernier passage de `build.rs` (après un commit ou un changement de branche). Journal plafonné à `info` pour `tungstenite` : vérifié à la main, sans test.
- **Test sensible à la charge, gardé** : `software_delay_of_the_voice_chain_stays_under_80_ms` échoue par moments machine chargée (DECISIONS) ; il a réussi au premier passage de T42.
- **Choix « à valider par Bastien » (T34 à T41)** : tous dans [DECISIONS.md](DECISIONS.md), section « V1.3 — en cours de route » ; repris un par un, avec « Réponse : », à la fin du § 7 d'[ESSAIS.md](ESSAIS.md) (« Choix à valider (V1.3) »), aucun validé.

### Non vérifié ou non vérifiable

- **Le client graphique (GPUI) n'a jamais été lancé pendant la V1.3** : icônes, accueil, onglets « Raccourcis » et « À propos », réglages repliés, bandeau, fenêtre du partage, rappel « ouvert dans une fenêtre ». Les tests couvrent le modèle et les vues de `client-core`, pas l'affichage.
- **Windows** : la compilation et les tests sans matériel ne sont vérifiés que par la CI, qui a tourné sur les commits des tâches T34 à T41, pas sur le passage de version (non poussé au moment d'écrire) ; aucun test Windows n'est lancé localement (T36 n'a compilé que les modules d'écoute, `clippy --target x86_64-pc-windows-msvc`). Les tests de `disvoice-platform` (`--features share`, hors de `cargo test --workspace`) ont été lancés sous macOS par T42 : 105 réussis, 0 échoué, dont `the_version_label_tells_windows_10_from_11` et les tests de la couche Maj ; le code Windows de l'écoute n'est lancé que par la CI.
- Raccourcis dans un vrai jeu, sous un jeu lancé en administrateur, et la demande « Surveillance des saisies » à la première entrée en vocal (T36).
- Les 18 sons à l'oreille, en particulier « Sorti du vocal », « Déplacé (départ) » et « Départ », proches (T37 point 1).
- Le sélecteur de dossier du système, « Ouvrir le dossier », le lien GitHub ouvert dans le navigateur (T39.6, T39.7).
- La date et le commit affichés par un vrai binaire construit (`crates/client/build.rs` n'a pas de test).
- La fenêtre du partage sur un second écran, son aller-retour de taille sous macOS (déduit des sources de GPUI 0.2.2) et sous Windows (fenêtre à cheval sur deux écrans), une seule image décodée fenêtre ouverte (T41.5, T41.8, T41.9).
- Le journal plafonné à `info` pour `tungstenite` (en `trace`, la trame `auth`, qui porte le mot de passe, n'est plus écrite) : vérifié à la main par l'agent de T39, sans test.
- Image Docker du serveur : non mesurée en T42 : le démon Docker ne répondait pas (`docker info` : socket absente). Aucune dépendance n'a été ajoutée au serveur en V1.3 (`git diff v0.2.0-beta.3` : `crates/server/Cargo.toml` inchangé).
- Mémoire et démarrage du client graphique : non remesurés en V1.3 (le client n'a pas été lancé) ; derniers chiffres : recette V1.2.

## Recette V1.4

Passe T53, le 09/12/2026 sur macOS 27.2.1 (Apple M3 Pro), `main` à `8a7cf69` plus le passage de version (`0.4.0-beta.1`) et des retouches de la recette : la décision « micro et casque en bas des canaux hors appel » (F180) passe de la vue de `crates/client` au champ `ServerView.mute_in_panel` de `client-core`, avec deux tests du modèle ; trois tests du modèle ajoutés pour F167 et F169 (`the_greeting_uses_the_first_server_nickname`, `see_all_opens_the_servers_tab`, `add_a_server_from_home_opens_the_form`) ; `full_ties_keep_the_bar_order` devient `full_ties_keep_the_list_order`. Le serveur, `crates/protocol`, le `Dockerfile` et `docker-compose.yml` n'ont pas changé depuis le tag `v0.3.0-beta.1` (`git diff v0.3.0-beta.1 main` vide sur ces chemins) : les tests de charge et les messages du protocole 4 ne sont pas repassés, leurs chiffres sont ceux de la recette V1.3. Emplacements de tests nouveaux : `client-core/src/i18n/tests.rs`, `client-core/src/app/{home,library,backdrop}/`, `client-core/src/app/model/tests/` (`navigation.rs`, `interface.rs`, `home*.rs`, `library*.rs`, `call*.rs`, `share_call.rs`, `share_back.rs`, `share_cover.rs`), `client-core/tests/f156_style.rs` et `f187_texts.rs`, `crates/client/src/` (`theme/tests.rs`, `fonts.rs`, `icons.rs`).

Rien de ce qui demande un écran, un clic, une autorisation du système, une oreille ou Windows n'est vérifié ici : le client graphique n'a pas été lancé pendant la V1.4. Ces essais sont dans [ESSAIS.md](ESSAIS.md) § 8, cités par leur numéro.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le code (vérifié par `grep -rn "fn <nom>"`). « Modèle » = `app/model/tests/` ; « moteur » = `app/runtime/tests/` (moteur complet contre un vrai serveur). Chemins relatifs à `crates/client-core/src/` sauf mention. Aucun essai à la main n'est fait.

| Exigence | Tests | À la main (non fait) |
| --- | --- | --- |
| F156 un seul thème, clair et sombre ; aucune valeur de style dans une vue | `client-core/tests/f156_style.rs` `views_take_their_style_from_the_theme` (lit tout `crates/client/src` hors `theme/`) et ses tests de l'analyseur (`colours_lengths_and_weights_are_found`, `size_shortcuts_are_found`, `only_the_marked_item_is_skipped`…) ; `client/src/theme/tests.rs` `light_and_dark_differ_but_share_their_metrics`, `every_text_pair_is_readable`, `hovered_states_stay_readable`, `contrast_matches_known_values`. Rendu de chaque écran : à la main | T47.1, T47.10 |
| F157 fond, deux taches, grain 0,22, rien au repos | `app/backdrop/blobs.rs` `blobs_sit_where_the_mockup_puts_them`, `blob_centres_have_the_mockup_colours`, `blob_edges_are_transparent`, `content_is_inset_by_half_a_texel` ; `app/backdrop/grain.rs` `grain_matches_the_mockup`, `tile_repeats_without_seam`, `grain_depends_on_the_scale_only`, `tiles_start_on_whole_screen_pixels_and_touch` ; `client/src/theme/tests.rs` `each_theme_has_its_background`. « Rien au repos » : mesuré sur le prototype T43 seulement, pas dans le client | T43.1 à T43.5, T47.6 à T47.9 |
| F158 panneaux translucides, titres en deux tons | `client/src/theme/tests.rs` `panels_are_translucent_in_both_themes`. Le second ton des titres est assemblé dans la vue (`widgets::two_tone`), sans test : vu à la main, comme la bordure, l'arrondi et le rendu | T47.1, T49.2 |
| F159 Geist embarquée (400, 500, 600, 700), licence | `client/src/fonts.rs` `embedded_files_are_the_three_geist_weights` (400, 500, 600). **La graisse 700 n'est pas embarquée** (DECISIONS, T47, à valider) ; licence `assets/fonts/OFL.txt` et ligne du README : relues | T47.5 |
| F160 accent corail ; initiales et teinte fixe par nom | `client/src/theme/tests.rs` `the_accent_is_coral_in_both_themes` ; `app/monogram.rs` `a_name_always_gets_the_same_tint`, `tints_are_spread_over_the_five`, `initials_of_one_and_two_words`, `initials_of_empty_accented_emoji_and_spaced_names` | T47.11 |
| F161 « Thème » : Système, Clair, Sombre ; tout de suite, gardé | `app/interface_prefs.rs` `the_theme_follows_the_choice_then_the_system`, `choices_survive_a_restart`, `a_damaged_file_is_tolerated` ; modèle `interface.rs` `the_appearance_tab_shows_both_choices` ; moteur `interface.rs` `language_and_theme_survive_a_restart` ; `client/src/theme/tests.rs` `the_appearance_picks_the_theme`. Application à toutes les fenêtres ouvertes (`theme::apply`) : pas de test | T44.2, T44.3, T47.2 |
| F162 « Système » suit le système, même client ouvert | modèle `interface.rs` `the_theme_follows_the_system_until_chosen`, `the_first_view_uses_the_launch_appearance`. Lecture de l'apparence par GPUI (`observe_window_appearance`) : pas de test | T44.4, T47.3, T47.4 |
| F163 icône de l'application (macOS, Windows) et logo dans le client | `client/src/icons.rs` `every_embedded_icon_loads_from_the_binary` (logo `bars.svg` et `dot.svg`) ; job de CI `client-windows` (`ci.yml` : icône 1 et manifeste dans `disvoice.exe`, réussi sur `main` à T51 et à T52, `8a7cf69`) ; `scripts/bundle-macos.sh` copie l'icône (vérifié par T46, sans test). Aucun test `cargo` de l'icône elle-même | T46.1 à T46.5, T48.1 |
| F164 barre du haut, deux onglets, ouverture sur l'accueil | modèle `navigation.rs` `the_client_opens_on_home`, `each_tab_shows_its_screen` ; `home_limits.rs` `home_and_cards_wait_for_a_modal` | T48.1, T48.2 |
| F165 un serveur seul, « ← Accueil », serveur hors ligne | modèle `navigation.rs` `a_server_is_opened_then_left` ; `home.rs` `back_to_home_opens_home` | T48.2, T48.3 |
| F166 barre d'appel sur tous les écrans en vocal sauf réglages ; « salon / serveur » ramène à l'appel | modèle `navigation.rs` `the_call_bar_is_on_every_screen_in_voice`, `the_call_place_returns_to_the_call`, `the_call_place_waits_for_a_modal`, `the_call_bar_follows_the_one_voice_channel`, `removing_the_voice_server_drops_the_call_bar` ; `home_limits.rs` `voice_stays_at_hand_on_home` | T48.4, T48.5, T48.9 |
| F167 bonjour et dernière visite | `app/home/visit.rs` `the_last_visit_reads_as_a_day_and_an_hour`, `days_follow_the_calendar_of_the_zone`, `midnight_and_noon_read_well` ; modèle `home_calm.rs` `greeting_and_last_visit` (titre et phrase de la dernière visite, un serveur), `the_greeting_uses_the_first_server_nickname` (deux serveurs, pseudo du premier de la liste) ; moteur `interface.rs` `the_last_visit_is_written_at_launch_and_at_closing`, `the_relaunch_tells_the_previous_visit`, `a_failed_visit_write_keeps_the_launch_notice`. « Bienvenue. » sans serveur : pas de test, essai T49.10 seulement. Écriture à la vraie fermeture (bornée à 100 ms par GPUI) : à la main | T49.1, T49.2, T49.10 |
| F168 bande de cinq chiffres, serveurs joignables seulement | `app/home/tests.rs` `summary_adds_up_connected_servers_only`, `unreachable_servers_never_count_in_the_figures` ; modèle `home.rs` `unreachable_servers_are_left_out_of_the_figures`, `personal_mentions_are_highlighted_when_there_are_some` | T49.2, T49.8 |
| F169 cartes « Vos serveurs » de l'accueil, « Rejoindre » | modèle `home.rs` `cards_are_ranked_and_show_their_figures`, `mention_pills_keep_the_total`, `join_from_a_card_opens_the_server_and_joins` ; `home_clicks.rs` `joining_from_home_marks_no_text_channel_read`, `a_server_without_unread_opens_on_its_remembered_channel` ; `home_limits.rs` `home_shows_five_cards_at_most`, `see_all_opens_the_servers_tab` (« Tout voir et ranger »), `add_a_server_from_home_opens_the_form` (« Ajouter un serveur ») ; moteur `home.rs` `join_from_home_joins_the_room`. Le lien entre ces boutons et leur intention est dans la vue : vu à la main | T49.2, T49.4, T50.11 |
| F170 « On parle de vous » | `app/home/mentions.rs` `entries_are_sorted_by_personal_then_everyone`, `three_entries_then_the_rest_on_demand` ; `state/chat.rs` `the_last_mention_is_known_only_for_this_session` ; modèle `home_mentions.rs` `entries_are_sorted_and_folded`, `a_live_mention_shows_its_text_and_opens_its_channel` ; `home_clicks.rs` `a_mention_entry_marks_only_its_channel_read`, `removing_the_shown_server_folds_the_mentions` ; moteur `home.rs` `a_live_mention_appears_then_goes_once_read` | T49.5, T49.6 |
| F171 accueil calme, « En direct », pastilles | `app/home/tests.rs` `calm_threshold_is_ten_unread_and_no_mention`, `everything_at_zero_is_calm` ; `app/home/live.rs` `live_rooms_are_sorted_by_crowd`, `names_end_with_and_n_others` ; modèle `home_calm.rs` `calm_until_ten_unread_without_mention`, `an_unreachable_server_does_not_break_the_calm`, `live_rooms_come_first_and_others_shrink_to_chips`, `a_live_room_opens_or_joins` ; `home_limits.rs` `see_all_opens_the_servers_tab` (« Voir tous vos serveurs ») ; moteur `home.rs` `join_from_home_joins_the_room` | T49.3, T49.4, T49.7, T50.11 |
| F172 accueil sans serveur | modèle `home.rs` `home_without_server_invites_to_add_one` | T48.11, T49.10 |
| F173 onglet « Vos serveurs » : sections, phrase de résumé | modèle `library.rs` `every_server_has_a_card` ; `app/view/library.rs` `summary_line` | T50.1 |
| F174 carte : initiales, nom, non-lus, état, « en vocal », étoile ; clic | `app/view/library.rs` `card_lines` ; modèle `library.rs` `a_card_opens_its_server` | T50.1 |
| F175 favoris | `app/library/tests/mod.rs` `a_favorite_stays_in_its_folder` ; modèle `library.rs` `the_star_toggles_a_favorite` | T50.2 |
| F176 dossiers : créer, renommer, couleur, replier, supprimer | `app/library/tests/mod.rs` `folder_names_are_checked`, `folders_are_created_renamed_colored_collapsed_and_deleted`, `a_server_is_in_one_folder_at_most` ; modèle `library.rs` `a_new_folder_opens_in_rename`, `the_folder_menu_and_deletion` ; `library_edit.rs` `color_and_collapse_are_saved`, `escape_closes_the_menu_before_the_rename`, `leaving_the_tab_ends_the_rename`, `a_modal_or_another_rename_ends_the_rename` | T50.3, T50.4, T50.8, T50.9 |
| F177 tri « Activité », « Nom », « Ordre manuel » | `app/library/tests/sort.rs` `activity_puts_mentions_first_and_offline_servers_last`, `activity_ties_fall_back_to_the_name_then_the_list`, `name_sorts_alphabetically`, `manual_order_follows_the_list_then_the_drops`, `the_sort_applies_in_each_section` | T50.7 |
| F178 glisser-déposer | `app/library/tests/mod.rs` `the_drop_zone_creates_a_folder`, `dropping_on_a_card_outside_manual_order_only_files_it`, `dropping_on_a_card_in_manual_order_places_it_before`, `a_server_is_in_one_folder_at_most` ; `app/library/tests/drops.rs` `dropping_on_the_next_card_changes_nothing`, `dropping_on_a_deleted_or_collapsed_folder`, `dropping_on_a_favorite_or_a_vanished_folder_card_does_nothing`. Le geste à la souris (GPUI `on_drag`, `on_drop`) : pas de test | T50.5, T50.6 |
| F179 `library.json`, lu avec tolérance, rien vers un serveur | `app/library/tests/file.rs` `the_library_survives_a_restart`, `a_broken_file_gives_an_empty_library`, `a_broken_file_is_kept_aside`, `damaged_entries_are_skipped`, `duplicates_in_the_manual_order_are_dropped` ; `app/library/tests/mod.rs` `removed_and_added_servers` ; modèle `library.rs` `a_removed_server_leaves_the_library` ; moteur `library.rs` `the_library_survives_a_restart`, `a_failed_save_shows_a_notice` ; `i18n/tests.rs` `library_errors_are_translated`. « Rien vers un serveur » : vrai par construction (`Library` n'a aucune commande vers le réseau, seulement l'écriture du fichier), sans test propre | T50.2, T50.6, T50.10 |
| F180 panneau des salons | modèle `call.rs` `the_channel_panel_keeps_categories_and_counts_voice`, `an_empty_voice_channel_shows_no_count`, `the_server_menu_and_user_card_stay_reachable_from_the_call`, `out_of_call_mic_and_headset_are_in_the_channel_panel`, `in_call_mic_and_headset_move_to_the_call_bar` (`ServerView.mute_in_panel`, lu par `views/user_panel.rs`) ; `home.rs` `back_to_home_opens_home` (« ← Accueil ») ; `chat.rs` `channels_are_grouped_by_category_with_voice_participants` (catégories, non-lus d'un salon, participants d'un salon vocal en direct) ; `mentions.rs` `mention_badge_is_distinct_from_the_unread_counter` (mentions d'un salon) ; `voice.rs` `one_voice_channel_across_servers` (salon vocal où je suis marqué), `who_is_speaking` ; `voice_icons.rs` `participant_icons_follow_each_case_live`, `participant_icons_are_shown_on_arrival` (pictogrammes des participants). Sans test, vus à la main seulement : le rendu de la mise en avant, l'anneau corail dans le panneau, l'engrenage « Réglages » en bas | T51.1, T51.2, T51.8, T51.9, T51.11 |
| F181 vue d'appel : avatars, anneau, un état sous le nom, fiche au clic | `app/view/call.rs` `each_presence_alone_gives_its_status`, `the_higher_status_wins`, `each_neighbouring_pair_shows_the_stronger`, `admin_mute_hides_everything_else`, `each_status_has_its_tone` ; modèle `call.rs` `the_joined_voice_channel_shows_the_call`, `each_avatar_shows_one_live_status`, `a_sharer_is_sharing_their_screen` ; moteur `call.rs` `the_call_view_shows_who_speaks_and_who_is_muted` | T51.2 |
| F182 barre d'appel : volume des voix, micro, casque, partage, « Quitter » | modèle `navigation.rs` `the_voice_volume_scales_every_voice`, `the_voice_volume_holds_without_the_voice_roster`, `the_voice_volume_is_saved` ; `app/audio_prefs/tests.rs` `the_voice_volume_is_kept_after_a_relaunch` ; `app/sliders.rs` `cells_map_to_bounded_values`. Les boutons de la barre reprennent ceux de la V1.3 (F139) : leur présence dans la barre ne se voit qu'à l'écran | T48.6, T48.7, T48.8 |
| F183 membres en ligne | modèle `call.rs` `online_members_say_where_they_talk`, `members_are_sorted_and_open_their_card` ; `share_call.rs` `watching_puts_the_share_in_place_of_the_avatars` (la colonne reste pendant un partage) | T51.7 |
| F184 chat pendant l'appel | modèle `call.rs` `a_text_chat_keeps_the_call_and_the_voice_channel_brings_it_back`, `the_voice_chat_opens_from_the_call_and_is_read_only_then`, `the_pane_is_kept_per_server` ; `navigation.rs` `the_call_place_returns_to_the_call` ; `call_follow.rs` (onze tests : sortie du vocal, refus, sortie ou déplacement par un admin, vocal ailleurs, expulsion puis reconnexion, `joining_keeps_the_voice_chat_unread`…) | T51.3 à T51.6 |
| F185 partage regardé au centre de la vue d'appel | modèle `share_call.rs` `watching_puts_the_share_in_place_of_the_avatars`, `watching_from_the_voice_chat_shows_the_call_view`, `opening_a_chat_keeps_the_share`, `the_voice_chat_then_back_keeps_the_share`, `the_home_screen_keeps_the_share`, `the_share_ending_gives_the_avatars_back`, `the_sharer_leaving_gives_the_avatars_back`, `leaving_voice_while_watching_ends_it`, `a_move_by_an_admin_ends_the_share`, `another_share_replaces_the_first_in_the_call_view`, `a_popup_covers_the_picture`, `stopping_watching_from_the_call_view`, `the_call_bar_leaves_a_share_in_its_window_to_the_reminder` ; `share_back.rs` (sept tests, dont `a_refused_watch_leaves_the_call_view_with_its_avatars`) ; `share_cover.rs` `every_popup_covers_the_picture`, `the_source_picker_covers_the_picture`. Image à sa place, coût par image : pas de test | T52.1 à T52.11 |
| F186 « Langue » : Système, Français, English ; tout de suite, gardé | `i18n/tests.rs` `the_system_language_is_french_or_english`, `the_choice_wins_over_the_system` ; modèle `interface.rs` `the_language_follows_the_system_until_chosen`, `switching_language_changes_the_view_without_restart` ; moteur `interface.rs` `language_and_theme_survive_a_restart`, `the_launch_notice_uses_the_system_language` | T44.1, T44.2, T44.3 |
| F187 tout texte vient des catalogues | `client-core/tests/f187_texts.rs` `interface_texts_come_from_the_catalogs`, `cfg_test_skips_only_what_it_marks`, `exemptions_hold_only_at_their_position`, `lowercase_words_are_found_where_they_are_shown` ; `i18n/tests.rs` `common_words_are_translated_once`, `view_texts_take_their_parameters_in_both_languages`, `long_texts_keep_their_words`, `a_listed_screen_is_named_in_both_languages`, `a_kept_message_is_shown_in_the_displayed_language` ; modèle `interface.rs` `switching_language_changes_the_view_without_restart`. Clé absente d'une langue : `match` exhaustif, refusé à la compilation. Qualité de l'anglais : à la main | T44.7, T45.1 à T45.5 |
| F188 codes et erreurs traduits ; nombres, pluriels, dates | `i18n/tests.rs` `a_server_code_is_translated`, `plurals_follow_the_language`, `dates_and_times_follow_the_language`, `percentages_follow_the_language`, `a_client_error_is_translated`, `audio_settings_errors_are_translated`, `interface_settings_errors_are_translated`, `server_list_errors_are_translated`, `known_servers_errors_are_translated`, `sharing_errors_are_translated`, `out_of_range_settings_are_named`, `an_unusable_address_is_explained`, `a_refused_admin_request_is_named` ; modèle `interface.rs` `model_messages_use_the_displayed_language` ; `app/form.rs` `messages_follow_the_language` ; `app/composer.rs` `the_error_follows_the_language` ; `app/sliders.rs` `values_follow_the_language` ; `app/time.rs` `formats_follow_the_language` | T44.5, T49.9 |
| F189 bot, MCP, `disvoice-cli`, journaux, export : pas traduits | `admin_tools/tests.rs` `tools_stay_in_french_when_the_client_is_in_english` (les outils d'administration du MCP et du bot, appelés avec un client en anglais). Les messages que le bot écrit dans le chat : en français par construction (le bot n'appelle pas les catalogues), sans test propre ; `app/debug_export/tests.rs` `the_summary_describes_build_system_audio_and_servers` (le résumé est écrit en `Lang::Fr`, fixé dans `debug_export.rs`). Journaux et `disvoice-cli` : aucune langue par construction (ils n'appellent pas les catalogues), sans test | T44.6 |
| F05 (modifiée) plus de barre des serveurs ; « Vos serveurs » | modèle `library.rs` `every_server_has_a_card`, `navigation.rs` `each_tab_shows_its_screen` (`views/sidebar.rs` supprimé par T48) | T48.2, T50.1 |
| F61 (étendue) onglet « Apparence » entre « Raccourcis » et « Identité » | modèle `about.rs` `the_tabs_come_in_the_spec_order`, `interface.rs` `the_appearance_tab_shows_both_choices` ; `app/panels/mod.rs` `each_tab_accepts_its_own_actions` | T44.2 |
| F120, F123, F154 (modifiées) partage dans la vue d'appel ; « Ramener » y revient | modèle `share_window.rs` `opening_the_window_moves_the_share_out_of_the_call_view`, `bringing_back_puts_the_share_in_the_call_view`, `closing_the_window_by_the_system_brings_the_share_back`, `fullscreen_from_the_call_view_returns_to_it`, `a_window_closed_behind_the_fullscreen_leaves_the_call_view`, `the_next_share_opens_in_the_call_view` ; `share_back.rs` `bringing_back_from_home_shows_the_call_view`, `bringing_back_from_a_chat_shows_the_call_view`, `bringing_back_from_another_server_shows_the_call_view` ; `share_watch.rs` `one_share_is_watched_at_a_time`, `the_share_volume_is_saved` (inchangés) | T52.1, T52.7, T52.8 |
| F150 (modifiée) accueil par l'onglet « Accueil » | modèle `navigation.rs` `the_client_opens_on_home`, `each_tab_shows_its_screen` ; `home.rs` `the_client_opens_on_home`, `back_to_home_opens_home` | T48.1 |
| F151 (modifiée) bande de chiffres, accueil calme, ligne des injoignables | voir F168 et F171 ; `app/home/tests.rs` `everything_at_zero_is_calm` | T49.3, T49.8 |
| F153 (modifiée) cartes de F169, ordre de `servers.json` | `app/home/tests.rs` `cards_rank_personal_then_everyone_then_unread`, `full_ties_keep_the_list_order`, `cards_need_an_unread_message_and_stop_at_five`, `best_channel_ranks_like_the_cards`, `best_channel_ties_go_to_the_first_in_the_list` ; modèle `home.rs` `a_card_opens_the_most_active_channel`, `a_card_breaks_channel_ties_by_list_order` | T49.2 |
| Rôles V1.4 (aucun droit nouveau) | `crates/server` inchangé depuis `v0.3.0-beta.1` ; `server/src/rights/tests.rs` `roles_table` (inchangé) | — |

Toutes les exigences F156 à F189 et les exigences modifiées ont au moins un test. Ne sont prouvés qu'à la main (ou par relecture) : tout le rendu (thèmes, police, fond, icône, barre du haut, accueil, « Vos serveurs », vue d'appel, image du partage), l'application du thème aux fenêtres ouvertes et le suivi du thème du système (F161, F162), le glisser-déposer à la souris (F178), la qualité de l'anglais (F187), Windows en entier.

### Mesures

| Mesure | Cible | V1.3 (T42) | V1.4 (T53) |
| --- | --- | --- | --- |
| Tests de charge, audio et vidéo | voir recette V1.3 | voir recette V1.3 | **non repassés** : serveur et protocole inchangés depuis `v0.3.0-beta.1` |
| Image Docker du serveur | < 50 Mo | non mesuré | **non mesuré** (serveur inchangé) |
| Mémoire et démarrage du client graphique, fond et police compris | < 150 Mo, < 2 s | non mesuré | **non mesuré** (client non lancé en V1.4) ; à relever pendant la séance d'essais ([ESSAIS.md](ESSAIS.md) § 8, « Mesures du client ») |
| Calcul du fond dans le client (taches, grain) | < 100 ms, hors du fil de l'interface | — | **non mesuré** ; prototype T43 : 6,9 ms (piste B, 1440×900, [DECISIONS.md](DECISIONS.md)) |
| `cargo test --workspace --no-fail-fast` | tout réussi | 1 264 réussis, 0 échoué, 1 ignoré | **1 473 réussis, 0 échoué, 1 ignoré** (58 lignes « test result ») ; charge 1,94 avant, 2,15 après ; `software_delay_of_the_voice_chain_stays_under_80_ms` réussi au premier passage |

### Essais à la main

Aucun essai à la main n'est fait : ni par T53, ni par les tâches T43 à T52. Ils sont tous dans [ESSAIS.md](ESSAIS.md) § 8 (T43.1 à T43.5, T44.1 à T44.7, T45.1 à T45.5, T46.1 à T46.5, T47.1 à T47.11, T48.1 à T48.11, T49.1 à T49.10, T50.1 à T50.11, T51.1 à T51.11, T52.1 à T52.11), avec en tête le déroulé d'une seule séance et le tableau des mesures du client à relever. Les essais des § 1 à § 7 restent eux aussi à faire.

### Écarts et limites connus

- **Image Docker du README (T53)** : `0.2.0-beta.3` devient `0.3.0-beta.1`, publiée au tag `v0.3.0-beta.1` (pré-version GitHub et image présentes) ; le serveur n'a pas changé depuis, un client 0.4 s'y connecte. L'image `0.4.0-beta.1` n'existera qu'au push du tag `v0.4.0-beta.1`, que T53 ne crée pas.
- **Noms de tests périmés dans la recette V1.3 (T48, T49, T52), signalé** : `the_home_icon_opens_home` (retiré par T48) ; `all_read_shows_no_card`, `everything_at_zero_is_all_read` (devenu `everything_at_zero_is_calm`), `a_card_with_nothing_left_opens_like_the_bar`, `home_counts_mentions_apart_and_follows_reading` (devenu `a_live_mention_appears_then_goes_once_read`), `a_card_tells_who_is_in_voice` (devenu `join_from_home_joins_the_room`) (T49) ; `opening_the_window_moves_the_share_out_of_the_panel`, `bringing_back_keeps_watching_in_the_panel`, `fullscreen_from_the_panel_returns_to_the_panel`, `a_window_closed_behind_the_fullscreen_leaves_the_panel` (renommés « call view » par T52) ; `full_ties_keep_the_bar_order` (devenu `full_ties_keep_the_list_order`, T53). Recette V1.3 non modifiée.
- **Écart de HISTORIQUE (T52), signalé** : `share_cover.rs` et `share_back.rs` sont dans `app/model/tests/`, pas dans `client-core/tests/`.
- **Test des textes en dur (T45), gardé** : il ne lit que `crates/client/src` et `client-core/src/app` ; `#[error]` est exempté partout (DECISIONS, « T45, test des textes en dur »).
- **Thème appliqué aux fenêtres (T47), non testé** : `theme::apply` n'a pas de test (pas de contexte de test GPUI sans `test-support`).
- **Coût par image du partage (T52), non mesuré** : seuls `VideoSurface`, `ShareViewer` et `Shell` se redessineraient, d'après la lecture de GPUI 0.2.2 ; essai T52.3.
- **Choix « à valider par Bastien » (cadrage, T44 à T52)** : tous dans [DECISIONS.md](DECISIONS.md), sections « V1.4 — choix du cadrage » et « V1.4 — en cours de route » ; repris à la fin du § 8 d'[ESSAIS.md](ESSAIS.md) (« Choix à valider (V1.4) »), aucun validé.

### Non vérifié ou non vérifiable

- **Le client graphique (GPUI) n'a jamais été lancé pendant la V1.4** : thèmes, police, fond, icône, barre du haut, accueil, « Vos serveurs », vue d'appel, barre d'appel, image du partage au centre, anglais à l'écran. Les tests couvrent le modèle et les vues de `client-core`, les valeurs du thème, du fond et des polices, pas l'affichage.
- **Windows** : compilation, icône dans l'exe et tests sans matériel vérifiés par la CI seulement (réussie sur `main` à T51 et à T52, `8a7cf69` ; rien pour T53, pas encore commité) ; aucun essai sur un vrai poste.
- Mémoire et démarrage du client avec le fond et la police, temps de calcul du fond, processeur pendant un partage regardé : non mesurés ([ESSAIS.md](ESSAIS.md) § 8, « Mesures du client »).

## Recette V1.5

Passe T70, le 10/12/2026 sur macOS 27.2.1 (Apple M3 Pro, 11 cœurs, 18 Go), `main` à `8d857ce` plus le passage de version (`0.5.0-beta.1`), des tests ajoutés pendant la recette (liste plus bas), des commentaires de `crates/protocol` et `crates/server` alignés sur le code (« juste après l'`ack` », `ErrorCode::Forbidden`) et un seul changement de comportement : l'écart F193 trouvé par la relecture est corrigé (spoiler masqué dans les extraits, voir plus bas). Le client graphique n'a pas été lancé : la mémoire du client est « non mesuré », et tout ce qui demande un écran, un clic, une oreille ou Windows est dans [ESSAIS.md](ESSAIS.md) § 9, cité par son numéro.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le code (vérifié par `grep -rn "fn <nom>"`, script dans la sortie de T70). Chemins relatifs à `crates/`. « Modèle » = `client-core/src/app/model/tests/` ; « moteur » = `client-core/src/app/runtime/tests/` (moteur complet contre un vrai serveur) ; `server/tests/` = vrai serveur sur des ports libres. Les tests du stockage du serveur (`server/src/chat/store/tests/`) existent en deux variantes, `_in_memory` et `_in_sqlite` : une seule est citée. Tous ces tests ont réussi au passage de T70 (« Résultats » plus bas). Aucun essai à la main n'est fait.

| Exigence | Tests | À la main (non fait) |
| --- | --- | --- |
| F190 mise en forme dans une ligne | `text/tests/formatting.rs` `bold`, `italic`, `strike`, `spoiler`, `inline_code_keeps_signs_as_written`, `all_styles_combine`, `bold_inside_italic`, `spoiler_inside_bold`, `styles_inside_a_spoiler`, `triple_star_is_bold_and_italic`, `crossing_signs_keep_the_inner_pair`, `signs_next_to_blanks_do_nothing`, `signs_inside_a_word_still_format`, `formatting_does_not_cross_a_line_break` ; `text/tests/nesting.rs` (12 tests, dont `italic_glued_inside_bold`, `lone_star_inside_bold_stays_a_star`) ; `client-core/src/app/view/rich/tests.rs` `inline_formats_are_distinct` ; modèle `formatting.rs` `every_format_reaches_the_message_view` ; moteur `formatting.rs` `formatting_is_shown_revealed_and_switched_live` | T56.1, T61.1 |
| F191 blocs | `text/tests/formatting.rs` `code_block`, `empty_code_block`, `quote_lines_form_one_block`, `bullet_list`, `numbered_list_keeps_written_numbers`, `different_neighbour_blocks_stay_apart`, `line_signs_need_their_space_and_the_line_start`, `blocks_do_not_nest` ; `client-core/src/app/view/rich/tests.rs` `blocks_are_distinct` | T56.1, T61.1 |
| F192 code tel quel, sans lien ni mention, mot de langage caché | `text/tests/formatting.rs` `inline_code_keeps_signs_as_written`, `language_word_is_not_shown`, `opening_line_with_two_words_is_not_a_fence`, `code_ranges_cover_inline_code_and_blocks` ; `text/tests/links.rs` `link_in_code_is_not_a_link` ; `client-core/src/app/view/rich/tests.rs` `a_mention_in_code_is_not_highlighted` ; `client/src/fonts.rs` `italic_and_mono_files_are_the_expected_faces`. Police à chasse fixe et fond : rendu | T56.2, T61.1 |
| F193 spoiler révélé chez moi seulement ; extraits | modèle `formatting.rs` `a_revealed_spoiler_is_forgotten` ; `client-core/src/app/model/bodies.rs` `revealed_spoilers_are_forgotten`, `spoilers_are_counted_in_every_block` ; `client-core/src/app/view/rich/tests.rs` `one_spoiler_out_of_two_is_revealed`, `a_link_in_a_hidden_spoiler_does_not_open`, `the_mask_keeps_blanks_only` ; `text/tests/excerpt.rs` `signs_are_removed`, `line_breaks_become_spaces`, `code_block_without_its_language_word`, `list_and_quote_lose_their_signs_but_numbers_stay`, `spoiler_stays_hidden`, `links_and_mentions_are_plain_text` ; `text/tests/properties.rs` `excerpt_segments_are_never_empty_nor_multiline` ; `client-core/src/app/view/excerpt.rs` `a_spoiler_reaches_the_view_masked`, `a_found_word_in_a_spoiler_stays_masked` (chemin commun des quatre extraits, ajoutés par T70) ; modèle `pins.rs` `excerpts_hide_spoilers`, modèle `replies.rs` `the_quote_shows_an_excerpt_and_jumps`, modèle `search_events.rs` `a_word_in_a_spoiler_is_not_highlighted`, modèle `reply_counts.rs` `the_home_mention_text_is_an_excerpt_with_hidden_spoilers` (un emoji dans le spoiler, masqué en `x` comme dans le fil). Coupe « à la place disponible » : rendu | T61.3, T67.3, T68.2, T69.6, T70.1 |
| F194 aucun texte refusé, analyse pure | `text/tests/formatting.rs` `sign_without_its_pair_is_text`, `unclosed_code_block_is_ordinary_text`, `code_ranges_ignore_unclosed_code` ; `text/tests/properties.rs` `parse_and_excerpts_never_panic`, `parse_long_runs_of_signs`, `plain_rebuilds_the_original_text` ; `text/tests/parse_properties.rs` `parse_only_drops_signs_line_prefixes_and_language_words`, `long_random_messages_parse_quickly` | — |
| F195 barre d'outils | `client-core/src/app/composer/format/tests.rs` `each_button_on_a_selection_then_again`, `each_button_without_a_selection_then_again`, `a_selection_over_several_lines_for_each_button`, `a_selection_bordered_by_blanks`, `a_selection_partly_formatted`, `a_cursor_between_an_empty_pair`, `a_button_that_would_exceed_2000_characters`, `an_invalid_selection_does_nothing`, `the_cursor_after_each_operation`, `the_parser_reads_what_each_button_writes` ; `client-core/src/app/composer/format/tests/reading.rs` (4 tests) ; modèle `formatting.rs` `the_toolbar_formats_the_draft`, `the_toolbar_works_while_editing_a_message` | T63.5, T63.9 |
| F196 ⌘B / ⌘I | `client/src/keys.rs` `shortcuts_give_the_buttons_of_the_toolbar`, `the_multiline_field_has_its_own_keys` ; modèle `formatting.rs` `no_toolbar_nor_shortcut_without_formatting`. Passage du raccourci à la sélection dans GPUI : sans test | T63.6 |
| F197 saisie à plusieurs lignes, collage nettoyé, 8 lignes | `client-core/src/app/text_field/tests.rs` `a_paste_is_cleaned_in_a_multiline_field`, `the_limit_counts_kept_line_breaks`, `a_line_break_is_one_character`, `home_and_end_stay_on_the_line_of_the_cursor` ; modèle `formatting.rs` `enter_sends_a_draft_of_several_lines` ; `client-core/src/app/composer/tests.rs` `an_edited_message_with_carriage_returns_is_cleaned` ; `client/src/text_input/multiline.rs` `newline_inserts_a_line_break`, `the_field_grows_up_to_eight_lines`, `scrolling_follows_the_cursor` ; `client/src/text_input/rows.rs` `arrows_keep_the_column` | T63.1 à T63.4, T56.3 |
| F198 mentions inactives dans le code | `server/src/chat/mentions.rs` `mentions_in_code_are_inactive` ; `server/tests/mentions.rs` `mentions_in_code_mention_nobody_whatever_the_formatting` ; `client-core/src/app/view/rich/tests.rs` `a_mention_in_code_is_not_highlighted`, `a_mention_in_raw_code_is_not_highlighted`, `a_mention_in_a_raw_code_block_is_not_highlighted` ; `client-core/src/app/model/bodies.rs` `raw_code_ranges_are_kept_without_formatting` | T61.8 |
| F199 réglage par canal, texte ou vocal, activé par défaut | `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused`, `formatting_follows_between_the_file_and_the_clients`, **`new_text_and_voice_channels_start_enabled_and_voice_switches_too`** (ajouté par T70) ; `server/src/layout/plan/tests.rs` `formatting_is_saved_on_the_channel` ; `server/src/storage/migrations/tests_0005.rs` `migration_0005_on_a_populated_v1_4_database` ; modèle `formatting.rs` `an_admin_switches_the_channel_formatting`, `the_channel_setting_switches_without_reloading` ; `client-core/src/app/panels/admin/tests.rs` `channel_settings_toggle` ; moteur `formatting.rs` `formatting_is_shown_revealed_and_switched_live` | T61.5 |
| F200 canal sans mise en forme | modèle `formatting.rs` `no_toolbar_nor_shortcut_without_formatting`, `the_channel_setting_switches_without_reloading` ; `client-core/src/app/view/rich/tests.rs` `a_disabled_channel_shows_the_raw_text` ; `text/tests/links.rs` `address_is_a_link_in_both_modes` ; `text/tests/excerpt.rs` `channel_without_formatting_keeps_every_sign` ; modèle `pins.rs` `excerpts_hide_spoilers` ; `client/src/chat_list/tests.rs` `a_formatting_switch_keeps_the_reading_place`. Bouton emoji présent sans mise en forme : sans test (rendu) | T61.5, T61.6, T63.8, T66.7 |
| F201 adresses `http` et `https` | `text/tests/links.rs` `http_is_a_link_too`, `other_addresses_stay_text`, `final_punctuation_is_not_part_of_the_link`, `glued_formatting_signs_are_not_part_of_the_link`, `glued_signs_without_formatting_give_the_same_link`, `address_is_a_link_in_both_modes` ; `text/src/links.rs` `address_runs_to_the_first_blank`, `scheme_inside_a_word_is_not_a_link`, `scheme_alone_is_not_a_link`, `balanced_parenthesis_is_kept`, `scheme_ignores_ascii_case`. Ouverture du navigateur : à la main | T61.4 |
| F202 texte affiché = adresse ouverte, aucun aperçu | `text/tests/links.rs` `bracket_text_does_not_hide_the_address`, `shown_text_is_the_opened_address` ; `client-core/src/app/view/rich/tests.rs` `a_link_shows_the_address_it_opens`. « Le client ne contacte jamais l'adresse » : vrai par construction (aucun appel réseau sur un lien), sans test | T61.4 |
| F203 sélecteur d'emojis | `client-core/src/app/composer/emoji/tests.rs` `a_picked_emoji_is_inserted_at_the_caret` ; modèle `reactions.rs` `the_draft_picker_inserts_at_the_caret` ; modèle `reactions_more.rs` `enter_in_the_search_picks_the_first_result`, `each_opening_gives_the_focus_back_to_the_search`, **`a_click_outside_closes_the_picker`** (ajouté par T70) ; `client-core/src/app/reactions/tests.rs` `the_picker_shows_one_category_or_bounded_results` ; `client-core/src/app/emoji.rs` `a_search_is_bounded` ; modèle `reply_escape.rs` `escape_goes_picker_then_edit_then_band` (Échap ferme le sélecteur) | T66.3, T66.4, T66.7 |
| F204 complétion `:nom:` | `client-core/src/app/composer/emoji/tests.rs` `completion_needs_a_colon_after_a_blank_and_two_characters`, `completion_stays_out_of_code`, `arrows_choose_and_validation_replaces_the_name`, `a_click_picks_and_escape_closes`, `replacing_keeps_the_rest_of_the_draft` ; modèle `reactions.rs` `typing_a_name_completes_an_emoji` ; modèle `reactions_more.rs` `tab_completes_an_emoji`, `names_and_mentions_live_side_by_side` | T66.6 |
| F205 jeu Unicode, noms GitHub | `protocol/src/types/emoji.rs` `table_forms_are_accepted`, `other_texts_are_refused`, `json_is_validated` ; `client-core/src/app/emoji.rs` `categories_hold_base_tones_only`, `every_cell_has_a_real_label_or_none`, `names_are_found_by_their_start_then_by_a_word` (noms courts de GitHub) | T56.4, T66.9 |
| F206 « Réagir », pastilles, nouvelle à la fin, la mienne en avant | `server/src/chat/reactions/summary.rs` `summary_is_ordered_and_depends_on_the_reader` ; `server/tests/reaction_rights.rs` `history_carries_ordered_reactions_for_each_reader` ; `client-core/src/state/reactions/tests.rs` `history_gives_the_chips_in_its_order`, `live_changes_keep_the_order_and_append_new_emojis` ; modèle `reactions.rs` `chips_keep_their_order_and_mine_stands_out`, `the_picker_announces_the_limit_live`. Mise en avant : rendu | T66.2, T66.3 |
| F207 clic sur une pastille, une par personne, lecteurs seulement, ni non-lu ni mention | `server/tests/reactions.rs` `add_remove_and_add_twice` ; `server/tests/reaction_rights.rs` `unreadable_messages_are_not_found`, `reactions_reach_only_readers_of_the_message`, `a_reaction_is_neither_unread_nor_a_mention` ; `server/src/chat/store/tests/reactions.rs` `add_remove_twice_in_memory`, `unreadable_in_memory`, `cascade_in_memory` ; modèle `reactions.rs` `a_click_on_a_chip_adds_or_removes_mine` ; modèle `reactions_more.rs` **`a_reaction_is_neither_unread_nor_a_mention`** (ajouté par T70, côté client) ; `client-core/src/state/reactions/tests.rs` `live_changes_keep_the_order_and_append_new_emojis`, `a_deleted_or_unknown_message_has_no_chips` | T66.2 |
| F208 qui a réagi | `server/tests/reactions.rs` `reactors_are_the_first_fifty` ; `server/src/chat/store/tests/reactions.rs` `reactors_in_memory` ; modèle `reactors.rs` `the_tip_names_fifty_then_counts_the_others`, `the_tip_asks_who_reacted_once`, `a_failed_request_is_shown_and_retried` ; `client-core/src/app/reactions/tests.rs` `the_tip_asks_once_and_keeps_the_answer`, `a_change_refreshes_the_open_tip_and_forgets_a_closed_one`. Infobulle au survol : rendu | T66.1, T66.8 |
| F209 5 emojis au plus | `server/tests/reactions.rs` `five_different_emojis_at_most`, `two_concurrent_sixths_let_only_one_through` ; `server/src/chat/reactions/summary.rs` `five_different_emojis_at_most` ; `server/src/chat/store/tests/reactions.rs` `five_emojis_in_memory` ; modèle `reactions.rs` `the_picker_announces_the_limit_live`, `a_refusal_shows_the_limit_text` ; modèle `reactions_more.rs` `a_picker_opened_at_five_refuses_only_a_new_emoji` ; `client-core/src/state/reactions/tests.rs` `two_skin_tones_are_two_chips` | T66.5 |
| F210 « Retirer » par un admin | `server/tests/reactions.rs` `admins_clear_an_emoji_for_everyone` ; `server/src/chat/store/tests/reactions.rs` `clear_in_memory` ; `server/src/chat/store/tests/message_rights.rs` `a_member_reads_before_his_role_counts_in_memory` ; `server/src/rights/tests.rs` `clearing_reactions_and_pinning_are_forbidden_to_members` ; modèle `reactors.rs` `only_an_admin_can_remove_an_emoji` ; `client-core/src/state/reactions/tests.rs` `a_cleared_emoji_disappears` | T66.1 |
| F211 « Répondre », bande, envoi refusé | `server/tests/replies.rs` `unreadable_targets_are_not_found` ; `server/src/chat/store/tests/replies.rs` `reply_targets_are_checked_in_memory`, `quotes_follow_the_quoted_message_in_memory` ; modèle `replies.rs` `the_band_is_set_cancelled_and_sent`, `changing_channel_drops_the_band`, `a_target_deleted_while_typing_removes_the_band`, `a_refused_reply_gives_the_text_back_without_the_band`, `a_failed_reply_brings_no_band_elsewhere_or_without_target`, `no_reply_while_editing` ; `client-core/src/app/composer/reply.rs` `the_band_makes_the_next_message_a_reply`, `a_deleted_target_removes_the_band_but_keeps_the_draft`, `editing_hides_the_band_until_it_ends` ; modèle `reply_escape.rs` `escape_closes_the_lists_before_the_band`, `escape_goes_picker_then_edit_then_band` | T68.1, T68.7, T68.8 |
| F212 message cité sur une ligne, qui suit les modifications | `server/tests/replies.rs` `each_reader_gets_the_quote_he_may_read` ; `client-core/src/state/chat/replies/tests.rs` `the_quote_follows_an_edit_of_the_cited_message` ; modèle `replies.rs` `the_quote_shows_an_excerpt_and_jumps`. « Sur une ligne » : rendu | T68.2 |
| F213 « Message supprimé », lecteur qui ne peut pas lire | `server/src/rights/tests.rs` `a_quote_is_shown_only_to_readers_of_the_quoted_message` ; `server/src/chat/store/tests/replies.rs` `quotes_are_hidden_from_later_readers_in_memory` ; `server/tests/replies.rs` `each_reader_gets_the_quote_he_may_read` ; `client-core/src/state/chat/replies/tests.rs` `a_deleted_cited_message_becomes_unavailable_and_stops_notifying` ; modèle `replies.rs` `the_quote_follows_an_edit_then_a_deletion`, `an_unavailable_quote_is_neither_clickable_nor_highlighted` | T68.3 |
| F214 saut à un message, « Revenir aux derniers messages » | modèle `jump.rs` `a_channel_opens_at_the_bottom_without_highlight`, `a_jump_to_a_loaded_message_scrolls_to_it`, `a_jump_to_an_unloaded_message_loads_around_it`, `a_jump_to_a_deleted_message_leaves_the_thread_where_it_was`, `going_back_reloads_the_latest_messages`, `going_back_from_a_loaded_jump_only_scrolls`, `a_jump_opens_another_channel` ; modèle `jump/detached.rs` `messages_are_read_only_at_the_bottom_of_the_thread`, `sending_while_detached_returns_to_the_latest_messages`, `a_channel_left_detached_reopens_on_its_latest_messages` ; modèle `jump/follow.rs` `a_voice_chat_hidden_by_the_call_reopens_on_its_latest_messages` ; `client-core/tests/jump.rs` `a_jump_detaches_the_thread_until_going_back` ; `client-core/src/state/window/tests.rs` `a_jump_detaches_the_window_and_keeps_live_messages_out` ; `client-core/src/app/thread/tests.rs` `a_jump_to_a_loaded_message_scrolls_and_highlights_it` ; `client/src/chat_list/tests.rs` `a_scroll_order_points_at_its_message_once` ; modèle `pins.rs` `clicking_a_pin_jumps_to_its_message` ; modèle `search_events.rs` `a_click_jumps_to_the_result`. Mise en évidence colorée : rendu | T65.1 à T65.8, T67.4, T68.2, T69.5 |
| F215 prévenir l'auteur cité | `server/tests/replies.rs` `replies_are_counted_for_the_quoted_author_offline`, `replies_skip_an_author_who_can_no_longer_read_the_channel` ; `server/src/chat/store/tests/replies.rs` `replies_are_counted_for_the_quoted_author_in_memory` ; `client-core/src/state/chat/replies/tests.rs` `only_a_readable_reply_of_someone_else_to_me_counts`, `replies_before_the_session_are_read_with_the_others` ; modèle `replies.rs` `the_quote_shows_an_excerpt_and_jumps` (surlignage et son), `a_reply_to_myself_or_to_someone_else_does_not_notify_me` ; modèle `reply_counts.rs` `a_reply_that_mentions_me_is_counted_once`, `the_server_count_replaces_the_session_count` | T68.4, T68.6 |
| F216 case « Me prévenir quand on répond à mes messages » | `client-core/src/app/interface_prefs.rs` `the_reply_notice_is_on_unless_saved_off` ; modèle `reply_counts.rs` `unchecked_replies_are_plain_messages_but_mentions_stay`, `replies_count_as_mentions_until_the_box_is_unchecked`, `an_unread_reply_breaks_the_calm_unless_unchecked` | T68.5 |
| F217 épingler, 50 au plus, membre refusé | `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only` ; `server/src/chat/store/tests/pins.rs` `fifty_pins_per_channel_in_sqlite`, `pinning_is_for_admins_in_sqlite` ; `server/src/chat/pins/store.rs` `fifty_pins_per_channel_at_most` ; `server/src/rights/tests.rs` `clearing_reactions_and_pinning_are_forbidden_to_members` ; modèle `pins.rs` `only_admins_see_the_pin_actions`, `the_server_refuses_the_fifty_first_pin` ; `client-core/src/i18n/pins.rs` **`spec_texts_are_kept_word_for_word`** (ajouté par T70) | T67.1, T67.7 |
| F218 liste des épinglés | `server/tests/pins.rs` `pins_follow_the_floor_and_the_reserved_channel`, `the_list_is_paged_in_bytes` ; `server/src/chat/store/tests/pins.rs` `the_list_follows_the_floor_in_sqlite`, `the_list_is_paged_in_bytes_in_sqlite` ; modèle `pins.rs` `the_button_switches_the_column_to_pins_and_back`, `changing_channel_gives_the_column_back_to_the_members`, `an_empty_list_says_so`, **`each_pin_gives_its_author_and_date`** (ajouté par T70), `the_list_loads_older_pins_page_by_page`, `clicking_a_pin_jumps_to_its_message`, `excerpts_hide_spoilers` ; modèle `pin_events.rs` `the_list_follows_message_pinned`, `the_list_follows_message_unpinned`, `the_list_follows_message_deleted`, `the_list_follows_message_edited`, `a_pin_change_before_the_first_page_asks_again` ; modèle `pin_requests.rs` `a_refused_first_page_can_be_asked_again`, `a_refused_jump_asks_the_list_again` ; `client-core/src/state/pins/tests.rs` `pages_fill_the_list_newest_first`, `a_pinned_message_enters_the_list` | T67.2 à T67.7 |
| F219 marque, ligne d'épinglage, épingle retirée à la suppression | `server/tests/pins.rs` `a_deleted_pin_leaves_the_list` ; modèle `pin_events.rs` `the_list_follows_message_pinned` (marque « Épinglé » dans le fil) ; `server/src/chat/store/tests/pins.rs` `deleted_pins_disappear_in_sqlite` ; modèle `pin_events.rs` `the_pin_notice_is_not_a_message`, `a_detached_thread_gets_no_notice` ; modèle `pin_requests.rs` `a_jump_takes_the_notices_away` ; `client-core/src/app/model/pins/notices.rs` `a_notice_follows_its_message` ; `client-core/src/i18n/pins.rs` `spec_texts_are_kept_word_for_word`. Pas de ligne dans un fil détaché : écart noté (DECISIONS, T67) | T67.1, T67.5, T67.8 |
| F220 barre de recherche, « Ce canal » / « Tout le serveur » | `server/tests/search.rs` `channel_and_server_scopes` ; modèle `search.rs` `this_channel_is_the_default_scope`, `an_empty_or_one_letter_search_is_not_sent` ; modèle `search_follow.rs` `a_detour_through_another_server_closes_the_results`. Entrée câblée dans l'interface (le modèle teste `Intent::Submit(Field::Search)`) | T69.1, T69.2 |
| F221 règle de correspondance, 100 caractères | `text/tests/search.rs` `matches_ignores_case_and_accents`, `matches_by_word_start`, `matches_needs_every_word_in_any_order`, `one_char_words_are_ignored`, `emojis_are_not_searchable`, `formatting_signs_are_not_searchable`, `index_and_rule_agree` ; `server/tests/search.rs` `the_matching_rule_is_that_of_f221`, `a_query_without_usable_words_gets_an_empty_page` ; `server/src/chat/store/tests/search.rs` `a_query_without_words_finds_nothing_in_sqlite` ; `server/src/chat/search/store/tests.rs` `a_refused_row_keeps_the_page_open` ; `protocol/src/types/text.rs` `search_query_bounds` ; modèle `search.rs` `an_empty_or_one_letter_search_is_not_sent`, **`the_search_bar_takes_a_hundred_characters_at_most`** (ajouté par T70) ; `client-core/src/i18n/search.rs` `spec_texts_are_kept_word_for_word` | T69.2, T69.3 |
| F222 résultats, pages de 25, extrait, clic | `server/tests/search.rs` `results_come_in_pages`, `pages_cut_in_bytes_resume_without_gap`, **`before_is_only_a_bound`** (ajouté par T70) ; `server/src/chat/store/tests/search.rs` `pages_go_backwards_in_sqlite`, `pages_are_bounded_in_bytes_in_sqlite` ; modèle `search.rs` `results_are_paged_from_the_last_one_received`, `results_stay_when_the_channel_changes`, `closing_gives_the_column_back_to_the_members` ; modèle `search_events.rs` `a_word_in_a_spoiler_is_not_highlighted`, `a_click_jumps_to_the_result` ; modèle `search_follow.rs` `the_excerpt_follows_the_channel_formatting` ; `client-core/src/state/search/tests.rs` `pages_follow_the_oldest_result_without_duplicates` ; `text/tests/excerpt.rs` `found_word_is_highlighted_whole`, `word_far_in_the_text_shifts_the_excerpt`, `word_only_in_a_spoiler_gives_the_start_without_highlight`, `word_only_in_the_language_word_gives_the_start`, `channel_without_formatting_highlights_everywhere` | T69.2, T69.4 à T69.6, T69.8 |
| F223 jamais un message illisible | `server/tests/search_rights.rs` `a_reserved_channel_is_hidden_from_members`, `a_guest_does_not_search_the_reserved_chat`, `the_floor_hides_old_messages_of_since_join_channels`, `the_quoted_message_follows_the_reader_floor`, `a_member_demoted_between_two_pages` ; `server/src/chat/store/tests/search.rs` `rights_apply_before_the_limit_in_sqlite`, `the_floor_hides_old_messages_in_sqlite` ; `server/src/rights/search.rs` `the_server_scope_admits_what_the_viewer_reads`, `the_channel_scope_follows_history_rights`, `common_floor_and_emptiness` | T69.9 |
| F224 messages supprimés et modifiés, résultat devenu illisible | `server/tests/search.rs` `edited_and_deleted_messages`, `a_deleted_channel_leaves_no_result` ; `server/tests/search_migration.rs` `a_database_migrated_from_0007_is_searchable` ; `server/src/chat/store/tests/search.rs` `edits_and_deletions_follow_in_sqlite` ; modèle `search_events.rs` `a_deleted_result_disappears`, `an_edited_result_follows_its_new_text`, `a_refused_jump_removes_the_result`, `a_jump_refused_for_rights_removes_the_result`, `a_search_in_a_lost_channel_closes`, `results_of_a_lost_channel_are_dropped`, `the_search_is_sent_again_when_access_changes` ; modèle `pin_events.rs` `the_list_is_asked_again_when_access_changes` ; `client-core/src/state/search/tests.rs` `an_edited_result_stays_only_if_it_still_matches` | T69.7, T69.9, T69.10 |
| F30 (modifiée) texte gardé tel qu'écrit, 2 000 caractères signes compris | `protocol/src/types/text.rs` `message_body_counts_characters_not_bytes` ; `client-core/src/app/composer/tests.rs` `plain_text_up_to_2000_chars_is_sent_then_cleared`, `too_long_draft_is_kept_with_an_error` ; `server/tests/mentions.rs` `mentions_in_code_mention_nobody_whatever_the_formatting` (texte mis en forme rediffusé à l'identique). Relu dans l'historique : pas de test propre | T61.1 |
| F32 (étendue) historique ancré, pages bornées | `server/tests/history_anchor.rs` `the_four_anchors_and_their_states`, `around_refuses_what_cannot_be_read_and_bounds_may_be_deleted`, `bounds_under_the_floor_reveal_nothing`, `pages_stay_under_a_frame`, `quoted_text_counts_in_the_page_size` ; `server/src/chat/store/tests/anchors.rs` `around_keeps_twenty_five_before_and_twenty_four_after_in_memory`, `pages_are_bounded_in_bytes_in_memory` ; `server/src/chat/page.rs` `the_far_side_goes_first`, `around_keeps_the_target_and_trims_both_sides` ; `client-core/src/state/window/tests.rs` `loading_newer_pages_reaches_the_latest_messages`, `loading_older_pages_reaches_the_start` ; modèle `jump/detached.rs` `short_pages_reach_both_ends` ; `client/src/chat_list/tests.rs` `a_newer_page_keeps_the_reading_place` | T65.5 |
| F33, F34 (étendues) suppression : réactions, épingle, recherche, « Message supprimé » | `server/src/chat/store/tests/reactions.rs` `cascade_in_memory` ; `server/src/chat/store/tests/pins.rs` `deleted_pins_disappear_in_sqlite` ; `server/tests/pins.rs` `a_deleted_pin_leaves_the_list` ; `server/tests/search.rs` `edited_and_deleted_messages` ; `server/src/chat/store/tests/replies.rs` `quotes_follow_the_quoted_message_in_memory` ; `client-core/src/state/reactions/tests.rs` `a_deleted_or_unknown_message_has_no_chips` ; modèle `reactors.rs` `a_deleted_message_closes_what_was_open_for_it` ; modèle `pin_events.rs` `the_list_follows_message_deleted` ; modèle `search_events.rs` `a_deleted_result_disappears` ; modèle `replies.rs` `the_quote_follows_an_edit_then_a_deletion` | T67.5, T68.3, T69.7 |
| F35 (précisée) fil remonté : non lu | modèle `jump/detached.rs` `a_message_received_while_detached_stays_unread_and_out_of_the_thread`, `messages_are_read_only_at_the_bottom_of_the_thread`, `a_newer_page_reaching_the_latest_messages_is_read_only_once_seen` ; `client/src/chat_list/tests.rs` `the_bottom_is_followed_only_for_arrived_messages`, `the_reading_is_reported_after_each_order_and_on_change` | T65.4, T65.7 |
| F76 (étendue) `formatting` dans le fichier | `server/src/config/engine_tests/roundtrip.rs` `fixture_is_read_with_defaults_and_order`, `round_trip_keeps_every_kind_of_value` ; `server/tests/formatting.rs` `formatting_follows_between_the_file_and_the_clients`, `an_unknown_formatting_word_is_refused`, `the_plan_describes_a_formatting_change` | — |
| F112, F114 (modifiées) mentions hors du code | voir F198 | T61.8 |
| F115, F152 (étendues) réponses comptées à part | `server/tests/replies.rs` `replies_are_counted_for_the_quoted_author_offline` ; `server/src/chat/store/tests/replies.rs` `replies_are_counted_for_the_quoted_author_in_memory` ; `server/src/chat/replies/mod.rs` `a_reply_counts_once_and_after_mentions` ; `client-core/src/state/chat/replies/tests.rs` `a_reply_that_mentions_me_is_counted_once_as_a_mention` | T68.4 |
| F153, F168 à F171, F174, F177, F180 (étendues) réponses avec les mentions | modèle `reply_counts.rs` `replies_count_as_mentions_until_the_box_is_unchecked` (chiffres, cartes, « On parle de vous », panneau des salons, tri « Activité »), `an_unread_reply_breaks_the_calm_unless_unchecked`, `the_home_mention_text_is_an_excerpt_with_hidden_spoilers`, `reading_the_channel_clears_the_replies`, **`a_card_opens_the_channel_with_a_reply`** (ajouté par T70, F153) ; `client-core/src/state/chat/replies/tests.rs` `the_last_reply_is_kept_whole_when_the_thread_is_detached`. « Deux lignes au plus » : rendu | T68.4, T68.5 |
| F164 (modifiée) la recherche existe | voir F220 à F224 | T69.1 |
| F183 (modifiée) colonne de droite : membres, épinglés ou résultats | modèle `pins.rs` `the_button_switches_the_column_to_pins_and_back`, `changing_channel_gives_the_column_back_to_the_members` ; modèle `search.rs` `closing_gives_the_column_back_to_the_members` ; modèle `pin_requests.rs` `the_call_view_closes_the_list` | T67.2, T69.8 |
| Rôles V1.5 | `server/src/rights/tests.rs` `roles_table`, `clearing_reactions_and_pinning_are_forbidden_to_members` ; `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused` ; `server/tests/reactions.rs` `admins_clear_an_emoji_for_everyone`, `add_remove_and_add_twice` ; `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only` ; `server/tests/replies.rs` `each_reader_gets_the_quote_he_may_read` ; `server/tests/search_rights.rs` `a_reserved_channel_is_hidden_from_members`. « Mettre en forme, lien, emoji » : le texte est libre, aucun droit à tester | — |

Toutes les exigences F190 à F224 et les exigences modifiées ont au moins un test automatique de leur logique. Ne sont prouvés qu'à l'écran (essais non faits) : le dessin de chaque mise en forme, des polices et des couleurs, les clics GPUI sur un lien ou un spoiler et l'ouverture du navigateur, la coupe des extraits, les infobulles au survol, la mise en évidence d'un message visé, la ligne citée sur une ligne, la barre de recherche, Windows en entier.

### Messages du protocole 5 → test d'intégration

Tous contre un vrai serveur (`server/tests/`), plus les tests de forme JSON de `crates/protocol` quand ils existent. Messages et champs ajoutés ou modifiés par la version 5 (les autres : recettes V1.1 à V1.3, inchangés).

Requêtes du client :

| Message / champ | Tests |
| --- | --- |
| `auth` (version 5) | toute connexion ; `protocol/src/messages/tests_v5.rs` `version_is_five` |
| `send_message.reply_to` | `server/tests/replies.rs` `unreadable_targets_are_not_found`, `each_reader_gets_the_quote_he_may_read` ; `protocol/src/messages/tests_v5.rs` `send_message_reply_to_may_be_omitted` |
| `fetch_history.anchor` (`latest`, `before`, `after`, `around`) | `server/tests/history_anchor.rs` `the_four_anchors_and_their_states`, `around_refuses_what_cannot_be_read_and_bounds_may_be_deleted`, `bounds_under_the_floor_reveal_nothing` ; `protocol/src/messages/tests_v5.rs` `history_anchor_shapes` |
| `set_channel_formatting` | `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused`, `new_text_and_voice_channels_start_enabled_and_voice_switches_too` ; `protocol/src/messages/tests_v5.rs` `channel_formatting_shape` |
| `add_reaction`, `remove_reaction` | `server/tests/reactions.rs` `add_remove_and_add_twice` ; `protocol/src/messages/tests_v5.rs` `reactions_validate_their_emoji` ; `protocol/src/messages/tests_v5/shapes.rs` `reaction_requests_shapes` |
| `clear_reaction` | `server/tests/reactions.rs` `admins_clear_an_emoji_for_everyone` ; `server/tests/reaction_rights.rs` `reactions_reach_only_readers_of_the_message` |
| `fetch_reactors` | `server/tests/reactions.rs` `reactors_are_the_first_fifty` ; `server/tests/reaction_rights.rs` `unreadable_messages_are_not_found` |
| `pin_message`, `unpin_message` | `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only`, `pins_follow_the_floor_and_the_reserved_channel` ; `protocol/src/messages/tests_v5/shapes.rs` `pin_requests_shapes` |
| `fetch_pins` | `server/tests/pins.rs` `the_list_is_paged_in_bytes`, `pins_follow_the_floor_and_the_reserved_channel` ; `protocol/src/messages/tests_v5/shapes.rs` `pin_requests_shapes` |
| `search_messages` (`scope`, `query`, `before`) | `server/tests/search.rs` `channel_and_server_scopes`, `results_come_in_pages`, `before_is_only_a_bound` ; `protocol/src/messages/tests_v5.rs` `search_shapes` ; `protocol/src/messages/tests_v5/shapes.rs` `search_scope_server_shape` |
| Types `Emoji`, `SearchQuery` | `protocol/src/types/emoji.rs` `table_forms_are_accepted`, `other_texts_are_refused`, `json_is_validated` ; `protocol/src/types/text.rs` `search_query_bounds` |

Messages du serveur :

| Message / champ | Tests |
| --- | --- |
| `history.older`, `history.newer` | `server/tests/history_anchor.rs` `the_four_anchors_and_their_states` ; `protocol/src/messages/tests_v5.rs` `history_page_shape` |
| `history.reactions` | `server/tests/reaction_rights.rs` `history_carries_ordered_reactions_for_each_reader` ; `protocol/src/messages/tests_v5.rs` `history_page_shape` |
| `ChatMessage.reply` (`available`, `unavailable`) | `server/tests/replies.rs` `each_reader_gets_the_quote_he_may_read` ; `server/tests/search_rights.rs` `the_quoted_message_follows_the_reader_floor` ; `protocol/src/messages/tests_v5.rs` `chat_message_carries_reply_and_pin` |
| `ChatMessage.pin` | `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only`, `a_deleted_pin_leaves_the_list` |
| `ChannelInfo.formatting`, `layout_changed` | `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused`, `new_text_and_voice_channels_start_enabled_and_voice_switches_too` ; `protocol/src/messages/tests_v5/shapes.rs` `channel_info_carries_formatting` |
| `UnreadCount.replies` (`welcome`, `view_refreshed`) | `server/tests/replies.rs` `replies_are_counted_for_the_quoted_author_offline`, `replies_skip_an_author_who_can_no_longer_read_the_channel` |
| `reaction_changed` | `server/tests/reactions.rs` `add_remove_and_add_twice` ; `server/tests/reaction_rights.rs` `reactions_reach_only_readers_of_the_message` ; `protocol/src/messages/tests_v5.rs` `reaction_messages_shapes` |
| `reaction_cleared` | `server/tests/reactions.rs` `admins_clear_an_emoji_for_everyone` ; `server/tests/reaction_rights.rs` `reactions_reach_only_readers_of_the_message` ; `protocol/src/messages/tests_v5/shapes.rs` `reaction_and_pin_broadcasts_shapes` |
| `reactors` | `server/tests/reactions.rs` `reactors_are_the_first_fifty` ; `protocol/src/messages/tests_v5.rs` `reaction_messages_shapes` |
| `message_pinned`, `message_unpinned` | `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only`, `pins_follow_the_floor_and_the_reserved_channel` ; `protocol/src/messages/tests_v5/shapes.rs` `reaction_and_pin_broadcasts_shapes` |
| `pins` | `server/tests/pins.rs` `the_list_is_paged_in_bytes` ; `protocol/src/messages/tests_v5/shapes.rs` `pins_and_search_results_shapes` |
| `search_results` | `server/tests/search.rs` `results_come_in_pages`, `before_is_only_a_bound` ; `protocol/src/messages/tests_v5/shapes.rs` `pins_and_search_results_shapes` |
| Pages bornées (`MAX_PAGE_BYTES`) | `server/tests/history_anchor.rs` `pages_stay_under_a_frame`, `quoted_text_counts_in_the_page_size` ; `server/tests/pins.rs` `the_list_is_paged_in_bytes` ; `server/tests/search.rs` `pages_cut_in_bytes_resume_without_gap` ; `protocol/src/messages/tests_v5.rs` `largest_reply_fits_in_a_frame` |

Codes d'erreur et cas nouveaux :

| Code / cas | Tests |
| --- | --- |
| `reaction_limit_reached` | `server/tests/reactions.rs` `five_different_emojis_at_most`, `two_concurrent_sixths_let_only_one_through` ; `protocol/src/messages/tests_v5.rs` `new_error_codes_shapes` |
| `pin_limit_reached` | `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only` ; `protocol/src/messages/tests_v5.rs` `new_error_codes_shapes` |
| `forbidden` : `clear_reaction`, `pin_message`, `unpin_message`, `set_channel_formatting` par un membre | `server/tests/reactions.rs` `admins_clear_an_emoji_for_everyone` ; `server/tests/pins.rs` `fifty_pins_per_channel_for_admins_only` ; `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused` |
| `forbidden` : invité, `fetch_pins` et recherche « ce canal » | `server/tests/reaction_rights.rs` `a_guest_does_not_react_in_the_reserved_chat` ; `server/tests/search_rights.rs` `a_guest_does_not_search_the_reserved_chat` |
| `not_found` : message visé par une réponse | `server/tests/replies.rs` `unreadable_targets_are_not_found` |
| `not_found` : réaction, épingle (illisible, invité) | `server/tests/reaction_rights.rs` `unreadable_messages_are_not_found`, `a_guest_does_not_react_in_the_reserved_chat` ; `server/tests/pins.rs` `pins_follow_the_floor_and_the_reserved_channel` |
| `not_found` : saut (`around`) | `server/tests/history_anchor.rs` `around_refuses_what_cannot_be_read_and_bounds_may_be_deleted`, `around_does_not_reveal_a_reserved_message` |
| `not_found` : canal (`fetch_pins`, recherche, mise en forme) | `server/tests/pins.rs` `pins_follow_the_floor_and_the_reserved_channel` ; `server/tests/search.rs` `channel_and_server_scopes` ; `server/tests/search_rights.rs` `a_reserved_channel_is_hidden_from_members` ; `server/tests/formatting.rs` `an_admin_sets_formatting_and_a_member_is_refused` |

Chaque requête, chaque message et chaque code nouveau a au moins un test contre un vrai serveur. Restent sans test contre un vrai serveur : un emoji hors table et une recherche de plus de 100 caractères (même désérialisation que les tests de `crates/protocol`) ; un `before` inexistant pour `fetch_pins` (il l'est pour la recherche). Les valeurs JSON `"none"` (`OwnReaction`) et `"added"` (`ReactionChange`) ne sont vérifiées que par les tests d'intégration, pas par un test de forme.

### Tests ajoutés par T70

Sans changement de comportement :

- `server/tests/formatting.rs` `new_text_and_voice_channels_start_enabled_and_voice_switches_too` (F199 : canal créé depuis un client activé, chat d'un canal vocal réglable).
- `server/tests/search.rs` `before_is_only_a_bound` (F222, protocole : `before` supprimé ou inexistant).
- `client-core/src/app/model/tests/reactions_more.rs` `a_click_outside_closes_the_picker` (F203), `a_reaction_is_neither_unread_nor_a_mention` (F207, côté client).
- `client-core/src/app/model/tests/pins.rs` `each_pin_gives_its_author_and_date` (F218).
- `client-core/src/i18n/pins.rs` `spec_texts_are_kept_word_for_word` (F217 à F219).
- `client-core/src/app/model/tests/search.rs` `the_search_bar_takes_a_hundred_characters_at_most` (F221). Pour qu'il passe par le vrai câblage, la création du contenu d'un champ, faite par l'interface (`crates/client/src/text_input/mod.rs`, `TextInput::new`), est déplacée dans `client-core` (`Field::empty_text`), sans changement de comportement ; le test l'appelle.
- `client-core/src/app/model/tests/reply_counts.rs` `a_card_opens_the_channel_with_a_reply` (F153 étendue).

Avec la correction de F193 :

- `client-core/src/app/view/excerpt.rs` `a_spoiler_reaches_the_view_masked`, `a_found_word_in_a_spoiler_stays_masked`.
- Quatre tests existants passent au texte masqué, avec un emoji dans le spoiler : modèle `pins.rs` `excerpts_hide_spoilers`, modèle `replies.rs` `the_quote_shows_an_excerpt_and_jumps`, modèle `search_events.rs` `a_word_in_a_spoiler_is_not_highlighted`, modèle `reply_counts.rs` `the_home_mention_text_is_an_excerpt_with_hidden_spoilers`. Un cinquième, `pin_events.rs` `the_list_follows_message_edited`, attend `corrigé xxx` au lieu de `corrigé fin`. Ils attendaient le vrai texte du spoiler : c'était l'écart.

Correction de F193 : `client-core/src/app/view/excerpt.rs`, `parts`, seul chemin des quatre extraits vers la vue, remplace le texte d'un spoiler par le cache du fil (`view/rich.rs`, `mask` : un `x` par caractère, blancs gardés). La vue ne reçoit plus le vrai texte. Recherche : un mot trouvé dans un spoiler n'est jamais mis en évidence et ne décale pas l'extrait (déjà vrai dans `crates/text`) ; le spoiler masqué ne laisse voir que la longueur de ses mots, comme dans le fil.

Commentaires alignés sur le code, sans changement de comportement : `Reactors`, `Pins` et `SearchResults` (`crates/protocol/src/messages/server.rs`) et `crates/server/src/provisioning/requests.rs` disaient « avant son `ack` » ; le serveur les envoie juste après (DECISIONS, T64). La doc de `ErrorCode::Forbidden` (`crates/protocol/src/error.rs`) cite maintenant tous les cas réels (relus dans `crates/server/src/rights.rs`), comme la ligne `forbidden` de [PROTOCOL.md](PROTOCOL.md).

### Mesures

Machine : Apple M3 Pro, 11 cœurs, 18 Go, macOS 27.2.1, aucune autre compilation pendant les mesures, binaires en release construits une fois (`cargo build --release -p disvoice-server -p disvoice-client-cli --bins --example search_bench`). Médiane de trois passages, pire entre parenthèses. « Charge » : moyenne de charge sur 1 min (`uptime`) avant et après. Sorties brutes hors du dépôt.

| Mesure | Cible | Avant (recette, tâche) | V1.5 (T70) | Tenu | Charge |
| --- | --- | --- | --- | --- | --- |
| Test de charge audio : 50 clients, 5 canaux, 25 locuteurs, 30 s (`disvoice-cli loadtest --seconds 30`) : pertes | 0 | 0 / 337 500 (V1.3, T42) | **0 / 337 500** aux trois passages | oui | 1,78 à 2,89 |
| Délai de relais, médiane / p95 / max | p95 < 40 ms | 0,80 / 2,05 / 6,16 ms (V1.3) | **0,79 (0,87) / 1,92 (2,11) / 8,03 (8,23) ms** | oui | 1,78 à 2,89 |
| Mémoire du serveur à 50 utilisateurs (pic) | < 256 Mo | 44,6 Mio (V1.3) | **45,1 (45,8) Mio** | oui | 1,78 à 2,89 |
| Test de charge avec vidéo (`--screen`) | voir V1.3 | V1.3 | **non repassé** : hors de la fiche T70 ; vocal et partage inchangés depuis la V1.3 | — | — |
| Recherche, un million de messages (`search_bench`, vrai serveur), aller-retour à vide, ce canal / serveur, p95 | — | 0,83 (1,01) / 0,92 (0,96) ms (T64, machine chargée) | **0,97 (1,12) / 1,06 (1,09) ms** | — | 2,39 → 2,56 |
| Mot fréquent, ce canal / serveur, p95 | < 100 ms | 15,3 (18,4) / 14,8 (15,4) ms (T64) | **16,0 (16,3) / 14,3 (14,5) ms** | oui | 2,39 → 2,56 |
| Mot rare, ce canal / serveur, p95 | < 100 ms | 2,08 (2,17) / 2,81 (3,06) ms (T64) | **2,36 (2,36) / 2,41 (2,94) ms** | oui | 2,39 → 2,56 |
| Trois mots, ce canal / serveur, p95 | < 100 ms | 10,9 (11,7) / 10,7 (11,1) ms (T64) | **10,9 (11,2) / 10,5 (10,6) ms** | oui | 2,39 → 2,56 |
| Pire cas des droits, ce canal / serveur, p95 | < 100 ms | 22,7 (22,9) / 22,9 (23,2) ms (T64) | **22,9 (22,9) / 23,6 (23,8) ms** | oui | 2,39 → 2,56 |
| Surcoût d'un envoi : SQL direct / vu du client | — | +0,040 (0,043) / +0,124 (0,129) ms (T64) | **+0,035 (0,037) / +0,129 (0,143) ms** | — | 2,39 → 2,56 |
| Envoi p95 pendant 10 recherches/s et 50 envois/s | < 50 ms | 14,0 (14,1) ms, médiane 1,0 ms (T64) | **14,1 (14,7) ms**, médiane 1,07 ms | oui | 2,39 → 2,56 |
| p95 des recherches pendant ces envois | < 100 ms | 34,7 (35,9) ms (T64) | **34,4 (34,8) ms** | oui | 2,39 → 2,56 |
| Base alourdie par l'index | < +50 % | +36,3 % (T64) | **+36,3 %** (133,8 → 182,3 Mo) | oui | 2,39 → 2,56 |
| Migration `0008` / démarrage du serveur | < 60 s | 6,58 (6,61) s (T64) | **6,35 (6,45) s / 6,36 (6,46) s** | oui | 2,39 → 2,56 |
| Mémoire du serveur : repos (10 sessions) / recherches / recherches et envois | < 256 Mo | 17,8 / 22,3 / 24,5 Mo (T64) | **17,9 / 21,6 / 24,1 Mo** | oui | 2,39 → 2,56 |
| Écarts entre l'index et la règle pure, 1 000 recherches tirées au hasard, après 2 000 modifications et 1 000 suppressions | 0 | 0 sur 1 000 (761 non vides), 520 pages (T57, appels SQL directs) | **0 sur 1 000** (777 non vides), 287 refus de canal vérifiés, 200 suites de pages (505 pages) ; seconde passe sur la même base : **0 sur 1 000** (778 non vides, 521 pages) | oui | 12,2 → 13,7 ; 2,9 → 11,9 |
| Réactions dans une page d'historique (suivi de T62) : 50 derniers messages, 3 emojis chacun, contre 50 sans réaction, aller-retour médian | — | non mesuré (T62) | **1,60 (1,65) ms contre 1,26 (1,28) ms**, écart **+0,35 (0,37) ms** ; première passe, juste après la compilation : 1,62 (1,65) contre 1,30 (1,31) ms | — | 2,9 au départ |
| Image Docker du serveur (`docker image inspect`) | < 50 Mo | 18 396 017 octets (T60) | **18 704 328 octets (18,7 Mo)** | oui | — |
| Image Docker du bot | — | 16 Mo (V1.1) | **17 220 448 octets (17,2 Mo)** | — | — |
| Mémoire du client : fil de 300 messages, sélecteur d'emojis ouvert | fil < +30 Mo, sélecteur < +20 Mo, client < 150 Mo | prototype T56 : +20,3 Mo (fil), +45,1 Mo (sélecteur, **non tenu**) | **non mesuré** : le client n'est pas lancé pendant que Bastien travaille sur la machine ; procédure dans [ESSAIS.md](ESSAIS.md) § 9 (T70.2) | — | — |
| `cargo test --workspace --no-fail-fast` | tout réussi | 2 024 réussis, 0 échoué, 1 ignoré (T69) | **2 034 réussis, 0 échoué, 1 ignoré** (78 lignes « test result »), dont les 10 tests ajoutés, après la correction de F193 et les corrections de la relecture ; `software_delay_of_the_voice_chain_stays_under_80_ms` réussi au premier passage | oui | 7,68 avant, 1,71 après |

Contrôle contre la règle pure (`search_bench --only-checks`, ajouté par T70 dans `crates/server/examples/search_bench/check.rs`) : comme T57, recherches tirées au hasard (morceaux de messages réels, casse, accents, troncatures, emojis, mots du vocabulaire, cas limites), demandeur admin une fois sur cinq, portée « tout le serveur » une fois sur deux ; l'attendu est `Query::matches` de `crates/text` appliqué à tous les messages de la base, avec le droit de lecture recalculé depuis la configuration du banc (canal réservé, plancher). Le serveur rendant des pages de 25, chaque recherche compare sa première page et son `more`, une sur cinq suit jusqu'à 4 pages ; T57 comparait la liste entière. La charge monte pendant le contrôle : l'attendu est calculé sur tous les cœurs. Coût des réactions (`search_bench/reactions.rs`) : les deux pages font chacune leurs 50 requêtes SQLite de réactions ; l'écart mesure la lecture et l'envoi de 150 réactions, pas le coût des 50 requêtes elles-mêmes, que seul un regroupement dans le code permettrait de comparer.

Le seuil de 100 ms pour une page de recherche, de 50 ms pour un envoi pendant les recherches, de +50 % pour la base et de 60 s pour l'index sont ceux de T57 ([DECISIONS.md](DECISIONS.md)). Les temps de T70 sont proches de ceux de T64 sur une machine moins chargée (charge 2,4 contre 11,6 pour T64) : la différence avec les appels SQL directs de T57 (mot fréquent 11 ms, mot rare 0,1 ms) ne vient donc pas de la charge ; la part de l'aller-retour et celle du serveur ne sont pas séparées.

### Essais à la main

Aucun essai à la main n'est fait : ni par T70, ni par les tâches T56 à T69. Ils sont tous dans [ESSAIS.md](ESSAIS.md) § 9 (T56.1 à T56.5, T61.1 à T61.8, T63.1 à T63.9, T65.1 à T65.8, T67.1 à T67.8, T66.1 à T66.9, T68.1 à T68.8, T69.1 à T69.10, T70.1 à T70.4), avec en tête le déroulé d'une seule séance, la mesure de mémoire du client (T70.2) et, à la fin, les choix à valider (V1.5). Les essais des § 1 à § 8 restent eux aussi à faire.

### Relecture de la spec contre le code

F190 à F224 et les exigences modifiées, relues ligne à ligne contre `crates/server`, `crates/client-core` et `crates/client`. « Noté » : l'écart est déjà dans [DECISIONS.md](DECISIONS.md).

| Exigence | Verdict | Détail |
| --- | --- | --- |
| F190, F191, F192, F194, F195, F197, F199, F201, F202, F205, F212, F216, F217, F218, F220, F221, F223 | conforme | — |
| F193 | conforme (corrigé par T70) | Les extraits gardaient le vrai texte du spoiler masqué, peint de la couleur du fond : un emoji en couleur, une sélection ou une copie pouvaient le révéler. Corrigé dans `client-core/src/app/view/excerpt.rs` (`parts`, cache du fil) ; tests `a_spoiler_reaches_the_view_masked`, `a_found_word_in_a_spoiler_stays_masked` ; à voir à l'écran : T70.1. Noté : spoilers révélés gardés par un passage à l'accueil (T61). |
| F196 | conforme | Raccourcis seulement dans la zone d'écriture (noté, T63). |
| F198 | conforme | Même règle au serveur et au client, quel que soit le réglage (noté, cadrage). |
| F200 | conforme | Barre d'outils cachée hors ligne (noté, T63). **Écart nouveau, mineur** : le bouton emoji de la zone d'écriture est caché hors ligne aussi (`client-core/src/app/view/reactions.rs`, `emoji_button`) ; F200 et F203 ne le prévoient pas ; essai T70.4. |
| F203 | conforme | Sélecteur fermé après un choix (noté, T66). |
| F204 | **écart nouveau, mineur** | Dans un canal sans mise en forme, la complétion `:nom` s'ouvre entre accents graves (`client-core/src/app/composer/emoji.rs`, `Composer::code`), alors que les mentions dans le code ne comptent jamais (F198) ; essai T70.3. Noms en anglais (noté, T66). |
| F206 | noté | Ordre des pastilles en direct et au rechargement (T62, T66). |
| F207 | conforme | — |
| F208 | conforme | « et 1 autre » au singulier pour une seule personne (accord de « et {n} autres »). |
| F209 | noté | Emoji déjà porté envoyé depuis la recherche du sélecteur (T66). |
| F210 | noté | « Retirer » enlève l'emoji entier (cadrage). |
| F211 | noté | Texte rendu seulement si la saisie est vide (T68). |
| F213 | noté | Message cité illisible dit « Message supprimé » (cadrage) ; suppression pendant la diffusion (T60, limite du protocole). |
| F214 | noté | Saut hors ligne ignoré (T65). |
| F215 | noté | Réponses comptées à la connexion non décomptées après suppression du message cité (T68). |
| F219 | noté | **Pas de ligne d'épinglage dans un fil détaché** (T67) ; « Désépingler » seulement dans le fil ; liste fermée par la vue d'appel (T67). |
| F222 | noté | Mise en évidence absente pour un mot trouvé dans un spoiler (cadrage). |
| F224 | noté | Recherche relancée au lieu de retirer les résultats (T69) ; une seule recherche en route (T69). |
| F30, F32, F33, F34, F35, F76, F112, F114, F115, F152, F153, F164, F168 à F171, F174, F177, F180, F183, rôles | conforme | — |
| `docs/PROTOCOL.md` | corrigé | « avant son `ack` » dans trois commentaires de `crates/protocol` et un de `crates/server` (une ligne chacun) ; la doc de `ErrorCode::Forbidden` (`crates/protocol/src/error.rs`) et la ligne `forbidden` de PROTOCOL.md ne citaient pas tous les cas (invité, partage, message d'un autre modifié, se modérer soi-même) : complétées. |

### Écarts et limites connus

- **Extraits et spoiler masqué (F193)** : écart trouvé par la relecture, corrigé par T70 (seul changement de comportement de la recette) ; le rendu reste à voir à l'écran (T70.1).
- **Complétion `:nom` sans mise en forme (F204) et bouton emoji hors ligne (F200), écarts nouveaux mineurs** : essais T70.3 et T70.4.
- **Limites du protocole 5** : ordre des `reaction_changed`, message supprimé ou cité supprimé pendant une diffusion, réponses comptées à la connexion, `pins` et `search_results` sans numéro de demande, durée de la recherche qui laisse deviner un mot fréquent dans des canaux illisibles : « Limites connues (V1.5) » de [PROTOCOL.md](PROTOCOL.md).
- **Bot, MCP et ligne de commande** : ancres `latest` et `before` seulement, `reply_to` à `null`, ni réaction, ni épingle, ni recherche.
- **Mémoire du sélecteur d'emojis (T56, T66)** : critère non tenu au prototype, à trancher par Bastien (choix V1).
- **Image Docker du README** : `0.3.0-beta.1` devient `0.4.0-beta.1`, publiée au tag `v0.4.0-beta.1` ; un client 0.5 ne se connecte pas à ce serveur (protocole 5). L'image `0.5.0-beta.1` n'existera qu'au push du tag `v0.5.0-beta.1`, que T70 ne crée pas : la ligne du README sera à passer en `0.5.0-beta.1` à ce moment.
- **Choix « à valider par Bastien » (cadrage, T56 à T69)** : tous dans [DECISIONS.md](DECISIONS.md), repris à la fin du § 9 d'[ESSAIS.md](ESSAIS.md) (« Choix à valider (V1.5) »), aucun validé.

### Non vérifié ou non vérifiable

- Tout ce qui se voit, s'entend ou se clique : rendu de la mise en forme, des polices, des couleurs, des icônes, des pastilles, du sélecteur, des infobulles, des extraits, de la barre de recherche ; clics GPUI sur un lien ou un spoiler, ouverture du navigateur ; Windows en entier ([ESSAIS.md](ESSAIS.md) § 9).
- Mémoire du client avec un fil de 300 messages et le sélecteur ouvert : non mesurée (T70.2).
- Test de charge avec vidéo : non repassé.
- F202 « le client ne contacte jamais l'adresse » : vrai par construction, sans test.
- F30 « texte tel qu'écrit » relu dans l'historique après rechargement : pas de test propre (prouvé en direct et par le stockage du texte brut).
