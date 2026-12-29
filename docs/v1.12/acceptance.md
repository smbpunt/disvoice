# Disvoice V1.12 — Recette

Partie V1.12 de [ACCEPTANCE.md](../ACCEPTANCE.md).

## Recette V1.12

Passe T183, le 25/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `v1.12/t182` à `c41a53bf` (T164 à T182, T184, T186 et T187 fusionnées), plus le passage de version (`0.12.0-beta.1`).

- **Aucune exigence non tenue trouvée, sauf une phrase de F474 tenue en partie seulement (X7)**, et aucun test exigé ne manque à F474 ni à F486.
- **Aucun essai à la main n'est fait** : ni vraie caméra, ni vrai partage, ni Windows, ni son à l'oreille. Le client graphique n'a pas été lancé par cette passe.
- Code ajouté : deux bancs de mesure (`mosaic.rs`), lancés à la main. Rien d'autre n'a changé dans le programme.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité (script en bas de page) et a été lu. Chemins relatifs à `crates/`. `client-core/src/app/model/tests/` joue le modèle sans réseau ; `client-core/src/app/runtime/tests/`, `client-core/src/media/tests/` et `server/tests/` démarrent un vrai serveur. Partout, les écrans, les caméras et les images sont faux.

| Exigence | Tests | Ce que ça ne prouve pas, ou ce qu'il faut savoir | À la main (non fait) |
| --- | --- | --- | --- |
| F448 un seul bouton, un panneau, sélecteur de macOS, annuler ne change rien | `client-core/src/app/model/tests/launcher.rs` `the_system_picker_opens_from_the_launcher`, `another_choice_takes_the_preview_once_it_is_open`, `closing_stops_every_capture_of_the_launcher`, `opening_the_launcher_changes_nothing_to_what_i_receive` ; `client-core/src/app/model/tests/launcher_menu.rs` `a_tab_without_its_right_is_greyed_and_says_why`, `the_system_decides_which_tabs_there_are` ; `platform/src/share/macos/picker.rs` `the_picker_offers_the_asked_kind_without_disvoice` ; `client-core/src/app/runtime/tests/webcam/launcher.rs` `a_source_of_the_system_picker_leaves_nothing_before_share` | Choix tardif ignoré, onglets, rien de changé dans ce que je reçois. Le vrai sélecteur n'est jamais ouvert par un test, et le dessin n'est pas testé | T169.1, T176.1, T176.2 |
| F449 accès à la caméra expliqué, demandé au clic ; jamais « Enregistrement de l'écran » | `client-core/src/app/model/tests/launcher_cameras.rs` `the_access_to_the_camera_is_explained`, `the_access_is_read_again_after_the_first_click`, `each_reason_a_camera_does_not_open_has_its_message` ; `platform/tests/camera_rules.rs` `a_camera_is_asked_for_and_turned_on_in_one_place`, `the_question_of_the_system_says_what_the_camera_is_for` ; `platform/tests/no_screen_recording.rs` `no_call_can_ask_for_screen_recording` ; `platform/src/camera/macos/mod.rs` `listing_the_cameras_leaves_the_access_as_it_was` ; `client-core/src/media/fake/camera/tests.rs` `an_opening_given_up_while_the_user_is_asked_ends_by_itself` | Les deux tests de `platform/tests` lisent le texte du code : une liste d'appels interdits ou réservés, pas une preuve. La vraie question de macOS n'a jamais été vue | T174.2 à T174.6, T174.13, T176.3, T176.6 |
| F450 trois onglets, aperçu, un clic ne partage jamais | `client-core/src/app/model/tests/launcher.rs` `nothing_is_chosen_beforehand_and_a_click_only_shows` ; `client-core/src/app/model/tests/launcher_settings.rs` `another_tab_releases_the_source` | Le modèle ; ni la disposition ni l'aperçu à l'écran | T176.1, T176.5 |
| F451 liste des fenêtres, rien de présélectionné, aucun historique | `platform/src/share/windows/picker.rs` `minimized_windows_are_left_out`, `hidden_tool_owned_untitled_and_own_windows_are_left_out` ; `platform/src/share/macos/picker.rs` `the_picker_offers_the_asked_kind_without_disvoice` ; `client-core/src/app/model/tests/launcher.rs` `nothing_is_chosen_beforehand_and_a_click_only_shows`, `closing_stops_every_capture_of_the_launcher` | Le tri des fenêtres est une fonction pure, jouée en CI Windows seulement. « Aucun historique sur le disque » : pas de test propre | T169.1, T176.5 |
| F452 vignettes toutes les 3 s, fenêtre figée, source disparue | `client-core/src/app/model/tests/launcher.rs` `a_refresh_keeps_the_choice_until_the_source_is_gone`, `a_frozen_window_keeps_its_thumbnail` ; `client-core/src/app/runtime/tests/webcam/launcher.rs` `a_refresh_keeps_the_source_until_it_goes` ; `platform/src/share/windows/patient.rs` `a_frozen_window_blocks_neither_the_others_nor_the_next_refresh` ; `platform/src/share/windows/picker.rs` `a_source_keeps_its_key_from_one_list_to_the_next` ; `platform/src/share/windows/thumbnail.rs` `thumbnails_fit_the_box_and_keep_their_ratio`, `a_window_that_ignores_the_scale_is_cut_in_its_own_pixels` | Les vraies vignettes n'ont pas été vues | T169.4 à T169.6, T176.5 |
| F453 une vignette de caméra ne montre que le nom, rien ne s'allume | `client-core/src/app/runtime/tests/webcam/launcher.rs` `the_cameras_tab_lights_no_camera` ; `client-core/src/app/model/tests/launcher_cameras.rs` `the_tab_lists_names_and_lights_no_camera`, `a_camera_is_never_shown_again_by_itself` ; `client-core/src/media/fake/camera/tests.rs` `the_list_says_when_it_changes_and_turns_nothing_on` ; `platform/tests/camera_rules.rs` `a_camera_is_asked_for_and_turned_on_in_one_place` | Test demandé, présent, avec une fausse caméra qui note son voyant | T174.2, T174.12 |
| F454 étape des réglages, choix gardés, limites du serveur | `client-core/src/app/model/tests/launcher_settings.rs` `a_choice_of_quality_is_seen_before_it_is_shared`, `a_choice_above_the_limit_is_brought_down_but_kept`, `a_limit_lowered_during_the_choice_shows_at_once`, `the_sound_can_be_left_out_before_sharing` ; `client-core/src/app/model/tests/launcher_cameras.rs` `the_definition_of_the_camera_is_kept_under_the_limit` ; `client-core/src/app/model/tests/share_change.rs` `a_kept_quality_survives_a_change` | — | T176.8 |
| F455 rien avant « Partager », fermer arrête tout | `client-core/src/app/model/tests/launcher.rs` `closing_stops_every_capture_of_the_launcher`, `losing_voice_closes_the_launcher` ; `client-core/src/app/runtime/tests/webcam/launcher.rs` `a_listed_source_leaves_nothing_before_share` | Voir aussi F486 | T176.1 |
| F456 changer de source ou de qualité sans arrêter | `client-core/src/app/model/tests/share_change.rs` `another_quality_replaces_the_share_without_choosing_again`, `another_source_replaces_the_shared_one_at_share_only`, `a_source_that_does_not_open_leaves_the_share_as_it_is`, `a_change_refused_by_the_server_leaves_the_old_source`, `a_source_gone_after_the_click_leaves_the_old_one_announced` ; `server/tests/screen_changes.rs` `a_share_changes_source_without_its_viewers_doing_anything` ; `client-core/src/media/tests/replace.rs` `both_versions_follow_a_new_source_without_the_viewers_doing_anything` ; `client-core/src/app/runtime/tests/webcam/change.rs` `another_quality_does_not_open_the_system_picker_again`, `the_sound_is_left_out_then_put_back_while_sharing` ; `client-core/src/app/model/tests/webcam.rs` `another_camera_replaces_the_one_that_films_at_share_only` | Sans test : la fin de l'ancienne source après un changement refusé, un changement pendant une coupure de la liaison vidéo | T171.4, T178.1 à T178.3, T178.6, T186.2 |
| F457 webcam et écran ensemble | `server/tests/webcam_relay.rs` `a_share_and_a_webcam_go_together` ; `server/tests/webcam_signaling.rs` `a_share_and_a_webcam_stop_apart` ; `client-core/src/media/tests/filming.rs` `a_share_and_a_webcam_go_out_together_and_stop_apart` ; `client-core/src/app/model/tests/webcam_ends.rs` `stopping_one_does_not_stop_the_other` | Vrai serveur | T176.7, T178.7 |
| F458 menu « Gérer », « Changer » ouvre la liste sur la source en cours | `client-core/src/app/model/tests/launcher_menu.rs` `the_button_opens_a_menu_once_something_is_shared`, `a_share_is_only_changed_once_it_is_announced` ; `client-core/src/app/model/tests/share_change_list.rs` `change_opens_the_list_on_what_is_shared`, `change_never_opens_the_picker_of_the_system_by_itself`, `a_click_on_the_open_tab_shows_its_list`, `the_tab_says_which_of_the_two_is_changed` ; `client-core/src/app/model/tests/share_change.rs` `settings_given_up_are_not_those_in_progress` | — | T176.7, T178.1 |
| F459 mon partage dans l'appel, sans son, image prise chez moi | `client-core/src/app/model/tests/own_share.rs` `my_share_shows_by_itself_without_sound`, `my_share_is_hidden_then_put_back`, `my_share_does_not_count_among_those_watched` ; `client-core/src/app/model/mosaic/tests.rs` `my_share_is_small_beside_the_others`, `my_share_alone_takes_the_place` ; `client-core/src/app/runtime/tests/webcam/change.rs` `my_own_share_is_only_prepared_while_it_is_shown` ; `client-core/src/app/runtime/tests/webcam/call.rs` `my_webcam_in_the_call_is_mirrored_for_me_alone` | Limites baissées pendant le partage : mon aperçu reste à la taille captée, pas à la taille envoyée | T178.4 |
| F460 qui regarde, pour le partageur et les admins | `server/tests/share_watchers.rs` `only_the_sharer_and_the_admins_learn_who_watches`, `a_sharer_learns_only_who_watches_their_own_share`, `an_admin_named_then_demoted_gains_then_loses_the_lists`, `an_admin_who_connects_learns_who_watches` ; `server/src/rights/video.rs` `watchers_are_told_to_the_sharer_and_the_admins` ; `client-core/src/app/model/tests/own_share.rs` `the_sharer_sees_who_watches`, `an_admin_sees_who_watches_until_demoted` | Un membre ordinaire ne reçoit rien | T178.5, T179.18 |
| F461 ajouter, « Tout regarder », retirer à part | `client-core/src/app/model/tests/videos.rs` `one_two_then_three_shares`, `watch_all_gives_the_sound_to_the_oldest`, `a_share_that_stops_leaves_the_others`, `a_share_that_stops_under_the_click_is_said` ; `client-core/src/app/model/tests/mosaic.rs` `the_channel_list_watches_one_or_all` ; `client-core/src/media/tests/several.rs` `three_shares_are_seen_and_heard_together_then_cut_one_by_one`, `no_image_shows_under_the_wrong_name_after_an_exchange` ; `client-core/src/media/tests/webcams.rs` `three_shares_and_four_webcams_arrive_together` ; `server/tests/screen_views.rs` `three_shares_are_watched_at_once` ; `server/tests/webcam_relay.rs` `eight_webcams_are_watched_at_once` | Vrai serveur, images de synthèse | T173.3, T175.4, T175.11 |
| F462 grille, un en grand, tout seul | `client-core/src/app/model/mosaic/tests.rs` `the_grid_gives_the_same_size_to_all`, `one_large_and_the_others_small`, `a_single_share_takes_everything`, `no_tile_overlaps_another_or_leaves_the_room` ; `client-core/src/app/model/tests/mosaic.rs` `a_click_makes_a_tile_large_then_goes_back_to_the_grid`, `a_tile_alone_cannot_be_resized` | Disposition calculée dans cinq tailles de fenêtre ; le dessin a été vu avec des images de synthèse (T175) | T175.4 à T175.6, T175.9 |
| F463 le son du premier regardé, puis à la main | `client-core/src/app/model/tests/videos.rs` `watch_all_gives_the_sound_to_the_oldest`, `each_share_has_its_sound_and_its_volume`, `a_share_that_stops_leaves_the_others` ; `client-core/src/audio/shares/tests.rs` `shares_are_mixed_at_their_own_volume_then_cut_one_by_one`, `a_muted_headset_cuts_every_share`, `a_share_starts_changes_and_stops_without_a_click` ; `client-core/src/media/tests/several.rs` `three_shares_are_seen_and_heard_together_then_cut_one_by_one` ; `client-core/src/audio/worker/tests/load.rs` `sixteen_voices_and_three_shares_fit_in_a_step_of_the_audio_thread` | Niveaux mesurés sur le son sorti ; jamais écouté | T173.3, T175.6, T175.11 |
| F464 une fenêtre et un plein écran par vidéo, sur l'écran de la vidéo | `client-core/src/app/model/tests/windows.rs` `two_fullscreens_on_two_screens`, `a_window_beside_disvoice_cuts_nothing` ; `client-core/src/app/model/tests/share_window.rs` `another_share_leaves_the_window_as_it_is`, `fullscreen_from_the_window_returns_to_it` ; `client-core/src/app/viewer_window/tests.rs` `a_window_is_not_opened_over_another`, `each_kind_of_video_has_its_place` | **« S'ouvre sur l'écran de la vidéo » : sans test.** Relu dans `views/viewer_window.rs`, à voir à la main | T177.1, T177.2, T177.10 |
| F465 ce qu'un plein écran cache n'est plus reçu | `client-core/src/desktop/window.rs` `a_fullscreen_covers_its_screen`, `the_other_screen_goes_on_unless_the_spaces_are_shared`, `another_application_covers_nothing`, `on_windows_the_stack_decides` ; `client-core/src/app/video_plan/tests.rs` `what_a_fullscreen_covers_is_cut`, `two_fullscreens_go_on_unless_one_covers_the_other` ; `client-core/src/app/model/tests/windows.rs` `a_fullscreen_over_disvoice_cuts_the_others_until_it_closes`, `a_fullscreen_of_the_system_counts`, `another_application_over_disvoice_cuts_nothing` ; `server/tests/screen_views.rs` `a_paused_view_receives_nothing_then_resumes_on_a_keyframe` | La règle, pas la lecture du système. Sous Windows, une autre application posée sur le plein écran laisse Disvoice coupé, et une fenêtre à cheval est jugée sur son écran principal | T177.1 à T177.6, T177.8, T177.11 |
| F466 tout reprend seul | `client-core/src/app/model/tests/windows.rs` `a_fullscreen_over_disvoice_cuts_the_others_until_it_closes`, `back_to_disvoice_without_leaving_the_fullscreen` ; `client-core/src/media/tests/several.rs` `the_last_image_stays_during_a_pause_and_a_change_of_version` | Son d'avant compris | T177.3, T177.4 |
| F467 vue d'appel absente ou fenêtre réduite | `client-core/src/app/video_plan/tests.rs` `without_the_call_view_shares_go_on_light_and_webcams_pause`, `a_reduced_window_is_like_a_call_view_not_displayed` ; `client-core/src/app/model/tests/videos.rs` `a_chat_opened_then_closed`, `a_small_window_over_the_call_changes_nothing` ; `client-core/src/app/model/tests/windows.rs` `a_reduced_window_keeps_its_shares_in_light` ; `client-core/src/app/runtime/tests/share_plan.rs` `what_the_plan_decides_is_what_the_server_is_asked` | Vrai serveur pour le chat ouvert puis fermé | T175.2, T175.8, T177.7 |
| F468 deux versions, rien d'encodé sans spectateur, image immobile | `client-core/src/media/tests/wanted.rs` `nothing_is_encoded_nor_sent_while_nobody_watches` ; `client-core/src/media/sender/tests/versions.rs` `a_version_is_encoded_only_while_it_is_wanted`, `a_still_image_is_repeated_and_encoded_again_on_demand` ; `client-core/src/app/video_plan/tests.rs` `a_share_alone_is_full_and_two_or_three_are_light`, `a_webcam_follows_its_size`, `the_size_does_not_swing_around_the_threshold` ; `server/tests/screen_views.rs` `a_change_of_version_cuts_neither_picture_nor_sound`, `a_version_nobody_receives_is_withdrawn` ; `server/tests/screen_changes.rs` `a_still_source_shows_even_if_its_first_keyframe_is_lost` ; `client-core/src/media/tests/replace.rs` `a_still_window_whose_first_image_is_lost_arrives_all_the_same` ; `client-core/src/app/runtime/tests/webcam/watched.rs` `a_webcam_drawn_larger_is_received_in_full` | Image et son comptés à la sortie du client. Encodeur logiciel des tests | T168.1, T171.1, T171.5, T175.3 |
| F469 droit de webcam par canal | `server/tests/webcam_signaling.rs` `a_webcam_needs_the_right_of_the_channel` ; `server/tests/video_settings.rs` `a_right_removed_turns_off_the_webcams`, `a_demotion_turns_off_the_webcam` ; `server/src/rights/video.rs` `each_kind_of_video_has_its_own_right` ; `client-core/src/app/model/tests/video_admin.rs` `an_admin_sets_the_webcam_right_of_a_voice_channel` ; `client-core/src/app/model/tests/launcher_menu.rs` `a_tab_without_its_right_is_greyed_and_says_why` ; `client-core/src/app/runtime/tests/webcam/ends.rs` `the_cameras_are_read_again_once_the_right_is_back` | — | T172.1, T180.2, T180.4 |
| F470 8 webcams par canal, de 1 à 16 | `server/tests/webcam_signaling.rs` `the_ninth_webcam_is_refused`, `a_lowered_number_turns_off_nothing` ; `protocol/src/types/tests_v12.rs` `webcam_limits_are_bounded`, `default_limits` ; `client-core/src/app/model/tests/webcam.rs` `a_refused_webcam_releases_its_camera` ; `server/src/config/engine_tests/video.rs` `limits_out_of_bounds_are_refused_with_their_line` | Le message affiché est vérifié mot pour mot | T172.2 |
| F471 480p, 720p, 1080p, 30 images par seconde, jamais agrandie | `platform/src/camera/format.rs` `a_wide_picture_is_read_in_the_format_just_above`, `a_4_3_camera_is_read_in_4_3`, `without_the_definition_the_format_above_is_read_never_the_one_below`, `with_nothing_above_the_largest_is_read` ; `client-core/src/media/sender/tests/webcam.rs` `an_image_is_reduced_never_stretched_nor_mirrored` ; `client-core/src/media/fake/camera/tests.rs` `a_camera_is_read_in_the_format_just_above` ; `platform/src/camera/windows/tests/mod.rs` `the_picture_is_the_same_from_every_format` | Formats annoncés par une fausse caméra (Windows : CI seulement) | T174.9, T174.10, T174.17 |
| F472 limites des partages | `client-core/src/app/model/tests/video_admin.rs` `the_limits_of_the_server_are_shown`, `a_choice_changes_one_limit_only` ; `client-core/src/media/sender/tests/limits.rs` `a_share_follows_the_limits_without_stopping` ; `protocol/src/types/tests_v12.rs` `a_share_and_a_webcam_have_their_own_definitions`, `default_limits` ; `server/src/storage/migrations/tests_0024.rs` `an_existing_database_reads_with_the_default_values`, `only_the_values_of_the_requirements_are_stored` | Tenue par le serveur : F474 | T180.1 |
| F473 limites des webcams | `client-core/src/app/model/tests/video_admin.rs` `a_choice_changes_one_limit_only` ; `client-core/src/media/sender/tests/limits.rs` `a_webcam_follows_the_limits_without_stopping` ; `client-core/src/media/tests/filming.rs` `lowered_limits_apply_to_the_videos_under_way` ; `client-core/src/app/runtime/tests/webcam/mod.rs` `lowered_limits_apply_to_the_webcam_that_films` ; `protocol/src/types/tests_v12.rs` `webcam_limits_are_bounded` | Tenue par le serveur : F474 | T180.1 |
| F475 client et fichier à jour l'un l'autre, MCP et bot, premier démarrage | `server/tests/video_settings_file.rs` `each_limit_goes_both_ways`, `the_right_of_a_channel_goes_both_ways`, `a_value_out_of_bounds_is_refused_with_its_line`, `the_file_and_a_request_at_once_end_alike`, `plan_and_apply_know_every_key` ; `server/tests/video_settings.rs` `an_admin_change_reaches_everyone_and_newcomers`, `a_member_sets_nothing` ; `client-core/src/app/runtime/tests/video_admin.rs` `the_menu_and_the_file_follow_each_other` ; `server/tests/first_start.rs` `every_setting_of_the_file_applies_and_stays` ; `server/src/provisioning/tests/seeding.rs` `the_file_of_every_setting_leaves_none_out` ; `client-core/tests/admin_tools_videos.rs` `the_tools_read_plan_and_apply_the_keys_of_the_videos` | « Tous les réglages » : un test échoue si un nouveau réglage est oublié dans le fichier d'essai. Aucun vrai LLM | T172.3, T180.3 |
| F476 ce qui éteint la webcam, jamais rallumée seule | `server/tests/webcam_departures.rs` `leaving_or_changing_channel_stops_both_videos`, `the_orders_of_an_admin_stop_both_videos`, `a_lost_or_replaced_connection_stops_both_videos`, `a_lost_channel_stops_both_videos`, `no_video_comes_back_with_the_server` ; `server/tests/webcam_relay.rs` `a_cut_of_the_video_session_leaves_the_webcam_on` ; `client-core/src/app/runtime/tests/webcam/ends.rs` `a_webcam_ends_with_the_voice_of_its_owner`, `a_webcam_ends_when_its_owner_connects_elsewhere`, `a_webcam_does_not_come_back_with_the_server` ; `client-core/src/app/model/tests/webcam_ends.rs` `leaving_voice_or_losing_the_server_turns_the_camera_off`, `the_webcam_never_comes_back_by_itself` ; `client-core/src/app/runtime/tests/share_live.rs` `a_share_resumes_when_the_session_of_the_sharer_is_lost` ; `client-core/src/app/runtime/tests/webcam/mod.rs` `the_webcam_and_the_share_resume_when_the_video_link_is_lost` | Quitter soi-même le canal pendant qu'on filme : le modèle et le serveur sont testés à part, pas ensemble | T171.6, T174.1, T186.3 |
| F477 un admin éteint la webcam d'un autre | `server/tests/webcam_signaling.rs` `an_admin_turns_off_the_webcam_of_another` ; `client-core/src/app/model/tests/webcam_admin.rs` `an_admin_turns_off_the_webcam_of_another` ; `client-core/src/app/runtime/tests/webcam/admin.rs` `a_webcam_is_heard_once_and_turned_off_by_an_admin` | De bout en bout, rallumage compris | T179.17 |
| F478 webcams reçues dès l'entrée, masquables, rectangle | `client-core/src/app/runtime/tests/webcam/call.rs` `a_webcam_is_received_from_the_entry_until_it_is_hidden` ; `client-core/src/app/model/tests/webcams.rs` `webcams_are_received_from_the_entry`, `a_hidden_webcam_is_not_received`, `all_the_webcams_are_hidden_until_the_channel_is_left`, `a_rectangle_keeps_the_name_the_state_and_the_ring` ; `client-core/src/app/model/tests/webcam_failures.rs` `an_undecodable_webcam_says_so_in_its_place` | Une webcam sortie de la vue par le défilement reste reçue | T179.1, T179.3, T179.4, T179.6 à T179.8 |
| F479 webcam en grand, en fenêtre, en plein écran | `client-core/src/app/model/tests/webcam_large.rs` `a_click_makes_a_webcam_large_and_brings_it_back`, `a_large_webcam_among_shares`, `a_webcam_goes_to_its_window_and_back`, `a_webcam_goes_fullscreen_and_back` ; `client-core/src/app/video_plan/tests.rs` `the_sound_is_the_one_chosen_and_a_webcam_has_none` | — | T179.9, T179.11, T187.5 |
| F480 miroir pour moi seul | `client-core/src/app/runtime/tests/webcam/launcher.rs` `one_s_own_camera_is_mirrored_and_what_is_sent_is_not` ; `client-core/src/app/runtime/tests/webcam/call.rs` `my_webcam_in_the_call_is_mirrored_for_me_alone` ; `client-core/src/app/runtime/own_images/tests.rs` `my_camera_is_mirrored_in_both_kinds_of_picture` | Images lues dans l'aperçu, dans l'appel et chez l'autre | T176.4, T179.2 |
| F481 rangée du haut pendant un partage | `client-core/src/app/model/tests/webcams.rs` `a_webcam_is_in_the_row_above_a_watched_share` | Le modèle seulement | T179.5 |
| F482 bulle sur le partage, déplacée, masquée | `client-core/src/app/model/tests/bubbles.rs` `the_webcam_follows_the_share_that_is_watched`, `the_bubble_is_in_the_three_places`, `the_place_lasts_as_long_as_the_share`, `a_bubble_can_be_hidden` ; `client-core/src/app/model/bubble/tests.rs` `the_bubble_never_leaves_the_picture`, `the_bubble_starts_at_the_bottom_right`, `the_same_place_at_every_size` | Le glisser à la souris n'est vérifié que sur le texte du code | T179.12 à T179.15 |
| F483 son « Webcam allumée » | `client-core/src/app/model/tests/webcam_admin.rs` `a_webcam_turned_on_is_heard_once_and_never_mine`, `a_webcam_turned_off_is_not_heard`, `the_webcam_sound_has_its_switch_and_its_button` ; `client-core/src/audio/cue/tests.rs` `every_cue_is_distinct_from_every_other` ; `client-core/src/app/runtime/tests/webcam/admin.rs` `a_webcam_is_heard_once_and_turned_off_by_an_admin` | Jamais entendu par une oreille | T179.16 |
| F484 menu déroulant | `client-core/src/app/model/tests/select.rs` `a_click_opens_the_list_on_the_current_value`, `a_click_on_a_value_chooses_it`, `closing_changes_nothing`, `the_keyboard_moves_and_chooses`, `a_current_value_out_of_the_list_is_kept`, `escape_closes_the_dropdown_first` ; `client/src/views/select.rs` `the_list_never_leaves_the_window`, `the_highlighted_value_is_scrolled_into_view`, `arrows_and_enter_act_on_the_list` | — | T167.1 à T167.4 |
| F485 les boutons qui défilaient deviennent des menus | `client-core/src/app/model/tests/channel_menus.rs` `the_history_dropdown`, `the_access_dropdown`, `the_formatting_dropdown`, `the_files_dropdown`, `the_share_right_dropdown`, `the_bitrate_dropdown`, `the_category_dropdown`, `the_dropdowns_in_english` ; `client-core/src/app/model/tests/priority_settings.rs` `each_choice_asks_for_its_value`, `the_dropdown_in_english` ; `client-core/src/app/model/tests/launcher_settings.rs` `a_choice_of_quality_is_seen_before_it_is_shared` | La demande exacte de chaque menu, dans les deux langues | T181.1 à T181.3 |
| F487 connexion lente : baisse pour cette personne seule | `server/tests/screen_slow.rs` `a_slow_viewer_goes_light_alone_then_comes_back`, `the_voices_are_never_touched`, `the_webcams_go_before_the_share`, `a_slow_viewer_who_changes_share_sees_nothing_under_the_wrong_name` ; `server/src/voice/screen/fit/tests.rs` `everything_goes_down_in_order_and_comes_back_in_reverse`, `a_link_at_the_edge_of_a_step_does_not_go_back_and_forth` ; `server/tests/screen_changes.rs` `a_viewer_losing_pictures_does_not_disturb_the_others` ; `client-core/src/app/model/tests/videos_shown.rs` `a_view_lowered_by_the_server_is_marked_and_still_asked` | Test demandé, présent (vrai serveur, un spectateur bridé). La lenteur est simulée : pas de vrai Wi-Fi | T168.2, T175.10, T184.1 à T184.4 |
| F488 gestes de macOS coupés | `platform/tests/camera_rules.rs` `gestures_in_front_of_the_camera_trigger_nothing` | Test demandé, présent : la clé de l'`Info.plist` | T174.8 |
| F489 pas de veille pendant un partage visible | `client-core/src/app/video_plan/tests.rs` `only_a_share_on_screen_keeps_it_on` ; `client-core/src/app/runtime/tests/awake.rs` `the_screen_sleeps_again_once_the_share_is_out_of_sight`, `the_screen_sleeps_again_once_nothing_is_watched`, `the_screen_sleeps_again_once_the_application_is_closed` ; `client-core/src/app/model/tests/awake.rs` `what_i_send_does_not_keep_the_screen_on`, `the_webcams_do_not_keep_the_screen_on` ; `platform/src/awake/macos.rs` `the_system_lists_the_request_until_it_is_given_back` | Tests demandés, présents. Sous macOS, le vrai système liste puis oublie la demande ; la mise en veille elle-même n'a jamais été observée | T187.1 à T187.4 |

