# Disvoice V1.13 — Recette

Partie V1.13 de [ACCEPTANCE.md](../ACCEPTANCE.md).

## Recette V1.13

Passe T201, le 25/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `v1.13/t200` à `e302af21` (T188 à T200 fusionnées), plus le passage de version (`0.13.0-beta.2`, protocole 13, migration 0025).

- **Aucune exigence non tenue trouvée, et aucun test exigé ne manque** à F493 ni à F511. Les phrases tenues plus faiblement que leur texte sont dites dans les tableaux.
- **Rien de la V1.13 n'a été vu par quelqu'un à l'écran, ni sous Windows.** Le client a tourné sur ce Mac pendant T191, T192, T195 et T200, lu dans ses journaux ; l'aspect n'a pas été regardé. T201 ne l'a pas lancé.
- **Une décision attend une mesure** : le fond animé sera-t-il fixe par défaut sous Windows ? C'est l'essai T188.1.
- **Deux cibles ne sont pas prouvées** : le changement de thème en moins de 200 ms n'est pas mesuré ; la mémoire du client avec une image de fond dépasse 150 Mo (X8).
- T201 n'a changé aucun code du client ni du serveur, seulement l'outil de test de charge (ci-dessous).

### Le spectateur figé de la 0.12.0-beta.1 est corrigé

Après une mauvaise passe du réseau, un spectateur dont le serveur avait coupé toutes les vidéos (F487) pouvait ne jamais les revoir. **Corrigé depuis la `0.13.0-beta.1`** (commit `d2ab4938`) : dans la vraie chaîne, 1 figé sur 20 avant, 120 sur 120 reviennent après, en 12,9 secondes au plus. Mesures du correctif, non refaites ici.

Tests : `server/src/voice/screen/peer/tests/pacing.rs` `a_link_left_congested_with_nothing_to_send_is_found_again`, `a_link_left_lossy_with_only_a_sound_to_send_is_found_again` ; `server/src/voice/screen/downlink.rs` `a_link_that_says_nothing_any_more_is_estimated_again`. Sur un vrai réseau : T201.1.

### Une course dans l'outil de test de charge est corrigée

`eight_clients_on_two_channels_pass_the_load_test` a échoué une fois sur la CI de `main` : une trame « mal attribuée », aucune perdue. Le serveur n'est pas en cause. Un client simulé pouvait recevoir la première trame d'un locuteur avant d'avoir vu la phase de chauffe, donc avant de savoir qui attendre. Il prend maintenant en compte la phase publiée avant de compter la trame. Une trame du mauvais émetteur reste une erreur.

Tests : `client-cli/src/loadtest/client/tests.rs` `a_frame_that_outruns_the_warm_up_is_from_an_expected_speaker` et `the_frame_that_meets_the_end_is_counted`, qui échouent sans le correctif ; `a_frame_from_someone_else_stays_misattributed`. Test de charge répété 60 fois, dont 40 sous charge : 60 réussites. L'ancien code réussit aussi ces 60 essais ici : la répétition ne prouve donc pas le correctif, les tests ci-dessus oui.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité (script en bas de page) et a été lu. Chemins relatifs à `crates/`.

- `client/src/views/tests/` lit le **texte du code** des vues : ces tests ne dessinent rien.
- `client-core/src/app/model/tests/` joue le modèle sans réseau.
- `client-core/src/app/runtime/tests/` et `server/tests/` démarrent un vrai serveur ; `server_theme/hostile.rs` joue un faux serveur qui ment.

