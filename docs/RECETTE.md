# Disvoice — Recettes

Recettes de la V1 et de la V1.1, et ce qui ne se vérifie pas automatiquement. La recette V1.2 (T32) s'ajoute ici. Les essais à la main en attente sont dans [ESSAIS.md](ESSAIS.md).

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

V1.2, à tester à la main :

- Tout le client sous Windows, sur la machine de Bastien : capture d'un écran et d'une fenêtre, son de la seule application, affichage, touche globale, lien cliqué. La CI ne prouve que la compilation.
- Le partage sous Windows 10 (sans son) et sur une seconde marque de carte graphique : non couverts par une seule machine.
- La qualité du partage à l'œil : texte lisible, fluidité à 30 et 60 images par seconde, décalage entre l'image et le son, plein écran.
- Ce que le partage coûte au jeu partagé, en images par seconde.
- Le son du partage : bonne application capturée, voix de Disvoice absente, pas d'écho chez un spectateur sur haut-parleurs.
- La touche de push-to-talk dans de vrais jeux en plein écran, avec un jeu lancé en administrateur et sous anti-triche (Vanguard, EAC, BattlEye) ; les boutons latéraux de plusieurs souris.
- Les autorisations macOS (partage, surveillance des saisies) : première demande, refus, et tenue après une mise à jour avec la signature ad hoc.
- Le lien d'invitation cliqué depuis un navigateur et une messagerie, application ouverte ou fermée, sur les deux systèmes.
- DeepFilterNet à l'oreille, et le ressenti de sa latence ; « Tester mon micro » avec un vrai micro.
- Le débit sortant d'un vrai serveur sur une connexion domestique, avec plusieurs spectateurs par Internet.
- La lecture du flux H.264 par un vrai navigateur (client web V2) : non vérifiée en V1.2.
- Le rendu GPUI des nouveaux écrans : sélecteur, vidéo, autocomplétion, menu de modération, pastilles.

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