F474 et F486 sont plus bas, phrase par phrase.

### Exigences étendues

| Exigence | Où | Tests |
| --- | --- | --- |
| F118 webcams hors des 3 partages | voir F457 et F470 | `server/tests/share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced` |
| F121 720p, 1080p, « Source » | voir F454, F472 | `client-core/src/app/model/tests/launcher_settings.rs` `a_choice_above_the_limit_is_brought_down_but_kept` |
| F123, F154, F185 pour chaque vidéo | voir F463, F464 | `client-core/src/app/model/tests/share_window.rs` `the_window_place_survives_a_restart`, `fullscreen_from_the_call_view_returns_to_it` |
| F124 fins d'un partage inchangées | — | `server/tests/share_signaling.rs` `shares_stop_by_their_owner_an_admin_or_leaving_voice`, `a_demoted_sharer_loses_a_share_reserved_to_admins` |
| F125 plafond de débit | voir F474 | `server/tests/screen_cap.rs` `bitrate_above_the_cap_is_ignored`, `a_cap_changed_by_the_configuration_applies_live` |
| Protocole 12 | un client en version 11 est refusé avec un message | `server/tests/protocol_v12.rs` `version_eleven_clients_are_refused`, `frames_out_of_bounds_are_malformed`, `an_offer_whose_roles_do_not_fit_is_refused` |