| Exigence | Tests | Ce que ça ne prouve pas, ou ce qu'il faut savoir | À la main (non fait) |
| --- | --- | --- | --- |
| F490 trois thèmes sombres, partout, sans rien changer d'autre | `client/src/theme/keys.rs` `a_theme_changes_no_size`, `only_the_new_themes_have_a_halo` ; `client/src/theme/backdrop.rs` `each_new_theme_has_its_motif` ; `client-core/tests/f491_alerts.rs` `no_view_asks_which_theme_applies` ; `client-core/tests/f156_style.rs` `views_take_their_style_from_the_theme` ; `client/src/views/tests/themes.rs` `the_halo_is_around_the_large_pictures_of_the_call`, `the_bar_of_the_current_channel_moves_nothing` ; `client-core/src/app/model/tests/theme_menu.rs` `the_menu_has_the_system_then_disvoice_then_the_imported` ; `theme/src/contrast/tests.rs` `only_light_is_not_dark` | **La barre sombre des fenêtres à part n'a pas de test** : relue dans `views/system_bar.rs`. « Cyberpunk » et « Tron » : cherchés dans tout le dépôt par T201, ils ne sont que dans les documents de suivi (PLAN, spec, exigences, recette) ; aucun test ne le garde | T191.1, T191.2, T191.5, T191.6 |
| F491 une couleur par sens | `client/src/theme/keys.rs` `an_error_is_not_a_deletion`, `a_priority_speaker_has_a_ring_of_its_own`, `the_new_themes_have_grey_initials_and_five_folder_colors`, `the_surround_of_a_video_is_black_in_every_theme` ; `client/src/views/widgets/ring.rs` `each_way_to_speak_has_its_ring` ; `client-core/tests/f491_alerts.rs` `no_view_draws_an_error_with_the_color_of_a_deletion`, `what_fails_reads_the_color_of_the_alerts` ; `client/src/views/tests/themes.rs` `leave_has_its_own_button`, `folders_have_their_own_colors`, `the_knob_of_a_switch_changes_with_it` | Une nouvelle erreur dessinée avec la couleur ordinaire du texte ne serait pas vue | T191.4 |
| F492 4,5:1 pour tout texte, 3:1 pour anneaux et pastilles | `theme/src/contrast/tests.rs` `the_new_themes_are_readable_everywhere`, `the_halo_and_the_shadow_of_a_panel_count`, `the_backdrop_counts`, `blobs_add_up_where_they_can_meet`, `the_ratio_is_that_of_wcag` | **Plus faible que « tous les couples du client »** : la liste des couples (`contrast/pairs.rs`) est tenue à la main. Un texte posé demain sur un nouveau fond et oublié dans la liste ne serait pas vu. Une grille ou un horizon qui croise un texte n'est pas compté, comme prévu : 3,69:1 au pire | T191.1 |
| F494 un menu, un aperçu, « Système » inchangé | `client-core/src/app/model/tests/theme_menu.rs` `the_menu_has_the_system_then_disvoice_then_the_imported`, `a_theme_of_the_menu_applies_at_once`, `only_the_appearance_tab_previews_the_theme` ; `client-core/src/app/themes/tests.rs` `system_follows_the_system`, `a_chosen_theme_ignores_the_system` ; `client-core/src/app/interface_prefs/tests.rs` `the_five_themes_are_kept` ; `client/src/views/tests/theme_page.rs` `the_themes_are_a_menu_with_one_preview`, `the_preview_draws_the_backdrop_of_the_window` | — | T190.2, T195.1, T195.2 |
| F495 polices des titres, rien de coupé | `client/src/theme/keys.rs` `each_theme_has_the_fonts_of_its_titles` ; `client/src/fonts.rs` `every_font_of_a_theme_is_embedded_at_its_weight`, `every_embedded_font_has_the_french_signs`, `no_sign_of_a_title_leaves_its_line` ; `client/src/views/tests/themes.rs` `titles_take_the_fonts_of_the_theme`, `a_line_is_cut_once_its_width_is_known` | Les contours sont lus dans les fichiers de police ; le rendu de GPUI n'est pas testé | T191.3, T195.7 |
| F496 les taches dérivent, le reste non, 12 images par seconde au plus | `client-core/src/app/backdrop/drift/tests.rs` `a_blob_stays_within_its_reach`, `a_blob_moves_without_a_jump`, `a_shifted_blob_is_drawn_on_its_pixel`, `a_timer_exists_only_while_the_backdrop_moves`, `light_and_dark_never_drift` ; `client-core/src/app/model/tests/backdrop.rs` `only_the_new_themes_move` | La cadence est celle demandée à la minuterie ; les images vraiment dessinées ont été comptées par T188 sur un prototype | T192.1, T192.4 |
| F497 le fond s'arrête quand il ne sert pas | `client-core/src/app/backdrop/drift/tests.rs` `the_backdrop_moves_only_if_nothing_holds_it`, `a_timer_exists_only_while_the_backdrop_moves`, `a_stop_does_not_move_the_backdrop` ; `client-core/src/app/model/tests/backdrop.rs` `the_backdrop_stops_when_out_of_sight_or_asked` ; `client-core/src/app/runtime/tests/desktop.rs` `fewer_animations_are_read_at_launch_and_on_each_return` ; `platform/src/motion/macos.rs` `the_setting_of_this_mac_is_read` ; `platform/src/motion/windows.rs` `the_animations_of_windows_give_the_setting`, `the_setting_of_this_windows_is_read` | Test demandé, présent. Que la vue transmette bien l'état de la fenêtre est relu, pas testé. **Une fenêtre active mais recouverte par une autre toujours au premier plan continue de bouger** (X9, accepté) | T192.2, T193.1 à T193.3, T188.4 |
| F498 « Fond fixe » | `client-core/src/app/model/tests/backdrop.rs` `a_fixed_backdrop_holds_for_every_theme` ; `client-core/src/app/model/tests/theme_menu.rs` `the_backdrop_is_fixed_from_the_tab` ; `client-core/src/app/interface_prefs/tests.rs` `the_backdrop_moves_unless_saved_fixed` ; `client/src/views/tests/theme_page.rs` `the_fixed_backdrop_is_a_box_of_the_tab` | Thème de serveur : le réglage est lu hors de tout thème, pas de test propre | T192.3 |
| F499 un fichier de valeurs, borné | `theme/tests/refusals.rs` `each_missing_key_is_reported`, `each_table_refuses_an_unknown_key`, `each_number_has_its_bounds`, `the_name_is_checked` ; `theme/tests/hostile.rs` `the_weight_is_checked_first`, `damaged_files_always_get_an_answer`, `deep_files_are_refused_without_a_deep_stack` ; `theme/src/name.rs` `a_name_that_looks_like_a_built_in_one_is_reserved`, `a_name_is_counted_in_characters`, `a_name_has_nothing_invisible`, `an_image_name_never_leaves_its_folder` ; `theme/src/scan.rs` `what_no_theme_needs_is_refused_where_it_is` | Un émoji composé est refusé (X6) | — |
| F500 tous les problèmes d'un coup | `theme/tests/listing.rs` `every_problem_is_listed_with_its_line`, `the_problem_of_the_image_joins_the_others`, `a_malformed_file_gives_a_single_line` ; `theme/tests/refusals.rs` `the_format_is_checked` ; `theme/tests/hostile.rs` `the_list_of_problems_is_bounded` ; `client-core/src/app/themes/tests/import.rs` `all_the_problems_are_listed_with_that_of_the_image` ; `client-core/src/i18n/themes_tests.rs` `each_problem_has_its_sentence_in_both_languages`, `a_problem_is_placed_by_its_line_and_its_key` ; `client-core/src/app/model/tests/themes.rs` `a_refused_import_changes_nothing` ; `client-core/src/app/model/tests/theme_menu.rs` `a_refused_file_lists_its_problems` ; `client-core/src/app/runtime/tests/themes.rs` `a_refused_import_leaves_the_folder_as_it_was` | Fichier trop lourd : une seule ligne aussi, ce que F500 ne dit pas mais que THEMES.md dit | T195.3 |
| F501 avertissement de contraste | `theme/src/contrast/tests.rs` `a_color_gives_one_warning_with_its_worst_place`, `only_texts_give_warnings`, `the_image_counts_under_its_veil`, `a_text_between_two_tones_vanishes` ; `client-core/src/app/themes/tests/import.rs` `a_light_image_under_a_thin_veil_warns_without_refusing` ; `client-core/src/app/model/tests/theme_menu.rs` `the_warnings_of_an_import_are_listed` ; `client-core/src/i18n/themes_tests.rs` `a_warning_names_its_ground_and_its_contrast` | Même liste de couples que F492, même réserve | — |
| F502 image de fond | `theme/src/image.rs` `the_weight_has_a_bound`, `the_pixels_have_a_bound`, `a_prepared_image_is_within_its_side_and_its_pixels` ; `client-core/src/app/themes/tests/import.rs` `an_image_that_does_not_suit_is_refused`, `an_image_that_announces_too_many_pixels_is_refused_on_its_header`, `a_link_or_a_named_pipe_is_not_an_image`, `an_image_is_kept_upright_without_its_metadata`, `a_large_image_is_reduced`, `a_transparent_image_is_reduced_without_dark_fringes` ; `client-core/src/app/backdrop/motifs.rs` `an_image_covers_the_window_without_distortion` ; `client/src/theme/backdrop.rs` `an_image_has_its_veil` ; `theme/tests/refusals.rs` `the_image_is_checked` | Une image carrée est réduite à 1 920 pixels, pas 2 560 (X8) | T194.1, T194.4, T192.5 |
| F503 importer, remplacer, 32 au plus | `client-core/src/app/runtime/tests/themes.rs` `a_theme_is_imported_kept_replaced_and_removed`, `the_image_comes_with_the_colors` ; `client-core/src/app/model/tests/themes.rs` `an_imported_theme_joins_the_menu_and_applies`, `a_theme_of_the_same_name_is_replaced_only_once_confirmed`, `the_same_theme_again_asks_nothing`, `a_33rd_theme_is_refused` ; `client-core/src/app/themes/tests/disk.rs` `the_themes_are_read_back`, `a_refused_writing_keeps_the_former_theme` ; `client/src/views/tests/theme_page.rs` `an_import_starts_from_one_file` | Le vrai sélecteur de fichier n'est jamais ouvert | T195.4, T194.1 |
| F504 retirer, illisible, jamais bloquant | `client-core/src/app/model/tests/themes.rs` `a_theme_is_removed_once_confirmed` ; `client-core/src/app/model/tests/theme_menu.rs` `an_unreadable_theme_is_greyed_with_its_reason`, `a_chosen_theme_that_cannot_be_read_says_so`, `a_chosen_theme_whose_file_has_gone_says_so` ; `client-core/src/app/themes/tests/disk.rs` `a_damaged_file_is_listed_with_its_reason`, `a_theme_of_a_later_format_says_so`, `a_strange_folder_does_not_prevent_the_launch`, `a_theme_removed_leaves_nothing` ; `client-core/src/app/themes/tests.rs` `the_system_replaces_a_theme_that_cannot_be_read` ; `client-core/src/app/runtime/tests/themes.rs` `a_damaged_theme_does_not_prevent_the_launch` | — | T194.2, T194.3, T195.5 |
| F505 documentation | `theme/tests/documentation.rs` `the_documented_keys_are_those_of_the_code`, `the_example_imports_without_problem_or_warning`, `the_example_of_an_image_replaces_the_blob_without_warning` ; `client-core/src/app/themes/tests/import.rs` `the_example_of_the_documentation_is_imported` ; `client-core/src/i18n/themes_tests.rs` `the_documentation_quotes_what_the_client_says` ; `client-core/src/i18n/server_theme.rs` `the_documentation_names_the_buttons` | Tests demandés, présents. **Les bornes écrites dans le document ne sont comparées au code par aucun test** ; T201 les a comparées à la main, toutes justes | T196.1, T196.2 |
| F506 un admin donne, remplace, retire, en direct | `server/tests/server_theme.rs` `a_theme_is_imported_replaced_and_removed`, `an_upload_serves_only_its_target_and_its_session`, `a_refreshed_view_names_the_theme` ; `server/tests/server_theme_order.rs` `two_imports_at_once_end_on_the_stored_theme`, `an_import_and_a_removal_at_once_leave_one_or_nothing`, `a_newcomer_misses_no_change` ; `client-core/src/app/model/tests/admin_theme.rs` `a_member_has_no_screen`, `the_problems_are_told_before_any_sending`, `the_warnings_come_with_the_question`, `a_demoted_admin_loses_the_screen` ; `client-core/src/app/model/tests/admin_theme_sending.rs` `an_image_goes_before_its_theme`, `a_theme_without_an_image_is_one_request` ; `client-core/src/app/model/tests/admin_theme_leaving.rs` `a_cut_connection_blocks_nothing`, `a_demotion_stops_the_sending` ; `client-core/src/app/runtime/tests/server_theme/import.rs` `an_admin_gives_replaces_and_removes_a_theme` ; `client/src/views/tests/admin_theme.rs` `the_theme_is_a_tab_of_the_admin_menu`, `the_tab_draws_what_the_model_says` | De bout en bout, avec un second client resté connecté | T200.1 à T200.6 |
| F507 personne ne croit personne | `server/tests/server_theme.rs` `a_member_is_refused_at_every_step`, `an_admin_demoted_before_the_import_is_refused`, `a_demotion_counts_before_the_session_reads_it` ; `server/tests/server_theme_refusals.rs` `hostile_values_leave_the_theme`, `hostile_images_leave_the_theme`, `the_weight_of_an_image_is_bounded`, `an_expired_upload_leaves_the_theme` ; `server/tests/protocol_v13.rs` `a_member_changes_no_theme_and_writes_nothing`, `frames_out_of_bounds_are_malformed` ; `server/src/server_theme/store/tests.rs` `a_refusal_changes_nothing_on_both_stores` ; `server/src/server_theme/check/tests.rs` `values_and_image_go_together`, `an_image_is_what_was_announced`, `damaged_images_never_panic` ; `client-core/src/app/themes/tests/server.rs` `a_theme_of_a_server_is_checked_again`, `an_image_is_the_announced_one`, `a_huge_image_is_refused_on_its_header` ; `client-core/src/app/runtime/tests/server_theme/hostile.rs` `an_invalid_theme_is_ignored`, `a_theme_applies_without_an_image_that_lies` | Le serveur lit l'en-tête de l'image, pas ses pixels : une image coupée après l'en-tête est acceptée, et chaque client applique le thème sans elle | — |
| F508 où le thème du serveur s'applique | `client-core/src/app/model/tests/server_theme_screens.rs` `the_rule_reads_the_screen_the_panel_and_the_box`, `each_server_shows_its_own_theme`, `what_opens_over_the_server_keeps_its_theme`, `a_call_on_another_server_changes_nothing`, `the_home_never_takes_the_theme_of_a_server` ; `client-core/src/app/runtime/tests/server_theme.rs` `a_member_sees_the_theme_of_a_server_change` | Test demandé, présent. Fenêtres à part : un seul thème pour toutes les fenêtres du client, donc le même ; pas de test propre | T199.1, T199.2, T199.6 |
| F509 copie, rien en double, image étalée | `client-core/src/app/model/tests/server_theme.rs` `a_kept_theme_is_never_asked_again`, `the_former_theme_stays_until_the_new_one_is_there`, `a_forgotten_server_takes_its_copy_with_it` ; `client-core/src/app/model/tests/server_theme_image.rs` `an_image_is_asked_only_on_screen`, `the_image_of_a_live_change_waits`, `the_theme_applies_before_its_image_and_without_it`, `one_image_is_in_memory` ; `client-core/src/app/themes/tests/session.rs` `a_server_is_never_asked_in_a_loop`, `an_image_is_asked_once` ; `client-core/src/app/themes/tests/server.rs` `each_server_has_its_own_copy`, `a_file_that_is_not_a_valid_copy_is_erased` ; `client-core/src/app/runtime/tests/server_theme.rs` `a_kept_theme_needs_nothing_from_the_server`, `a_removed_theme_leaves_the_member` | Requêtes et téléchargements comptés, vrai serveur, serveur éteint compris. Les 10 secondes sont l'attente avant de demander l'image ; le téléchargement s'y ajoute | T199.3, T199.5 |
| F510 « Ignorer les thèmes des serveurs » | `client-core/src/app/model/tests/server_theme.rs` `ignored_themes_are_neither_applied_nor_asked`, `an_answer_that_comes_once_ignored_is_dropped` ; `client-core/src/app/runtime/tests/server_theme.rs` `ignored_themes_are_not_downloaded` ; `client-core/src/app/interface_prefs/tests.rs` `the_themes_of_the_servers_are_followed_unless_saved_ignored` ; `client-core/src/app/model/tests/admin_theme.rs` `ignored_themes_are_explained` ; `client/src/views/tests/theme_page.rs` `ignoring_the_server_themes_is_a_box_of_the_tab` | — | T199.4 |
| F512 quota, stockage, nettoyages, jeton, fichier | `server/tests/server_theme_storage.rs` `the_total_quota_counts_the_image`, `the_image_counts_in_no_member_quota`, `cleanups_and_retention_leave_the_theme`, `a_shared_content_outlives_the_theme`, `the_configuration_does_not_know_the_theme` ; `server/tests/server_theme.rs` `nothing_is_told_before_the_password`, `the_token_of_an_ended_session_is_refused`, `a_theme_is_imported_replaced_and_removed` ; `server/tests/server_theme_order.rs` `a_download_under_way_goes_to_its_end` ; `server/src/server_theme/store/tests.rs` `a_lowered_quota_refuses_an_image_on_both_stores`, `a_shared_content_stays_until_its_last_reference_on_both_stores` ; `server/src/storage/migrations/tests_0025.rs` `the_theme_references_its_background`, `uploads_contents_and_references_go_through` | Seule l'image compte dans le quota ; les valeurs, 16 Kio au plus, sont dans le poids de la base (X28) | T200.4 |
| F513 un thème ancien continue de marcher | `theme/src/read/tests.rs` `a_key_added_since_takes_the_value_of_its_neighbor`, `a_key_removed_since_is_ignored_in_an_older_file_only`, `a_key_of_today_is_required_in_a_file_of_today`, `every_later_key_takes_from_one_of_the_same_kind` ; `theme/tests/identity.rs` `the_keys_of_the_format_are_frozen_with_its_number` ; `server/tests/theme_format.rs` `the_format_of_the_themes_is_tied_to_the_protocol`, `a_changed_key_needs_both_numbers`, `a_bound_changes_the_fingerprint` ; `server/tests/server_theme_storage.rs` `a_theme_goes_through_restarts_and_formats` | Test demandé, présent, sur une table fictive : il n'existe encore qu'un format, aucune vraie montée n'a eu lieu. Le test figé ne voit pas qu'on modifie une ligne existante, ni les règles sur les noms | — |

