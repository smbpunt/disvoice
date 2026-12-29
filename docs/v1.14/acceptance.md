# Disvoice V1.14 — Recette

Partie V1.14 de [ACCEPTANCE.md](../ACCEPTANCE.md).

Trois livraisons, trois parties : les **vidéos** (`0.14.0-beta.1`, T217), ci-dessous ; la **musique, avec les corrections et l'interface** (`0.14.0-beta.2`, T227), [plus bas](#recette-de-la-musique-0140-beta2) ; les **retours d'essais** (`0.14.0-beta.3`, T251), [à la fin](#recette-des-retours-dessais-0140-beta3).

Le premier tableau (F514 à F543, F554, F555) a été **remis à jour par T227** : il dit l'état de la `0.14.0-beta.2`. F526 a changé depuis : voir la troisième partie. Le reste de cette première partie (mutations, mesures, limites, résultats) décrit la `0.14.0-beta.1`.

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
| F514 commandes | `client-core/src/app/composer/command/tests.rs` `f514_each_word_alone_is_read`, `f514_a_launch_takes_a_link_or_a_title`, `f514_a_launch_says_what_is_wrong`, `f514_a_position_is_absolute_or_relative`, `f514_a_number_and_a_speed_are_bounded`, `f514_a_command_names_the_music_or_the_video`, `f514_the_case_does_not_matter`, `f514_an_unknown_word_is_an_ordinary_message` ; `client-core/src/app/model/tests/playback/commands.rs` `each_command_sends_its_request`, `a_malformed_command_stays_with_what_to_correct`, `what_is_not_a_command_goes_as_a_message` ; `client-core/src/app/model/tests/playback/which_one.rs` `with_nothing_every_command_says_so`, `with_one_every_command_acts_on_it`, `with_both_every_command_asks_which_one`, `a_number_and_a_clear_are_those_of_the_queue_named` ; `client-core/src/app/model/tests/playback/offers.rs` `a_command_cuts_the_other_lists` | — | T212.1, T244.4 |
| F515 liens | `protocol/src/types/tests_v14/youtube.rs` `links_of_videos_are_read`, `links_of_playlists_are_read`, `other_pages_of_youtube_are_refused`, `links_to_other_sites_are_refused`, `a_video_id_has_eleven_characters` ; `server/tests/playback_start.rs` `a_video_is_launched_by_its_identifier`, `a_hostile_title_is_cleaned` ; `client-cli/tests/playback.rs` `a_video_is_launched_and_driven_from_the_command_line` ; `server/tests/music_launch.rs` `a_piece_of_music_is_launched` | Les réponses de YouTube sont celles d'un faux serveur | T211.1 |
| F516 où et par qui | `server/tests/playback_start.rs` `a_place_where_one_does_not_write_launches_nothing`, `without_the_right_nothing_is_launched`, `the_chat_of_a_voice_channel_launches_too` ; `client-core/src/app/model/tests/playback/commands.rs` `a_command_that_is_not_allowed_says_why` ; `server/tests/protocol_v14.rs` `out_of_voice_nothing_is_launched` ; `server/tests/music_launch.rs` `the_rights_are_those_of_a_video` | — | T214.4 |
| F518 « Regarder ensemble » | `client-core/src/app/model/tests/playback/together.rs` `a_click_launches_the_video_of_the_message`, `a_double_click_launches_once`, `out_of_voice_it_is_greyed_with_the_reason`, `offline_it_is_greyed_with_the_reason`, `without_the_right_it_is_greyed_with_the_reason`, `switched_off_it_is_absent`, `only_a_video_has_it`, `a_hidden_preview_launches_nothing` ; `server/tests/playback_youtube.rs` `a_preview_is_watched_together` ; `client/src/views/tests/playback.rs` `watch_together_never_opens_the_card` ; `client-core/src/app/model/tests/playback/together.rs` `a_conversation_does_not_have_it` | Messages privés et groupes : **test ajouté par T227**. Rien ne se voit entre le clic et la réponse | T214.3, T214.4 |
| F519 files et bornes | `server/src/playback/model/tests.rs` `the_queue_and_the_share_of_each_are_bounded` ; `server/tests/playback_control.rs` `the_bounds_of_the_queue_hold` ; `server/tests/playback_start.rs` `the_eleventh_launch_of_the_minute_waits` ; `server/tests/music_search.rs` `the_eleventh_search_of_the_minute_waits` ; `server/tests/music_playlist.rs` `a_playlist_adds_what_can_be_launched`, `a_playlist_fills_the_queue_up_to_its_bounds`, `a_slow_playlist_keeps_its_turn` ; `server/tests/music_launch.rs` `a_piece_that_cannot_play_is_refused_at_once` ; `server/tests/playback_long.rs` `the_longest_titles_go_through_both_connections`, `a_long_queue_is_not_told_again`, `those_who_arrive_during_an_addition_miss_nothing` ; `server/src/playback/channels/tests/follow.rs` `everyone_has_the_same_queues_after_any_changes`, `the_longest_queue_fits_in_the_frames` ; `protocol/src/messages/tests_v15/largest.rs` `the_messages_of_the_server_fit_in_a_frame` ; `client-core/src/app/model/tests/playback/answers.rs` `a_launch_says_what_it_became` ; `server/tests/playback_crossings.rs` `the_order_of_the_requests_is_kept` | Test demandé (200 titres les plus longs, deux connexions) : présent. Durée réelle d'une playlist de 200 titres jamais mesurée | T211.1, T245.1, T245.2 |
| F520 refus | `server/src/playback/youtube/tests.rs` `each_failure_is_told_apart`, `the_calls_are_bounded_in_number_and_in_time` ; `server/tests/playback_youtube.rs` `each_answer_of_youtube_has_its_failure`, `a_false_youtube_is_not_believed` ; `client-core/src/app/playback/viewer/tests/reports.rs` `a_live_betrays_itself_by_its_place`, `a_live_whose_length_comes_first_is_still_one`, `a_late_length_is_not_a_live`, `a_jump_by_hand_is_not_a_live`, `a_jump_before_it_begins_is_not_a_live`, `a_live_past_the_length_all_know_is_still_one` ; `server/tests/music_launch.rs` `a_piece_that_cannot_play_is_refused_at_once`, `a_video_is_checked_by_the_program_too` | Sans programme, direct, vidéo pour adultes ou trop longue ne se voient que dans le lecteur ; un direct peut passer, limite écrite dans F520 | T211.2 |
| F521 canaux, musique et vidéo séparés | `server/tests/playback_control.rs` `two_channels_play_apart` ; `server/src/playback/channels/tests/apart.rs` `every_action_on_one_leaves_the_other_unchanged`, `an_end_or_a_failure_of_one_leaves_the_other_unchanged`, `the_last_of_one_kind_starts_nothing_of_the_other` ; `server/tests/playback_apart.rs` `what_is_asked_of_one_does_not_touch_the_other`, `clearing_one_queue_leaves_the_other`, `an_end_or_a_failure_stays_on_its_side` ; `server/tests/music_sound.rs` `a_music_and_a_video_play_together` ; `client-core/src/app/model/tests/playback/both.rs` `a_music_never_touches_the_player`, `one_changes_and_the_other_stays` | Test demandé (pause, passage, fin, vidage, panne) : présent, des deux côtés | T244.1, T244.5 |
| F522 qui contrôle | `server/src/rights/playback.rs` `an_entry_is_controlled_by_its_requester_an_admin_or_those_left` ; `server/src/playback/channels/tests.rs` `the_requester_controls_and_those_inside_once_they_left`, `a_replaced_session_is_no_longer_there` ; `server/tests/playback_control.rs` `the_requester_who_comes_back_takes_over_again`, `an_admin_controls_from_outside_the_channel`, `hostile_requests_change_nothing` ; `client-core/src/app/playback/control.rs` `the_requester_an_admin_or_everyone_once_they_left`, `the_requester_who_comes_back_takes_the_hand_again` ; `client-core/src/app/playback/viewer/tests/gestures.rs` `the_hand_changes_with_the_player_open` ; `client-core/src/app/model/tests/playback/which_one.rs` `the_right_is_that_of_the_one_named` | La même règle est écrite deux fois : au serveur, qui décide, et au client, pour l'affichage | T212.6 |
| F523 contrôles | `server/src/playback/model/tests.rs` `the_controls_act_on_the_clock`, `a_position_past_the_end_passes_to_the_next_one` ; `server/src/playback/channels/tests.rs` `a_request_that_comes_too_late_changes_nothing`, `an_entry_that_waits_is_only_removed` ; `server/tests/playback_control.rs` `two_skips_at_once_pass_a_single_entry` ; `client-core/src/app/model/tests/playback/banner.rs` `a_double_click_on_next_skips_one_item`, `the_buttons_act_on_the_item_shown` ; `client-core/src/app/model/tests/playback/both.rs` `next_on_each_counts_twice`, `each_banner_acts_on_its_own` ; `server/src/playback/model/tests/kinds.rs` `a_queue_of_music_has_neither_viewers_nor_speed` | — | T212.5 |
| F524 tout arrêter, vider | `server/src/playback/channels/tests.rs` `the_requests_on_a_channel_check_who_asks` ; `server/src/rights/playback.rs` `the_queue_is_for_those_inside_and_the_admins` ; `client-cli/tests/playback.rs` `clear_and_stop_follow_the_role` ; `server/tests/playback_control.rs` `an_admin_controls_from_outside_the_channel` ; `server/tests/playback_apart.rs` `clearing_one_queue_leaves_the_other` | Les boutons sont à F562 | — |
| F525 fin de la lecture | `server/src/playback/model/tests.rs` `an_empty_channel_keeps_its_queue_for_a_while` ; `server/src/playback/channels/tests.rs` `each_channel_has_its_queue_and_its_end` ; `server/tests/playback_life.rs` `an_empty_channel_waits_for_a_return`, `a_lost_connection_stops_the_video_of_who_watched_alone`, `an_unwatched_video_waits_and_nothing_is_skipped` ; `server/tests/playback_rights.rs` `a_deleted_channel_stops_what_it_plays` ; `server/tests/playback_life.rs` `nothing_is_kept_after_a_restart` ; `server/tests/playback_apart.rs` `an_empty_channel_keeps_both_for_a_return` ; `server/src/playback/channels/tests/apart/seats.rs` `an_empty_channel_ends_both` ; `server/src/playback/model/tests/sound.rs` `an_empty_channel_holds_the_music` | « Rien n'est gardé après un redémarrage » : **test ajouté par T227**, avec une vidéo en cours et une en attente. La musique est dans la même mémoire, sans test à elle | T234.1 |
| F526 volumes | `client-core/src/app/playback/sound.rs` `the_volume_kept_is_given_once_at_the_opening`, `a_volume_changed_in_the_player_is_kept_and_left_alone`, `a_muted_headset_mutes_the_player_and_no_choice_is_made_of_it`, `a_sound_muted_in_the_player_stays_so`, `an_advertisement_says_nothing_of_the_choice`, `a_page_that_says_nothing_changes_nothing` ; `client-core/src/app/model/tests/playback/sound.rs` `the_volume_chosen_in_the_player_is_kept`, `nothing_of_disvoice_changes_the_volume_of_a_video`, `a_headset_muted_while_it_opens_is_told_before_it_plays`, `the_volume_of_the_music_goes_to_the_audio_chain_alone` ; `client-core/src/audio/music/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing`, `my_volume_starts_at_half_and_is_bounded` ; `client-core/src/audio/worker/tests/duck/music.rs` `the_music_is_lowered_once_and_the_priority_speaker_is_not`, `my_volume_of_the_music_still_applies` ; `client-core/src/app/audio_prefs/tests.rs` `the_playback_volumes_are_kept_after_a_relaunch` ; `client-core/src/app/model/tests/playback/card.rs` `the_volume_is_set_on_the_card` | Tests demandés : présents, avec un lecteur simulé et un son de synthèse. Si la carte se ferme pendant le réglage, le nouveau volume peut ne pas être gardé (non vérifié) | T241.3 à T241.6, T244.2, T224.4 |
| F527 le bot et sa carte | `client-core/src/app/model/tests/playback/banner.rs` `what_plays_is_shown_but_not_counted` ; `client-core/src/app/model/tests/playback/card.rs` `everyone_reads_the_card_and_who_controls_acts`, `the_card_says_what_the_music_does`, `the_card_says_what_holds_the_music_back`, `the_card_of_another_channel_is_only_read` ; `client-core/src/app/model/tests/playback/card_place.rs` `it_opens_near_the_click_and_closes`, `it_goes_with_the_music_and_not_with_a_video`, `while_watching_it_opens_beside_the_player`, `its_queue_takes_its_place` ; `client/src/views/tests/playback.rs` `the_music_is_beside_the_participants_and_opens_its_card`, `the_card_of_the_music_draws_what_it_is_given` | Aspect jamais regardé. La tuile et la ligne de la musique ne s'ouvrent qu'à la souris | T242.1 à T242.5 |
| F528 barre de la vidéo, files | `client-core/src/app/model/tests/playback/video_bar.rs` `before_watching_each_state_is_said`, `while_watching_the_bar_says_what_to_do`, `everything_is_read_under_the_pointer`, `the_music_has_no_bar_of_the_video`, `only_the_fullscreen_loses_its_bar` ; `client-core/src/app/model/tests/playback/banner.rs` `the_banner_shows_only_what_i_may_do`, `the_bar_sends_its_position_when_released`, `a_position_held_dies_with_its_item`, `the_banner_moves_once_a_second`, `nothing_wakes_for_a_banner_still_or_out_of_sight` ; `client-core/src/app/model/tests/playback/bar.rs` `it_leaves_after_three_seconds_and_comes_back`, `it_stays_while_the_progress_is_dragged`, `a_problem_brings_it_back` ; `client-core/src/app/playback/bar.rs` `it_stays_under_the_mouse`, `a_key_brings_it_back` ; `client-core/src/player/pointer.rs` `a_video_that_changes_size_is_not_a_move`, `a_move_on_another_screen_is_not_told` ; `client-core/src/app/model/tests/playback/row.rs` `who_watches_has_only_the_webcams_above` ; `client-core/src/app/model/tests/playback/queue.rs` `the_menu_offers_the_queues_that_have_an_item`, `the_queue_lists_what_waits_and_removes_mine`, `an_admin_opens_the_queue_of_another_channel`, `leaving_the_channel_closes_its_queue`, `a_cut_asks_the_queue_again_or_closes_it` ; `client/src/views/tests/video_bar.rs` `the_bar_is_always_at_the_bottom_of_the_call`, `every_line_of_the_bar_holds_in_its_height`, `every_button_holds_in_french_and_in_english`, `the_fullscreen_gives_the_place_of_the_bar_to_the_video` ; `client/src/views/tests/playback.rs` `the_banner_and_the_queue_are_reached_by_tab` | Places et largeurs calculées, jamais vues. **« Une touche la fait revenir » est tenue en partie** : pas quand le clavier est dans le lecteur YouTube ; la souris, toujours | T212.2 à T212.8, T236.1 à T236.6, T241.1, T241.2 |
| F529 liste de `!` | `client-core/src/app/model/tests/playback/offers.rs` `the_list_offers_what_is_allowed`, `the_list_offers_what_is_allowed_on_either` ; `client-core/src/app/composer/command/tests.rs` `f529_the_word_being_typed_offers_what_is_allowed`, `f529_a_chosen_command_is_written_ready_for_its_value` ; `client/src/views/tests/playback.rs` `a_command_is_offered_with_its_explanation` | — | T212.1 |
| F530 « Regarder » | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_click`, `the_next_videos_open_alone_until_the_queue_ends`, `stopping_or_leaving_closes_the_player` ; `client-core/src/app/model/tests/playback/leaving.rs` `a_move_to_another_channel_closes_the_player`, `the_voice_taken_away_closes_the_player`, `back_after_a_cut_the_video_of_the_moment_opens`, `back_after_a_cut_with_nothing_playing_the_player_closes`, `a_server_that_stops_closes_the_player`, `there_is_never_a_second_player` ; `client-core/src/app/model/tests/playback/visibility.rs` `the_component_is_freed_after_a_minute_unseen` ; `platform/src/player/windows/tests/window.rs` `the_player_takes_its_place_when_the_loop_turns`, `a_window_closed_first_takes_the_player_with_it` ; `client-core/src/app/model/tests/playback/both.rs` `a_music_never_touches_the_player`, `the_end_of_the_videos_closes_the_player_during_a_music` | Faux lecteur ; le vrai n'est ouvert que par la CI Windows, sur une page sans YouTube. Sous macOS, la libération du vrai composant a été vue une fois par T208, sans test | T210.1, T210.7 |
| F531 accord | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement`, `no_window_goes_round_the_agreement` ; `client-core/src/app/model/tests/playback/watch.rs` `every_way_out_of_the_agreement_loads_nothing` | **Exigée** : tableau plus bas | T213.1, T213.2, T216.1 |
| F532 place du lecteur | `client-core/src/app/playback/layout.rs` `a_player_is_never_too_small_nor_covered`, `the_smallest_window_gets_the_compact_player`, `a_wide_window_gets_a_screen_and_its_neighbours` ; `client-core/src/app/playback/stage.rs` `nothing_is_laid_under_the_player`, `the_row_makes_way_in_a_small_window`, `without_room_the_others_are_laid_alone` ; `client-core/src/app/model/tests/playback/window_offers.rs` `without_room_the_window_is_offered` ; `client-core/src/app/model/tests/playback/watch.rs` `a_covered_place_says_why` ; `platform/src/player/mod.rs` `the_page_waits_for_the_video_and_keeps_the_controls` ; `client/src/views/tests/video_bar.rs` `the_smallest_main_window_has_room_for_the_player`, `the_smallest_window_has_room_for_the_player` | Calcul seulement : 316 × 200 dans l'appel à 860 × 600, 560 × 334 dans la plus petite fenêtre à part. **Il ne reste que 9 points de marge en hauteur** : un bandeau de reconnexion peut arrêter le lecteur ; le client le dit et propose « Ouvrir à part » | T213.5, T213.6, T236.1 |
| F533 jamais caché | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen`, `apart_only_its_own_window_counts` ; `client-core/tests/f533_overlays.rs` `all_that_opens_over_a_page_is_known_to_the_rule` ; `client-core/src/app/model/tests/playback/card_place.rs` `while_watching_it_opens_beside_the_player` ; `client/src/views/tests/video_bar.rs` `a_tooltip_of_the_bar_has_room_under_it`, `in_its_windows_the_bar_says_what_the_pointer_is_on`, `a_tooltip_of_the_header_is_not_under_the_player` | **Exigée** : tableau plus bas | T213.3, T213.4, T215.5, T215.6 |
| F534 ensemble | `client-core/src/app/playback/viewer/tests/following.rs` `a_latecomer_starts_where_the_others_are`, `what_all_do_is_followed_and_never_sent_back`, `a_player_opened_during_a_pause_stays_paused`, `an_ignored_pause_is_given_again`, `an_ignored_play_is_given_again`, `a_loading_is_caught_up`, `an_advertisement_is_left_alone_then_caught_up`, `a_small_gap_is_left`, `three_failures_then_the_person_is_asked`, `the_advance_of_a_jump_is_learnt`, `the_end_is_neither_a_pause_nor_a_reason_to_play_again` ; `client-core/src/app/playback/viewer/tests/gestures.rs` `a_gesture_of_who_controls_is_sent_for_all`, `a_jump_while_playing_is_sent_both_ways`, `an_offered_speed_is_sent_and_another_one_put_back`, `a_pause_of_another_holds_for_them_alone`, `the_rest_is_put_back_for_another`, `what_is_not_a_gesture_is_never_sent`, `a_jump_during_our_own_loading_is_seen` ; `client-core/src/app/playback/viewer/tests/reports.rs` `it_plays_is_told_once_the_position_advances`, `an_advertisement_first_is_not_the_video`, `a_changed_length_is_told_again`, `it_plays_is_told_again_when_the_server_waits` ; `client-core/src/app/model/tests/playback/server.rs` `a_pause_holds_for_all_only_by_who_controls`, `a_refused_gesture_is_put_back`, `the_server_is_told_again_after_a_cut`, `a_player_already_closed_is_not_heard`, `nothing_wakes_the_engine_without_a_player` ; `server/src/playback/model/tests.rs` `a_video_waits_for_a_player_that_plays`, `it_loads_again_while_the_viewers_left_have_not_played`, `the_end_passes_to_the_next_one_until_none_is_left`, `a_wrong_length_is_corrected`, `a_report_does_not_move_the_entry` ; `server/src/playback/reports.rs` `the_length_is_the_median_of_what_the_viewers_say`, `the_first_player_starts_close_to_where_the_entry_waits` ; `server/tests/playback_life.rs` `it_goes_on_from_where_the_last_viewer_left_it`, `a_wrong_length_is_corrected_and_the_end_passes_on`, `an_endless_loading_neither_advances_nor_skips` ; `server/src/playback/channels/tests.rs` `the_players_are_those_of_the_channel`, `what_is_due_happens_at_its_own_time` ; `client-core/src/state/tests/playback.rs` `a_clock_is_tied_to_its_arrival` | Lecteur simulé. « À une seconde près » vient des prototypes. **Aucune publicité n'a jamais été vue** : la règle qui la reconnaît est supposée | T213.10, T212.4, T202.6 |
| F535 fenêtre à part, plein écran | `client-core/src/app/model/tests/playback/windows.rs` `the_player_goes_from_a_window_to_another`, `escape_leaves_fullscreen_only_once`, `a_fullscreen_left_by_the_system_is_left`, `the_main_window_put_away_closes_them` ; `client-core/src/app/model/tests/playback/window_offers.rs` `each_window_offers_its_own_moves`, `outside_the_call_a_reminder_offers_both`, `the_place_of_the_window_is_kept` ; `client-core/src/app/model/tests/playback/server.rs` `a_fresh_position_is_asked_after_a_voice_cut` ; `client/src/views/tests/player.rs` `the_reminder_is_above_the_call_bar` ; `server/tests/playback_start.rs` `a_video_is_none_of_the_three_shares` | « Sans compter parmi les trois » : **test ajouté par T227**, trois partages et une vidéo dans le même canal | T215.1 à T215.11 |
| F536 vidéo refusée | `server/src/playback/reports.rs` `a_video_is_given_up_by_one_who_decides_or_by_all` ; `server/src/playback/model/tests/refused.rs` `all_those_who_watch_pass_it`, `one_who_decides_passes_it_alone`, `a_departure_can_pass_it`, `the_note_of_the_last_entry_is_corrected_too`, `a_player_that_plays_after_all_refuses_no_more` ; `server/src/playback/channels/tests.rs` `who_passes_a_refused_video`, `a_departure_leaves_the_word_to_the_others` ; `server/tests/playback_refused.rs` `it_passes_once_all_those_who_watch_refuse_it`, `the_word_of_the_requester_is_enough`, `the_word_of_an_admin_who_watches_is_enough`, `who_does_not_watch_says_nothing`, `a_hidden_player_does_not_lose_the_video`, `a_departure_makes_the_queue_go_on` ; `client-core/src/app/model/tests/playback/opening.rs` `a_refused_video_is_told_and_the_next_one_opens`, `a_breakdown_here_stays_here` ; `client-core/src/app/playback/viewer/tests/reports.rs` `only_a_refusal_of_youtube_is_told` ; `client-core/src/app/model/tests/playback/window_offers.rs` `a_video_that_fails_keeps_its_window` | Une personne seule à regarder est crue | T211.3 |
| F537 isolation | `platform/src/player/address.rs` `our_page_opens_once_and_nothing_takes_its_place`, `a_frame_only_opens_youtube`, `a_clicked_link_goes_to_the_browser`, `the_log_names_the_site_alone` ; `platform/src/player/script.rs` `each_order_is_a_function_of_the_page`, `a_hostile_identifier_is_no_video` ; `platform/src/player/link.rs` `a_hostile_page_is_bounded`, `the_page_opens_once_and_links_leave_one_at_a_time` ; `platform/src/player/mod.rs` `the_page_opens_youtube_and_nothing_else` ; `platform/src/player/windows/tests/isolation.rs` `nothing_takes_the_place_of_the_page`, `a_window_is_never_opened_and_a_click_goes_to_the_browser`, `a_link_clicked_in_the_player_leaves_it_in_place`, `neither_camera_nor_microphone_nor_screen`, `no_file_is_downloaded`, `the_session_is_never_written` ; `platform/src/player/windows/tests/folder.rs` `the_folder_goes_with_its_player`, `an_abandoned_folder_goes_at_the_next_launch_alone`, `two_players_never_share_a_folder` | **Tenue avec deux écarts** : cadres de publicité de Google (X18), boîte de fichier sous Windows (X62). **Sous macOS, aucun test ne pose ces questions au vrai composant** ; ceux de Windows ne tournent qu'en CI | T208.3, T208.4, T210.5, T210.7 à T210.9 |
| F538 composant absent | `client-core/src/app/model/tests/playback/watch.rs` `without_the_component_watch_is_greyed_with_the_reason`, `a_component_that_does_not_start_greys_watch`, `a_component_that_started_is_trusted_again` ; `platform/src/player/unavailable.rs` `a_system_without_a_player_says_it_is_missing` ; `platform/src/player/windows_rules.rs` `an_old_or_odd_version_is_refused` ; `platform/src/player/link.rs` `a_component_that_ends_before_a_word_did_not_start` ; `client-core/src/app/model/tests/playback/video_bar.rs` `a_greyed_watch_says_why` | — | T213.9 |
| F539 message dans le chat | `server/tests/playback_life.rs` `a_video_leaves_its_note_when_its_turn_comes` ; `server/src/playback/model/tests/notes.rs` `a_video_leaves_its_note_when_its_turn_comes`, `music_leaves_no_note_before_it_plays`, `a_late_refusal_corrects_the_note`, `a_video_that_played_keeps_its_note` ; `server/tests/playback_messages.rs` `the_same_video_twice_has_two_messages`, `a_message_deleted_meanwhile_does_not_come_back` ; `server/src/playback/notes/tests.rs` `a_note_is_corrected_unless_it_is_gone_in_sqlite`, `a_note_is_signed_by_who_launched_in_sqlite`, `no_note_without_the_right_to_write_in_sqlite`, `no_note_of_a_banned_member_in_sqlite` ; `server/tests/playback_notes.rs` `a_note_holds_data_only` ; `server/tests/playback_notes_rights.rs` `no_note_where_the_requester_no_longer_writes`, `no_note_in_a_conversation_nor_a_deleted_channel`, `a_requester_gone_leaves_a_note_unless_banned` ; `client-core/src/app/model/tests/notes.rs` `a_note_says_what_was_launched_and_by_whom`, `a_refused_item_says_why`, `a_title_is_shown_as_it_is`, `the_title_asks_before_opening_the_browser` ; `client-cli/tests/playback.rs` `the_note_goes_to_the_text_channel_asked_for` ; `client/src/views/tests/playback.rs` `a_note_is_drawn_as_it_is` ; `server/tests/playback_messages.rs` `who_does_not_see_the_voice_channel_learns_nothing_more` ; `client-core/src/app/model/tests/playback/see_video.rs` `the_button_is_on_the_message_of_the_video`, `the_button_is_on_the_pinned_and_the_found_message`, `the_button_is_there_after_a_reconnection`, `nothing_for_whoever_does_not_see_the_voice_channel`, `it_leads_to_the_call`, `out_of_the_channel_it_joins_it`, `a_launch_does_not_change_the_screen` ; `client-core/src/app/model/tests/notes.rs` `a_late_refusal_changes_the_message_quietly` ; `client/src/views/tests/playback.rs` `the_way_to_the_video_is_drawn_under_each_message` | Test demandé (fil, historique, recherche, épinglés, reconnexion, vocal invisible) : présent | T214.1, T214.2, T227.1, T238.1, T238.3, T243.6, T243.7 |
| F540 note discrète | `server/tests/playback_notes.rs` `a_note_is_never_unread_after_a_reconnection`, `a_note_is_read_and_found_like_a_message`, `a_note_is_deleted_but_never_edited`, `a_reply_quotes_a_note_until_it_is_deleted`, `a_note_never_asks_a_link_preview` ; `server/tests/playback_notes_rights.rs` `notes_follow_the_retention_and_the_cleanups`, `notes_leave_with_their_channel` ; `client-core/src/app/model/tests/notes.rs` `a_note_counts_nowhere`, `a_reply_to_ones_note_notifies`, `a_note_is_deleted_like_a_message_of_its_requester`, `one_does_not_edit_ones_note`, `a_pinned_note_and_a_found_note_show_the_title`, `the_quote_of_a_note_shows_its_title` ; `server/src/storage/migrations/tests_0026.rs` `a_note_leaves_with_its_message`, `a_note_holds_the_values_of_the_protocol_only` ; `bot/tests/playback.rs` `the_bot_ignores_the_note_of_a_playback` | — | T214.1 |
| F541 droit d'un canal | `server/src/rights/playback.rs` `the_right_of_the_channel_names_who_launches`, `the_rights_of_the_videos_change_nothing` ; `server/tests/playback_rights.rs` `closing_the_right_stops_what_plays`, `a_launch_does_not_slip_past_a_change_of_right`, `a_demoted_admin_loses_what_they_launched`, `the_configuration_stops_what_it_forbids` ; `server/tests/playback_settings.rs` `an_admin_sets_the_right_of_a_channel`, `a_member_is_refused_and_changes_nothing` ; `server/tests/playback_settings_file.rs` `the_right_of_a_channel_goes_both_ways` ; `server/src/config/engine_tests/playback.rs` `the_right_of_a_channel_is_read_planned_and_patched`, `the_plan_says_each_change_of_the_section` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_sets_who_may_launch_in_a_voice_channel`, `only_an_admin_has_these_settings` | — | T214.6 |
| F542 interrupteur du serveur | `server/src/rights/playback.rs` `nobody_launches_while_switched_off`, `only_admins_change_and_follow_the_settings` ; `server/tests/playback_rights.rs` `switching_off_stops_everything` ; `server/tests/playback_settings.rs` `an_admin_switches_the_function_for_everyone` ; `server/tests/playback_settings_file.rs` `the_switch_goes_both_ways`, `a_filled_file_holds_from_the_first_start`, `the_file_and_a_request_at_once_keep_both_changes`, `plan_and_apply_know_every_key` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_switches_the_function_off_for_the_server` ; `client-core/src/app/model/tests/playback/together.rs` `switched_off_it_is_absent` ; `client-core/src/admin_tools/spec/tests.rs` `configuration_tools_describe_the_music_and_videos` | — | T214.6, T205.1 |
| F543 qui voit quoi | `server/tests/playback_seen.rs` `an_invisible_channel_tells_nothing`, `the_queue_is_told_inside_only`, `a_guest_of_a_reserved_channel_is_told_what_plays`, `a_refreshed_state_holds_what_plays` ; `server/tests/playback_snapshot.rs` `a_great_many_playbacks_do_not_overflow_the_welcome`, `a_refreshed_state_holds_ones_own_channel_first` ; `server/tests/playback_messages.rs` `who_does_not_see_the_voice_channel_learns_nothing_more`, `who_does_not_read_the_message_is_told_its_number_only` ; `client-core/src/state/tests/playback.rs` `a_queue_no_longer_told_is_forgotten`, `a_refreshed_view_keeps_the_queue`, `a_gone_channel_plays_nothing` ; `server/tests/playback_seen.rs` `an_arrival_is_told_that_nothing_plays` ; `server/src/playback/channels/tests/notes.rs` `the_number_of_the_note_is_told_with_its_entry` | Au-delà d'environ 256 lectures visibles à la fois, l'accueil peut déconnecter un client | — |
| F554 son « Vidéo lancée » | `client-core/src/app/model/tests/playback/launched.rs` `three_videos_in_a_row_make_one_sound`, `neither_mine_nor_the_music_makes_a_sound`, `what_already_played_on_arrival_is_silent`, `another_channel_is_silent_and_a_move_starts_afresh`, `a_reconnection_is_silent`, `it_follows_the_settings_of_the_sounds` ; `client-core/src/app/model/tests/playback/launched.rs` `a_video_is_heard_even_while_a_music_plays`, `the_end_of_the_music_is_not_that_of_the_videos` | Son jamais écouté | T214.5, T214.7 |
| F555 fenêtre partagée fermée | `client-core/src/app/runtime/tests/share_departures.rs` `a_closed_window_ends_the_share_out_loud` ; `client-core/src/app/model/tests/share.rs` `a_source_that_ends_stops_and_announces_the_share` ; `server/tests/share_signaling.rs` `a_closed_window_is_told_and_only_its_sharer_is_believed` ; `platform/src/share/windows/presence.rs` `a_window_that_stays_hidden_is_over_within_two_seconds`, `a_window_hidden_for_a_moment_is_not_over`, `a_frozen_window_is_never_over` ; `platform/src/share/windows/capture/tests.rs` `a_closed_window_ends_the_share_within_two_seconds`, `a_window_that_only_changes_is_still_shared`, `a_window_hidden_for_good_ends_the_share_within_two_seconds`, `a_frozen_window_is_still_shared`, `only_a_window_is_said_closed` ; `platform/src/share/macos/ending.rs` `a_closed_window_ends_the_share_an_empty_screen_does_not`, `only_a_window_without_a_source_is_said_closed` ; `platform/src/share/windows/capture/tests/one_thread.rs` `a_source_is_captured_by_the_thread_that_created_it` | Tests demandés, présents : règle pure, et vraie fenêtre sous Windows en CI. **Sous macOS, la règle seule est prouvée** ; avant macOS 15.2, le système ne signale pas la fermeture | T228.1 à T228.9 |

F517 (recherche par titre) demande le programme de musique : voir la seconde partie, avec F544 à F553 et F556 à F564.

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
| Panneau, carte ou menu qui le recouvrirait | `client-core/src/app/model/tests/playback/visibility.rs` `each_overlay_that_reaches_the_player_hides_it` ; `client/src/views/tests/player.rs` `nothing_goes_over_the_player`, `a_window_of_the_player_has_nothing_over_it`, `the_player_does_not_hide_that_nobody_hears_me` ; `client/src/views/tests/playback.rs` `nothing_of_what_plays_goes_over_a_video`, `the_results_float_over_nothing`, `the_lost_music_never_goes_over_a_video` | oui. Les menus du serveur, des niveaux et du statut sont **déclarés** sans contact avec l'appel ; aucun test ne mesure leur place |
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
| F118 trois partages | F535 | `server/tests/share_signaling.rs` `fourth_share_is_refused_and_shares_are_announced` ; `server/tests/playback_start.rs` `a_video_is_none_of_the_three_shares` (T227) |
| F136 sons | F554, F555 | `client-core/src/app/model/tests/playback/launched.rs` `three_videos_in_a_row_make_one_sound` ; `client-core/src/app/model/tests/alert_cues.rs` `row_shared_window_closed` |
| F381, F400 le serveur contacte YouTube | F515 | `server/tests/playback_youtube.rs` `the_settings_of_the_previews_do_not_count` ; `client-core/src/app/model/tests/link_previews/settings.rs` `the_tab_asks_the_settings_and_says_what_the_server_contacts` ; `client-core/src/admin_tools/spec/tests.rs` `tools_describe_the_link_previews_without_their_content` |
| F385 carte d'un aperçu | F518 | `client-core/src/app/model/tests/link_previews.rs` `a_video_shows_youtube_and_its_channel` |
| F427 rien du client vers les sites | F531 | `client-core/tests/link_previews.rs` `a_preview_reaches_two_clients_and_the_site_sees_only_the_server` ; `client/src/views/tests/outbound.rs` `no_image_comes_from_an_address` |
| F434, F435 parole prioritaire | F526 | `client-core/src/audio/music/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing` ; `client-core/src/app/model/tests/duck.rs` `the_priority_speakers_of_my_channel_lower_the_others` |
| F458 changer de source | T228 | `client-core/src/app/model/tests/share_change_list.rs` `change_opens_the_list_on_what_is_shared`, `change_never_opens_the_picker_of_the_system_by_itself`, `a_click_on_the_open_tab_shows_its_list`, `the_tab_says_which_of_the_two_is_changed` |
| F465, F467 vidéos des partages hors de vue | F533 | `client-core/src/app/video_plan/tests.rs` `what_a_fullscreen_covers_is_cut` |
| F489 veille | F533 | `client-core/src/app/model/tests/playback/visibility.rs` `the_screen_stays_on_while_it_plays` ; `client-core/src/app/model/tests/playback/window_rule.rs` `the_screen_stays_on_while_it_plays_apart` ; `client-core/src/app/playback/viewer/tests/following.rs` `an_advertisement_counts_as_playing` |
| Son d'un partage d'écran pendant que je regarde (X66) | F452 | `client-core/src/app/model/tests/playback/share_sound.rs` `a_shared_screen_is_silent_while_i_watch`, `the_sound_comes_back_while_the_player_is_hidden`, `the_sound_comes_back_after_a_breakdown`, `a_window_or_a_silent_share_is_left_alone`, `a_share_started_while_i_watch_is_silent_at_once` |
| F546, moitié sans programme | ci-dessous | `client-core/src/app/model/tests/playback/commands.rs` `what_needs_the_music_program_is_said_unavailable` ; `server/tests/playback_start.rs` `what_needs_the_music_program_says_so` ; `server/tests/playback_settings.rs` `a_declared_program_is_absent` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_reads_the_state_of_the_music_program`, `the_state_is_asked_when_the_tab_opens_and_after_a_cut` |

F427 : ces tests ne lisent que les vues et les aperçus ; voir F531.

### Sans programme de musique, et avec

C'est ce que voyait un utilisateur de la `0.14.0-beta.1`, où la musique n'était pas jouée. « Sans programme » vaut toujours ; **« Si quelqu'un branche quand même le programme » n'est plus vrai depuis la `0.14.0-beta.2`**, qui joue la musique.

**Sans programme** (cas normal)

- `!play`, une playlist, ou `!watch` avec un titre : « Fonctionnalité non disponible sur ce serveur ». Le texte est gardé, rien n'est publié.
- `!play` n'est pas proposé dans la liste de `!`. `!watch` y est expliqué par « un lien YouTube ».
- Aucun bouton ne propose de musique.
- Administration, onglet « Serveur » : « Non installé : ni musique, ni recherche par titre, ni playlist. Les vidéos se lancent par leur lien. » Avec une clé dans le fichier mais aucun programme : « Déclaré, mais pas connecté ».
- Les réglages s'appellent « Musique et vidéos » : le mot musique se voit donc déjà. Laissé tel quel, il sera juste avec la version suivante.

**Si quelqu'un branche quand même le programme**, construit depuis les sources, puisque son image n'est pas publiée

- L'admin lit « Connecté » et les versions. `!play` est proposé, la recherche par titre et les playlists marchent, et servent aux vidéos. Durées et refus sont connus dès le lancement.
- Une **musique** entre dans la file, reste en chargement, puis est abandonnée au bout de 30 secondes (5 min 30 depuis T235), avec une note « Non lue ». La file continue : `server/tests/music_launch.rs` `a_piece_without_sound_does_not_block_the_queue`.
- Rien ne se bloque et la voix n'est pas touchée, mais aucun son ne sort.

### Confidentialité

[PRIVACY.md](../PRIVACY.md) relue phrase par phrase contre le code et contre les textes de la fenêtre d'accord : aucune phrase fausse. Restent à voir à l'écran la fenêtre, le retrait et le lien (T216.1, T213.1).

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
| Le casque coupé n'a plus d'effet | F526 | `client-core/src/audio/music/volume.rs` `the_volumes_multiply_and_a_muted_headset_hears_nothing` |
| Le son « Vidéo lancée » s'entend aussi chez qui lance | F554 | `client-core/src/app/model/tests/playback/launched.rs` `neither_mine_nor_the_music_makes_a_sound` |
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

Ceux qui touchent les vidéos, les plus visibles d'abord. Détail dans [decisions.md](decisions.md#v114--choix-pris-en-route-à-valider-par-bastien), avec les 21 choix de cadrage (C1 à C21). Ceux de la musique, des corrections et de l'interface sont [plus bas](#choix-de-la-0140-beta2-à-valider).

**À regarder en premier**

- **X66** — Je partage un écran avec le son et je regarde la vidéo : mes spectateurs n'entendent plus le son de mon écran. Il revient environ 2 secondes après « Ne plus regarder ».
- **X73** — Fermer la fenêtre à part, c'est « Ne plus regarder ». Pour un partage, fermer sa fenêtre ramène dans l'appel : les deux ne font pas pareil.
- **X75** — La vidéo à part se met en pause dès qu'une autre fenêtre de Disvoice passe devant une partie de sa fenêtre, même à côté de l'image. Une autre application ne l'arrête pas.
- **X70** — Une fenêtre partagée que son application cache, sans la fermer, arrête le partage après une seconde.
- **X71** — Un jeu qui change de fenêtre en passant en plein écran arrête le partage.
- **X27** — « Tout arrêter » et « vider la file » n'existaient qu'en commande. **Changé** : ils ont des boutons dans la file (F562).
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
- **X76** — Pendant une musique, la fenêtre à part se fermait, puis se rouvrait. **Sans objet** depuis que musique et vidéo sont séparées (D31).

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

État de la `0.14.0-beta.1`. **Levées par la `0.14.0-beta.2`** : la place du lecteur à 860 × 600 (T236), la fausse erreur de webcam (T230), le pseudo qui tardait dans la file (T245). Les autres restent.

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

Rangés dans [manual-tests.md](manual-tests.md) . Résumé dans [MANUAL-TESTS.md](../MANUAL-TESTS.md), section 11 nonies. T202.1 est fait et bon. T217 en a ajouté un (T217.1). T227 a rangé toute la liste.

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
for line in open("docs/v1.14/acceptance.md", encoding="utf-8"):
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
                if not m or not re.search(r"#\[((tokio|gpui)::)?test\b", m.group(1)):
                    missing.append((toks[0], name))
print(len(cited), len(set(cited)), len(cited) - len(missing), missing)
```

## Recette de la musique (0.14.0-beta.2)

Passe T227, le 29/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `98a15504` (T218 à T245 comprises), plus le passage de version (`0.14.0-beta.2`, protocole 15).

- **Aucun défaut nouveau trouvé.** Les phrases tenues plus faiblement que leur texte sont dites dans les tableaux.
- **Rien n'a été écouté, aucun écran n'a été regardé, rien n'a été essayé sous Windows** depuis la `0.14.0-beta.1`. Tout ce qui suit repose sur les tests, sur des mesures et sur la CI.
- **Le partage sous Windows 10 n'est pas prouvé** (F558) : la cause est corrigée d'après le code, mais seul le testeur peut le dire (T230.1).
- **F548 (la voix n'y perd rien), exigée avec son test, l'a.** La mesure longue est bonne aussi, sur ce Mac seulement. Le NAS n'a pas été mesuré.
- **Deux cibles de temps sont dépassées sur le NAS**, le premier son et la recherche. Bastien l'a accepté le 28/12/2026.
- **Trois tests manquaient** pour des phrases de la première livraison (F525, F535, F518). T227 les a écrits.

### Traçabilité exigence → test (musique)

Même règle que plus haut : chaque test cité existe sous ce nom, chemins depuis `crates/`. Dans les tests, le serveur parle à un **faux programme de musique**, et le programme de musique à un **faux `yt-dlp`**. Le vrai a été essayé à la main sous macOS (T219, T223), sous Linux arm64 et sur le NAS pour les temps de réponse.

| Exigence | Tests | Ce que ça ne prouve pas, ou ce qu'il faut savoir | Essais |
| --- | --- | --- | --- |
| F517 recherche | `client-core/src/app/model/tests/playback/search.rs` `a_title_shows_its_five_results`, `the_chosen_result_is_launched`, `escape_gives_up_the_search`, `a_title_without_result_says_so`, `a_superseded_answer_is_dropped`, `another_chat_ends_the_search` ; `server/tests/music_search.rs` `the_results_go_to_the_session_that_asked` ; `music/src/ytdlp/answer/tests.rs` `a_search_gives_five_results_without_live_streams` ; `client/src/views/tests/playback.rs` `the_results_float_over_nothing`, `a_result_is_drawn_as_it_is` | Liste jamais vue | T225.1 à T225.3 |
| F544 on entend la musique | `server/tests/music_sound.rs` `a_piece_plays_from_its_first_second_to_its_last_frame`, `a_skipped_piece_is_not_asked_for` ; `server/tests/music_voice.rs` `the_music_is_heard_in_its_channel_only`, `an_arrival_hears_the_music_at_once` ; `server/src/playback/model/tests/held.rs` `the_third_failure_in_a_row_stops_the_queue`, `a_piece_that_plays_forgets_the_failures` ; `client-core/src/app/runtime/tests/music.rs` `the_music_of_the_channel_is_heard` | **Sans test** : « continue quand Disvoice est réduit ou caché, donc pendant un jeu ». **Pas de test à elle** : « prennent effet chez tous en même temps » ; il n'y a qu'une horloge, celle du serveur. « Moins d'une seconde » : la meilleure de trois arrivées. Son de synthèse, jamais écouté | T224.1, T224.2, T224.5, T224.7, T222.1 |
| F545 programme à part | `server/tests/music_entry.rs` `the_program_is_no_member`, `nobody_is_let_in_without_a_declared_key`, `a_program_set_up_wrong_is_told_why_and_blocks_nobody`, `a_blocked_client_does_not_block_the_program` ; `server/tests/music_presence.rs` `a_key_withdrawn_live_disconnects_the_program`, `another_program_with_the_key_takes_its_place` ; `server/src/music/auth.rs` `only_the_declared_key_with_its_own_proof_is_let_in` | « Une autre machine » : à la main. « Ni message, ni pseudo, ni nom de canal » : garanti par les messages du protocole, qui n'ont pas ces champs | T226.1, T226.2, T220.2 |
| F546 sans le programme | `client-core/src/app/model/tests/playback/commands.rs` `what_needs_the_music_program_is_said_unavailable` ; `server/tests/playback_start.rs` `what_needs_the_music_program_says_so` ; `client-core/src/app/model/tests/playback_admin.rs` `an_admin_reads_the_state_of_the_music_program` ; `server/tests/music_presence.rs` `its_state_goes_to_the_admins_and_its_presence_to_everyone` ; `client/src/views/tests/playback.rs` `the_admin_sees_the_music_program` | — | T225.4 |
| F547 rien n'est cru | `server/tests/music_search.rs` `an_answer_out_of_bounds_ends_the_connection` ; `server/tests/music_sound.rs` `sound_that_was_not_asked_for_ends_the_connection` ; `music/tests/ytdlp.rs` `hostile_searches_reach_yt_dlp_as_one_argument`, `yt_dlp_runs_alone_and_limited` ; `music/src/ytdlp/arguments.rs` `no_run_reads_a_configuration_or_starts_a_program` ; `music/tests/program.rs` `the_number_of_processes_is_that_of_the_admin` | La mémoire n'est bornée que sous Linux | T219.3, T240.1 |
| **F548 la voix n'y perd rien** | `client-cli/tests/loadtest.rs` `the_music_takes_nothing_from_the_voice` ; `client-core/src/audio/worker/tests/music.rs` `the_music_changes_nothing_to_the_voices` | Le test demandé : 5 canaux de 10, musique et voix, file de 200 changée cinq fois par seconde, 0 trame de voix perdue. **Plus court que l'usage** : 12 secondes, délais relâchés. Il est tombé une fois sur une machine saturée, pour la musique, sans perte de voix. La mesure de 10 minutes est [plus bas](#exigences-non-fonctionnelles-musique) | T222.2 |
| F549 programme perdu | `server/tests/music_held.rs` `the_music_goes_on_by_itself_after_a_short_loss`, `the_music_waits_for_someone_after_a_long_loss`, `ten_minutes_without_a_program_stop_the_music` ; `server/src/playback/channels/tests/chain.rs` `a_loss_during_a_refusal_ends_with_someone` ; `server/src/playback/model/tests/held.rs` `a_lost_program_holds_the_music_once_nothing_is_left`, `a_paused_music_stays_paused`, `a_short_loss_ends_by_itself` ; `server/tests/music_sound.rs` `the_music_goes_on_where_a_lost_program_left_it` ; `server/tests/music_presence.rs` `a_silent_program_is_lost` ; `client-core/src/app/model/tests/playback/lost.rs` `the_lost_music_is_said_in_the_call` | Les trois pertes demandées et le cache vide : présents, avec un programme simulé et une horloge avancée à la main | T235.1 à T235.4 |
| F550 mise à jour de `yt-dlp` | `music/tests/update.rs` `the_first_one_is_downloaded`, `a_new_release_takes_the_place_of_the_old_one`, `an_update_does_not_cut_the_music` ; `music/tests/update_refused.rs` `a_release_without_the_right_signature_is_never_run`, `a_release_without_the_right_sum_is_never_run`, `a_release_that_works_less_well_is_refused` ; `music/src/update/trust.rs` `a_real_release_is_accepted` | À la toute première installation, seul HTTPS empêche de recevoir une ancienne version signée | T223.1, T223.2, T226.3 |
| F551 sons temporaires | `music/tests/cache.rs` `a_sound_is_removed_after_its_time`, `a_full_cache_is_said_and_never_takes_what_is_read` ; `music/src/sounds/tests.rs` `nothing_survives_a_restart` | Le test efface après un délai raccourci ; les 10 minutes sont une constante du code. **Sans test** : « rien n'est gardé côté serveur ni côté client » ; lu dans le code, aucun des deux n'écrit de son | T221.2, T227.3 |
| F552 documentation | — | Un texte, sans test : l'avertissement en tête de [MUSIC.md](../MUSIC.md), repris dans le [README](../../README.md) | — |
| F553 images séparées | — | **Pas de test Rust** : une étape de la CI et `scripts/check-image.sh` cherchent `yt-dlp` et le programme dans l'image du serveur. « Aucun compte » : `--no-cookies`, contrôlé par `music/src/ytdlp/arguments.rs` | T226.4 |
| F564 refus de YouTube | `music/tests/refusal.rs` `nothing_is_asked_during_the_wait`, `what_waits_for_a_place_does_not_leave_after_a_refusal`, `five_refusals_at_the_same_time_are_one`, `one_request_goes_first_after_the_wait`, `a_restart_does_not_end_the_wait`, `a_download_in_progress_goes_on` ; `music/tests/update_put_off.rs` `a_release_is_not_tried_during_the_wait` ; `music/tests/program.rs` `a_refusal_from_end_to_end` ; `server/src/playback/channels/tests/chain.rs` `refusals_lose_no_piece` ; `server/tests/music_held.rs` `a_refusal_holds_the_music_until_someone_resumes_it` ; `client-core/src/app/model/tests/playback/answers.rs` `a_launch_while_youtube_refuses_says_how_long_to_wait` ; `client-core/src/app/model/tests/playback/card.rs` `the_card_says_what_holds_the_music_back`, `the_wait_is_counted_here` | Les cinq cas demandés : présents. **On ne sait pas si 10 minutes suffisent** : le seul vrai refus vu a duré environ 35 minutes | T240.3, T242.6 |

### Traçabilité exigence → test (files, corrections et interface)

| Exigence | Tests | Ce que ça ne prouve pas, ou ce qu'il faut savoir | Essais |
| --- | --- | --- | --- |
| F556 boutons de la fenêtre | `client/src/views/title_zones.rs` `a_press_goes_on_only_on_the_title_bar` ; `client/src/views/tests/title_zones.rs` `the_zones_are_written_in_each_frame`, `the_row_and_the_buttons_are_zones`, `every_menu_lets_the_title_bar_be_pressed` | La règle est testée ; les vues, seulement par lecture de leur code. **Le vrai clic sous Windows n'a jamais été essayé** | T229.1, T229.2 |
| F557 curseurs | `client/src/views/slider.rs` `the_track_gives_its_length_to_the_bar` | Le test lit le code. La preuve est l'essai | T229.3 |
| **F558 Windows 10** | `platform/src/share/windows/capture/tests/one_thread.rs` `a_source_is_captured_by_the_thread_that_created_it` | **Preuve insuffisante** : la règle du fil unique passe en CI, sur un Windows récent et sans carte graphique. Rien n'a tourné sous Windows 10 | T230.1 à T230.3 |
| F559 bandeau | `client-core/src/app/model/tests/notices.rs` `each_kind_stays_its_time`, `an_important_text_comes_back_after_a_short_one`, `a_text_no_longer_true_does_not_come_back`, `a_short_text_replaces_the_one_before`, `the_important_texts_follow_the_oldest_first`, `a_hidden_banner_does_not_run_out`, `the_pointer_stops_the_time` ; `client/src/notice_icons.rs` `each_kind_has_its_own_icon` ; `client/src/views/tests/notices.rs` `each_kind_has_its_colors`, `a_banner_is_one_line_that_closes`, `a_banner_leaves_its_room_to_the_video` | Micro rétabli pendant que j'étais déconnecté : l'ancien bandeau rouge reste jusqu'à « Fermer » | T231.1 à T231.7 |
| F560 sélection du texte | `client-core/src/app/model/tests/selection.rs` `a_double_click_takes_a_word_and_a_triple_click_a_paragraph`, `composed_characters_are_never_cut`, `several_messages_are_copied_in_the_order_of_the_thread`, `a_hidden_spoiler_is_not_copied`, `the_selection_goes_away_with_its_first_or_last_message`, `the_menu_of_a_message_keeps_the_selection`, `a_double_click_acts_once` ; `client-core/src/app/model/tests/selection_places.rs` `the_selection_goes_away_with_its_channel` ; `client/src/keys.rs` `copy_works_in_and_out_of_the_fields` | **Sans test** : « auteur, heure, citation, fichier, aperçu et réactions ne se sélectionnent pas », et le défilement pendant le geste. Arabe et hébreu : la surbrillance peut être mal placée | T233.1 à T233.9 |
| F561 fausse erreur de webcam | `client-core/src/app/runtime/tests/webcam/lost.rs` `a_server_that_restarts_says_nothing_of_the_webcam`, `a_video_link_lost_with_its_server_is_not_said`, `an_order_of_an_admin_is_all_that_is_said` ; `client-core/src/app/model/tests/webcam_admin.rs` `only_a_webcam_that_may_still_be_on_is_said`, `a_server_lost_during_the_turning_on_is_not_a_refusal` ; `client-core/src/app/model/tests/webcam_ends.rs` `a_camera_that_goes_away_turns_the_webcam_off` | — | T230.5 |
| F562 boutons et ordre des files | `server/src/playback/channels/tests/order.rs` `an_admin_changes_the_order`, `a_member_does_not_change_the_order`, `a_move_that_makes_no_sense_changes_nothing`, `a_queue_that_changes_meanwhile_is_left_as_it_is`, `a_long_queue_is_changed_in_a_few_messages` ; `server/tests/playback_long.rs` `an_admin_changes_the_order_for_everyone` ; `client-core/src/app/model/tests/playback/queue_orders.rs` `the_buttons_depend_on_the_role`, `only_emptying_the_queue_asks_first`, `a_member_changes_neither_the_order_nor_the_queue_of_others`, `a_row_goes_from_one_end_to_the_other_in_one_gesture`, `what_no_longer_waits_does_not_move`, `the_queue_changes_during_the_gesture` ; `client/src/views/tests/playback.rs` `a_long_queue_is_drawn_by_its_visible_rows` | L'ordre ne se change pas au clavier, et ne s'affiche qu'après la réponse du serveur | T243.1 à T243.5, T243.9 |
| F563 message d'une playlist | `server/tests/playback_messages.rs` `a_playlist_has_a_single_message` ; `server/src/playback/channels/tests/notes.rs` `a_playlist_leaves_one_note` ; `server/src/playback/model/tests/notes.rs` `the_entries_of_a_playlist_share_its_note` ; `client-core/src/app/model/tests/playback/see_video.rs` `a_playlist_has_it_for_each_of_its_videos` ; `client-core/src/app/model/tests/notes.rs` `the_note_of_a_playlist_shows_its_name_or_its_link` | — | T238.2, T227.1, T243.8 |

### Exigences modifiées par la 0.14.0-beta.2

| Exigence | Tests | À savoir | Essais |
| --- | --- | --- | --- |
| F118 trois partages | `server/tests/playback_start.rs` `a_video_is_none_of_the_three_shares` | Test ajouté par T227 | — |
| F126 « Avancée » qui s'arrête | `client-core/src/audio/denoise/tests/late.rs` `an_isolated_late_block_is_covered_and_advanced_comes_back`, `a_lasting_slowness_never_delays_the_voice_further_then_stops_advanced`, `a_new_attempt_that_fails_says_why`, `the_next_start_of_the_microphone_tries_again` ; `client-core/src/audio/worker/tests/noise.rs` `advanced_is_tried_again_on_a_click_a_new_microphone_and_a_new_channel` ; `client-core/src/app/runtime/audio/tests.rs` `a_level_clicked_again_is_tried_again_by_the_running_chain` | La ligne qui relie le clic au pilote audio n'a pas de test. **La cause chez le testeur de l'issue 19 reste inconnue** | T239.1 à T239.4 |
| F134, F559 types des textes | `client-core/src/i18n/notice/tests.rs` `each_action_of_an_admin_has_its_kind`, `the_other_texts_named_have_their_kind`, `a_text_not_named_is_a_failure` | — | T231.3 |
| F136 sons | `client-core/src/app/model/tests/playback/launched.rs` `three_videos_in_a_row_make_one_sound` ; `client-core/src/app/model/tests/alert_cues.rs` `row_shared_window_closed` | — | T228.1 |
| F171, F181, F440 qui parle | `server/tests/voice_speaking.rs` `a_session_outside_the_channel_is_told_nothing`, `an_arrival_and_a_departure_in_the_middle_of_a_sentence`, `an_invisible_speaker_is_told_to_those_present_only`, `the_sentence_ends_with_the_audio_link` ; `client-core/src/app/model/tests/priority_view.rs` `from_outside_the_channel_nobody_speaks`, `the_ring_shows_wherever_my_channel_does_until_i_leave` | Les deux cas demandés : présents, admin compris | T232.1, T232.2 |
| F181 avatars centrés | `client/src/views/tests/webcams.rs` `people_are_centred_and_can_all_be_scrolled_to` | Lit le code | T229.4 |
| F185, F481 rangée des webcams | `client-core/src/app/model/tests/webcam_row.rs` `only_those_who_film_are_in_the_row`, `a_webcam_not_seen_yet_keeps_the_row`, `a_webcam_seen_elsewhere_keeps_its_owner_in_the_row`, `a_large_webcam_alone_keeps_everyone` | — | T229.5 |
| F218, F55 bouton des épinglés | `server/tests/history_pins.rs` `a_page_names_a_pinned_message_that_it_does_not_hold`, `an_unreadable_pinned_message_is_not_counted` ; `client/src/views/tests/pins.rs` `the_button_is_absent_when_the_model_hides_it` ; `client-core/src/app/model/tests/pins_button.rs` `nothing_pinned_no_button`, `a_pinned_message_out_of_the_window_gives_the_button`, `the_button_follows_the_first_and_the_last_pin`, `the_open_list_closes_with_its_last_message`, `the_button_waits_for_the_page_asked_again`, `a_channel_elsewhere_is_asked_again_once_opened` | — | T232.3 |
| F306 fiche ouverte | `client/src/views/tests/title_zones.rs` `every_menu_lets_the_title_bar_be_pressed` | Comme F556 | T229.1, T229.2 |
| F434, F435 parole prioritaire | `client-core/src/audio/worker/tests/duck/music.rs` `the_music_is_lowered_once_and_the_priority_speaker_is_not` ; `client-core/src/app/model/tests/playback/sound.rs` `nothing_of_disvoice_changes_the_volume_of_a_video` | — | T244.2, T224.4 |

F381, F385, F400, F427, F458, F465, F467 et F489 n'ont pas changé depuis la première livraison : voir [plus haut](#exigences-étendues).

### Exigences non fonctionnelles (musique)

| Mesure | Cible | Ce Mac | NAS |
| --- | --- | --- | --- |
| `!play`, premier son (95 fois sur 100) | 8 s | 1,9 s | **12,0 s**, 3,7 s une fois sur deux. **Dépassé, accepté** |
| Recherche par titre (95 fois sur 100) | 4 s | 1,44 s | **8,1 s. Dépassé, accepté** |
| Voix perdue, 50 clients, 10 minutes, musique partout | 0 | 0 sur 6 750 000 trames | non mesuré (T222.2) |
| Délai de la voix (95 fois sur 100) | 5 ms | 3,07 ms, contre 2,77 sans musique | non mesuré |
| Entrer dans un canal et entendre la musique | 1 s | 93 ms au pire | non mesuré |
| Débit de la musique | — | environ 133 kbit/s par personne qui écoute | — |
| Ports | aucun de plus | aucun de plus | aucun de plus |

- Ces mesures viennent de T218, T219, T223 et du NAS. T227 ne les a pas refaites.
- Pendant une grosse compilation sur la même machine, la voix a pris jusqu'à 321 ms de retard sans musique et 817 avec, sans rien perdre. L'écart n'est pas expliqué.

### Images et publication

L'étape de `release.yml` qui choisit les images a été lancée ici, sans rien publier :

| Départ | Images | Publié |
| --- | --- | --- |
| Tag `v0.14.0-beta.2` | serveur et musique | oui, en préversion |
| Lancement à la main | serveur et musique | non |
| Tag `v0.14.0-beta.1` | refusé : la version ne correspond pas | non |

`release.yml` a été lancé à la main le 29/12/2026 (T226.4, run 52504309436) : les quatre images se construisent, rien n'est publié. L'envoi sur Docker Hub n'a pas été essayé avec `disvoice-music`. Les notes de version sont écrites par GitHub.

### Choix de la 0.14.0-beta.2 à valider

X92 à X145, les plus visibles d'abord. Détail dans [decisions.md](decisions.md#v114--choix-pris-en-route-à-valider-par-bastien).

**À regarder en premier**

- **X135** — Dès qu'on regarde une vidéo dans l'appel, la carte de la musique passe dans la colonne de droite, et y reste ensuite.
- **X142** — « Vider la file » pose sa question à la place des boutons, dans la colonne : une fenêtre par-dessus l'appel arrêterait la vidéo.
- **X99** — Pendant une vidéo dans l'appel, un bandeau cache le titre de l'appel et ses boutons, le temps de s'afficher.
- **X139** — La réduction de bruit « Avancée » s'arrête après 10 retards en 5 secondes. En dessous, elle reste affichée active, même quand « Standard » la remplace un instant.
- **X134** — Avec l'annulation d'écho et de la musique sur haut-parleurs, le début de parole part un peu plus tard (environ 95 ms au lieu de 67). Laissé tel quel, à juger à l'oreille (T224.3).
- **X97** — Couper son micro ou son casque éteint tout de suite son anneau chez les autres.
- **X103** — Après un refus de YouTube, toute réponse de sa part remet l'attente à 10 minutes, même « vidéo privée ».

**Musique et files**

- **X136** — La carte s'ouvre pour tout canal visible ; le volume n'y est que pour le canal où l'on est.
- **X137** — Pendant l'attente de YouTube, le bouton grisé dit « Reprendre dans m:ss ». La barre ne se tire plus, « Suivant » marche.
- **X138** — La carte reste ouverte pendant une coupure du serveur, et se ferme si l'on est exclu.
- **X143** — Une ligne déposée prend la place de celle qu'elle vise.
- **X144** — « Suivant » n'est dans la file que si rien au-dessus ne le propose déjà.
- **X133** — Couper le casque coupe la musique net ; quitter le canal l'éteint en fondu.
- **X95** — `!speed` ne demande jamais laquelle : seule une vidéo a une vitesse. `!queue` sans rien en cours répond « Rien n'est lancé ».
- **X126** — Une musique arrêtée par un refus de YouTube ne reprend jamais seule, même si le programme redémarre entre-temps.
- **X127** — Une musique prête à reprendre est retenue de nouveau si YouTube refuse encore, même à cause d'un autre canal.
- **X128** — Une vidéo introuvable, interdite ou trop longue est passée sans compter dans les trois échecs. Une vidéo sans aucun son compte.
- **X129** — Pendant l'attente, un morceau déjà récupéré joue quand même. Les demandes refusées ne comptent pas dans la limite par minute.
- **X130** — Une musique mise en pause par quelqu'un est retirée elle aussi après 10 minutes sans programme.
- **X106** — Une playlist coupée par un refus échoue en entier, au lieu d'être ajoutée à moitié.
- **X105** — « YouTube refuse » s'efface chez l'admin à la fin de l'attente, et non à la première réussite (remplace X34).

**Vidéos et messages du chat**

- **X145** — Vidéo à part ou en plein écran : le bouton du chat ramène sa fenêtre devant. Si elle est finie au moment du clic, on ne rejoint pas le vocal.
- **X109** — « Mon volume » n'existe plus pour une vidéo : c'est celui du lecteur YouTube.
- **X110** — En plein écran, la barre reste tant que le lecteur attend un clic ou affiche un problème. Seule la souris sur cette fenêtre la ramène.
- **X115** — Dans la barre, la phrase d'état passe avant le nom du demandeur. Barre étroite : elle remplace aussi le titre, lisible au survol.
- **X116** — « Casque conseillé » ne se lit qu'au survol de « Regarder ».
- **X117** — Pendant une vidéo dans l'appel, l'avis de musique perdue prend la place du titre du canal, et les textes au survol s'ouvrent vers le haut.
- **X93** — Une playlist sans nom connu montre son lien.
- **X107** — Une vidéo lue par quelqu'un, puis passée sur un refus chez son demandeur, garde son message « lancée ».
- **X108** — Une vidéo passée dès son arrivée laisse son message ; retirée avant son tour, elle n'en laisse pas.

**Interface**

- **X100** — Un message important devenu faux ne revient pas : « micro coupé » après « micro rétabli ».
- **X101** — Un message important arrivé pendant un message court attend sa fin.
- **X102** — Sont importants aussi : droit de partager ou de filmer perdu, caméra débranchée, import ou export d'identité raté.
- **X112** — Une personne dont je vois la webcam ailleurs reste dans la rangée, avec sa photo.
- **X113** — Une webcam mise en grand garde tout le monde au-dessus. Mon propre partage affiché suit la règle d'un partage regardé.
- **X114** — Menu ouvert, un clic sur la recherche ou les onglets du haut ferme seulement le menu. Les boutons de la fenêtre marchent du premier coup.
- **X98** — Le bouton des épinglés n'apparaît qu'une fois les premiers messages reçus.
- **X122** — Le texte sélectionné prend une seule couleur, liens et citations compris.
- **X123** — Les puces et numéros de liste ne se sélectionnent pas. Un triple clic prend la ligne telle qu'elle a été écrite.
- **X124** — La sélection reste après la copie. Un double clic sur un lien l'ouvre une seule fois.
- **X125** — Copier depuis un champ sans sélection copie celle du chat. Ni `Maj`+clic, ni « Tout sélectionner » dans le chat.
- **X140** — « Avancée » est aussi réessayée quand on change de canal vocal.
- **X141** — Une panne d'« Avancée » en plein appel affiche « ne fonctionne pas sur cet ordinateur pour le moment ».
- **X94** — Serveur perdu pendant que la webcam s'allume : rien n'est dit non plus.

**Technique, sans effet visible**

- **X92** — Les raisons d'un échec deviennent des objets dans le protocole.
- **X96** — `disvoice-cli` demande `--media` si une musique et une vidéo jouent.
- **X104** — Une version de `yt-dlp` à l'essai pendant un refus est réessayée au bout d'une heure.
- **X111** — Un volume annoncé par YouTube à l'ouverture ou pendant une publicité n'est pas pris pour un choix.
- **X118** — Un morceau finit où le programme le dit, pas à la durée affichée.
- **X119** — Un son que le serveur n'a pas demandé ferme la connexion du programme ; un son en retard est ignoré.
- **X120** — La piste de la musique reste ouverte après le dernier morceau.
- **X121** — Le serveur attend une seconde avant de demander un morceau, aussi après un saut à la fin ou un changement de file.
- **X131** — La musique garde 100 ms d'avance, 200 si le réseau est irrégulier.
- **X132** — Un trou de 60 ms au plus est comblé ; au-delà, la musique s'éteint en fondu puis reprend.

**Déjà acceptés, complétés depuis**

- **X90** — Pendant une vidéo, la carte s'ouvre depuis la liste des canaux, dans la colonne de droite.
- **X91** — Le droit de lancer et la limite de 10 lancements par minute sont communs à la musique et aux vidéos.

### Limites connues de la 0.14.0-beta.2

État à la publication, avant la première séance d'essais du 29/12/2026. Ce qui reste vrai est repris dans les [limites de la `0.14.0-beta.3`](#limites-connues-de-la-0140-beta3).

**Pas encore vu ni entendu**

- Rien n'a été écouté : ni la musique, ni la voix par-dessus.
- Aucun nouvel écran n'a été regardé.
- Rien n'a été essayé sous Windows. Le partage sous Windows 10 n'est pas prouvé.
- La charge n'est pas mesurée sur le NAS.

**Musique**

- Le premier son et la recherche dépassent leur cible sur le NAS.
- YouTube peut refuser l'adresse de la machine. L'attente de 10 puis 30 minutes n'a jamais été essayée contre un vrai refus.
- Une playlist faite seulement de directs ou de vidéos de plus de 12 heures répond « introuvable ». Le temps pris par 200 titres n'est pas mesuré.
- Avec l'annulation d'écho et de la musique sur haut-parleurs, le début de parole est plus lent (X134).
- Le programme ne tourne pas sous Windows. Sa mémoire n'est bornée que sous Linux.
- La tuile et la ligne de la musique ne s'ouvrent qu'à la souris.

**Vidéo**

- À 860 × 600, il ne reste que 9 points de marge en hauteur : un bandeau de reconnexion peut arrêter le lecteur.
- En plein écran, une touche ne ramène pas la barre si le clavier est dans le lecteur YouTube. La souris la ramène.

**Voix et reste**

- **Après environ 90 arrivées dans un même canal, ceux qui y sont restés n'entendent plus les nouveaux venus.** Quitter puis rejoindre le canal devrait suffire (déduit du code, non essayé). Défaut plus ancien que la V1.14, non corrigé.
- L'arrêt d'« Avancée » chez le testeur de l'issue 19 n'est pas expliqué.
- L'ordre d'une file ne se change pas au clavier.
- Arabe et hébreu : la surbrillance de la sélection peut être mal placée.

### Essais de la 0.14.0-beta.2

Dans [manual-tests.md](manual-tests.md), les plus importants d'abord ; résumé dans [MANUAL-TESTS.md](../MANUAL-TESTS.md), section 11 nonies. T227 en ajoute trois : T227.1 (messages d'un morceau, d'une playlist et d'un refus), T227.2 (client et serveur de versions différentes), T227.3 (sons effacés).

### Vérifié par la CI seulement, 0.14.0-beta.2

- Tout le code Windows, dont F558.
- Le programme de musique sous Linux, et les images Docker.

CI entièrement verte sur `415a609e`, le commit de cette recette (runs 52504307684 et 52504307659).

### Tests ajoutés par T227

| Phrase | Test |
| --- | --- |
| F525, « Rien n'est gardé après un redémarrage du serveur » | `server/tests/playback_life.rs` `nothing_is_kept_after_a_restart` |
| F118 et F535, une vidéo ne compte pas dans les trois partages | `server/tests/playback_start.rs` `a_video_is_none_of_the_three_shares` |
| F518, pas de bouton dans une conversation | `client-core/src/app/model/tests/playback/together.rs` `a_conversation_does_not_have_it` |

Mutation du troisième : dans `client-core/src/app/model/playback/together.rs`, une conversation rend le bouton refusé au lieu d'absent. Le test tombe, le fichier a été remis. Les deux autres n'ont pas été essayés ainsi.

### Résultats de T227

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo test -p disvoice-client-core --test f156_style --test f187_texts` | 22 réussis, 0 échec |
| `cargo test -p disvoice-server --test playback_life --test playback_start` | 16 réussis, 0 échec, cinq fois de suite |
| `cargo test -p disvoice-client-core --lib together` | 14 réussis, 0 échec |
| `cargo check --workspace`, puis lecture de `Cargo.lock` | seules les 11 versions du projet ont changé |
| Script de vérification des tests cités (plus haut) | 693 citations, 624 couples fichier et test distincts, tous trouvés |
| Liens et ancres de toute la documentation | tous bons, hors trois exemples de syntaxe dans les pages V1.5 |

Passage complet du workspace, lancé par l'orchestrateur : 6 584 réussis, 0 échec, 5 ignorés.

## Recette des retours d'essais (0.14.0-beta.3)

Passe T251, le 29/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `5b67097e` (T246 à T250 comprises), plus le passage de version (`0.14.0-beta.3`, protocole 15, inchangé).

- **Aucun défaut du produit trouvé.**
- **Tous les tests demandés par F351, F354, F526, F565 et F567 existent.** Un seul était plus faible que son texte, celui du texte cherché dans le journal (F565). T251 l'a renforcé.
- **F566 n'a pas de test** : c'est un guide, seul un essai sur un NAS peut le prouver.
- **Rien n'a été écouté, aucun écran n'a été regardé, rien n'a été essayé sur le NAS** dans cette version. Le client n'a pas été lancé et YouTube n'a pas été contacté.
- **Le serveur, la base et le protocole n'ont pas changé.**

### Traçabilité exigence → test (0.14.0-beta.3)

Même règle que plus haut : chaque test cité existe sous ce nom, chemins depuis `crates/`, et a été lu en face du texte de l'exigence.

**F351 : icône près de l'horloge**

| Phrase | Tests | À savoir |
| --- | --- | --- |
| Hors vocal, l'icône de Disvoice, même micro ou son coupé | `client-core/src/app/model/tests/desktop_icon.rs` `the_icon_shows_what_is_muted_in_voice_only` ; `client-core/src/app/runtime/tests/desktop_icon.rs` `the_icon_is_only_called_when_its_image_changes` ; `platform/src/tray/picture.rs` `only_out_of_voice_has_no_circle` | Sous Windows, l'image vient de l'exe : aucun test ne la voit (T249.1) |
| Sous macOS, le logo dans la couleur de la barre des menus | `platform/src/tray/macos.rs` `each_voice_state_has_its_image` ; `platform/src/tray/picture.rs` `the_logo_keeps_its_bars_and_its_dot_apart` | Le test vérifie que l'image est donnée comme modèle ; la couleur est celle du système |
| Quatre états ; le son coupé l'emporte, puis le micro coupé, par moi ou par un admin | `client-core/src/desktop/tray.rs` `the_image_follows_the_voice_state` ; `client-core/src/app/model/tests/desktop_icon.rs` `the_icon_lights_up_while_i_speak`, `the_menu_greys_the_microphone_muted_by_an_admin` | Les douze cas, hors vocal compris |
| Un simple cercle ; formes et couleurs différentes, aussi en niveaux de gris | `platform/src/tray/picture.rs` `each_circle_has_its_shape`, `the_images_differ_in_shades_of_grey` | À 16, 20, 24 et 32 pixels, sur les deux barres |
| Contraste d'au moins 3 pour 1 | `platform/src/tray/picture.rs` `every_image_stands_out_of_both_bars` | Deux couleurs de barre supposées, pas un vrai fond d'écran |
| Le même dessin sous Windows et macOS | `platform/src/tray/macos.rs` `the_bitmap_holds_the_picture` ; `platform/src/tray/canvas.rs` `each_system_gets_its_order_of_bytes` ; `platform/src/tray/windows/state.rs` `an_image_is_drawn_again_only_when_it_changes`, `a_replaced_icon_is_freed` | Les deux derniers ne tournent que sous Windows, en CI |
| Elle change en moins d'une seconde | Aucun | **Sans mesure.** Les tests vérifient qu'elle change, pas en combien de temps (T249.3) |

**F354 : aucune notification sur cette icône**

| Phrase | Tests | À savoir |
| --- | --- | --- |
| Des non-lus ne changent pas l'icône, et changent toujours la pastille | `client-core/src/app/model/tests/desktop_icon.rs` `unreads_change_the_badge_and_not_the_icon` ; `client-core/src/app/runtime/tests/desktop_icon.rs` `the_badge_follows_a_real_unread` | Hors vocal et en vocal ; le second avec un vrai serveur (T249.5) |

**F526 : niveau de la musique**

| Phrase | Tests | À savoir |
| --- | --- | --- |
| 100 % vaut les 5 % d'avant, 50 % la moitié, 0 % le silence | `client-core/src/audio/music/volume.rs` `the_scale_goes_from_silence_to_the_background` ; `client-core/src/audio/worker/tests/music.rs` `the_music_is_played_in_stereo_at_its_own_volume_and_cut_when_deafened` ; `client-core/src/app/runtime/tests/music.rs` `the_music_of_the_channel_is_heard` | 0, 1, 50 et 100 % |
| Départ à 50 %, gardé d'un lancement à l'autre ; l'ancien réglage n'est pas repris | `client-core/src/audio/music/volume.rs` `my_volume_starts_at_half_and_is_bounded` ; `client-core/src/app/audio_prefs/tests.rs` `the_playback_volumes_are_kept_after_a_relaunch`, `a_music_volume_from_before_starts_again_at_half` ; `client-core/src/app/model/tests/playback/card.rs` `the_volume_is_set_on_the_card` | |
| Seule, la musique n'atteint jamais le limiteur | `client-core/src/audio/playback/tests.rs` `the_loudest_music_alone_never_reaches_the_limiter` | Au niveau maximal et 40 % au-dessus, avec un son pur, pas un vrai morceau |
| Baissée une seule fois par la parole prioritaire, puis le volume revient | `client-core/src/audio/worker/tests/duck/music.rs` `the_music_is_lowered_once_and_the_priority_speaker_is_not`, `my_volume_of_the_music_still_applies` ; `client-core/src/audio/music/tests.rs` `a_priority_speaker_lowers_the_music_once` | |
| Le volume d'une vidéo n'est jamais changé | `client-core/src/app/model/tests/playback/sound.rs` `nothing_of_disvoice_changes_the_volume_of_a_video`, `the_volume_of_the_music_goes_to_the_audio_chain_alone`, `the_volume_chosen_in_the_player_is_kept` ; `client-core/src/app/playback/sound.rs` `a_volume_changed_in_the_player_is_kept_and_left_alone` | Avec un lecteur simulé |
| Lecteur, cas par cas : ouverture, geste, casque coupé, son coupé dans YouTube, publicité, page muette | `client-core/src/app/playback/sound.rs` `the_volume_kept_is_given_once_at_the_opening`, `a_volume_changed_in_the_player_is_kept_and_left_alone`, `a_muted_headset_mutes_the_player_and_no_choice_is_made_of_it`, `a_sound_muted_in_the_player_stays_so`, `an_advertisement_says_nothing_of_the_choice`, `a_page_that_says_nothing_changes_nothing` | Inchangés depuis la `0.14.0-beta.2` |
| À 50 %, on comprend quelqu'un qui parle | Aucun | **À l'oreille seulement** (T247.1 à T247.3) |

**F565 : journal des refus de YouTube**

| Phrase | Tests | À savoir |
| --- | --- | --- |
| La phrase connue, en avertissement, en erreur, ou avant un arrêt pour durée ; rien d'autre du texte reçu | `music/tests/refusal_logs.rs` `a_refusal_is_written_with_its_known_words_only` ; `music/src/ytdlp/reason/tests.rs` `phrases_are_those_of_youtube`, `the_refusal_of_the_error_is_the_one_kept` | Lien, identifiant, adresse, conseil sur les cookies et texte cherché. **Renforcé par T251** pour ce dernier |
| Une seule fois par attente ; cinq refus simultanés, une ligne | `music/tests/refusal_logs.rs` `five_refusals_at_the_same_time_write_one_line` ; `music/src/ytdlp/gate/rule.rs` `simultaneous_refusals_count_once` | |
| Attente d'avant le démarrage annoncée comme telle, avec le temps restant ; finie, elle ne l'est pas (#29) | `music/tests/refusal_logs.rs` `a_wait_from_before_the_restart_is_said_as_such` ; `music/tests/program.rs` `a_wait_from_the_previous_start_is_said_as_such` ; `music/src/ytdlp/gate/tests.rs` `minutes_are_rounded_up` | Le second lance le vrai programme |
| Conseil sur le réseau : pas au premier refus, mais au deuxième de suite | `music/tests/refusal_logs.rs` `the_advice_comes_with_the_second_refusal` ; `music/src/ytdlp/gate/rule.rs` `youtube_goes_on_refusing_from_the_second_refusal`, `a_wait_known_from_the_previous_start_counts` | |
| Recherche réussie, puis refus à 29 minutes avec, à 31 sans | `music/tests/refusal_logs.rs` `the_advice_comes_when_youtube_refuses_again_soon` ; `music/src/ytdlp/gate/rule.rs` `a_refusal_soon_after_a_wait_goes_on` | |
| La durée des attentes ne change pas | `music/src/ytdlp/gate/rule.rs` `the_waits_follow_each_other` | |

Tous ces tests parlent à un faux `yt-dlp`. Aucun vrai refus n'a été vu avec ce journal (T246.1, T246.2).

**F566 : guide quand YouTube refuse**

Pas de test, comme prévu. Relu par T251 phrase par phrase : [MUSIC.md](../MUSIC.md#quand-youtube-refuse) contient les lignes à changer dans chaque cas, le moyen de vérifier, l'isolement réduit, le retour en arrière, l'effacement d'une attente et l'aveu qu'on ne sait pas pourquoi ce réseau aide. Les messages cités sont ceux du code. **Personne n'a suivi ce guide**, et les boutons de Portainer sont nommés sans avoir été vérifiés (T250.1 à T250.4).

**F567 : lignes des files**

| Phrase | Tests | À savoir |
| --- | --- | --- |
| Toute la largeur, bouton entier au bord droit, titre court ou le plus long permis | `client/src/views/queue/tests.rs` `the_button_is_at_the_right_edge` | Vraies lignes mises en page par gpui, à deux largeurs, avec des lettres toutes de même largeur |
| Bouton pour qui en a le droit ; atteint avec Tab, déclenché par Entrée | `client-core/src/app/model/tests/playback/queue.rs` `the_queue_lists_what_waits_and_removes_mine` ; `client/src/views/queue/tests.rs` `the_button_takes_the_keyboard_and_the_click` | |
| Cadre visible au clavier ; « Retirer » au survol | `client/src/views/tests/playback.rs` `the_banner_and_the_queue_are_reached_by_tab` | **Plus faible** : le cadre est lu dans le code, pas dessiné. Le texte au survol n'a pas de test (T248.1) |
| Pas de pictogramme devant les titres | `client/src/views/tests/playback.rs` `the_titles_of_a_queue_have_no_pictogram` | Lit le code |
| Le titre trop long défile sous la souris, jamais sans elle | `client-core/src/app/title_scroll.rs` `it_waits_slides_stops_and_starts_again`, `nothing_slides_without_the_pointer`, `a_title_that_fits_stays_still` ; `client/src/views/queue/tests.rs` `a_long_title_slides_under_the_pointer`, `nothing_is_drawn_again_when_nothing_slides`, `a_title_stops_when_the_pointer_leaves_the_window` | |
| Rien ne défile pendant qu'on glisse une ligne | `client-core/src/app/title_scroll.rs` `nothing_slides_during_a_drag` ; `client/src/views/queue/tests.rs` `nothing_slides_while_a_row_is_dragged` | |
| Moins d'animations : pas de défilement, une bulle ; aucune autre ligne n'en a | `client-core/src/app/title_scroll.rs` `fewer_animations_stop_it_at_once` ; `client/src/views/queue/tests.rs` `fewer_animations_stop_the_title`, `only_a_cut_title_that_cannot_slide_has_a_tooltip` ; `client-core/src/app/model/tests/playback/queue_orders.rs` `the_queue_says_which_animations_the_system_asks_for` | |
| Titre en arabe | `client/src/views/widgets/sliding_line.rs` `the_start_of_a_title_is_where_it_is_read_from` | Le côté de départ seulement ; l'aspect reste à voir (T248.2) |

### Ce qui ne devait pas changer

Ces tests existaient dans la `0.14.0-beta.2`, sauf mention contraire, et passent encore.

| Exigence | Tests | Touché depuis |
| --- | --- | --- |
| F564 attente de 10 puis 30 minutes | `music/tests/refusal.rs` `nothing_is_asked_during_the_wait`, `what_waits_for_a_place_does_not_leave_after_a_refusal`, `five_refusals_at_the_same_time_are_one`, `one_request_goes_first_after_the_wait`, `a_restart_does_not_end_the_wait`, `a_download_in_progress_goes_on` ; `music/src/ytdlp/gate/rule.rs` `the_waits_follow_each_other` ; `server/src/playback/channels/tests/chain.rs` `refusals_lose_no_piece` | La règle porte en plus la phrase et le conseil ; les durées sont les mêmes |
| F527 le bot et sa carte | `client-core/src/app/model/tests/playback/card.rs` `everyone_reads_the_card_and_who_controls_acts`, `the_card_says_what_the_music_does`, `the_card_says_what_holds_the_music_back` ; `client-core/src/app/model/tests/playback/card_place.rs` `it_opens_near_the_click_and_closes`, `while_watching_it_opens_beside_the_player` ; `client/src/views/tests/playback.rs` `the_card_of_the_music_draws_what_it_is_given` | Le nom du réglage du volume |
| F562 boutons et ordre des files | `server/src/playback/channels/tests/order.rs` `an_admin_changes_the_order`, `a_member_does_not_change_the_order`, `a_move_that_makes_no_sense_changes_nothing` ; `client-core/src/app/model/tests/playback/queue_orders.rs` `the_buttons_depend_on_the_role`, `a_row_goes_from_one_end_to_the_other_in_one_gesture`, `the_queue_changes_during_the_gesture` ; `client/src/views/queue/tests.rs` `nothing_slides_while_a_row_is_dragged` | Le dessin des lignes ; le dernier test, nouveau, dépose une ligne sur une autre |
| **F531** rien vers YouTube sans accord | `client-core/src/app/model/tests/playback/opening.rs` `nothing_is_opened_without_the_agreement`, `no_window_goes_round_the_agreement`, `the_agreement_taken_back_closes_the_player` ; `client-core/src/app/model/tests/playback/watch.rs` `the_first_watch_says_what_youtube_learns`, `every_way_out_of_the_agreement_loads_nothing` ; `client/src/views/tests/outbound.rs` `no_image_comes_from_an_address` | L'adresse de la page de confidentialité, renommée |
| **F533** jamais de lecture cachée | `client-core/src/app/video_plan/player.rs` `the_player_never_plays_unseen`, `it_plays_only_with_everything_right`, `apart_only_its_own_window_counts` ; `client-core/src/app/model/tests/playback/visibility.rs` `each_overlay_that_reaches_the_player_hides_it` ; `client-core/tests/f533_overlays.rs` `all_that_opens_over_a_page_is_known_to_the_rule`, `a_tooltip_is_only_text` | Une bulle de plus déclarée, celle d'un titre coupé ; ce n'est que du texte |
| **F548** la voix n'y perd rien | `client-cli/tests/loadtest.rs` `the_music_takes_nothing_from_the_voice` ; `client-core/src/audio/worker/tests/music.rs` `the_music_changes_nothing_to_the_voices` | Le niveau attendu de la musique dans le second. La mesure de 10 minutes n'a pas été refaite |
| Pastille du Dock et de la barre des tâches | `client-core/src/desktop/badge.rs` `the_badge_counts_then_dots_then_hides` ; `client-core/src/app/desktop/tests.rs` `the_badge_comes_from_the_unreads` ; `client-core/src/app/model/tests/direct/counts.rs` `the_app_badge_counts_an_unread_direct_message` ; `client-core/src/app/runtime/tests/desktop_icon.rs` `the_badge_and_the_menu_follow_the_engine` ; `platform/src/tray/badge.rs` `the_badge_writes_its_label`, `every_label_character_has_a_glyph` | Son dessin a changé de fichier. La pose sur le vrai Dock et la vraie barre des tâches n'a pas de test |

### Choix de la 0.14.0-beta.3 à valider

X146 à X163, les plus visibles d'abord. X154 est déjà tranché. Détail dans [decisions.md](decisions.md#v114--choix-pris-en-préparant-la-0140-beta3-à-valider-par-bastien).

**À regarder en premier**

- **X146** : Les quatre cercles : grand disque vert (je parle), anneau vert fin (je ne parle pas), anneau orange épais (micro coupé), petit disque rouge (son coupé).
- **X147** : Sous macOS, hors vocal, le logo prend la couleur de la barre des menus. Son point n'est plus corail.
- **X162** : Sous Windows, fenêtre cachée près de l'horloge, plus rien de permanent ne signale les non-lus.
- **X150** : Tout le monde repart à 50 % : l'ancien réglage ne veut plus dire la même chose.
- **X154** : Tranché le 29/12/2026 : le 5 % d'avant est le maximum. Monter le curseur peut couvrir les voix, c'est le choix de chacun.

**Files**

- **X152** : L'icône pour retirer est une croix. La corbeille reste pour supprimer un message.
- **X151** : Le pictogramme part aussi devant la vidéo en cours, en haut de sa file. La carte du bot garde son disque.
- **X153** : Le titre attend 1 seconde, défile à 40 points par seconde, s'arrête 1,5 seconde à la fin, puis recommence.
- **X155** : Une ligne n'a de bulle que si son titre est coupé et que le système demande moins d'animations.
- **X159** : Le titre de la vidéo en cours garde sa bulle et ne défile pas.
- **X160** : Le titre défile aussi quand la souris est sur la croix ou le numéro. Un titre arabe part de la droite.
- **X161** : La bulle d'une ligne ne donne que le titre, sans « · Musique ».

**Journal du programme de musique**

- **X148** : « Le refus continue » vaut aussi quand YouTube a répondu entre-temps, si le nouveau refus arrive moins de 30 minutes après l'attente.
- **X149** : Le journal donne la phrase connue, pas le texte exact reçu.
- **X156** : Plusieurs phrases de refus à la fois : celle de la dernière erreur, sinon celle du dernier avertissement.
- **X157** : Attente finie avant un redémarrage, puis refus sans réponse entre-temps : le conseil est donné. À 30 minutes pile, il ne l'est pas.

**Client, peu visible**

- **X163** : Sous Windows, si l'icône de l'exe manque, le logo dessiné est gris.
- **X158** : La fréquence de la sortie est écrite dans le journal du client à chaque ouverture du haut-parleur, même pour un son d'interface hors vocal.

### Limites connues de la 0.14.0-beta.3

**Pas encore vu ni entendu**

- Le niveau de la musique n'a pas été écouté. Rien ne garantit qu'elle ne couvre personne : Disvoice ne met aucune voix à niveau.
- Le grésillement à 100 % a une cause plausible, le limiteur, désormais écartée. Elle n'a jamais été prouvée. Une sortie qui n'est pas à 48 kHz abîme toujours un peu les aigus (T247.3).
- L'icône et les lignes des files n'ont pas été regardées. À 125 % sous Windows, l'icône de Disvoice peut être floue.
- Le coût d'un titre qui défile n'est pas mesuré : chaque pas redessine la fenêtre, 30 fois par seconde au plus (T248.4).

**Musique**

- Le réseau de la machine aide sans empêcher tout refus : YouTube a refusé une fois avec lui, après environ deux heures. On ne sait pas pourquoi il aide.
- Après une réponse de YouTube puis un redémarrage, le programme oublie la fin de la dernière attente. Le conseil peut alors venir un refus plus tard.
- Une vidéo qui n'a son son qu'en AAC ne se joue pas en musique.
- Le premier son et la recherche dépassent leur cible sur le NAS. La charge n'y est pas mesurée.

**Interface**

- Sous macOS, un titre ne défile pas si la fenêtre de Disvoice n'est pas active.
- Si l'Explorateur de Windows refuse une mise à jour de l'icône, l'image reste fausse jusqu'au changement suivant. Déjà le cas avant.
- L'ordre d'une file ne se change pas au clavier.

**Plus anciennes, toujours là**

- **Après environ 90 arrivées dans un même canal, ceux qui y sont restés n'entendent plus les nouveaux venus.**
- Le partage sous Windows 10 (#18) et l'arrêt d'« Avancée » (#19) attendent le testeur.
- Les autres limites de la [`0.14.0-beta.2`](#limites-connues-de-la-0140-beta2) sur la vidéo, la voix sur haut-parleurs et la sélection du texte ne changent pas.
- Un client `0.14.0-beta.2` ouvre une page de confidentialité qui n'existe plus : elle a changé de nom. La `0.14.0-beta.3` ouvre la bonne.

### Essais de la 0.14.0-beta.3

Aucun n'est fait. Les 18 essais T246.1 à T250.4 sont dans [manual-tests.md](manual-tests.md#nouveautés-de-la-0140-beta3), avec ceux qui restent de la `0.14.0-beta.2`. T251 n'en ajoute pas.

### Vérifié par la CI seulement, 0.14.0-beta.3

- L'icône sous Windows : pose, changement d'échelle, libération. CI verte sur la [PR 32](https://github.com/smbpunt/disvoice/pull/32) de T249, Windows, Linux et macOS.
- Le programme de musique sous Linux et les images Docker.

T251 n'a pas de CI à elle : la sienne est à lire après la fusion.

### Test renforcé par T251

`music/tests/refusal_logs.rs`, `a_refusal_is_written_with_its_known_words_only` : le faux `yt-dlp` ne répétait jamais le texte cherché, comme le vrai peut le faire. Le test ne voyait donc que le texte écrit par le programme lui-même. Le faux le répète maintenant, dans l'avertissement et dans l'erreur. Mutation : le journal écrit aussi les mots simples de l'erreur reçue. Le test tombe, le fichier a été remis. L'ancien serait tombé aussi, sur le mot « cookies ».

### Résultats de T251

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | aucune différence |
| Les trois `cargo clippy` de [WORKFLOW.md](../WORKFLOW.md#à-savoir), workspace compris | aucun avertissement sur notre code |
| `cargo-nextest` sur `disvoice-music`, `-client-core`, `-client`, `-platform`, `-server` et `-client-cli` | 6 019 réussis, 0 échec, 4 ignorés |
| `cargo test -p disvoice-client-core --test f156_style --test f187_texts` | 22 réussis, 0 échec |
| `cargo check --workspace`, puis lecture de `Cargo.lock` | seules les 11 versions du projet ont changé |
| Script de vérification des tests cités (plus haut), qui reconnaît maintenant `#[gpui::test]` | 804 citations, 682 couples fichier et test distincts, tous trouvés |
| Liens et ancres de toute la documentation | tous bons, hors deux exemples de syntaxe dans les pages V1.5 |

Le passage complet du workspace n'a pas été fait par T251 : c'est l'orchestrateur qui le lance.