Les autres exigences modifiées (F117, F120, F122, F129, F136, F357, F65, F76, F90, F262, F181) sont tenues par les lignes ci-dessus qu'elles citent.

### F474, phrase par phrase : le serveur ne croit pas le client

Tous les tests de `server/tests/` jouent un client modifié contre un vrai serveur, pour un partage et pour une webcam.

| Phrase | Tests | Tenu |
| --- | --- | --- |
| Refus sans le droit ou au-delà du nombre | `server/tests/webcam_signaling.rs` `a_webcam_needs_the_right_of_the_channel`, `the_ninth_webcam_is_refused` ; `server/tests/share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced`, `channel_right_is_enforced_and_its_change_stops_shares` | oui |
| Taille lue dans chaque SPS, recadrage compris, taille codée bornée à 16 pixels | `protocol/src/h264/tests.rs` `true_sps_give_their_size` ; `server/src/voice/screen/inspect/tests.rs` `the_largest_size_of_a_frame_counts` ; `server/src/voice/screen/limits/tests.rs` `a_size_fits_in_the_definition_and_its_alignment` | oui ; de vrais SPS d'encodeurs dans le premier |
| Rien n'est relayé : trop grand, SPS illisible, image clé sans SPS connu | `server/tests/screen_limits.rs` `a_share_larger_than_the_limit_is_not_relayed` ; `server/tests/webcam_limits.rs` `a_webcam_larger_than_the_limit_is_not_relayed` ; `server/tests/screen_hostile.rs` `a_lying_sps_is_not_relayed`, `a_keyframe_of_unknown_size_is_not_relayed` ; `server/src/voice/screen/inspect/tests.rs` `a_key_frame_may_not_say_its_size` | oui |
| Reprise à la première image clé conforme | `server/tests/screen_limits.rs` `a_share_larger_than_the_limit_is_not_relayed` ; `server/src/voice/screen/limits/tests.rs` `a_stream_resumes_at_the_first_key_frame_that_complies` | oui |
| Rythme et débit : (n + 1) secondes au plus | `server/tests/screen_limits.rs` `the_pace_is_held`, `the_bitrate_of_each_version_is_held` ; `server/tests/webcam_limits.rs` `the_pace_is_held`, `the_bitrate_of_each_version_is_held` ; `server/src/voice/screen/limits/tests.rs` `the_pace_holds_with_one_second_in_advance` | oui ; pour un partage avec son, le test tolère 0,1 s de plus |
| Image refusée : attente d'une image clé | `server/tests/screen_limits.rs` `the_pace_is_held` ; `server/src/voice/screen/limits/tests.rs` `a_refused_frame_counts_for_nothing` | oui |
| Deux images cachées comptent pour deux | `server/tests/screen_limits.rs` `the_pace_is_held` ; `server/src/voice/screen/inspect/tests.rs` `hidden_pictures_are_counted`, `a_change_of_reference_is_a_new_picture` | **en partie** : un client modifié peut cacher des images partielles, dans la limite de 64 unités par trame et du plafond de débit (X7) |
| 10 % de marge : 33 images pour 30 | `server/tests/screen_limits.rs` `the_pace_is_held` | oui ; 33 et 17 par seconde mesurées |
| Plafond pour chaque version, le plus petit pour la légère | `server/tests/screen_limits.rs` `the_bitrate_of_each_version_is_held` ; `server/src/voice/screen/limits/tests.rs` `the_light_version_has_fixed_limits` | oui |
| Son compté une seule fois | `server/tests/screen_limits.rs` `the_bitrate_of_each_version_is_held` ; `server/src/voice/screen/relay/tests/views.rs` `each_version_has_its_own_gaps_and_cap` | oui |
| Limite baissée : annoncée, 2 secondes au plus | `server/tests/screen_limits.rs` `a_lowered_limit_holds_after_two_seconds`, `a_client_who_follows_a_lowered_limit_loses_nothing` ; `server/tests/webcam_limits.rs` `a_lowered_limit_holds_after_two_seconds` ; `server/tests/video_settings.rs` `an_admin_change_reaches_everyone_and_newcomers` | oui, à 0,15 s près ; le débit, lui, s'applique tout de suite (X6) |
| *Tests* : 60 sous 30, double du plafond, grande image sur la légère | `server/tests/screen_limits.rs` `the_pace_is_held`, `the_bitrate_of_each_version_is_held`, `a_large_picture_on_the_light_track_is_not_relayed` ; `server/tests/webcam_limits.rs` `a_large_picture_on_the_light_track_is_not_relayed` | oui, vrai serveur |
| *Tests* : témoin d'une minute, image clé toutes les 500 ms, rien de perdu | `server/tests/screen_limits.rs` `an_honest_client_loses_no_picture` ; `server/tests/webcam_limits.rs` `an_honest_webcam_loses_no_picture` | oui ; une image perdue par le réseau de la machine est excusée si les numéros des paquets le montrent. Images de synthèse, pas un vrai encodeur |
| *Tests* : SPS tronqué, absurde, hors image clé, en plusieurs exemplaires | `server/tests/screen_hostile.rs` `a_lying_sps_is_not_relayed`, `an_sps_outside_a_keyframe_is_read_too`, `a_repeated_sps_within_the_limit_passes` ; `protocol/src/h264/tests.rs` `absurd_sps_are_unreadable`, `hostile_bytes_are_read_without_panic` | oui ; le serveur sert encore les autres après |