F493 et F511 sont plus bas, phrase par phrase.

### F493, phrase par phrase : « Clair » et « Sombre » ne bougent pas

| Phrase | Tests | Tenu |
| --- | --- | --- |
| Les cinq thèmes dans le format d'un thème importé, lus par le même code | `theme/tests/identity.rs` `the_built_in_themes_read_like_imported_ones` ; `client-core/src/app/themes/tests.rs` `the_client_starts_with_the_themes_it_can_read` | oui |
| Mêmes couleurs | `theme/tests/identity.rs` `every_color_is_the_one_of_before`, `the_tints_are_those_of_before`, `the_added_keys_show_what_was_there` ; `client/src/theme/identity.rs` `every_color_drawn_is_the_one_of_before`, `every_tint_drawn_is_the_one_of_before` ; `client/src/theme/keys.rs` `the_split_keys_draw_what_was_there` | oui, dans le fichier puis dans la couleur donnée à GPUI |
| Mêmes ombres | `theme/tests/identity.rs` `the_shadows_are_those_of_before` ; `client/src/theme/identity.rs` `every_shadow_drawn_is_the_one_of_before` ; `client/src/theme/keys.rs` `only_the_new_themes_have_a_halo` | oui |
| Même fond | `theme/tests/identity.rs` `the_backdrop_is_the_one_of_before` ; `client/src/theme/identity.rs` `the_backdrop_is_drawn_from_the_values_of_the_theme` ; `client/src/theme/backdrop.rs` `light_and_dark_have_no_motif` ; `client-core/tests/f493_backdrop.rs` `the_blobs_are_at_the_same_place_as_before` ; `client-core/src/app/backdrop/drift/tests.rs` `light_and_dark_never_drift` | oui |
| Seule différence : l'anneau d'un prioritaire | `client/src/theme/keys.rs` `a_priority_speaker_has_a_ring_of_its_own` ; `client/src/views/widgets/ring.rs` `each_way_to_speak_has_its_ring` | oui pour le thème. Le menu d'administration, lui, passe de 640 à 730 points dans tous les thèmes (X36) : ce n'est pas le thème, mais ça se voit |
| *Test* : comparées sans tolérance à une copie figée | `theme/tests/identity.rs` `every_color_is_the_one_of_before` ; `client/src/theme/identity.rs` `every_color_drawn_is_the_one_of_before` | oui, égalité exacte |
| *Test* : mêmes octets pour les images du fond | `client-core/tests/f493_backdrop.rs` `the_blobs_have_the_same_bytes_as_before`, `the_grain_has_the_same_bytes_as_before` | oui |
| Le choix gardé avant la V1.13 est relu | `client-core/src/app/interface_prefs/tests.rs` `the_five_themes_are_kept`, `an_unknown_theme_is_the_system_one` | oui |

