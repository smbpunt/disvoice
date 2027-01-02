# Disvoice V1.17 — Tâches terminées

Partie V1.17 de [HISTORY.md](../HISTORY.md).

## Préparation

- [x] **T282** — Règle de compatibilité, spec, exigences et méthode de publication (orchestrateur).
  - **Fait le 01/01/2027** : `CLAUDE.md`, `WORKFLOW.md` (« Publier »), dossier `v1.17` ; les invitations passent dans `v1.18`, les versions suivantes se décalent.

## Étape 160

- [x] **T287** — Publication et CI (dev senior, normale).
  - **Fait le 02/01/2027** : `scripts/release/` (règles pures dans `channels.py`, contrôle de branche, création d'une release, `promote.sh`, seul à déplacer les tags mobiles) ; `promote` et son passage à blanc dans `release.yml` ; noms de fichiers fixes ; CI sur `stable`, caches écrits par `main` seule ; travail « release scripts » dans la CI.
  - **Tests** : 25, avec de faux `gh` et `docker`. F619 : `test_semver_order`, `test_a_channel_never_goes_back`, `test_an_incomplete_version_neither_moves_nor_blocks_a_channel`, `test_stopped_anywhere_then_run_again_it_ends_right`. F620 : `test_a_stable_version_comes_from_stable`, `test_a_beta_comes_from_main`. F621 : `test_a_file_of_beta_is_missing_only_between_two_requests`.
  - **Non vérifié avant une vraie publication** : la file d'attente entre deux `promote`, la copie des images vers les tags mobiles, la préversion `beta`, la bascule en « dernière version ».
  - **Limite** : GitHub peut refuser au workflow de déplacer le tag git `beta` (d'après des tickets, pas sa documentation). Il bouge donc en dernier, et le travail affiche la commande à lancer à la main.
  - **Revue** : `code-review medium`, aucune remarque ; `promote.sh` et le diff de `release.yml` lus par l'orchestrateur.
- [x] **T285** — Options absentes du fichier (dev senior, sensible).
  - **Fait le 02/01/2027** : `config/complete.rs`, pur : `absent_options` donne ce qui manque, `complete` rend le texte complété. Valeurs et commentaires viennent du rendu de l'état de la base : une option ajoutée au rendu est complétée sans code de plus. Insertion dans le texte d'origine (`toml_edit` perdrait les CRLF et le BOM). `[storage]` et `[profile]` entrent dans le modèle. Rien n'est branché avant T291.
  - **F627** : `each_option_taken_out_comes_back_as_the_database_has_it` (chaque option, en LF, en CRLF et sans fin de ligne), `a_file_with_nothing_but_its_blocks_is_completed`, `what_the_file_writes_stays`, `complete_shapes.rs`, `complete_roles.rs`. **F628** : `an_option_not_asked_for_stays_absent`. **F632** : `engine_tests/model.rs`.
  - **Limites** : la réécriture existante (`patch`) change encore les CRLF en LF ; l'en-tête du fichier, écrit deux fois, n'est pas comparé.
  - **Revue** : `code-review medium`, une remarque, corrigée ; code lu par l'orchestrateur.
- [x] **T283** — Protocole 18 (dev senior, sensible).
  - **Fait le 02/01/2027** : `MessageReader` (`protocol/received.rs`), seul endroit qui distingue message connu, inconnu et mal formé ; `known.rs` : variantes `Unknown` lues mais sans forme écrite, éléments inconnus retirés des listes ; requêtes toujours strictes ; `OLDEST_PROTOCOL_VERSION` et `is_accepted_version`, seule règle des deux côtés ; signature sur le défi et le certificat (`disvoice-auth-v2:`). `PROTOCOL.md` : « Compatibilité entre versions », historique des versions rangé à part.
  - **F622** : `what_a_newer_server_adds_is_read`, `a_state_with_unknown_rights_and_elements_is_read`, `a_malformed_message_is_not_an_unknown_one`, `a_value_of_a_client_is_never_read_as_unknown`, `unknown_values_of_a_client_are_refused_and_change_nothing` (vrai serveur). **F623** : `only_versions_under_the_minimum_are_refused`, `only_clients_under_the_minimum_are_refused`, `the_first_frames_are_read_by_every_version`. **F625** : `a_challenge_passed_on_by_another_server_is_refused` (deux vrais serveurs).
  - **Reste** : dire quel côté mettre à jour et finir l'affichage de l'inconnu (T289) ; un ancien client peut écraser un réglage qu'il ne connaît pas (T288, T289).
  - **Mesure** : délai vocal de 67,7 ms au calme ; jusqu'à 88 ms avec deux compilations à côté (charge de 27). Le changement ne touche le son que par trois lignes de `match`.
  - **Revue** : `code-review medium`, six remarques, trois corrigées, trois écrites comme règles ou reportées ; cœur du protocole, serveur et musique lus par l'orchestrateur.
- [x] **T284** — Base trop récente refusée, copie avant migration (dev senior, sensible ; avancée, elle ne dépendait de rien).
  - **Fait le 02/01/2027** : `storage/upgrade.rs`. La version se lit avant toute ouverture en écriture ; la base passe avant le dossier `gifs/` et le certificat. Copie par `VACUUM INTO` sous un nom provisoire, synchronisée puis renommée : `backups/before-migration-<date>-000-v<schéma>.sqlite`, droits 0600, trois gardées. `migration-under-way.txt` évite une copie de plus à chaque redémarrage en boucle.
  - **F630** : `a_more_recent_database_is_refused_untouched`, `a_more_recent_version_still_in_the_wal_is_refused_untouched`, `the_refusal_names_the_copy_to_put_back`, `a_more_recent_database_stops_the_startup_before_any_write` (vrai serveur). **F631** : `the_copy_is_whole_with_what_the_wal_holds`, `three_copies_are_kept_beside_the_other_backups`, `without_a_copy_nothing_is_migrated`, `repeated_failures_keep_the_good_copies`, `an_older_database_is_copied_then_migrated` (vrai serveur).
  - **Limites** : vrai disque plein non essayé ; une horloge fausse donne une date fausse aux copies ; `BACK_TO_30` (`tests/upgrade.rs`) à compléter à la prochaine migration.
  - **Revue** : `code-review medium`, trois remarques corrigées, une écartée (trier les copies par version) ; code lu par l'orchestrateur.
  - **Vérification** : 5 échecs sur 7 580, disque du Mac plein pendant le passage ; les cinq verts relancés. `members_invisible` échoue dès que le vrai disque dépasse 80 % (une `StorageAlert` s'ajoute aux messages comparés) : défaut du test, confié à T292.
- [x] **T286** — Fichier de configuration impossible à écrire (dev senior, sensible).
  - **Cause** : `disvoice.synced.toml` n'était enregistré qu'après l'écriture du fichier ; en échec, chaque démarrage recalculait les mêmes créations.
  - **Fait le 02/01/2027** : ordre base, version synchronisée, fichier (`mirror/settle.rs`). La version synchronisée garde les identifiants que le fichier n'a pas reçus, dans une première ligne de commentaire (`record.rs`) ; un bloc sans `id` est reconnu (`identity.rs`), les changements qui ne valent plus sont écartés (`sieve.rs`).
  - **F629** : `three_startups_in_a_read_only_folder_create_a_single_channel`, `every_block_without_identifier_is_recognized`, `changes_of_the_clients_survive_the_startups`, `the_warning_says_what_to_do`, `a_file_that_can_be_written_again_catches_up_by_itself`, et les cinq arrêts nets de `unwritable_config_stops.rs` (vrai serveur).
  - **Limites** : vrai conteneur non essayé (T286.1) ; SQLite redonne le numéro du dernier canal supprimé, contourné dans `mirror/` seulement (T295) ; un fichier d'ancien format n'est converti qu'au démarrage suivant.
  - **Revue** : `code-review medium`, six remarques corrigées ; code lu par l'orchestrateur.
  - **Vérification** : 7 622 tests verts, trois clippy, délai vocal 76,0 ms.
- [x] **T288** — Le serveur devant un client d'une autre version (dev senior, sensible).
  - **Fait le 02/01/2027** : une requête d'un type inconnu reçoit `unsupported_request`, une requête illisible `malformed_message`, avec leur `request_id` (`protocol/src/requested.rs`) ; la session reste ouverte.
  - **Réglages** : dans `set_storage_limits`, `set_video_limits` et `set_link_preview_settings`, un champ absent laisse le réglage tel quel (`Edit<T>`, `messages/edits.rs`), `null` reste une valeur ; lecture et écriture dans le même travail de base. `set_server_password` sans `password` et `move_channel` sans `category_id` sont refusés.
  - **F624** : `bad_frames_after_welcome_keep_the_session`, `what_cannot_be_read_keeps_its_number`, et les sept tests de `partial_settings.rs` (vrai serveur), dont `two_admins_at_once_keep_both_changes` et `a_locked_quota_is_judged_on_the_result`.
  - **Limites** : le client envoie encore tout le groupe (T289) ; la version de l'autre côté n'est pas gardée en session, `PROTOCOL.md` dit où la mettre.
  - **Revue** : `code-review medium`, une remarque corrigée ; code lu par l'orchestrateur.
  - **Vérification** : 7 636 tests verts, trois clippy, délai vocal 66,9 ms.
- [x] **T289** — L'application, le bot et le MCP devant un serveur d'une autre version (dev senior, sensible).
  - **Fait le 02/01/2027** : le refus dit quel côté mettre à jour (`Outdated`, `servers/policy.rs`), `unsupported_request` a son texte, et ce que l'application ne connaît pas est dit quand même (`i18n/versions.rs`).
  - **Réglages** : les limites des vidéos, du stockage et les aperçus n'envoient que ce qui a changé. Une valeur lue `Unknown` est arrêtée avant l'envoi, à un seul endroit (`servers/reserved.rs`).
  - **F623** : `the_application_says_which_side_to_update`, `bot/tests/versions.rs`, `mcp/tests/versions.rs`. **F624** : `two_admins_change_two_limits_of_the_videos` et ses deux voisins (vrai client, vrai serveur), `an_action_the_server_does_not_know_is_said`. **F622** : `a_limit_read_as_another_is_not_written_back`, `a_setting_read_as_unknown_stays`, `a_role_of_an_unknown_kind_stays_ticked`, `no_unknown_value_is_ever_written`.
  - **Limites** : deux admins qui changent la même liste en même temps, la dernière écriture gagne ; requête inconnue non essayée par le bot, qui passe par les outils du MCP.
  - **Revue** : `code-review medium`, une remarque corrigée ; code lu par l'orchestrateur, un test resserré à sa demande.
  - **Vérification** : 7 661 tests verts, trois clippy, délai vocal 66,6 ms.
- [x] **T290** — Le programme de musique devant un serveur d'une autre version (dev senior, sensible).
  - **Fait le 02/01/2027** : un message inconnu avec un `request_id` reçoit aussitôt `failed` / `internal` (`CompanionOrder`, `protocol/src/received.rs`), au lieu de 65 s d'attente ; les morceaux en cours ne sont pas coupés. Le journal des deux côtés dit une fois quel côté mettre à jour.
  - **Règles écrites** (`PROTOCOL.md`, « D'une version à l'autre ») : trames binaires, nouveau message sur un morceau, tri du programme dans `Connection::send`. `MUSIC.md` : même version conseillée, plus obligatoire.
  - **F622** : `unknown_messages_do_not_cut_the_sound`, `an_unknown_request_gives_its_number`, `a_newer_program_adds_fields_but_no_values` (vrai serveur). **F623** : `a_newer_server_is_served`, `an_outdated_server_gets_no_proof`, `the_side_to_update_is_said_once`, `a_program_too_old_is_news_once`.
  - **Limites** : serveur trop ancien pour le programme, seul le journal du programme le dit ; le tri de `Connection::send` n'existe pas encore, il n'y a rien à trier (T292).
  - **Revue** : `code-review medium`, une remarque corrigée ; code lu par l'orchestrateur.
  - **Vérification** : 7 667 tests verts, trois clippy, délai vocal 67,4 ms.
- [x] **T291** — Fichier complété au démarrage (dev senior, sensible).
  - **Fait le 02/01/2027** : `mirror/options.rs` et `mirror/known.rs` ajoutent au démarrage les options absentes, avec leur commentaire et la valeur de la base ; `disvoice.synced.toml` retient celles qui attendent et celles que l'admin a retirées. Un fichier plus récent est refusé avant l'ouverture de la base. `config_version` reste à 3 ; la règle de son prochain changement est dans `PROTOCOL.md`.
  - **F627** : `each_new_option_comes_with_the_value_of_the_server`, `comments_inside_the_lists_stay`, `a_second_startup_writes_nothing`, `a_client_plans_and_applies_after_the_addition`. **F628** : `an_option_taken_out_by_the_admin_is_not_put_back`, `a_line_of_the_defaults_taken_out_is_still_refused`, `without_synchronized_version_the_database_completes_the_file`. **F629** : `options_wait_for_a_folder_that_can_be_written`, `a_file_put_back_still_receives_its_options`. **F630** : `a_more_recent_file_stops_the_startup_before_any_write`, `a_more_recent_file_creates_nothing`.
  - **Repris après l'essai de T293** : deux ports identiques sont dits du fichier, avec la ligne, et non de la base (`a_wrong_network_is_refused_as_that_of_the_file`, `a_synchronized_version_with_a_wrong_network_is_ignored`) ; les champs inconnus sont cités d'un coup, avec quoi faire (`unknown_fields_say_what_to_do`).
  - **Limites** : une option facultative retirée avant la première mise à jour revient une fois ; serveur démarré sans son fichier, puis ancien fichier remis sans une nouvelle ligne de `[defaults]` : refusé ; les CRLF passent en LF ; le refus d'un fichier que l'ajout abîmerait n'a pas de test.
  - **Revue** : `code-review medium`, deux remarques corrigées, puis aucune sur la reprise ; code lu par l'orchestrateur.
- [x] **T292** — Fichiers et messages figés (dev senior, sensible).
  - **Fait le 02/01/2027** : un exemple de chaque message, valeur et champ facultatif (`crates/protocol/tests/frozen_messages/catalog/`) ; jeux figés de la 0.17 pour les messages, la musique, les signatures, le fichier fourni, un fichier annoté et une base ; modèles de douze bêtas. `scripts/freeze.sh` écrit le jeu d'une stable, `scripts/release/check-frozen.sh` refuse en CI qu'il change ensuite.
  - **F626** : `every_frozen_message_keeps_its_meaning`, `every_frozen_block_of_music_keeps_its_bytes`, `every_frozen_signature_is_still_accepted`, `every_variant_has_an_example`, `the_messages_of_a_frozen_protocol_version_do_not_move`, `a_stable_version_is_frozen`. **F632** : `a_file_of_a_published_version_keeps_its_settings_and_its_comments`, `an_annotated_file_receives_new_options_and_keeps_the_rest`, `a_change_from_a_client_touches_nothing_else_in_the_file`, `the_provided_file_and_the_server_have_the_same_options`, `a_database_of_a_published_version_keeps_all_that_it_holds`.
  - **Défaut corrigé** : une valeur inchangée n'est plus réécrite ; les commentaires d'une liste `rights = [ … ]` restent (`engine_tests/kept.rs`).
  - **Tests** : l'alerte de stockage ne dépend plus du disque de la machine ; la base au format 30 est un vrai fichier (`version_30.sqlite`), obtenu en défaisant la migration 31.
  - **Limites** : quand une liste change vraiment, ses commentaires intérieurs peuvent se perdre ou se décaler ; une borne abaissée n'est pas détectée à coup sûr ; l'API HTTP des fichiers n'est pas figée ; `annotated.toml` se complète à la main avant chaque stable.
  - **Revue** : `code-review medium`, aucune remarque ; code et scripts lus par l'orchestrateur.

## Hors plan

- [x] **Test du partage sous Windows** (dev senior, 02/01/2027). `both_versions_follow_a_new_source_without_the_viewers_doing_anything` a échoué deux fois dans la CI Windows : 960×540 au lieu de 1280×720.
  - **Cause** : sur une machine chargée, le serveur croit la connexion du spectateur lente et lui sert la version légère, ce que F487 demande. Reproduit sur le Mac, avec le code de T288 aussi (2 fois sur 24) : pas une régression. Très probable pour la CI, non prouvé, ses journaux ne donnant que la taille.
  - **Correction** : les deux spectateurs du test passent par `LossyProxy`, qui ne dit rien de leur connexion ; 24 réussites sur 24 sous la même charge. Trois pannes volontaires restent refusées.
  - **À étudier** (F487) : sur un Mac saturé, l'image est revenue en 1 s, en 14 s, et pas encore après 38 s. Cause non cherchée.
  - **Autre test exposé** : `a_viewer_sees_the_shared_screen_and_hears_it_in_stereo` (`chain.rs`), jamais vu en échec.
- [x] **Permissions de `disvoice.toml`** (dev senior, 02/01/2027). Chaque réécriture ouvrait à tous un fichier réservé (0600 devenait 0644) et remplaçait un lien symbolique par un fichier ; T291 rendait ces réécritures plus fréquentes.
  - **Correction** : `mirror/access.rs`, `mirror/write.rs`. Permissions gardées, propriétaire et groupe aussi quand le système le permet ; la cible d'un lien est remplacée, pas le lien ; `disvoice.synced.toml` et `disvoice.toml.v2` ne sont pas plus ouverts que l'original. Le refus d'une base trop récente dit aussi de retirer les options nouvelles du fichier.
  - **Tests** : `config_permissions.rs` (`a_reserved_file_stays_reserved`, `a_link_stays_a_link`, `a_broken_link_is_told_and_left`, `a_loop_of_links_stops_the_startup`, `the_copy_of_an_older_file_is_as_reserved`) et `going_back.rs` (`the_advice_followed_gives_a_server_that_starts`), vus en échec sur l'ancien code.
  - **Limites** : les ACL sont perdues, comme avant ; si le serveur ne peut pas laisser le fichier à son propriétaire, il en devient propriétaire et l'avertit. Serveur root et vrai conteneur non essayés.
  - **Revue** : `code-review medium`, cinq remarques, trois corrigées, deux écartées (ACL, fichier supprimé recréé en 0644) ; code final lu par l'orchestrateur.
- [x] **Modification de `disvoice.toml` perdue** (dev senior, 02/01/2027). `a_key_withdrawn_live_disconnects_the_program` a échoué une fois sous Linux, dans le passage à blanc de la publication.
  - **Cause** : le serveur lisait le fichier, écrivait sa version, attendait le disque, puis remplaçait le fichier ; une modification faite pendant cette attente (6 à 9 ms sur le Mac) disparaissait sans un mot. Défaut de la V1.1, exposé dans ce test par T291. Reproduit sur le Mac (17 fois sur 48 avec T291, 0 avant) ; très probable pour la CI, non prouvé.
  - **Correction** : la version du serveur est prête à côté, puis le fichier est relu juste avant d'être remplacé ; s'il a changé, le texte de l'admin reste et s'applique (`mirror/write.rs`). Une modification de même taille et de même date est vue, et un fichier illisible un instant est relu (`mirror/watch.rs`).
  - **Tests** : `an_edit_made_while_the_server_writes_is_not_overwritten`, `an_edit_of_the_same_size_at_the_same_date_is_seen`, `a_file_that_could_not_be_read_is_tried_again`, `a_file_closed_while_the_server_writes_is_not_opened_again`, `a_file_at_rest_is_not_read`.
  - **Limite** : il reste une fenêtre d'environ 1 ms entre la dernière lecture et le remplacement ; la fermer demanderait un code propre à chaque système. Linux et Windows : vus par la CI seulement.
  - **Revue** : `code-review medium`, une remarque corrigée ; code lu par l'orchestrateur.

## Étape 165

- [x] **T293** — `0.17.0-beta.1` (normale).
  - **Publiée le 02/01/2027**, tag sur `6e92747f`, après l'accord de Bastien : deux passages à blanc (le second vert), puis la publication, verte du premier coup.
  - **Vérifié en ligne** : pour le serveur et la musique, `0.17.0-beta.1` et `beta` ont la même empreinte (amd64 et arm64) ; les deux préversions GitHub ont le même `.zip` et le même `.dmg` ; le tag git `beta`, créé par le workflow, est sur le même commit. Ni `stable` ni `latest`.
  - **Reste à voir** : le tag git `beta` déplacé, et non créé, à la prochaine bêta (T287.3) ; la file d'attente entre deux publications.