### F486, phrase par phrase : rien ne part sans accord

Fausses sources, vrai serveur, relevé de tout ce qui est encodé et de tous les messages émis.

| Phrase | Tests | Tenu |
| --- | --- | --- |
| Avant « Partager », aucune image encodée ni envoyée, aucun message | `client-core/src/app/runtime/tests/webcam/mod.rs` `nothing_leaves_the_client_before_share` ; `client-core/src/app/runtime/tests/webcam/launcher.rs` `a_listed_source_leaves_nothing_before_share`, `a_source_of_the_system_picker_leaves_nothing_before_share`, `a_source_seen_while_the_webcam_films_is_not_sent` ; `client-core/src/media/sender/tests/versions.rs` `nothing_is_encoded_before_share_then_only_the_last_preview_image` | oui ; toutes les images encodées et tous les messages sont relevés, avec un témoin après « Partager » |
| Images en attente jetées ; écran : la dernière vue peut partir | `client-core/src/media/sender/tests/versions.rs` `nothing_is_encoded_before_share_then_only_the_last_preview_image` | oui ; neuf images en attente, seule la neuvième part |
| Caméra : première image captée après le clic | `client-core/src/media/sender/tests/webcam.rs` `the_first_image_sent_is_captured_after_the_click` ; `client-core/src/app/runtime/tests/webcam/mod.rs` `nothing_leaves_the_client_before_share` ; `platform/src/camera/instant.rs` `an_image_dated_just_after_the_click_does_not_pass_for_a_later_one`, `a_wrong_date_never_makes_an_image_younger` | oui, avec une caméra en retard de 300 et 400 ms |
| Caméra relâchée : autre source, autre onglet, lanceur fermé | `client-core/src/app/runtime/tests/webcam/ends.rs` `a_camera_of_the_launcher_is_released_when_its_use_ends` ; `client-core/src/app/runtime/tests/webcam/launcher.rs` `the_camera_of_the_preview_is_released_with_its_tab_or_its_server`, `only_the_last_camera_chosen_stays_on` | oui |
| Relâchée : arrêtée, éteinte par un admin, droit retiré, refusée | `client-core/src/app/runtime/tests/webcam/ends.rs` `a_webcam_releases_its_camera_however_it_ends`, `a_refused_webcam_releases_its_camera` | oui |
| Relâchée : départ du canal | `client-core/src/app/runtime/tests/webcam/ends.rs` `a_camera_of_the_launcher_is_released_when_its_use_ends`, `a_webcam_ends_with_the_voice_of_its_owner` ; `client-core/src/app/model/tests/webcam_ends.rs` `leaving_voice_or_losing_the_server_turns_the_camera_off` | oui ; partir de soi-même en filmant n'est joué que par le modèle, déplacé, sorti, exclu et banni le sont de bout en bout |
| Relâchée : serveur perdu, application fermée | `client-core/src/app/runtime/tests/webcam/ends.rs` `a_webcam_does_not_come_back_with_the_server`, `closing_the_application_releases_the_camera`, `a_camera_that_opens_during_the_closing_does_not_stay_on` | oui |
| Même capture pour le lanceur et le canal | `client-core/src/app/runtime/tests/webcam/mod.rs` `the_launcher_and_the_channel_use_the_same_camera` | oui |
| Changement : rien de l'ancienne source après la nouvelle, dans les deux versions | `client-core/src/media/sender/hub/tests.rs` `nothing_of_a_past_source_goes_through`, `no_old_image_follows_a_new_one_whatever_the_thread` ; `client-core/src/media/sender/tests/switch.rs` `a_slow_source_leaves_no_image_of_the_old_one_behind_it`, `a_late_encoder_gives_no_old_image_after_the_new_source` ; `client-core/src/media/sender/tests/webcam.rs` `another_camera_leaves_no_image_of_the_old_one_behind_it` ; `client-core/src/media/tests/replace.rs` `both_versions_follow_a_new_source_without_the_viewers_doing_anything` | oui pour l'envoi ; une ou deux anciennes images déjà dans l'encodeur peuvent encore être encodées, puis sont jetées |
| Rien de la nouvelle avant « Partager » | `client-core/src/app/runtime/tests/webcam/change.rs` `nothing_of_a_new_source_leaves_before_share` | oui, vrai serveur |
| *Tests* : fausses sources, dont une en retard ; la caméra constate sa fermeture | `client-core/src/media/fake/camera/tests.rs` `a_camera_films_from_its_opening_to_its_release_only`, `an_opening_given_up_leaves_no_camera_on` ; `platform/src/camera/windows/tests/mod.rs` `a_camera_is_off_once_released` | oui ; « rien ne part » est observé pendant 500 ms. **Aucune vraie caméra n'a été ouverte** (T174.1, T174.12, T186.1) |