**La copie figée est-elle la bonne ?** T201 l'a comparée au code de la fin de la V1.12 (`0efda357`) : 47 couleurs, les teintes et les ombres sont les mêmes ; les fichiers des taches et du grain ne diffèrent que par leur en-tête et leurs tests. Le changement de chaque vue depuis `0efda357` a aussi été relu : aucune couleur changée en « Clair » ni en « Sombre ». **Ce qui reste sans test** : le dessin dans la fenêtre (T190.1).

### F511, phrase par phrase : sortir d'un thème de serveur illisible

| Phrase | Tests | Tenu |
| --- | --- | --- |
| Le client s'ouvre sur l'accueil, avec le thème du membre | `client-core/src/app/model/tests/server_theme_screens.rs` `the_home_never_takes_the_theme_of_a_server` ; `client-core/src/app/runtime/tests/server_theme/hostile.rs` `the_way_out_of_an_unreadable_theme_stays_readable` ; `client-core/src/app/runtime/tests/server_theme.rs` `a_kept_theme_needs_nothing_from_the_server` | oui, relance comprise |
| Les réglages ne prennent jamais le thème d'un serveur | `client-core/src/app/model/tests/server_theme_screens.rs` `the_settings_never_take_the_theme_of_a_server` ; `client-core/src/app/model/tests/server_theme_image.rs` `the_settings_hide_the_image_too` ; `client-core/src/app/runtime/tests/server_theme.rs` `a_member_sees_the_theme_of_a_server_change` | oui, chaque onglet, image comprise, même si le thème change pendant ce temps |
| « Ignorer les thèmes des serveurs » s'y trouve et suffit | `client-core/src/app/runtime/tests/server_theme/hostile.rs` `the_way_out_of_an_unreadable_theme_stays_readable` ; `client/src/views/tests/theme_page.rs` `ignoring_the_server_themes_is_a_box_of_the_tab` | oui |
| *Test* : les deux écrans, tous les textes invisibles | `client-core/src/app/model/tests/server_theme_screens.rs` `the_home_never_takes_the_theme_of_a_server`, `the_settings_never_take_the_theme_of_a_server` ; `client-core/src/app/runtime/tests/server_theme/hostile.rs` `the_way_out_of_an_unreadable_theme_stays_readable` | oui ; chaque test vérifie d'abord que le thème illisible s'applique bien sur le serveur |

