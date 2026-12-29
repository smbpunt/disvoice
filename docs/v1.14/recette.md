# Disvoice V1.14 — Recette

Partie V1.14 de [RECETTE.md](../RECETTE.md).

Deux livraisons, deux parties : les **vidéos** (`0.14.0-beta.1`, T217), ci-dessous, et la **musique** (`0.14.0-beta.2`, T227), [réservée en bas de page](#recette-de-la-musique-0140-beta2).

## Recette des vidéos (0.14.0-beta.1)

Passe T217, le 26/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `v1.14/t215` à `0292dfab` (T228 comprise), plus le passage de version (`0.14.0-beta.1`, protocole 14, migration 0026).

- **Aucun défaut trouvé.** Les phrases tenues plus faiblement que leur texte sont dites dans les tableaux.
- **Rien du lecteur n'a été vu dans le vrai client**, ni sous macOS ni sous Windows. Seuls les prototypes ont joué une vidéo. T217 n'a pas lancé le client et n'a pas contacté YouTube.
- **F531 et F533, exigées avec leurs tests, les ont** : dans l'appel, à part et en plein écran. Un test manquait, T217 l'a écrit : aucune des deux fenêtres ne contourne l'accord.
- **F548** (la voix n'y perd rien), exigée elle aussi, porte sur la musique : elle attend la `0.14.0-beta.2`.
- **F537 est tenue avec deux écarts assumés** (X18, X62), et les limites du vrai composant ne sont testées que sous Windows, en CI.
- **Aucune publicité n'a jamais été vue** : la règle qui les reconnaît est supposée.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité (script en bas de page) et a été lu. Chemins relatifs à `crates/`.

- `client-core/src/app/model/tests/playback/` joue le modèle avec un **faux lecteur** : ni composant web, ni YouTube.
- `client-core/src/app/playback/viewer/tests/` joue les règles de synchronisation avec un YouTube simulé.
- `client/src/views/tests/` et `client-core/tests/f533_overlays.rs` lisent le **texte du code** des vues : rien n'est dessiné.
- `server/tests/` démarre un vrai serveur, devant un faux YouTube.
- `platform/src/player/windows/tests/` et `platform/src/share/windows/capture/tests.rs` ouvrent le vrai composant ou de vraies fenêtres, **sous Windows en CI seulement**.

| Exigence | Tests | Ce que ça ne prouve pas, ou ce qu'il faut savoir | À la main (non fait) |
| --- | --- | --- | --- |
| F514 commandes | `client-core/src/app/composer/command/tests.rs` `f514_each_word_alone_is_read`, `f514_a_launch_takes_a_link_or_a_title`, `f514_a_launch_says_what_is_wrong`, `f514_a_position_is_absolute_or_relative`, `f514_a_number_a_speed_and_a_volume_are_bounded`, `f514_the_case_does_not_matter`, `f514_an_unknown_word_is_an_ordinary_message` ; `client-core/src/app/model/tests/playback/commands.rs` `each_command_sends_its_request`, `a_malformed_command_stays_with_what_to_correct`, `what_is_not_a_command_goes_as_a_message` ; `client-core/src/app/model/tests/playback/offers.rs` `a_command_cuts_the_other_lists` | `!play` est lu, mais ne lance rien sans programme de musique (F546) | T212.1 |
| F515 liens | `protocol/src/types/tests_v14/youtube.rs` `links_of_videos_are_read`, `links_of_playlists_are_read`, `other_pages_of_youtube_are_refused`, `links_to_other_sites_are_refused`, `a_video_id_has_eleven_characters` ; `server/tests/playback_start.rs` `a_video_is_launched_by_its_identifier`, `a_hostile_title_is_cleaned` ; `client-cli/tests/playback.rs` `a_video_is_launched_and_driven_from_the_command_line` | Les réponses de YouTube sont celles d'un faux serveur | T211.1 |
| F516 où et par qui | `server/tests/playback_start.rs` `a_place_where_one_does_not_write_launches_nothing`, `without_the_right_nothing_is_launched`, `the_chat_of_a_voice_channel_launches_too` ; `client-core/src/app/model/tests/playback/commands.rs` `a_command_that_is_not_allowed_says_why` ; `server/tests/protocol_v14.rs` `out_of_voice_nothing_is_launched` | — | T214.4 |
| F518 « Regarder ensemble » | `client-core/src/app/model/tests/playback/together.rs` `a_click_launches_the_video_of_the_message`, `a_double_click_launches_once`, `out_of_voice_it_is_greyed_with_the_reason`, `offline_it_is_greyed_with_the_reason`, `without_the_right_it_is_greyed_with_the_reason`, `switched_off_it_is_absent`, `only_a_video_has_it`, `a_hidden_preview_launches_nothing` ; `server/tests/playback_youtube.rs` `a_preview_is_watched_together` ; `client/src/views/tests/playback.rs` `watch_together_never_opens_the_card` | **Absence du bouton dans les messages privés et les groupes : dans le code, sans test à elle.** Rien ne se voit entre le clic et la réponse | T214.3, T214.4 |
| F519 file et bornes | `server/src/playback/model/tests.rs` `the_queue_and_the_share_of_each_are_bounded` ; `server/tests/playback_control.rs` `the_bounds_of_the_queue_hold` ; `server/tests/playback_start.rs` `the_eleventh_launch_of_the_minute_waits` ; `client-core/src/app/model/tests/playback/answers.rs` `a_launch_says_what_it_became` ; `server/tests/playback_crossings.rs` `the_order_of_the_requests_is_kept` | Playlists et durée d'un morceau : `0.14.0-beta.2` | T211.1 |
| F520 refus | `server/src/playback/youtube/tests.rs` `each_failure_is_told_apart`, `the_calls_are_bounded_in_number_and_in_time` ; `server/tests/playback_youtube.rs` `each_answer_of_youtube_has_its_failure`, `a_false_youtube_is_not_believed` ; `client-core/src/app/playback/viewer/tests/reports.rs` `a_live_betrays_itself_by_its_place`, `a_live_whose_length_comes_first_is_still_one`, `a_late_length_is_not_a_live`, `a_jump_by_hand_is_not_a_live`, `a_jump_before_it_begins_is_not_a_live`, `a_live_past_the_length_all_know_is_still_one` | Sans programme, direct, vidéo pour adultes ou trop longue ne se voient que dans le lecteur ; un direct peut passer, limite écrite dans F520 | T211.2 |
| F521 un canal, une lecture | `server/tests/playback_control.rs` `two_channels_play_apart` | Deux canaux, pas plus | — |
| F522 qui contrôle | `server/src/rights/playback.rs` `an_entry_is_controlled_by_its_requester_an_admin_or_those_left` ; `server/src/playback/channels/tests.rs` `the_requester_controls_and_those_inside_once_they_left`, `a_replaced_session_is_no_longer_there` ; `server/tests/playback_control.rs` `the_requester_who_comes_back_takes_over_again`, `an_admin_controls_from_outside_the_channel`, `hostile_requests_change_nothing` ; `client-core/src/app/playback/control.rs` `the_requester_an_admin_or_everyone_once_they_left`, `the_requester_who_comes_back_takes_the_hand_again` ; `client-core/src/app/playback/viewer/tests/gestures.rs` `the_hand_changes_with_the_player_open` | La même règle est écrite deux fois : au serveur, qui décide, et au client, pour l'affichage | T212.6 |
| F523 contrôles | `server/src/playback/model/tests.rs` `the_controls_act_on_the_clock`, `a_position_past_the_end_passes_to_the_next_one` ; `server/src/playback/channels/tests.rs` `a_request_that_comes_too_late_changes_nothing`, `an_entry_that_waits_is_only_removed` ; `server/tests/playback_control.rs` `two_skips_at_once_pass_a_single_entry` ; `client-core/src/app/model/tests/playback/banner.rs` `a_double_click_on_next_skips_one_item`, `the_buttons_act_on_the_item_shown` | — | T212.5 |
| F524 tout arrêter, vider | `server/src/playback/channels/tests.rs` `the_requests_on_a_channel_check_who_asks` ; `server/src/rights/playback.rs` `the_queue_is_for_those_inside_and_the_admins` ; `client-cli/tests/playback.rs` `clear_and_stop_follow_the_role` ; `server/tests/playback_control.rs` `an_admin_controls_from_outside_the_channel` | Commandes seulement, sans bouton (X27) | — |
| F525 fin de la lecture | `server/src/playback/model/tests.rs` `an_empty_channel_keeps_its_queue_for_a_while` ; `server/src/playback/channels/tests.rs` `each_channel_has_its_queue_and_its_end` ; `server/tests/playback_life.rs` `an_empty_channel_waits_for_a_return`, `a_lost_connection_stops_the_video_of_who_watched_alone`, `an_unwatched_video_waits_and_nothing_is_skipped` ; `server/tests/playback_rights.rs` `a_deleted_channel_stops_what_it_plays` | **« Rien n'est gardé après un redémarrage » n'a pas de test** : la file n'est qu'en mémoire. Au retour, la vidéo reprend quand quelqu'un la regarde (F534) | — |
| F526 volumes | `client-core/src/app/playback/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing`, `my_volume_starts_at_half_and_is_bounded` ; `client-core/src/app/model/tests/playback/sound.rs` `the_volume_chosen_in_the_player_is_kept`, `nothing_of_disvoice_changes_the_volume_of_a_video`, `a_headset_muted_while_it_opens_is_told_before_it_plays` ; `client-core/src/app/model/tests/playback/banner.rs` `the_common_volume_is_for_everyone` ; `server/src/playback/model/tests.rs` `the_volume_is_that_of_the_queue` ; `server/tests/playback_life.rs` `an_empty_channel_waits_for_a_return` | Le volume de la vidéo est celui du lecteur YouTube depuis T241 ; la fonction commune reste pour la musique | — |
| F527, F528 bandeau, tuile, file | `client-core/src/app/model/tests/playback/banner.rs` `what_plays_is_shown_but_not_counted`, `the_banner_shows_only_what_i_may_do`, `the_bar_sends_its_position_when_released`, `a_position_held_dies_with_its_item`, `a_slider_no_longer_mine_is_let_go`, `the_banner_moves_once_a_second`, `nothing_wakes_for_a_banner_still_or_out_of_sight` ; `client-core/src/app/model/tests/playback/queue.rs` `the_queue_lists_what_waits_and_removes_mine`, `an_admin_opens_the_queue_of_another_channel`, `leaving_the_channel_closes_its_queue`, `a_cut_asks_the_queue_again_or_closes_it` ; `client-core/src/app/playback/position.rs` `only_a_playing_clock_advances`, `what_is_drawn_moves_once_a_second`, `it_stops_at_the_end`, `a_position_sent_is_bounded` ; `client-core/src/app/model/tests/playback/window_offers.rs` `the_banner_of_the_window_moves_while_it_is_seen` ; `client/src/views/tests/playback.rs` `the_banner_never_goes_over_a_video`, `what_plays_is_beside_the_participants_and_not_clickable`, `the_banner_and_the_queue_are_reached_by_tab` | Aspect jamais regardé ; un lecteur d'écran n'annonce rien | T212.2 à T212.8 |
| F529 liste de `!` | `client-core/src/app/model/tests/playback/offers.rs` `the_list_offers_what_is_allowed` ; `client-core/src/app/composer/command/tests.rs` `f529_the_word_being_typed_offers_what_is_allowed`, `f529_a_chosen_command_is_written_ready_for_its_value` ; `client/src/views/tests/playback.rs` `a_command_is_offered_with_its_explanation` | — | T212.1 |
| F530 « Regarder » | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_click`, `the_next_videos_open_alone_until_the_queue_ends`, `stopping_or_leaving_closes_the_player` ; `client-core/src/app/model/tests/playback/leaving.rs` `a_move_to_another_channel_closes_the_player`, `the_voice_taken_away_closes_the_player`, `back_after_a_cut_the_video_of_the_moment_opens`, `back_after_a_cut_with_nothing_playing_the_player_closes`, `a_server_that_stops_closes_the_player`, `there_is_never_a_second_player` ; `client-core/src/app/model/tests/playback/visibility.rs` `the_component_is_freed_after_a_minute_unseen` ; `platform/src/player/windows/tests/window.rs` `the_player_takes_its_place_when_the_loop_turns`, `a_window_closed_first_takes_the_player_with_it` | Faux lecteur ; le vrai n'est ouvert que par la CI Windows, sur une page sans YouTube. Sous macOS, la libération du vrai composant a été vue une fois par T208, sans test | T210.1, T210.7 |
| F531 accord | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement`, `no_window_goes_round_the_agreement` ; `client-core/src/app/model/tests/playback/watch.rs` `every_way_out_of_the_agreement_loads_nothing` | **Exigée** : tableau plus bas | T213.1, T213.2, T216.1 |
| F532 place du lecteur | `client-core/src/app/playback/layout.rs` `a_player_is_never_too_small_nor_covered`, `the_smallest_window_gets_the_compact_player`, `a_wide_window_gets_a_screen_and_its_neighbours` ; `client-core/src/app/playback/stage.rs` `nothing_is_laid_under_the_player`, `the_row_makes_way_in_a_small_window`, `without_room_the_others_are_laid_alone` ; `client-core/src/app/model/tests/playback/window_offers.rs` `without_room_the_window_is_offered` ; `client-core/src/app/model/tests/playback/watch.rs` `a_covered_place_says_why` ; `platform/src/player/mod.rs` `the_page_waits_for_the_video_and_keeps_the_controls` | Calcul seulement. En 860 × 600 avec le bandeau complet, le lecteur n'a sans doute pas la place : le client dit d'agrandir | T213.5, T213.6 |
| F533 jamais caché | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen`, `apart_only_its_own_window_counts` ; `client-core/tests/f533_overlays.rs` `all_that_opens_over_a_page_is_known_to_the_rule` | **Exigée** : tableau plus bas | T213.3, T213.4, T215.5, T215.6 |
| F534 ensemble | `client-core/src/app/playback/viewer/tests/following.rs` `a_latecomer_starts_where_the_others_are`, `what_all_do_is_followed_and_never_sent_back`, `a_player_opened_during_a_pause_stays_paused`, `an_ignored_pause_is_given_again`, `an_ignored_play_is_given_again`, `a_loading_is_caught_up`, `an_advertisement_is_left_alone_then_caught_up`, `a_small_gap_is_left`, `three_failures_then_the_person_is_asked`, `the_advance_of_a_jump_is_learnt`, `the_end_is_neither_a_pause_nor_a_reason_to_play_again` ; `client-core/src/app/playback/viewer/tests/gestures.rs` `a_gesture_of_who_controls_is_sent_for_all`, `a_jump_while_playing_is_sent_both_ways`, `an_offered_speed_is_sent_and_another_one_put_back`, `a_pause_of_another_holds_for_them_alone`, `the_rest_is_put_back_for_another`, `what_is_not_a_gesture_is_never_sent`, `a_jump_during_our_own_loading_is_seen` ; `client-core/src/app/playback/viewer/tests/reports.rs` `it_plays_is_told_once_the_position_advances`, `an_advertisement_first_is_not_the_video`, `a_changed_length_is_told_again`, `it_plays_is_told_again_when_the_server_waits` ; `client-core/src/app/model/tests/playback/server.rs` `a_pause_holds_for_all_only_by_who_controls`, `a_refused_gesture_is_put_back`, `the_server_is_told_again_after_a_cut`, `a_player_already_closed_is_not_heard`, `nothing_wakes_the_engine_without_a_player` ; `server/src/playback/model/tests.rs` `a_video_waits_for_a_player_that_plays`, `it_loads_again_while_the_viewers_left_have_not_played`, `the_end_passes_to_the_next_one_until_none_is_left`, `a_wrong_length_is_corrected`, `a_report_does_not_move_the_entry` ; `server/src/playback/reports.rs` `the_length_is_the_median_of_what_the_viewers_say`, `the_first_player_starts_close_to_where_the_entry_waits` ; `server/tests/playback_life.rs` `it_goes_on_from_where_the_last_viewer_left_it`, `a_wrong_length_is_corrected_and_the_end_passes_on`, `an_endless_loading_neither_advances_nor_skips` ; `server/src/playback/channels/tests.rs` `the_players_are_those_of_the_channel`, `what_is_due_happens_at_its_own_time` ; `client-core/src/state/tests/playback.rs` `a_clock_is_tied_to_its_arrival` | Lecteur simulé. « À une seconde près » vient des prototypes. **Aucune publicité n'a jamais été vue** : la règle qui la reconnaît est supposée | T213.10, T212.4, T202.6 |
| F535 fenêtre à part, plein écran | `client-core/src/app/model/tests/playback/windows.rs` `the_player_goes_from_a_window_to_another`, `escape_leaves_fullscreen_only_once`, `a_fullscreen_left_by_the_system_is_left`, `the_main_window_put_away_closes_them` ; `client-core/src/app/model/tests/playback/window_offers.rs` `each_window_offers_its_own_moves`, `outside_the_call_a_reminder_offers_both`, `the_place_of_the_window_is_kept` ; `client-core/src/app/model/tests/playback/server.rs` `a_fresh_position_is_asked_after_a_voice_cut` ; `client/src/views/tests/player.rs` `the_reminder_is_above_the_call_bar` | « Sans compter parmi les trois » n'a pas de test à elle : la lecture et les partages sont deux structures séparées au serveur | T215.1 à T215.11 |
| F536 vidéo refusée | `server/src/playback/reports.rs` `a_video_is_given_up_by_one_who_decides_or_by_all` ; `server/src/playback/model/tests/refused.rs` `all_those_who_watch_pass_it`, `one_who_decides_passes_it_alone`, `a_departure_can_pass_it`, `the_note_of_the_last_entry_is_corrected_too`, `a_player_that_plays_after_all_refuses_no_more` ; `server/src/playback/channels/tests.rs` `who_passes_a_refused_video`, `a_departure_leaves_the_word_to_the_others` ; `server/tests/playback_refused.rs` `it_passes_once_all_those_who_watch_refuse_it`, `the_word_of_the_requester_is_enough`, `the_word_of_an_admin_who_watches_is_enough`, `who_does_not_watch_says_nothing`, `a_hidden_player_does_not_lose_the_video`, `a_departure_makes_the_queue_go_on` ; `client-core/src/app/model/tests/playback/opening.rs` `a_refused_video_is_told_and_the_next_one_opens`, `a_breakdown_here_stays_here` ; `client-core/src/app/playback/viewer/tests/reports.rs` `only_a_refusal_of_youtube_is_told` ; `client-core/src/app/model/tests/playback/window_offers.rs` `a_video_that_fails_keeps_its_window` | Une personne seule à regarder est crue | T211.3 |
| F537 isolation | `platform/src/player/address.rs` `our_page_opens_once_and_nothing_takes_its_place`, `a_frame_only_opens_youtube`, `a_clicked_link_goes_to_the_browser`, `the_log_names_the_site_alone` ; `platform/src/player/script.rs` `each_order_is_a_function_of_the_page`, `a_hostile_identifier_is_no_video` ; `platform/src/player/link.rs` `a_hostile_page_is_bounded`, `the_page_opens_once_and_links_leave_one_at_a_time` ; `platform/src/player/mod.rs` `the_page_opens_youtube_and_nothing_else` ; `platform/src/player/windows/tests/isolation.rs` `nothing_takes_the_place_of_the_page`, `a_window_is_never_opened_and_a_click_goes_to_the_browser`, `a_link_clicked_in_the_player_leaves_it_in_place`, `neither_camera_nor_microphone_nor_screen`, `no_file_is_downloaded`, `the_session_is_never_written` ; `platform/src/player/windows/tests/folder.rs` `the_folder_goes_with_its_player`, `an_abandoned_folder_goes_at_the_next_launch_alone`, `two_players_never_share_a_folder` | **Tenue avec deux écarts** : cadres de publicité de Google (X18), boîte de fichier sous Windows (X62). **Sous macOS, aucun test ne pose ces questions au vrai composant** ; ceux de Windows ne tournent qu'en CI | T208.3, T208.4, T210.5, T210.7 à T210.9 |
| F538 composant absent | `client-core/src/app/model/tests/playback/watch.rs` `without_the_component_watch_is_greyed_with_the_reason`, `a_component_that_does_not_start_greys_watch`, `a_component_that_started_is_trusted_again` ; `platform/src/player/unavailable.rs` `a_system_without_a_player_says_it_is_missing` ; `platform/src/player/windows_rules.rs` `an_old_or_odd_version_is_refused` ; `platform/src/player/link.rs` `a_component_that_ends_before_a_word_did_not_start` | — | T213.9 |
| F539 note dans le chat | `server/tests/playback_life.rs` `a_video_leaves_its_note_when_its_turn_comes` ; `server/src/playback/model/tests/notes.rs` `a_video_leaves_its_note_when_its_turn_comes`, `music_leaves_no_note_before_it_plays`, `a_late_refusal_corrects_the_note`, `a_video_that_played_keeps_its_note` ; `server/tests/playback_messages.rs` `the_same_video_twice_has_two_messages`, `a_message_deleted_meanwhile_does_not_come_back` ; `server/src/playback/notes/tests.rs` `a_note_is_corrected_unless_it_is_gone_in_sqlite`, `a_note_is_signed_by_who_launched_in_sqlite`, `no_note_without_the_right_to_write_in_sqlite`, `no_note_of_a_banned_member_in_sqlite` ; `server/tests/playback_notes.rs` `a_note_holds_data_only` ; `server/tests/playback_notes_rights.rs` `no_note_where_the_requester_no_longer_writes`, `no_note_in_a_conversation_nor_a_deleted_channel`, `a_requester_gone_leaves_a_note_unless_banned` ; `client-core/src/app/model/tests/notes.rs` `a_note_says_what_was_launched_and_by_whom`, `a_refused_item_says_why`, `a_title_is_shown_as_it_is`, `the_title_asks_before_opening_the_browser` ; `client-cli/tests/playback.rs` `the_note_goes_to_the_text_channel_asked_for` ; `client/src/views/tests/playback.rs` `a_note_is_drawn_as_it_is` | — | T214.1, T214.2 |
| F540 note discrète | `server/tests/playback_notes.rs` `a_note_is_never_unread_after_a_reconnection`, `a_note_is_read_and_found_like_a_message`, `a_note_is_deleted_but_never_edited`, `a_reply_quotes_a_note_until_it_is_deleted`, `a_note_never_asks_a_link_preview` ; `server/tests/playback_notes_rights.rs` `notes_follow_the_retention_and_the_cleanups`, `notes_leave_with_their_channel` ; `client-core/src/app/model/tests/notes.rs` `a_note_counts_nowhere`, `a_reply_to_ones_note_notifies`, `a_note_is_deleted_like_a_message_of_its_requester`, `one_does_not_edit_ones_note`, `a_pinned_note_and_a_found_note_show_the_title`, `the_quote_of_a_note_shows_its_title` ; `server/src/storage/migrations/tests_0026.rs` `a_note_leaves_with_its_message`, `a_note_holds_the_values_of_the_protocol_only` ; `bot/tests/playback.rs` `the_bot_ignores_the_note_of_a_playback` | — | T214.1 |
| F541 droit d'un canal | `server/src/rights/playback.rs` `the_right_of_the_channel_names_who_launches`, `the_rights_of_the_videos_change_nothing` ; `server/tests/playback_rights.rs` `closing_the_right_stops_what_plays`, `a_launch_does_not_slip_past_a_change_of_right`, `a_demoted_admin_loses_what_they_launched`, `the_configuration_stops_what_it_forbids` ; `server/tests/playback_settings.rs` `an_admin_sets_the_right_of_a_channel`, `a_member_is_refused_and_changes_nothing` ; `server/tests/playback_settings_file.rs` `the_right_of_a_channel_goes_both_ways` ; `server/src/config/engine_tests/playback.rs` `the_right_of_a_channel_is_read_planned_and_patched`, `the_plan_says_each_change_of_the_section` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_sets_who_may_launch_in_a_voice_channel`, `only_an_admin_has_these_settings` | — | T214.6 |
| F542 interrupteur du serveur | `server/src/rights/playback.rs` `nobody_launches_while_switched_off`, `only_admins_change_and_follow_the_settings` ; `server/tests/playback_rights.rs` `switching_off_stops_everything` ; `server/tests/playback_settings.rs` `an_admin_switches_the_function_for_everyone` ; `server/tests/playback_settings_file.rs` `the_switch_goes_both_ways`, `a_filled_file_holds_from_the_first_start`, `the_file_and_a_request_at_once_keep_both_changes`, `plan_and_apply_know_every_key` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_switches_the_function_off_for_the_server` ; `client-core/src/app/model/tests/playback/together.rs` `switched_off_it_is_absent` ; `client-core/src/admin_tools/spec/tests.rs` `configuration_tools_describe_the_music_and_videos` | — | T214.6, T205.1 |
| F543 qui voit quoi | `server/tests/playback_seen.rs` `an_invisible_channel_tells_nothing`, `the_queue_is_told_inside_only`, `an_arrival_is_told_that_nothing_plays`, `a_guest_of_a_reserved_channel_is_told_what_plays`, `a_refreshed_state_holds_what_plays` ; `server/tests/playback_snapshot.rs` `a_great_many_playbacks_do_not_overflow_the_welcome`, `a_refreshed_state_holds_ones_own_channel_first` ; `server/tests/playback_messages.rs` `who_does_not_see_the_voice_channel_learns_nothing_more`, `who_does_not_read_the_message_is_told_its_number_only` ; `client-core/src/state/tests/playback.rs` `a_queue_no_longer_told_is_forgotten`, `a_refreshed_view_keeps_the_queue`, `a_gone_channel_plays_nothing` | Au-delà d'environ 256 lectures visibles à la fois, l'accueil peut déconnecter un client | — |
| F554 son « Vidéo lancée » | `client-core/src/app/model/tests/playback/launched.rs` `three_videos_in_a_row_make_one_sound`, `neither_mine_nor_music_makes_a_sound`, `what_already_played_on_arrival_is_silent`, `another_channel_is_silent_and_a_move_starts_afresh`, `a_reconnection_is_silent`, `it_follows_the_settings_of_the_sounds` | Son jamais écouté | T214.5, T214.7 |
| F555 fenêtre partagée fermée | `client-core/src/app/runtime/tests/share_departures.rs` `a_closed_window_ends_the_share_out_loud` ; `client-core/src/app/model/tests/share.rs` `a_source_that_ends_stops_and_announces_the_share` ; `server/tests/share_signaling.rs` `a_closed_window_is_told_and_only_its_sharer_is_believed` ; `platform/src/share/windows/presence.rs` `a_window_that_stays_hidden_is_over_within_two_seconds`, `a_window_hidden_for_a_moment_is_not_over`, `a_frozen_window_is_never_over` ; `platform/src/share/windows/capture/tests.rs` `a_closed_window_ends_the_share_within_two_seconds`, `a_window_that_only_changes_is_still_shared`, `a_window_hidden_for_good_ends_the_share_within_two_seconds`, `a_frozen_window_is_still_shared`, `only_a_window_is_said_closed` ; `platform/src/share/macos/ending.rs` `a_closed_window_ends_the_share_an_empty_screen_does_not`, `only_a_window_without_a_source_is_said_closed` | Tests demandés, présents : règle pure, et vraie fenêtre sous Windows en CI. **Sous macOS, la règle seule est prouvée** ; avant macOS 15.2, le système ne signale pas la fermeture | T228.1 à T228.9 |

F517 (recherche par titre) demande le programme de musique : avec T227.

### F531 — rien ne contacte YouTube sans l'accord

| Phrase | Tests | Tenu |
| --- | --- | --- |
| Au premier « Regarder », une fenêtre dit que YouTube verra l'adresse IP et peut déposer des cookies, avec trois liens | `client-core/src/app/model/tests/playback/watch.rs` `the_first_watch_says_what_youtube_learns`, `the_agreement_takes_the_clicks` ; `client/src/views/tests/player.rs` `the_agreement_is_drawn_whole` ; `client-core/src/app/outside.rs` `the_privacy_page_is_ours_and_names_the_same_pages` | oui, dessin non regardé |
| Sans accord, rien n'est chargé : **dans l'appel** | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement` ; `client-core/src/app/model/tests/playback/watch.rs` `every_way_out_of_the_agreement_loads_nothing`, `the_question_goes_with_the_video` | oui |
| Sans accord, rien n'est chargé : **fenêtre à part et plein écran** | `client-core/src/app/model/tests/playback/opening.rs` `no_window_goes_round_the_agreement` | oui, **test ajouté par T217** : jamais demandé, question ouverte, refusé, retiré à part, retiré en plein écran |
| L'accord est gardé, et se retire dans les réglages | `client-core/src/app/model/tests/playback/watch.rs` `an_agreement_is_asked_once`, `the_settings_say_the_agreement_and_take_it_back` ; `client-core/src/app/model/tests/playback/opening.rs` `the_agreement_taken_back_closes_the_player` ; `client-core/src/app/interface_prefs/tests.rs` `youtube_is_never_agreed_to_by_default` | oui |
| Avant ce clic, le client ne contacte jamais YouTube, miniatures comprises | `client/src/views/tests/outbound.rs` `only_the_warning_and_the_text_open_a_link`, `no_image_comes_from_an_address`, `preview_pictures_come_through_the_picture_cache` ; `client/src/views/tests/player.rs` `only_the_layer_holds_the_web_component` | **plus faible** : ces tests lisent le texte des vues. Pour `client-core` et `platform`, T217 l'a relu à la main : seules connexions, celles au serveur Disvoice ; le composant web n'est créé que par l'ordre d'ouverture |
| *Test* : les deux chemins, avec un faux lecteur | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement`, `the_agreement_taken_back_closes_the_player` | oui |

### F533 — jamais de lecture cachée

| Phrase | Tests | Tenu |
| --- | --- | --- |
| En pause chez moi et retiré quand l'appel n'est plus affiché, réglages et autre serveur compris | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen`, `it_plays_only_with_everything_right` ; `client-core/src/app/model/tests/playback/visibility.rs` `off_the_screen_it_is_paused_and_told`, `on_another_server_it_is_paused`, `the_next_video_never_opens_unseen` | oui |
| Fenêtre réduite ou cachée | `client-core/src/app/model/tests/playback/visibility.rs` `each_window_over_the_call_hides_it` ; `client-core/src/app/model/tests/playback/window_rule.rs` `its_own_window_out_of_sight_pauses_it`, `it_is_freed_after_a_minute_out_of_sight`, `the_next_video_waits_for_its_window` ; `client-core/src/desktop/window.rs` `a_reduced_window_is_neither_covered_nor_covering` | oui |
| Panneau, carte ou menu qui le recouvrirait | `client-core/src/app/model/tests/playback/visibility.rs` `each_overlay_that_reaches_the_player_hides_it` ; `client/src/views/tests/player.rs` `nothing_goes_over_the_player`, `a_window_of_the_player_has_nothing_over_it`, `the_player_does_not_hide_that_nobody_hears_me` ; `client/src/views/tests/playback.rs` `the_results_float_over_nothing`, `the_lost_music_never_goes_over_a_video` | oui. Les menus du serveur, des niveaux et du statut sont **déclarés** sans contact avec l'appel ; aucun test ne mesure leur place |
| Derrière un plein écran de Disvoice | `client-core/src/desktop/window.rs` `a_fullscreen_covers_its_screen`, `the_other_screen_goes_on_unless_the_spaces_are_shared`, `back_to_disvoice_with_the_fullscreen_still_open`, `on_windows_the_stack_decides`, `on_windows_another_desktop_hides_the_fullscreen`, `an_unknown_screen_covers_nothing`, `a_fullscreen_left_in_its_space_is_overlapped` | oui |
| **Fenêtre à part et plein écran** : seule leur fenêtre compte | `client-core/src/app/video_plan/player.rs` `apart_only_its_own_window_counts`, `apart_it_plays_only_with_everything_right` ; `client-core/src/app/model/tests/playback/window_rule.rs` `it_plays_whatever_the_main_window_displays`, `it_plays_under_no_overlay_of_the_main_window`, `it_plays_without_the_main_window_in_sight`, `its_own_window_too_small_pauses_it` ; `client-core/src/desktop/window.rs` `a_window_in_front_overlaps_the_one_behind`, `only_a_window_in_sight_overlaps` | oui, les deux fenêtres passent par les mêmes tests |
| Un passage d'une fenêtre à l'autre ne laisse aucun lecteur derrière | `client-core/src/app/model/tests/playback/windows.rs` `the_player_goes_from_a_window_to_another`, `the_last_words_of_the_closed_player_are_ignored`, `a_pause_for_myself_goes_with_the_video`, `the_whole_queue_stays_in_its_window`, `nothing_outlives_the_video`, `the_window_behind_a_fullscreen_does_not_wait` | oui |
| Au retour, il reprend seul là où en sont les autres | `client-core/src/app/playback/viewer/tests/following.rs` `hidden_it_is_paused_then_back_with_the_others` ; `client-core/src/app/model/tests/playback/visibility.rs` `a_pause_for_myself_outlives_the_component` | oui |
| Recouvert par une autre application, il continue | `client-core/src/desktop/window.rs` `another_application_covers_nothing` | oui |
| *Test* : une fonction pure, cas par cas | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen`, `it_plays_only_with_everything_right` | oui, toutes les combinaisons |
| *Test* : chaque menu qui peut toucher le centre est connu de la règle | `client-core/tests/f533_overlays.rs` `all_that_opens_over_a_page_is_known_to_the_rule`, `a_tooltip_is_only_text`, `a_menu_is_found_and_a_comment_is_not` | oui, en comptant dans le code des vues ce qui flotte ; un menu de plus fait échouer le test |

Tous ces tests passent par un faux lecteur. Que le vrai se taise et disparaisse reste à voir (T213.3, T213.4).

### Exigences étendues

| Exigence | Où | Tests |
| --- | --- | --- |
| F118 trois partages | F535, sans test propre | `server/tests/share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced` |
| F136 sons | F554, F555 | `client-core/src/app/model/tests/playback/launched.rs` `three_videos_in_a_row_make_one_sound` ; `client-core/src/app/model/tests/alert_cues.rs` `row_shared_window_closed` |
| F381, F400 le serveur contacte YouTube | F515 | `server/tests/playback_youtube.rs` `the_settings_of_the_previews_do_not_count` ; `client-core/src/app/model/tests/link_previews/settings.rs` `the_tab_asks_the_settings_and_says_what_the_server_contacts` ; `client-core/src/admin_tools/spec/tests.rs` `tools_describe_the_link_previews_without_their_content` |
| F385 carte d'un aperçu | F518 | `client-core/src/app/model/tests/link_previews.rs` `a_video_shows_youtube_and_its_channel` |
| F427 rien du client vers les sites | F531 | `client-core/tests/link_previews.rs` `a_preview_reaches_two_clients_and_the_site_sees_only_the_server` ; `client/src/views/tests/outbound.rs` `no_image_comes_from_an_address` |
| F434, F435 parole prioritaire | F526 | `client-core/src/app/playback/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing` ; `client-core/src/app/model/tests/duck.rs` `the_priority_speakers_of_my_channel_lower_the_others` |
| F458 changer de source | T228 | `client-core/src/app/model/tests/share_change_list.rs` `change_opens_the_list_on_what_is_shared`, `change_never_opens_the_picker_of_the_system_by_itself`, `a_click_on_the_open_tab_shows_its_list`, `the_tab_says_which_of_the_two_is_changed` |
| F465, F467 vidéos des partages hors de vue | F533 | `client-core/src/app/video_plan/tests.rs` `what_a_fullscreen_covers_is_cut` |
| F489 veille | F533 | `client-core/src/app/model/tests/playback/visibility.rs` `the_screen_stays_on_while_it_plays` ; `client-core/src/app/model/tests/playback/window_rule.rs` `the_screen_stays_on_while_it_plays_apart` ; `client-core/src/app/playback/viewer/tests/following.rs` `an_advertisement_counts_as_playing` |
| Son d'un partage d'écran pendant que je regarde (X66) | F452 | `client-core/src/app/model/tests/playback/share_sound.rs` `a_shared_screen_is_silent_while_i_watch`, `the_sound_comes_back_while_the_player_is_hidden`, `the_sound_comes_back_after_a_breakdown`, `a_window_or_a_silent_share_is_left_alone`, `a_share_started_while_i_watch_is_silent_at_once` |
| F546, moitié sans programme | ci-dessous | `client-core/src/app/model/tests/playback/commands.rs` `what_needs_the_music_program_is_said_unavailable` ; `server/tests/playback_start.rs` `what_needs_the_music_program_says_so` ; `server/tests/playback_settings.rs` `a_declared_program_is_absent` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_reads_the_state_of_the_music_program`, `the_state_is_asked_when_the_tab_opens_and_after_a_cut` |

F118 : aucun test ne lance trois partages avec une vidéo. F427 : ces tests ne lisent que les vues et les aperçus ; voir F531.

### Sans programme de musique, et avec

C'est ce que voit un utilisateur de la `0.14.0-beta.1`, où la musique n'est pas jouée.

**Sans programme** (cas normal)

- `!play`, une playlist, ou `!watch` avec un titre : « Fonctionnalité non disponible sur ce serveur ». Le texte est gardé, rien n'est publié.
- `!play` n'est pas proposé dans la liste de `!`. `!watch` y est expliqué par « un lien YouTube ».
- Aucun bouton ne propose de musique.
- Administration, onglet « Serveur » : « Non installé : ni musique, ni recherche par titre, ni playlist. Les vidéos se lancent par leur lien. » Avec une clé dans le fichier mais aucun programme : « Déclaré, mais pas connecté ».
- Les réglages s'appellent « Musique et vidéos » : le mot musique se voit donc déjà. Laissé tel quel, il sera juste avec la version suivante.

**Si quelqu'un branche quand même le programme**, construit depuis les sources, puisque son image n'est pas publiée

- L'admin lit « Connecté » et les versions. `!play` est proposé, la recherche par titre et les playlists marchent, et servent aux vidéos. Durées et refus sont connus dès le lancement.
- Une **musique** entre dans la file, reste en chargement, puis est abandonnée au bout de 30 secondes, avec une note « Non lue ». La file continue : `server/tests/music_launch.rs` `a_piece_without_sound_does_not_block_the_queue`.
- Rien ne se bloque et la voix n'est pas touchée, mais aucun son ne sort.

### Confidentialité

[CONFIDENTIALITE.md](../CONFIDENTIALITE.md) relue phrase par phrase contre le code et contre les textes de la fenêtre d'accord : aucune phrase fausse. Restent à voir à l'écran la fenêtre, le retrait et le lien (T216.1, T213.1).

### Mutations

Le code a été abîmé, les tests lancés, puis le code remis.

| Abîmé | Exigence | Attrapé par |
| --- | --- | --- |
| « Regarder » ouvre sans l'accord | F531 | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement`, `no_window_goes_round_the_agreement` |
| « Ouvrir à part » lance une vidéo que personne n'a acceptée | F531 | `client-core/src/app/model/tests/playback/opening.rs` `no_window_goes_round_the_agreement` |
| Retirer l'accord ne ferme pas le lecteur | F531 | `client-core/src/app/model/tests/playback/opening.rs` `the_agreement_taken_back_closes_the_player` |
| Une fenêtre réduite ne cache plus le lecteur | F533 | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen` ; `client-core/src/app/model/tests/playback/window_rule.rs` `its_own_window_out_of_sight_pauses_it` |
| Une autre fenêtre de Disvoice par-dessus la vidéo à part ne compte plus | F533 | `client-core/src/app/video_plan/player.rs` `apart_only_its_own_window_counts` |
| Le menu du partage n'est plus vu comme un menu au-dessus de l'appel | F533 | `client-core/src/app/model/tests/playback/visibility.rs` `each_overlay_that_reaches_the_player_hides_it` |
| La vidéo suivante s'ouvre même cachée | F533 | `client-core/src/app/model/tests/playback/visibility.rs` `the_next_video_never_opens_unseen` ; `client-core/src/app/model/tests/playback/window_rule.rs` `the_next_video_waits_for_its_window` |
| Le composant caché est gardé 10 minutes au lieu d'une | F530 | `client-core/src/app/model/tests/playback/visibility.rs` `the_component_is_freed_after_a_minute_unseen` ; `client-core/src/app/model/tests/playback/window_rule.rs` `it_is_freed_after_a_minute_out_of_sight` |
| Un lecteur caché compte encore parmi ceux qui regardent | F533, F534 | `client-core/src/app/model/tests/playback/visibility.rs` `off_the_screen_it_is_paused_and_told` |
| Le casque coupé n'a plus d'effet | F526 | `client-core/src/app/playback/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing` |
| Le son « Vidéo lancée » s'entend aussi chez qui lance | F554 | `client-core/src/app/model/tests/playback/launched.rs` `neither_mine_nor_music_makes_a_sound` |
| « Personne » laisse lancer les admins | F541 | `server/src/rights/playback.rs` `the_right_of_the_channel_names_who_launches` ; `server/tests/playback_rights.rs` `closing_the_right_stops_what_plays` |
| Toute personne du canal contrôle, demandeur présent ou non | F522 | `server/src/rights/playback.rs` `an_entry_is_controlled_by_its_requester_an_admin_or_those_left` ; `server/tests/playback_control.rs` `hostile_requests_change_nothing` |
| Un membre hors du canal reçoit la file | F543 | `server/tests/playback_seen.rs` `the_queue_is_told_inside_only`, `an_invisible_channel_tells_nothing` |
| « Suivant » sur un élément qui attend passe celui qui joue | F523 | `server/src/playback/channels/tests.rs` `an_entry_that_waits_is_only_removed` |
| Un canal vide garde sa lecture 5 minutes au lieu de 30 secondes | F525 | `server/src/playback/model/tests.rs` `an_empty_channel_keeps_its_queue_for_a_while` ; `server/tests/playback_life.rs` `an_empty_channel_waits_for_a_return` |
| N'importe quel spectateur fait passer une vidéo refusée | F536 | `server/tests/playback_refused.rs` `it_passes_once_all_those_who_watch_refuse_it` ; `server/src/playback/channels/tests.rs` `a_departure_leaves_the_word_to_the_others` |
| La note part même si le demandeur ne peut plus écrire | F539 | `server/tests/playback_notes_rights.rs` `no_note_where_the_requester_no_longer_writes` ; `server/src/playback/notes/tests.rs` `no_note_without_the_right_to_write_in_sqlite` |
| Un admin peut faire croire que la fenêtre d'un autre s'est fermée | F555 | `server/tests/share_signaling.rs` `a_closed_window_is_told_and_only_its_sharer_is_believed` |
| Une fenêtre fermée passe pour une panne sous macOS | F555 | `platform/src/share/macos/ending.rs` `only_a_window_without_a_source_is_said_closed` |
| Un cadre du lecteur ouvre n'importe quel site | F537 | `platform/src/player/address.rs` `a_frame_only_opens_youtube` |
| Un élément flottant de plus dans une vue du lecteur | F533 | `client-core/tests/f533_overlays.rs` `all_that_opens_over_a_page_is_known_to_the_rule` |

### Exigences non fonctionnelles

| Cible V1.14 | Preuve | Résultat |
| --- | --- | --- |
| Écart entre deux personnes : moins de 1 s dans 95 % des mesures | T202 (macOS) et T202.1 (Windows), **prototype** | **tenu hors transitions** : 100 % plus de 3 s après un ordre. Transitions comprises : 98,1 % sous Windows, de 90 à 98 % sous macOS |
| Première image et son : moins de 4 s | T202, T202.1, **prototype** | **tenu** : 1,5 à 3 s sous macOS, 0,9 à 1,8 s sous Windows. La toute première ouverture a pris 7 à 9,5 s sur la CI Windows |
| Mémoire d'une vidéo : moins de 600 Mo, rendus ensuite | T202, T202.1, **prototype** | **tenu** : 485 Mo au plus sous macOS, 495 sous Windows. Sous macOS, WebKit garde un processus d'environ 25 Mo |
| `!play`, recherche, débit de la musique, voix pendant la musique | — | avec T227 |
| Ports : 1 TCP + 1 UDP | image Docker ci-dessous | **tenu** : 7443/tcp et 7444/udp seulement |

Aucune de ces mesures n'a été refaite avec le vrai client.

### Image Docker

`docker build` du `Dockerfile` de la racine, contrôle par `scripts/check-image.sh` (ni `yt-dlp` ni programme de musique dedans), puis démarrage sur un volume vide et des ports libres. Image, conteneur et volume supprimés ensuite, rien poussé.

| Mesure | Cible | V1.13 | V1.14 (T217) | Tenu |
| --- | --- | --- | --- | --- |
| Taille | < 50 Mo | 24 810 146 octets | **25 757 760 octets (25,8 Mo)**, `linux/arm64`, `disvoice-server 0.14.0-beta.1` | oui |

Base neuve à la **migration 26**, intègre (`integrity_check`) ; le fichier créé contient `[playback] enabled = true`, sans clé de programme. Arrêt propre (code 0). Aucun client ne s'y est connecté. L'image x86_64 publiée par la CI n'est pas mesurée ici.

**Image de musique** : elle n'est pas publiée avec cette version. L'étape de `release.yml` qui choisit les images a été lancée telle quelle, hors de GitHub : `0.14.0-beta.1` donne le serveur seul, par un tag comme à la main ; `0.14.0-beta.2` donne les deux ; un tag qui ne correspond pas à `Cargo.toml` est refusé. Le travail entier n'a jamais tourné sur GitHub (T226.4).

### Choix pris en route, à valider

Ceux qui touchent les vidéos, les plus visibles d'abord. Détail dans [decisions.md](decisions.md#v114--choix-pris-en-route-à-valider-par-bastien), avec les 21 choix de cadrage (C1 à C21). Ceux de la musique attendent T227.

**À regarder en premier**

- **X66** — Je partage un écran avec le son et je regarde la vidéo : mes spectateurs n'entendent plus le son de mon écran. Il revient environ 2 secondes après « Ne plus regarder ».
- **X73** — Fermer la fenêtre à part, c'est « Ne plus regarder ». Pour un partage, fermer sa fenêtre ramène dans l'appel : les deux ne font pas pareil.
- **X75** — La vidéo à part se met en pause dès qu'une autre fenêtre de Disvoice passe devant une partie de sa fenêtre, même à côté de l'image. Une autre application ne l'arrête pas.
- **X70** — Une fenêtre partagée que son application cache, sans la fermer, arrête le partage après une seconde.
- **X71** — Un jeu qui change de fenêtre en passant en plein écran arrête le partage.
- **X27** — « Tout arrêter » et « vider la file » n'existent qu'en commande, sans bouton.
- **X18** — Dans le lecteur, YouTube peut aussi ouvrir les pages de publicité de Google. C'est un écart avec « n'ouvre que YouTube » (F537).

**Ce qu'on voit**

- **X68** — Dans une petite fenêtre, la rangée des participants s'efface d'abord, webcams comprises ; puis le lecteur, avec « agrandissez la fenêtre ».
- **X74** — Fermer la fenêtre principale ferme aussi la vidéo, qui attend en pause et reprend au retour. La réduire ne change rien à la fenêtre à part.
- **X26** — Les vitesses sont quatre petits boutons : une liste ouverte mettrait la vidéo en pause.
- **X72** — Un seul son, « Partage interrompu », pour un arrêt par un admin et pour une fenêtre fermée.
- **X37** — « Vidéo lancée » est rangé avec les sons du partage et de la webcam.
- **X35** — Cliquer sur le titre d'une note demande confirmation avant d'ouvrir le navigateur.
- **X36** — Cliquer deux fois sur « Regarder ensemble », à plus d'une demi-seconde, lance deux fois la vidéo.
- **X25** — Une espace devant `!` en fait un message ordinaire.
- **X28** — Un membre n'ouvre la file que de son canal ; un admin, celle de tous.
- **X67** — Après deux échecs du composant web, « Regarder » reste grisé jusqu'au prochain lancement.
- **X76** — À la vidéo suivante, la fenêtre à part peut se rouvrir, mais jamais directement en plein écran.

**Qui décide**

- **X21** — Quelqu'un chez qui la vidéo a joué compte encore dans le vote « vidéo refusée », même s'il a ouvert ses réglages.
- **X16** — Les vidéos d'une personne partie ou bannie restent dans la file ; ceux du canal les contrôlent.
- **X9** — Une vidéo refusée chez moi compte dans ce vote ; une panne de mon poste, non.
- **X14** — Une personne seule à regarder est crue sur la durée de la vidéo ; à plusieurs, c'est la valeur du milieu.
- **X15** — Le premier lecteur ne peut pas faire démarrer la vidéo à plus de 10 secondes de l'endroit prévu.
- **X23** — Un lancement raté compte dans les 10 par minute.
- **X12** — Un demandeur déconnecté ou expulsé laisse quand même sa note ; un banni, non.

**Isolation**

- **X62** — Sous Windows, une page du lecteur pourrait ouvrir la boîte de choix d'un fichier. Il faut un clic, et seul le fichier choisi est donné. Deuxième écart avec F537.
- **X65** — Sous Windows, le lecteur écrit un dossier temporaire, sans cookies, effacé à la fermeture ou au lancement suivant.
- **X19** — Un lien cliqué dans le lecteur part toujours dans le navigateur, même vers YouTube.
- **X63** — Il faut WebView2 115 ou plus, de juillet 2023.
- **X64** — SmartScreen et l'envoi des rapports de panne à Microsoft sont coupés dans le lecteur.
- **X69** — Le client n'ouvre de lui-même que quatre pages, écrites dans le code.

**Technique, sans effet visible**

- **X24** — Un test ancien (F414) exigeait une réponse du serveur en 50 ms pendant une lecture d'image. Il échouait quand la machine était chargée. Il exige maintenant dix réponses pendant ce travail, la plus lente sous le quart de sa durée.
- **X44** — Le son de la musique est lu par notre propre code, sans dépendance de plus. Il ne sert pas encore : `0.14.0-beta.2`.
- X1 à X8, X10, X11, X13, X17, X20, X22, X29 et X61 : détail dans [decisions.md](decisions.md).

### Limites connues

**Lecteur**

- Jamais vu dans le vrai client, sous aucun système.
- À 860 × 600 avec le bandeau complet, il n'a sans doute pas la place : environ 150 points de haut pour 200 demandés (calcul). Le client dit d'agrandir.
- Un direct peut passer pour une vidéo, et une vidéo de durée encore inconnue pour un direct si on saute avant son départ.
- Sans casque, le micro renvoie le son de la vidéo. Ce son suit la sortie du système, pas celle choisie dans Disvoice.
- « Made for Kids » n'est pas vérifié ; c'est écrit dans la page de confidentialité.
- Lecteurs d'écran : rien n'est annoncé.

**Fenêtre à part et plein écran (T215)**

- La fenêtre à part s'ouvre au centre, souvent sur la principale : un clic dans la principale la recouvre, et la vidéo se met en pause jusqu'à ce qu'on la déplace.
- Chaque passage d'une fenêtre à l'autre recharge le lecteur, avec peut-être une publicité.
- La vidéo dans l'appel n'est pas mise en pause sous la fenêtre à part d'un partage, alors que la vidéo à part l'est (X75).
- À 860 points de large, une icône peut être un peu coupée.

**File et serveur**

- Rien ne se voit entre le clic sur « Regarder ensemble » et la réponse.
- YouTube lent et plusieurs lancements d'un coup : celui d'une autre personne peut échouer.
- Au-delà d'environ 256 lectures visibles à la fois, l'accueil peut déconnecter un client.
- Un nouveau pseudo n'apparaît dans la file qu'au changement suivant.

**Partage (T228)**

- Aucune vraie application essayée depuis le correctif.
- Avant macOS 15.2, le système ne dit pas qu'une fenêtre s'est fermée : le partage peut continuer.
- Écran débranché sous Windows : non essayé.
- La capture d'images et la surveillance de la fenêtre n'ont jamais tourné ensemble en test : pas de carte graphique en CI.
- À la déconnexion, la webcam peut afficher une fausse erreur du même genre. Plus ancien, non corrigé.

**Publication** : l'image `0.14.0-beta.1` citée dans le README n'existera qu'avec le tag `v0.14.0-beta.1`, que T217 ne pose pas.

### Essais à la main

Rangés dans [essais.md](essais.md) : macOS seul, Windows seul, à deux, à trois ; musique à part. Résumé dans [ESSAIS.md](../ESSAIS.md), section 11 nonies. T202.1 est fait et bon. T217 en ajoute un (T217.1).

### Vérifié par la CI seulement

Le code Windows : lecteur WebView2, dossier temporaire, fermeture d'une vraie fenêtre partagée. T217 n'a pas lu la CI.

### Résultats

Commandes passées par T217, avec la version `0.14.0-beta.1`, sur une machine chargée par une autre vérification :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo test -p disvoice-client-core -p disvoice-server -p disvoice-client -p disvoice-protocol -p disvoice-platform -p disvoice-client-cli --no-fail-fast` | 5 660 réussis, 0 échec, 4 ignorés |
| `cargo test -p disvoice-client-core --no-fail-fast`, après la relecture du test ajouté | 3 070 réussis, 0 échec, 3 ignorés |
| `scripts/check-image.sh server` sur l'image construite ici | bonne |
| Script de vérification des tests cités (ci-dessous) | 431 citations, 382 couples fichier et test distincts, tous trouvés |

Le passage complet du workspace n'a pas été fait par T217 : c'est l'orchestrateur qui le lance.

Script de vérification, lancé depuis la racine du dépôt :

```python
import re, os
cited, missing = [], []
for line in open("docs/v1.14/recette.md", encoding="utf-8"):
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

## Recette de la musique (0.14.0-beta.2)

**À remplir par T227.** Rien n'est recetté ici : F517, F544 à F553, les playlists de F515 et F519, la moitié « musique » de F520, F526 et F546, et F548 avec son test de charge (5 canaux de 10 personnes, 50 clients, 0 trame de voix perdue).