### Exigences non fonctionnelles

| Cible V1.12 | Preuve | Résultat |
| --- | --- | --- |
| Voix pendant 16 webcams et 3 partages : 0 perte, moins de 5 ms au p95 | mesure T182 (X53), 50 clients, conteneur Linux, boucle locale, 60 s | **tenu** : 0 perte, 0,99 ms ; 2,62 ms au pire des quatre cas |
| Version légère vers pleine : moins de 1 s | mesure T182 (X53) | **tenu** : 538 ms au p95, 607 ms au plus |
| Reprise après un plein écran : moins de 1 s | banc T183 `client-core/src/media/tests/mosaic.rs` `a_still_window_shows_in_less_than_a_second` | **tenu pour le relais** : 54 ms au p95, 55 ms au plus sur 50, du message à l'image décodée. Le temps que met le client à voir la fenêtre se fermer (X33, X34) n'est pas compris : T183.3 |
| Première image d'une source immobile : moins de 1 s | même banc, 50 fois | **tenu en boucle locale** : 40 ms en médiane, 55 ms au p95, 56 ms au plus. Vrai réseau : T183.2 |
| Un spectateur à 5 Mbit/s parmi quinze : une image clé de plus toutes les 2 s au plus chez les autres | mesure T182 (X53) ; `server/tests/screen_slow.rs` `a_slow_viewer_goes_light_alone_then_comes_back` | **tenu** : une image clé de plus en 60 s |
| Mémoire du client stable sur 10 minutes, rien gardé d'une vidéo fermée | banc T183 `client-core/src/media/tests/mosaic.rs` `the_viewer_memory_stays_stable_over_a_mosaic` | **tenu en boucle locale, après une montée au début** : au plus 3 Mo de plus sur les cinq dernières minutes. Une vidéo fermée ne garde ni décodeur ni image (vérifié à chacune des 50 fermetures). Détail et réserve sous le tableau |
| Ports : 1 TCP + 1 UDP | journal du serveur de l'image Docker | **tenu** : 7443/tcp et 7444/udp seulement |
| Le serveur ne décode ni image ni son | `cargo tree -p disvoice-server -e normal` | **tenu** : ni H.264, ni Opus dans ses dépendances ; il lit seulement l'en-tête des images |