**Ce qui reste sans test** : le chemin à l'œil. Sur un serveur illisible, l'engrenage des réglages et « ← Accueil » sont eux aussi illisibles ; il faut les trouver par leur place, ou relancer le client, qui s'ouvre sur l'accueil (T201.4).

### Exigences étendues

| Exigence | Où | Tests |
| --- | --- | --- |
| F156, F157 un thème par variante, un fond par thème | F490, F496 | `client/src/theme/keys.rs` `a_theme_changes_no_size` ; `client-core/tests/f156_style.rs` `views_take_their_style_from_the_theme` |
| F159 deux polices de plus, avec leur licence | F495 | `client/src/fonts.rs` `every_font_of_a_theme_is_embedded_at_its_weight` |
| F160, F176 initiales et dossiers | F491 | `client/src/theme/keys.rs` `the_new_themes_have_grey_initials_and_five_folder_colors` ; `client/src/views/tests/themes.rs` `folders_have_their_own_colors` |
| F161 menu déroulant | F494 | `client-core/src/app/model/tests/theme_menu.rs` `the_menu_has_the_system_then_disvoice_then_the_imported` |
| F171, F181, F439 anneaux | F491 | `client/src/theme/keys.rs` `the_split_keys_draw_what_was_there`, `a_priority_speaker_has_a_ring_of_its_own` ; `client/src/views/widgets/ring.rs` `each_way_to_speak_has_its_ring` |
| F80, F81 rien dans le fichier de configuration | F512 | `server/tests/server_theme_storage.rs` `the_configuration_does_not_know_the_theme` |
| F90, F262 le MCP et le bot lisent le poids, rien d'autre | F512 | `client-core/src/admin_tools/storage_tests.rs` `the_weight_of_the_theme_of_the_server_is_told` ; `bot/src/run/tests.rs` `theme_events_are_ignored` |
| F255, F259 ligne du stockage, quota total | F512 | `server/tests/server_theme_storage.rs` `the_total_quota_counts_the_image` ; `client-core/src/app/model/tests/storage_direct.rs` `a_theme_without_image_says_so` |
| Protocole 13 | un client en version 12 est refusé avec un message | `server/tests/protocol_v13.rs` `version_twelve_clients_are_refused` ; `server/tests/theme_format.rs` `the_two_crates_have_the_same_bounds`, `the_two_crates_take_the_same_characters` |

