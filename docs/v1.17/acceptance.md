# Disvoice V1.17 — Recette

Partie V1.17 de [ACCEPTANCE.md](../ACCEPTANCE.md).

Préparée le 02/01/2027 par T293, sur `main` après T292 (T282 à T292), avant le passage de version. Protocole 18, base au format 31 (comme la 0.16), fichier de configuration version 3.

- **F619 à F632 sont faites, et chacune a ses tests.**
- **Une part de F626 attend T294** : l'ancien client contre le serveur courant, possible après la première stable.
- **La publication a tourné en vrai pour le canal `beta`**, à la `0.17.0-beta.1` ([détail](history.md#étape-165)). Le canal `stable` attend la `0.17.0`.
- **Rien n'a été vu à l'écran ni essayé dans un vrai conteneur** ([essais](manual-tests.md)).
- **Un manque trouvé** : après un ajout d'options, revenir à la version d'avant demande de les retirer du fichier ([détail](#retour-en-arrière-et-options-ajoutées)).

## Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité et n'est pas ignoré. Chemins relatifs à `crates/`, sauf `scripts/release/`.

### Versions et publication (§ 1)

| Exigence | État | Tests | À la main |
| --- | --- | --- | --- |
| **F619** tags mobiles | Faite, lancée en vrai pour `beta` | `scripts/release/test_channels.py` `test_semver_order`, `test_each_channel_follows_its_highest_version`, `test_a_channel_never_goes_back`, `test_a_late_lower_stable_version_is_finished`, `test_an_incomplete_version_neither_moves_nor_blocks_a_channel` ; `scripts/release/test_publication.py` `test_stopped_anywhere_then_run_again_it_ends_right`, `test_a_version_without_its_dmg_moves_nothing`, `test_a_missing_image_moves_nothing`. La file d'attente entre deux publications n'a pas de test | T287.1 à T287.4 |
| **F620** origine | Faite | `scripts/release/test_channels.py` `test_a_stable_version_comes_from_stable`, `test_a_beta_comes_from_main`, `test_another_suffix_is_refused`. La CI sur les deux branches et les caches se lisent dans `ci.yml` et `ci-macos.yml` | |
| **F621** liens fixes | Faite, lancée en vrai pour `beta` | `scripts/release/test_publication.py` `test_a_beta_then_a_stable_then_the_next_beta`, `test_a_file_of_beta_is_missing_only_between_two_requests`, `test_a_file_with_another_name_is_refused` | T287.2, T287.4 |

### Protocole (§ 2 et 5)

| Exigence | État | Tests | À la main |
| --- | --- | --- | --- |
| **F622** lecture tolérante | Faite, tests exigés présents | `protocol/src/messages/tests_v18.rs` `what_a_newer_server_adds_is_read`, `a_state_with_unknown_rights_and_elements_is_read`, `a_malformed_message_is_not_an_unknown_one`, `a_value_of_a_client_is_never_read_as_unknown` ; `protocol/src/received/tests.rs` `something_unknown_is_noted_once` ; `server/tests/protocol_v18.rs` `unknown_values_of_a_client_are_refused_and_change_nothing` ; `client-core/tests/between_versions.rs` `a_limit_read_as_another_is_not_written_back`, `a_setting_read_as_unknown_stays`, `a_role_of_an_unknown_kind_stays_ticked` ; `client-core/tests/unknown_values.rs` `no_unknown_value_is_ever_written` ; `music/tests/streams.rs` `unknown_messages_do_not_cut_the_sound` | |
| **F623** versions acceptées | Faite | `protocol/src/auth.rs` `only_versions_under_the_minimum_are_refused` ; `protocol/src/messages/tests_v18.rs` `the_first_frames_are_read_by_every_version` ; `server/tests/protocol_v18.rs` `only_clients_under_the_minimum_are_refused` ; `client-core/tests/between_versions.rs` `the_application_says_which_side_to_update` ; `bot/tests/versions.rs` `the_running_bot_says_which_side_to_update` ; `mcp/tests/versions.rs` `serve_says_which_side_to_update` ; `music/tests/link.rs` `a_newer_server_is_served`, `an_outdated_server_gets_no_proof` ; `music/tests/version_logs.rs` `the_side_to_update_is_said_once` | T283.2, T289.1, T289.2, T290.1 |
| **F624** requêtes entre versions | Faite | `server/tests/handshake.rs` `bad_frames_after_welcome_keep_the_session` ; `protocol/src/requested/tests.rs` `what_cannot_be_read_keeps_its_number` ; `server/tests/partial_settings.rs` `each_setting_alone_leaves_the_others`, `two_admins_at_once_keep_both_changes`, `a_lone_setting_left_out_is_refused` ; `client-core/tests/between_versions.rs` `an_action_the_server_does_not_know_is_said`, `two_admins_change_two_limits_of_the_storage`. Rien à masquer encore dans le client : la règle est écrite (X274) | T288.1, T288.2, T289.3 |
| **F625** signature liée au serveur | Faite, test exigé présent | `protocol/src/auth.rs` `payload_is_domain_then_challenge_then_certificate` ; `server/tests/protocol_v18.rs` `a_challenge_passed_on_by_another_server_is_refused` | T283.1, T283.3 |
| **F626** messages figés | Faite ; l'ancien client contre le serveur courant attend T294 | `protocol/tests/frozen_messages/` `every_frozen_message_keeps_its_meaning`, `every_frozen_block_of_music_keeps_its_bytes`, `every_frozen_signature_is_still_accepted`, `every_variant_has_an_example`, `every_optional_field_is_shown_both_ways`, `the_messages_of_a_frozen_protocol_version_do_not_move`, `a_stable_version_is_frozen` ; `scripts/release/test_frozen.py` `test_a_published_file_never_changes` | |

### Fichier de configuration et base (§ 3 et 4)

| Exigence | État | Tests | À la main |
| --- | --- | --- | --- |
| **F627** options ajoutées | Faite, tests exigés présents | `server/src/config/engine_tests/complete.rs` `each_option_taken_out_comes_back_as_the_database_has_it`, `what_the_file_writes_stays` ; `server/tests/new_options.rs` `each_new_option_comes_with_the_value_of_the_server`, `comments_inside_the_lists_stay`, `a_second_startup_writes_nothing`, `a_file_edited_during_the_update_is_applied_and_completed` ; `server/tests/new_options_limits.rs` `stopped_just_after_the_addition_adds_nothing_more` | T291.1 |
| **F628** option retirée par l'admin | Faite | `server/src/config/engine_tests/complete.rs` `an_option_not_asked_for_stays_absent` ; `server/tests/new_options.rs` `an_option_taken_out_by_the_admin_is_not_put_back`, `a_line_of_the_defaults_taken_out_is_still_refused` ; `server/tests/new_options_limits.rs` `a_wrong_network_is_refused_as_that_of_the_file` ; `server/src/config/engine_tests/rules.rs` `unknown_fields_say_what_to_do` | T293.1 |
| **F629** fichier qu'on ne peut pas écrire | Faite | `server/tests/unwritable_config.rs` `three_startups_in_a_read_only_folder_create_a_single_channel`, `every_block_without_identifier_is_recognized`, `the_warning_says_what_to_do` ; `server/tests/unwritable_config_live.rs` `a_file_that_can_be_written_again_catches_up_by_itself` ; `server/tests/unwritable_config_stops.rs` `stopped_just_after_the_database_creates_nothing_twice` ; `server/tests/new_options_limits.rs` `options_wait_for_a_folder_that_can_be_written` | T286.1 |
| **F630** trop récent | Faite, tests exigés présents | fichier : `server/tests/newer_file.rs` `a_more_recent_file_stops_the_startup_before_any_write`, `a_more_recent_file_creates_nothing` ; base : `server/src/storage/upgrade/tests.rs` `a_more_recent_database_is_refused_untouched`, `the_refusal_names_the_copy_to_put_back` ; `server/tests/upgrade.rs` `a_more_recent_database_stops_the_startup_before_any_write` | T284.1 |
| **F631** copie avant migration | Faite | `server/src/storage/upgrade/tests/copying.rs` `the_copy_is_whole_with_what_the_wal_holds`, `a_new_or_up_to_date_database_is_not_copied`, `three_copies_are_kept_beside_the_other_backups`, `without_a_copy_nothing_is_migrated`, `repeated_failures_keep_the_good_copies` ; `server/tests/upgrade.rs` `an_older_database_is_copied_then_migrated` | T284.1 |
| **F632** fichiers figés | Faite, tests exigés présents | `server/tests/frozen_files.rs` `a_file_of_a_published_version_keeps_its_settings_and_its_comments`, `an_annotated_file_receives_new_options_and_keeps_the_rest`, `a_change_from_a_client_touches_nothing_else_in_the_file` ; `server/tests/frozen_base.rs` `a_database_of_a_published_version_keeps_all_that_it_holds` ; modèle : `server/src/config/engine_tests/model.rs` `every_option_read_is_in_the_provided_file_with_the_same_comment`, et `the_provided_file_and_the_server_have_the_same_options` | T291.1 |

Le temps pris pour compléter le fichier (50 ms au plus) n'est pas mesuré.

## Essais de T293 sur de vrais serveurs

Le 02/01/2027, sur un Mac, binaires de développement, serveur neuf sans membre ni message.

| Essai | Résultat |
| --- | --- |
| Données créées par la `0.16.0-beta.1`, puis démarrage de la branche | Six options ajoutées à la fin du fichier (`[storage]` et `[profile]`), avec leur commentaire ; le reste est identique ; aucune copie de la base, déjà au format 31 |
| Second démarrage | Rien n'est écrit |
| Retour à la `0.16.0-beta.1` sur ces données | Elle démarre, le fichier ne bouge pas |
| Base marquée au format 32 | Refus clair, avec la copie à remettre ; en suivant les étapes, le serveur redémarre et efface le fichier que la base ne connaît pas |
| Option inconnue dans le fichier et dans la version synchronisée | Le serveur ne démarre pas et cite la ligne (le message a été complété depuis) ; une fois l'option retirée du fichier, il démarre |

## Retour en arrière et options ajoutées

Un serveur refuse un fichier qui porte une option inconnue (X280) : il les cite, dix au plus, et dit de les retirer, ou de remettre la version plus récente. Après une mise à jour qui en ajoute, la version d'avant ne démarre donc plus : ni le fichier ni la dernière version synchronisée ne se lisent. Le message de refus de la base (F630) ne parle que de la base. Le [README](../../README.md#mettre-à-jour-et-revenir-en-arrière) dit de retirer ces options. Cela ne touche pas le retour de la `0.17.0-beta.1` à la `0.16.0-beta.1`.

## À finir avant la publication

- Les commandes complètes (`fmt`, trois `clippy`, tests du workspace) sur l'arbre en version `0.17.0-beta.1`.
- Les choix X258 à X284 à valider ([decisions.md](decisions.md#choix-pris-pendant-le-développement)) ; aucun ne bloque.