Conditions des deux bancs de T183 : Mac M3 Pro, version optimisée, client et serveur dans le même programme, boucle locale sans perte, encodeur et décodeur logiciels (OpenH264) à la place de ceux du système, fenêtre de 1080p immobile pour les délais, trois partages 720p et quatre webcams 360p pour la mémoire. Ne sont donc pas mesurés : le vrai décodeur, l'affichage, les tampons de l'écran. C'est l'objet de T183.1.

**Mémoire, en détail.** Le banc ferme et rouvre une vidéo toutes les 10 secondes pendant 10 minutes 30. La mémoire est celle du programme de test entier, serveur et encodeurs compris.

- Première version du banc : **échec**. Il comparait la fin au début, avec 32 Mo de marge. La mémoire est passée de 254 à 334 Mo : montée pendant quatre à cinq minutes, puis plus de hausse.
- Recherche de la cause, deux programmes côte à côte pendant 20 minutes. Avec 100 fermetures : 239 puis 304 Mo. Sans aucune fermeture : 239 puis 257 Mo. La mémoire réellement utilisée, lue six fois avec `heap`, ne monte pas : 243 Mo au début et 229 Mo à la fin avec fermetures, 243 Mo aux deux bouts sans. La hausse vient donc très probablement de pages libérées que le système laisse au programme, pas d'une fuite.
- Le banc a donc changé de règle : il compare la fin à la moitié du parcours, avec 12 Mo de marge (une fuite d'un demi-méga-octet par fermeture le ferait échouer). Relancé : 236 Mo au début, 271 à la moitié, 274 à la fin, **réussi**.
- Réserve : la mémoire affichée par le système monte bien au début, de 35 à 80 Mo selon les essais. T183.1 le regarde sur le vrai client.

### Image Docker

`docker build` du `Dockerfile` de la racine (4 min 30 s, machine occupée), puis démarrage sur un volume vide et des ports libres. Image, conteneur et volume supprimés ensuite, rien poussé.

| Mesure | Cible | V1.10 | V1.12 (T183) | Tenu |
| --- | --- | --- | --- | --- |
| Taille | < 50 Mo | 24 198 919 octets | **24 514 916 octets (24,5 Mo)**, `linux/arm64`, `disvoice-server 0.12.0-beta.1` | oui |

Base neuve à la **migration 24**, intègre (`integrity_check`) ; limites par défaut 1440p, 60, 8 000 kbit/s, 8 webcams, 1080p, 3 000 kbit/s ; webcam permise à tous dans chaque canal ; les six clés sont dans le fichier créé. Arrêt propre (code 0). L'image x86_64 publiée par la CI n'est pas mesurée ici.

### Choix pris en route, à valider

Les plus visibles d'abord. Le détail est dans [decisions.md](decisions.md#v112--choix-pris-en-route), avec les 30 choix de cadrage (C1 à C33).

**Attendent une réponse de Bastien**

- **X13** — La preuve que le son ne réserve pas de mémoire en pleine lecture est indirecte ; une preuve complète demanderait du code `unsafe` dans un test.
- **Retard du son** — Après un gros à-coup, le son reçu peut garder jusqu'à 200 ms de retard jusqu'à la réouverture de la sortie audio. Ce défaut est plus ancien que la V1.12.

**Ce qu'on voit dans l'appel**

- **X44** — Cliquer sur une webcam la met en grand ; la carte du membre s'ouvre par son nom. Ma webcam ne se met pas en grand.
- **X23** — Cliquer sur une petite vignette l'échange avec la grande ; cliquer sur la grande revient à la grille.
- **X24** — Le nom d'un partage reste affiché quand il y en a plusieurs ; ses boutons apparaissent au survol.
- **X21** — « Tout regarder » apparaît à partir de deux partages et donne le son au plus ancien, sauf si j'en regardais déjà un.
- **X42** — « Masquer les webcams » vaut aussi pour celles qui s'allument ensuite, jamais pour la mienne.
- **X45** — La bulle est toujours en petite qualité ; masquée, elle se réaffiche depuis la place de la photo. Mon propre partage ne porte pas ma webcam.
- **X41** — Une webcam qui ne s'affiche pas n'est pas redemandée toute seule : il faut cliquer.
- **X47** — Les spectateurs sont en haut à gauche en plein écran, et sous l'image dans une fenêtre à part.
- **X40** — Mon partage se masque et se remet depuis sa ligne dans la liste des canaux ; chaque nouveau partage démarre affiché.
- **X46** — Un admin éteint une webcam depuis une ligne sous le canal, qu'il est seul à voir.
- **X22** — Ouvrir les réglages compte comme quitter l'appel des yeux : partages en petite qualité, webcams coupées.
- **X50** — L'écran reste allumé même si le partage est derrière une autre application, mais pas pendant les réglages.

**Partager et changer de source**

- **X31** — Le bouton de la barre d'appel s'appelle « Gérer » dès que quelque chose est partagé.
- **X30** — Un clic hors du lanceur le ferme ; cacher la fenêtre dans la zone de notification aussi.
- **X29** — Changer d'onglet relâche ce qui était montré ; annuler le sélecteur de macOS ne change rien.
- **X38** — « Changer » est proposé aussi quand seule la webcam est partagée ; « Partager » sans changement ferme le lanceur.
- **X39** — Un seul changement à la fois ; si la nouvelle source échoue, l'ancienne revient.
- **X9** — Au clic sur « Partager » pour une nouvelle source, les spectateurs gardent la dernière image jusqu'à l'arrivée de la nouvelle.
- **X4** — Un écran partagé continue même sans aucune fenêtre ouverte ; fermer la fenêtre partagée arrête son partage.
- **X8** — Une coupure de la seule liaison vidéo n'arrête plus un partage : il reprend.
- **X28** — Une caméra prise par une autre application pendant l'envoi s'éteint, et ne se rallume pas seule.

**Plein écran**

- **X33** — Une vidéo cachée par un plein écran se coupe environ une seconde après le clic sous macOS.
- **X34** — À la fermeture, tout revient aussitôt, sauf si un autre plein écran est ouvert (0,4 s environ).
- **X35** — Masquer Disvoice (Cmd+H) vaut fenêtre réduite.
- **X36** — Le bouton vert de macOS sur une fenêtre à part cache ce qui est derrière, comme un plein écran.

**Réglages d'admin et menus**

- **X15** — Si deux admins changent deux limites au même instant, le dernier l'emporte.
- **X48** — Des changements rapides partent l'un après l'autre ; un changement refusé n'est pas renvoyé.
- **X49** — Les débits proposés sont une liste fixe : de 1 000 à 20 000 kbit/s pour un partage, de 500 à 6 000 pour une webcam.
- **X51** — Un réglage différent du défaut n'est plus en couleur.
- **X52** — La rétention, « GIF » et « Aperçus de liens » gardent leurs boutons.
- **X3** — Choisir la valeur déjà en cours ferme le menu sans rien envoyer ; une liste vide est grisée.

**Qualité et débit**

- **X18** — Une connexion lente est baissée après 2 secondes environ, et remonte après au moins 4 secondes, jusqu'à 32 si elle retombe.
- **X19** — Sur une connexion déjà lente, une vidéo qu'on ouvre commence en petite qualité.
- **X17** — Une webcam vise 800, 1 500 ou 3 000 kbit/s selon sa définition ; elle passe avant le partage en pleine qualité.
- **X32** — Un partage en 720p vise 2 500 kbit/s à 30 images par seconde, 4 000 à 60.
- **X16** — Mon aperçu reste à la taille de la caméra, même si l'admin baisse la limite.
- **X6** — Quand l'admin baisse une limite, le débit s'applique tout de suite, la taille et le rythme en 2 secondes au plus.
- **X27** — Une caméra est lue dans son plus petit format suffisant, en évitant ceux sous 20 images par seconde.

**Technique, sans effet visible**

- **X1** — Une demande hors limites est refusée comme mal formée.
- **X2** — Réglé : cliquer sur un partage qui s'arrête au même moment affiche maintenant un message.
- **X5** — Compiler le client pour macOS demande le SDK 15.2 ; il tourne toujours sur les versions plus anciennes.
- **X7** — Une image découpée en plus de 64 morceaux est refusée par le serveur.
- **X10** — La première petite image d'un texte très dense est plus lourde que prévu.
- **X11** — Un canal devenu invisible n'annonce pas l'extinction de ses webcams : le client les oublie avec lui.
- **X12** — La liste des spectateurs est renvoyée en entier à chaque changement.
- **X14** — L'affichage suit le clic sans attendre le serveur, et revient en arrière s'il refuse.
- **X20** — Quand seul le son d'un partage est reçu, la petite image part quand même.
- **X25** — Une vidéo cachée est encore décodée, mais plus dessinée.
- **X26** — Une image de caméra est datée 100 ms trop tôt exprès, pour qu'aucune image d'avant le clic ne passe.
- **X37** — Sous Windows, c'est le système qui dit quelle fenêtre est devant.
- **X43** — Si le serveur refuse la liste des vidéos juste après un clic sur un partage, c'est ce partage qui est abandonné, avec un message.
- **X53, X54** — Des mesures, pas des choix.

### Limites connues

**Vidéo**

- Des images partielles peuvent être cachées par un client modifié, dans la limite de 64 unités par trame et du plafond de débit (X7).
- Une grosse image clé dont un paquet se perd peut figer jusqu'à 2 secondes sur une connexion rapide qui reçoit plusieurs vidéos.
- Un spectateur lent reste en pleine qualité si le partageur n'envoie jamais la petite ; un ordinateur à bout de souffle peut être pris pour une connexion lente.
- Une webcam sortie de la vue par le défilement reste reçue.
- La bulle est toujours en 16:9, et ses boutons ne s'atteignent pas au clavier en plein écran ni dans une fenêtre à part.
- Son et image d'un partage ne sont pas synchronisés l'un sur l'autre, comme avant.

**Systèmes**

- 16 webcams et 3 partages sous Windows : non prouvé (T182.2, T165.4).
- Windows : une autre application posée sur le plein écran laisse Disvoice coupé ; une fenêtre à cheval est jugée sur son écran principal ; la caméra virtuelle d'OBS n'apparaîtra sans doute pas.
- macOS redemandera sans doute l'accès à la caméra à chaque mise à jour, faute de signature.
- Si le système refuse de garder l'écran allumé, la demande n'est pas refaite tant que le partage reste visible.

**Serveur et son**

- **Plus de 50 personnes dans un canal** : avec 71 personnes et un partage, ou 99 en voix seule, tous n'entendent pas tous les locuteurs après 30 s. À 50, la cible, tout passe. Cause non cherchée.
- Deux admins qui changent deux limites en même temps : le dernier l'emporte (X15).
- Après un gros à-coup, jusqu'à 200 ms de retard du son reçu ; plus ancien que la V1.12.
- L'absence de réservation de mémoire dans le son n'est prouvée qu'indirectement (X13).

**Publication** : l'image `0.12.0-beta.1` citée dans le README n'existera qu'avec le tag `v0.12.0-beta.1`, que T183 ne pose pas.

### Essais à la main

144 essais, aucun fait, rangés dans [manual-tests.md](manual-tests.md) : macOS seul, Windows seul, à deux, à trois ou plus. Résumé dans [MANUAL-TESTS.md](../MANUAL-TESTS.md), section 11 septies. T183 en ajoute quatre (T183.1 à T183.4) et reprend T29.1, T29.6, T30.1 à T30.6 et T87.6 à T87.8.

### Vérifié par la CI seulement

Le code Windows : liste et vignettes des fenêtres, caméras par Media Foundation avec une fausse caméra, lecture des fenêtres, écran gardé allumé. Compilé et testé sans matériel. La CI n'a pas été lue par T183.

### Résultats

Commandes passées par T183, avec la version `0.12.0-beta.1` :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo test --workspace --no-fail-fast` | 4 981 réussis, 0 échec, 4 ignorés (des bancs lancés à la main) ; aucun test relancé |
| `cargo test -p disvoice-client-core --no-fail-fast`, après la dernière retouche du banc de mémoire | 2 649 réussis, 0 échec, 3 ignorés |
| Script de vérification des tests cités (ci-dessous) | 349 citations, 309 couples fichier et test distincts, tous trouvés |

Script de vérification, lancé depuis la racine du dépôt :

```python
import re, os
cited, missing = [], []
for line in open("docs/v1.12/acceptance.md", encoding="utf-8"):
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