Toutes les exigences modifiées sont dans [requirements.md](requirements.md#exigences-modifiées), comme pour les versions passées.

### Limites de la spec

Relues une par une dans le code et la documentation.

| Limite de [spec.md](spec.md) | Tenue |
| --- | --- |
| Aucune fonctionnalité ajoutée par la maquette | oui : un thème ne porte que des valeurs |
| « Cyberpunk » et « Tron » nulle part | oui, dans le client, le code et les documents pour les utilisateurs |
| Trois thèmes sombres ; « Système » ne les prend jamais | oui (F490, F494) |
| Noir autour d'une vidéo, thème importé compris | oui : ce n'est pas une clé du format |
| Un fichier de valeurs, sans code ni adresse | oui (F499) |
| Hors de la V1.13 : bibliothèque en ligne, éditeur, polices importées, dossier de dépôt, couleur d'accent, versions claires | oui, rien de cela n'existe ; le README et [THEMES.md](../THEMES.md) n'en parlent pas |

### Mutations

Quatorze points abîmés exprès, en deux séries de sept qui touchent des endroits différents, puis remis. **Les quatorze sont attrapés** ; un des tests qui échouent est cité. Celles des tâches T189 à T200 sont dans [history.md](history.md).

| Abîmé | Exigence | Attrapé par |
| --- | --- | --- |
| « Clair » : une opacité de 78 à 77 % | F493 | `theme/tests/identity.rs` `every_color_is_the_one_of_before` |
| « Sombre » : le flou d'une ombre de 30 à 31 | F493 | `client/src/theme/identity.rs` `every_shadow_drawn_is_the_one_of_before` |
| La marge des taches de fond | F493 | `client-core/tests/f493_backdrop.rs` `the_blobs_have_the_same_bytes_as_before` |
| L'anneau de parole prend la couleur du prioritaire | F491, F493 | `client/src/theme/keys.rs` `the_split_keys_draw_what_was_there` |
| Les réglages prennent le thème du serveur | F508, F511 | `client-core/src/app/runtime/tests/server_theme/hostile.rs` `the_way_out_of_an_unreadable_theme_stays_readable` |
| « Ignorer les thèmes des serveurs » sans effet | F510, F511 | `client-core/src/app/model/tests/server_theme.rs` `ignored_themes_are_neither_applied_nor_asked` |
| Un texte effacé de « Néon » trop sombre | F492 | `theme/src/contrast/tests.rs` `the_new_themes_are_readable_everywhere` |
| Le fond bouge fenêtre inactive | F497 | `client-core/src/app/model/tests/backdrop.rs` `the_backdrop_stops_when_out_of_sight_or_asked` |
| La minuterie survit à l'arrêt du fond | F497 | `client-core/src/app/backdrop/drift/tests.rs` `a_timer_exists_only_while_the_backdrop_moves` |
| L'image demandée par tous au même instant | F509 | `client-core/src/app/model/tests/server_theme_image.rs` `the_image_of_a_live_change_waits` |
| Un membre peut changer le thème du serveur | F507 | `server/tests/server_theme.rs` `a_member_is_refused_at_every_step` |
| La taille de l'image n'est plus vérifiée par le serveur | F507 | `server/tests/server_theme_refusals.rs` `hostile_images_leave_the_theme` |
| Le quota n'est plus revu à l'import | F512 | `server/tests/server_theme_storage.rs` `the_total_quota_counts_the_image` |
| Une borne du format changée sans changer de numéro | F513 | `server/tests/theme_format.rs` `the_format_of_the_themes_is_tied_to_the_protocol` |

### Exigences non fonctionnelles

| Cible V1.13 | Preuve | Résultat |
| --- | --- | --- |
| Fond animé au premier plan : moins de 3 % d'un cœur, 5 % de la carte | mesure T188, **prototype**, 14 séries | **tenu en moyenne sur ce Mac** : +1,3 point de processeur (de −0,3 à +3,7), +2,3 points de carte, 2,6 au pire. La version livrée n'a pas été remesurée ; plusieurs webcams affichées et Windows, jamais (T188.1, T192.6) |
| Fond animé, fenêtre au second plan ou réduite : aucun dessin | mesure T188 ; `drift/tests.rs` pour la minuterie | **tenu** sur ce Mac ; Windows : T188.4 |
| Mémoire stable après 50 changements de thème | mesure T188 | **tenu** sur le prototype ; sur le client, 50 changements sans erreur (T192), mémoire non relevée (T201.3) |
| Changement de thème : moins de 200 ms, sans éclair | aucune mesure | **non prouvé** : T201.3 |
| Voix pendant que 50 membres reçoivent un thème : 0 perte | mesure T198, 50 clients vocaux et 50 téléchargements de 1 Mio à la fois toutes les 5 s, même Mac | **tenu** : 0 perte, p95 sous 2 ms. Sans pause, environ 3 500 téléchargements par seconde : 0 perte, p95 de 20 à 57 ms. Pas essayé sur une vraie carte réseau |
| Ports : 1 TCP + 1 UDP | image Docker ci-dessous | **tenu** : 7443/tcp et 7444/udp seulement |
| Mémoire du client : moins de 150 Mo (cible plus ancienne) | mesure T188 | **non tenu avec une image de fond** : 143 Mo sans image, 188 avec une image de 2 560 × 1 440 (X8). T200 a relevé 251 Mo au plus haut après vingt aperçus de suite |

### Image Docker

`docker build` du `Dockerfile` de la racine (6 min 36 s, machine très chargée), puis démarrage sur un volume vide et des ports libres. Image, conteneur et volume supprimés ensuite, rien poussé.

| Mesure | Cible | V1.12 | V1.13 (T201) | Tenu |
| --- | --- | --- | --- | --- |
| Taille | < 50 Mo | 24 514 916 octets | **24 810 146 octets (24,8 Mo)**, `linux/arm64`, `disvoice-server 0.13.0-beta.2` | oui |

Base neuve à la **migration 25**, intègre (`integrity_check`), sans thème ; le fichier créé ne parle pas de thème. Arrêt propre (code 0). Aucun client ne s'y est connecté. L'image x86_64 publiée par la CI n'est pas mesurée ici.

### Choix pris en route, à valider

Les plus lourds d'abord. Le détail est dans [decisions.md](decisions.md#v113--choix-pris-en-route), avec les 18 choix de cadrage (C1 à C18), déjà présentés à Bastien le 24/12/2026.

**À regarder en premier**

- **X6** — Un nom de thème avec un émoji composé (« ❤️ ») est refusé, car il contient un caractère invisible. Un émoji simple passe.
- **X8** — Une image de fond ne dépasse pas la surface d'un 2 560 × 1 440 ; une image carrée est donc réduite à 1 920. Avec elle, le client dépasse les 150 Mo visés.
- **X10** — Le halo de parole est bien plus serré que dans la maquette : il teintait les voisins.
- **X18** — Un thème importé est gardé dans un seul fichier, et non dans un dossier comme prévu : jamais de moitié de thème sur le disque.
- **X29** — Sur un serveur presque plein, il faut retirer le thème en place avant d'en donner un autre. Une sauvegarde restaurée peut servir le thème sans son image.
- **X30** — Si la lecture de l'image du thème choisi échoue une fois, recliquer ce thème ne suffit pas : il faut en choisir un autre puis y revenir.
- **X31** — Réglages ouverts par-dessus un serveur, les fenêtres à part prennent elles aussi le thème du membre.

**Ce qu'on voit**

- **X9** — Une fenêtre active mais recouverte par une autre toujours au premier plan garde son fond en mouvement.
- **X17** — Le fond continue derrière une fenêtre posée par-dessus, mais s'arrête derrière les réglages. Sur une machine lente, il ralentit au lieu de sauter.
- **X12** — La police de titre sert aux pages, aux fenêtres, aux dossiers et au nom du canal de l'appel ; les noms de personnes et de serveurs restent en Geist.
- **X13** — Le halo a la même couleur pour un prioritaire, seul l'anneau change.
- **X14** — Avec un thème clair, la barre d'une fenêtre à part suit le système.
- **X1, X11** — Deux couleurs éclaircies pour rester lisibles : le lien de « Noir et rouge », les textes effacés de « Lignes de lumière ».
- **X36** — Le menu d'administration passe de 640 à 730 points, pour loger sept onglets.

**Importer un thème**

- **X19** — « Même nom » ignore la casse, les accents et les espaces répétés. Un fichier identique ne pose aucune question.
- **X20** — Les thèmes illisibles comptent dans les 32 et ne sont jamais effacés tout seuls.
- **X21** — Quitter l'onglet n'arrête pas un import : son résultat y attend.
- **X22** — Un bouton « Retirer » par thème, illisibles compris.
- **X23** — Si le fichier du thème choisi a disparu, le menu le dit et « Système » s'applique.
- **X24, X25** — Taches immobiles dans l'aperçu ; nom coupé à 32 caractères dans une phrase.
- **X2, X4** — « Système » et « System » sont aussi des noms réservés ; un nom d'image interdit sous Windows est refusé partout.
- **X5** — Un texte plus clair qu'un endroit du fond et plus sombre qu'un autre est signalé.

**Thème de serveur**

- **X34** — « Donner au serveur » demande toujours confirmation, avec l'aperçu. Menu fermé, l'envoi continue et son résultat attend dans l'onglet.
- **X35** — Un thème refusé pour manque de place reste prêt pendant qu'on retire celui en place.
- **X32** — Les couleurs sont demandées à tous les serveurs connectés, l'image seulement à celui qu'on regarde. « Ignorer » garde les copies.
- **X33** — Une image refusée n'est pas redemandée ; après une panne, elle l'est au retour sur le serveur.

**Technique, sans effet visible**

- **X3** — `background` est une couleur pleine, et `blobs` est obligatoire même vide.
- **X7** — Si aucun thème intégré ne se lit, le client ne démarre pas et le dit.
- **X15, X16** — Façon de dessiner le fond, et quelles images restent en mémoire.
- **X26** — Connexion lente : l'estimation repart après 2 sondes sans réponse si rien ne part, 8 sinon.
- **X27** — Un thème qui s'importe peut toujours partir vers un serveur : mêmes bornes des deux côtés.
- **X28** — Le quota compte l'image seule.

### Limites connues

**Apparence**

- Aspect jamais regardé, sous aucun système.
- « Lignes de lumière » : un texte discret posé sur un croisement de la grille tombe à 3,69:1.
- « Clair » et « Sombre » gardent trois couleurs sous 4,5:1, comme avant.
- Un thème importé avec un grand halo peut teinter les voisins ou être coupé au bord du défilement.
- Un grain `dark` ne se voit pas si une composante du fond vaut 0.
- Après un changement de « Réduire les animations », le fond peut bouger un court instant au retour dans Disvoice.

**Import**

- Deux écritures Unicode d'un même nom vietnamien ou cyrillique comptent pour deux thèmes.
- Un thème au-delà du 32e n'a pas de nom affichable ; deux thèmes abîmés sans nom ont le même libellé.
- La molette ne fait rien sur une liste de plus de trois lignes qui tient sans défiler.

**Thème de serveur**

- À la première visite, le thème du membre se voit un instant.
- Le serveur ne décode pas l'image : coupée après son en-tête, elle est acceptée, et les membres ont le thème sans elle.
- Un serveur hostile qui change de thème sans arrêt fait écrire le client sans arrêt, comme pour les photos de serveur.
- Si le disque du membre refuse l'écriture, l'image est retéléchargée à chaque retour sur le serveur.
- Après un remplacement par l'admin, son propre client attend l'image comme les autres. Avec « Ignorer les thèmes des serveurs », l'aperçu d'un thème déjà en copie n'a pas son image.
- La sauvegarde automatique ne copie pas l'image.

**Publication** : l'image `0.13.0-beta.2` citée dans le README n'existera qu'avec le tag `v0.13.0-beta.2`, que T201 ne pose pas.

### Essais à la main

52 essais, aucun fait, rangés dans [manual-tests.md](manual-tests.md) : le coût sous Windows d'abord, puis macOS seul, Windows seul, à deux. Résumé dans [MANUAL-TESTS.md](../MANUAL-TESTS.md), section 11 octies. T201 en ajoute quatre (T201.1 à T201.4) ; T201.1 est l'ancien « Correctif F487 ».

### Vérifié par la CI seulement

Le code Windows : lecture des « Effets d'animation », barre sombre des fenêtres à part, dossiers de thèmes. Compilé et testé sans matériel. La CI n'a pas été lue par T201.

### Résultats

Commandes passées par T201, avec la version `0.13.0-beta.2`, sur une machine très chargée par une autre session :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo test -p disvoice-theme -p disvoice-server -p disvoice-client-core -p disvoice-client -p disvoice-protocol --no-fail-fast` | 4 919 réussis, 1 échec, 3 ignorés |
| `cargo test -p disvoice-client-cli --no-fail-fast`, après le correctif du test de charge | 52 réussis, 0 échec |
| Script de vérification des tests cités (ci-dessous) | 271 citations, 228 couples fichier et test distincts, tous trouvés |

L'échec est `the_server_answers_during_a_decode` (`server/tests/link_preview_limits.rs`, V1.9) : une réponse attendue n'est pas arrivée à temps, machine très chargée. Relancé seul, il réussit 10 fois sur 10. Il n'a pas été modifié et reste sensible à la charge.

Le passage complet du workspace n'a pas été fait par T201 : c'est l'orchestrateur qui le lance.

Script de vérification, lancé depuis la racine du dépôt :

```python
import re, os
cited, missing = [], []
for line in open("docs/v1.13/acceptance.md", encoding="utf-8"):
    if not line.startswith("| "):
        continue
    for cell in line.strip().strip("|").split(" | "):
        for seg in cell.split(" ; "):
            toks = re.findall(r"`([^`]+)`", seg)
            if not toks or not toks[0].endswith(".rs"):
                continue
            path = os.path.join("crates", toks[0])
            src = open(path, encoding="utf-8").read() if os.path.exists(path) else ""
            for name in toks[1:]:
                if not re.fullmatch(r"[a-z0-9_]+", name):
                    continue
                cited.append((toks[0], name))
                m = re.search(r"((?:[^\n]*\n){0,4})[^\n]*\bfn " + re.escape(name) + r"\s*\(", src)
                if not m or not re.search(r"#\[(tokio::)?test\b", m.group(1)):
                    missing.append((toks[0], name))
print(len(cited), len(set(cited)), len(cited) - len(missing), missing)
```
