# Disvoice V1.6 — Recette

Partie V1.6 de [ACCEPTANCE.md](../ACCEPTANCE.md).

## Recette V1.6

Passe T88, le 14/12/2026 sur macOS 27.2.1 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `5281787`, plus le passage de version (`0.6.0-beta.1`), puis `main` fusionné dedans par le chef d'orchestre une fois `1b6f21c` arrivé (correctif du client, plus bas « CI »). Les écarts trouvés par la relecture ont ensuite été corrigés dans la même tâche, à la demande du chef d'orchestre (complément de T88, plus bas « Écarts corrigés par T88 ») ; rien d'autre n'a changé dans le code hors des numéros de version. Le client graphique n'a pas été lancé : tout ce qui demande un écran, un clic, une oreille ou Windows est dans [v1.6/manual-tests.md](manual-tests.md), cité par son numéro. Aucun essai à la main n'est fait.

### Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité (vérifié par `grep` sur chaque paire fichier / nom au passage de T88). Chemins relatifs à `crates/`. « Modèle » = `client-core/src/app/model/tests/` ; « moteur » = `client-core/src/app/runtime/tests/` (client complet contre un vrai serveur) ; `server/tests/` = vrai serveur sur des ports libres. Tous ces tests ont réussi au passage de T88 (« Résultats » plus bas).

| Exigence | Tests | À la main (non fait) |
| --- | --- | --- |
| F229 fichiers en HTTPS sur le port du WebSocket, même certificat, aucun port ajouté | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical`, `malformed_requests_are_refused` ; `server/src/net/http/target.rs` `the_file_routes_are_read`, `unknown_paths_and_methods_are_refused` ; `server/src/net/http/response.rs` `a_file_is_never_displayed` ; `client-core/src/files/transfer/http_tests.rs` `a_certificate_other_than_the_pinned_one_is_refused`. « Aucun port ajouté » : pas de test automatique (relu : un seul `TcpListener` et un seul `UdpSocket` dans `server/src/server.rs`) | T78.1, T78.2 |
| F230 jeton par session, mort avec elle, jamais dans une adresse | `server/tests/protocol_v6.rs` `welcome_carries_a_token_and_the_defaults` ; `server/tests/files_transfer.rs` `a_request_needs_the_token_of_an_open_session` ; `server/tests/files_stalls.rs` `moderation_revokes_the_token`, `a_closed_session_cuts_its_stuck_download` ; `server/src/net/http/target.rs` `only_a_bearer_token_is_read` ; `client-core/src/files/transfer/mod.rs` `paths_carry_identifiers_only` ; `protocol/src/types/token.rs` `debug_hides_the_secret` ; moteur `transfer_stops.rs` `a_refused_token_stops_every_transfer_and_sends_nothing_more` | — |
| F231 disque et SQLite, aucune image décodée, aucun site contacté | `server/src/files/disk.rs` `a_committed_content_is_stored_under_its_hash` ; `server/src/files/store/tests.rs` `contents_leave_with_their_last_reference_on_both_stores` ; `server/src/files/lifecycle/tests.rs` `reconcile_sorts_orphans_and_missing_contents` ; `server/tests/files_lifecycle.rs` `a_restart_erases_what_nothing_references` ; `server/src/files/signature.rs` `only_the_two_gif_signatures_are_gifs`, `the_head_is_gathered_across_chunks` ; `server/src/files/receive.rs` `a_gif_is_recognized_by_its_six_first_bytes`. « Aucune image décodée, aucun site contacté » : pas de test automatique (relu : ni `image` ni client HTTP dans les dépendances du serveur, hors `dev-dependencies`) | — |
| F232 un fichier suit les droits de son message ; illisible = inconnu | `server/tests/files_rights.rs` `a_file_is_read_like_its_message`, `a_guest_does_not_read_the_reserved_files`, `history_carries_the_files` ; `server/tests/files_transfer.rs` `an_unknown_file_is_not_found` ; `server/src/rights/files.rs` `a_file_is_readable_like_its_message` ; `server/src/files/store/tests.rs` `a_file_is_read_like_its_message_on_both_stores` | — |
| F233 envoi vérifié avant puis pendant ; non joint en 10 min ou session fermée = effacé | `server/src/files/store/tests.rs` `begin_checks_right_then_size_then_count_on_both_stores` ; `server/tests/files_transfer.rs` `a_body_must_match_the_announced_size` ; `server/src/files/receive.rs` `one_byte_more_or_less_is_refused` ; `server/tests/files_lifecycle.rs` `ten_uploads_wait_at_most`, `an_abandoned_upload_is_erased_after_ten_minutes`, `an_expired_upload_is_refused_before_the_sweep`, `the_uploads_of_a_closed_session_are_erased`, `cancelling_cuts_the_transfer_in_progress` ; `server/tests/files_messages.rs` `an_upload_belongs_to_its_session_and_channel` ; `server/tests/storage_quotas.rs` `the_total_quota_counts_pending_uploads` | — |
| F234 tout type, 5 fichiers, 10 Mo réglable, vide refusé, textes | `server/tests/files_messages.rs` `five_files_are_accepted_six_refused` ; `server/tests/files_transfer.rs` `the_maximum_size_is_10_mib` ; `server/tests/storage_quotas.rs` `the_maximum_size_is_set_by_an_admin` ; `server/src/files/quota.rs` `the_default_size_is_10_mib` ; `protocol/src/types/tests_v6.rs` `size_bounds` ; `protocol/src/messages/tests_v6/reads.rs` `attachment_limits_hold_on_a_frame` ; modèle `attach.rs` `a_sixth_file_is_refused_with_the_spec_text`, `sizes_are_checked_against_the_server_limit` ; `client-core/src/state/draft_files_tests.rs` `an_empty_file_is_refused` ; `client-core/src/files/attach_tests.rs` `empty_and_missing_files` | — |
| F235 « Joindre », glisser-déposer, collage d'une image ; fichiers joints au-dessus de la saisie, propres au canal | modèle `attach.rs` `files_are_prepared_outside_the_model_then_shown`, `files_stay_with_their_channel_and_can_be_removed`, `the_same_path_is_attached_once`, `the_files_of_a_deleted_channel_are_forgotten` ; moteur `attach.rs` `a_photo_is_prepared_and_shown_in_the_composer` ; moteur `transfers.rs` `a_dropped_folder_is_refused` ; `client-core/src/files/attach_tests.rs` `the_same_pasted_bytes_have_the_same_key`. Sélecteur du système, vrai dépôt, vrai collage : pas de test automatique. Miniature au-dessus de la saisie : dessinée par le cache d'images depuis T88 (`client/src/views/composer_files.rs`), rendu sans test | T81.1, T81.2, T81.3, T88.1 |
| F236 réglage « Fichiers » par canal, « tout le monde » par défaut, admin seul, à chaud, « Joindre » et onglet GIF absents | `server/tests/files_messages.rs` `the_file_setting_of_a_channel_is_enforced`, `the_file_setting_changes_live` ; `server/src/rights/files.rs` `the_file_setting_decides_by_role` ; `server/src/storage/migrations/tests_0009.rs` `existing_channels_accept_files_from_everyone` ; `server/src/config/engine_tests/roundtrip.rs` `round_trip_keeps_every_kind_of_value` ; `server/tests/gifs_send.rs` `a_sent_gif_follows_the_file_right` ; modèle `transfers.rs` `attach_is_offered_only_where_i_may_send_files`, `the_files_setting_of_a_channel_goes_to_the_server` ; modèle `attach.rs` `files_are_refused_where_the_channel_does_not_allow_me` ; modèle `gifs/mod.rs` `gif_tab_is_absent_where_i_may_not_send_files` ; moteur `transfers.rs` `a_refusal_of_the_server_is_said_with_its_reason` | T81.7, T84.3 |
| F237 fichiers puis message, progression, « Annuler », échec rendu, saisie libre | modèle `transfers.rs` `enter_sends_the_files_then_posts_the_message_with_them`, `a_failed_send_gives_back_its_text_and_files_and_cancels_its_uploads`, `cancel_gives_the_draft_back_and_a_late_grant_is_cancelled`, `a_file_still_being_prepared_holds_the_send` ; modèle `outbox.rs` `the_message_is_posted_once_every_file_is_sent_in_order`, `a_send_being_posted_can_no_longer_be_cancelled` ; moteur `transfers.rs` `cancel_during_the_upload_gives_the_draft_back`, `a_server_cut_during_the_upload_gives_the_draft_back`, `one_then_five_files_are_sent_then_downloaded` ; moteur `transfer_driver.rs` `a_refused_begin_upload_says_its_reason` ; `client-core/src/app/view/transfers.rs` `the_bar_stays_between_zero_and_one_thousand` | T81.4, T81.5 |
| F238 retirer un fichier en modifiant, pas en ajouter ; effacé du disque ; dernier fichier sans texte refusé | `server/tests/files_messages.rs` `files_are_removed_by_editing` ; `server/src/chat/attachments.rs` `only_files_of_the_message_are_removed`, `a_message_never_ends_without_text_nor_file` ; `server/tests/storage_edges.rs` `a_shared_content_stays_for_the_other_message` ; `protocol/src/messages/tests_v6/reads.rs` `edit_message_needs_its_body_field` ; modèle `transfers.rs` `a_file_is_removed_by_editing_and_the_last_one_refusal_is_said` ; modèle `attach.rs` `no_file_is_added_while_editing_a_message` | T81.8 |
| F239 images reconnues par leur début ; orientation, métadonnées retirées, 2 560 px, miniature ; GIF tel quel ; image illisible = fichier | `client-core/src/files/picture_tests.rs` `images_are_recognised_by_their_first_bytes`, `a_jpeg_loses_its_exif_and_gps_metadata`, `the_eight_orientations_are_applied`, `an_image_of_2560_px_is_kept_and_one_of_2561_is_reduced`, `a_gif_gets_the_thumbnail_of_its_first_frame`, `an_unreadable_image_is_a_plain_file` ; `client-core/src/files/picture_meta_tests.rs` `a_png_loses_its_text_exif_and_colour_profile`, `a_webp_loses_its_exif_and_xmp` ; `client-core/src/files/attach_tests.rs` `a_gif_is_sent_byte_for_byte`, `an_image_is_known_by_its_bytes_not_its_name` ; moteur `pictures.rs` `a_prepared_image_arrives_without_its_metadata` ; `server/tests/files_transfer.rs` `an_image_needs_its_thumbnail` | T79.1 à T79.3 |
| F240 miniature de 400 px, place réservée, chargée près de la zone visible | modèle `pictures.rs` `a_thumbnail_reserves_a_bounded_box_and_other_files_are_cards`, `thumbnails_near_the_visible_zone_are_fetched_once` ; `client-core/src/files/display/layout.rs` `a_large_picture_fits_in_400_proportions_kept`, `a_small_picture_is_not_enlarged`, `the_box_is_bounded_whatever_is_announced` ; `client-core/src/files/thumbnails_tests.rs` `a_thumbnail_near_the_visible_zone_is_fetched_once` ; `client-core/src/files/thumbnail.rs` `fit_keeps_proportions_and_never_enlarges`. Rangée qui passe à la ligne, fil qui ne saute pas : rendu | T83.1, T83.9 |
| F241 GIF figés dans le fil, animés au survol et dans la visionneuse (repli tranché le 11/12) ; image en grand dans la visionneuse seulement | modèle `picture_motion.rs` `one_gif_is_animated_under_the_pointer`, `a_large_gif_stays_still_in_the_thread`, `a_gif_scrolled_away_stops`, `the_viewer_opened_on_a_hovered_gif_owns_its_fetch` ; `client-core/src/files/display/gif_tests.rs` `frames_come_one_at_a_time_and_the_loop_starts_again`, `a_gif_plays_in_the_thread_only_within_its_bounds`. Vrai survol : rendu | T83.2, T75.2, T75.5 |
| F242 visionneuse : flèches, Échap, clic à côté, « Enregistrer sous » | modèle `pictures.rs` `the_viewer_follows_the_images_of_the_message_in_order`, `save_as_downloads_the_image_shown_to_the_chosen_path` ; modèle `viewer_keys.rs` `a_window_over_the_viewer_takes_esc_and_the_arrows_first` ; modèle `save_as_place.rs` `save_as_answered_in_another_channel_saves_the_picture`, `save_as_answered_on_another_server_saves_the_picture_of_the_first` ; `client-core/src/files/display/layout.rs` `the_viewer_fits_and_centres_a_picture` ; `client-core/src/files/transfer/replace.rs` `an_existing_file_is_replaced`, `a_short_save_keeps_the_former_file`. Clic à côté, boîte du système : pas de test automatique | T83.3 à T83.5, T83.10 |
| F243 carte, « Télécharger », dossier choisi, nom numéroté, progression, jamais hors du dossier, jamais ouvert | modèle `transfers.rs` `download_goes_to_the_chosen_folder_once_at_a_time` ; `client-core/src/files/transfer/save.rs` `a_taken_name_gets_a_number`, `a_received_path_stays_in_the_folder`, `a_missing_folder_is_refused_and_not_created`, `a_long_download_stops_at_its_size_and_leaves_nothing` ; `client-core/src/files/name.rs` `a_path_never_leaves_the_folder`, `a_name_taken_three_times_gets_the_number_3` ; moteur `transfers.rs` `downloads_never_overwrite` ; `client-core/src/files/transfer/http_tests.rs` `a_content_length_other_than_the_attachment_is_refused_before_writing`. « N'ouvre jamais un fichier » : pas de test automatique (relu : aucun appel qui ouvre un fichier dans `client` et `client-core`) | T81.6, T83.1 |
| F244 mémoire du client, images hors vue rendues | Pas de test automatique de la mémoire ; mesures de T83 plus bas. Logique de libération : `client-core/src/files/display/retention_tests.rs` `an_entry_no_frame_asks_for_leaves_after_one_frame`, `everything_leaves_when_nothing_is_asked_for` ; `client-core/src/files/thumbnails_tests.rs` `the_budget_evicts_the_oldest_not_shown`, `another_thread_forgets_the_thumbnails` ; `client-core/src/files/display/playback.rs` `frames_without_a_draw_are_not_kept` ; `client-core/src/files/display/still.rs` `a_picture_beyond_its_use_is_refused` ; modèle `gifs/pictures.rs` `only_the_thumbnails_near_the_visible_zone_are_kept` | T83.6, T83.11, T75.1, T75.3, T79.2, T84.5 |
| F245 nom de fichier cherché comme un mot ; résultat qui montre ce nom | `server/tests/files_rights.rs` `files_are_found_by_name` ; `server/src/chat/attachments.rs` `the_search_sees_the_text_then_the_file_names` ; modèle `picture_excerpts.rs` `a_result_without_text_names_its_first_file`, `a_result_found_by_a_file_name_shows_that_name`, `a_result_found_by_its_text_names_no_file` | T83.8, T88.2 |
| F246 canal sans mise en forme : images et fichiers affichés | modèle `pictures.rs` `a_channel_without_formatting_still_shows_its_pictures` | T83.8 |
| F247 fichier retiré par nettoyage ou rétention : disparaît sans marque ; message sans texte supprimé | `server/tests/storage_cleanup.rs` `files_of_a_channel_leave_and_their_messages_stay`, `a_single_file_edits_then_deletes_its_message` ; `server/tests/storage_retention.rs` `history_reset_only_to_readers` ; `server/src/cleanup/plan/tests.rs` `the_files_of_a_channel_leave_and_their_messages_stay`, `files_and_messages_kept_for_different_delays` ; modèle `pictures.rs` `a_file_removed_by_an_edit_disappears_and_closes_the_viewer`, `history_reset_reloads_the_displayed_thread` ; `client-core/src/files/thumbnails_tests.rs` `a_removed_file_leaves` | T83.7 |
| F248 banque propre au serveur, rien d'extérieur | `server/src/gifs/tests.rs` `most_sent_first_on_the_test_source`, `most_sent_first_on_the_library`, `unknown_and_removed_gifs_are_not_found_on_the_library` (trait `GifSource`, deux implémentations) ; `server/tests/gifs_library.rs` `the_gif_routes_serve_the_library` ; moteur `gifs.rs` `thumbnails_and_whole_gifs_come_from_the_server`. « Aucun site extérieur » : vrai par construction, sans test | T82.1, T84.1 |
| F249 entrée automatique : canal ouvert, nom sans extension, une fois, pas de retour seul | `server/tests/gifs_intake.rs` `a_gif_from_an_open_channel_enters_once`, `only_a_real_gif_enters`, `a_removed_gif_comes_back_by_import_only` ; `server/tests/gifs_edges.rs` `only_open_sends_count_once_per_message` ; `server/src/gifs/intake/tests.rs` `a_gif_is_named_after_its_file_without_the_extension`, `only_open_channels_feed_an_enabled_library`, `one_entry_per_content_in_sqlite` ; `server/src/rights/gifs.rs` `only_channels_open_to_all_feed_the_library` | T82.1 |
| F250 onglet « GIF » : plus envoyés, recherche, pages, clic = message à part (en réponse), droit du canal, banque vide | `server/tests/gifs_intake.rs` `the_most_sent_come_first` ; `server/tests/gifs_library.rs` `the_library_is_read_by_pages` ; `server/tests/gifs_send.rs` `a_sent_gif_is_an_ordinary_file`, `a_sent_gif_follows_the_file_right` ; `server/src/gifs/tests.rs` `search_is_folded_and_by_word_start_on_the_library`, `sixty_gifs_in_three_pages_on_the_library`, `pages_survive_changes_on_the_library` ; modèle `gifs/send.rs` `a_click_sends_the_gif_as_a_reply`, `a_refused_send_is_said_and_keeps_the_strip` ; modèle `gifs/mod.rs` `a_too_short_search_asks_nothing`, `a_refused_page_can_be_retried`, `the_connected_status_after_the_welcome_keeps_the_picker` ; moteur `gifs.rs` `pages_search_and_send_as_a_reply` ; `client-core/src/i18n/gifs.rs` `spec_texts_are_kept_word_for_word`. « Le brouillon ne bouge pas » : sans test | T84.1, T84.2 |
| F251 gestion par un admin : import multiple, renommer, retirer, faux GIF refusé, membre refusé | `server/tests/gifs_intake.rs` `an_import_takes_a_whole_gif_from_an_admin` ; `server/tests/gifs_library.rs` `a_member_does_not_manage_the_library` ; `server/tests/gifs_send.rs` `a_removed_gif_stays_in_its_messages` ; `server/src/rights/gifs.rs` `only_admins_manage_the_library` ; `server/src/gifs/rules.rs` `an_import_is_checked_right_first_then_state_then_format` ; modèle `gifs/admin.rs` `rename_checks_the_name_then_reloads`, `each_imported_file_goes_its_own_way` ; moteur `gifs.rs` `three_imports_one_false_then_rename_and_remove` ; `client-core/src/i18n/gifs.rs` `a_false_gif_says_why` | T82.2, T84.4 |
| F252 banque désactivable (client et fichier) : onglet absent, rien n'entre, contenu gardé | `server/tests/gifs_library.rs` `a_disabled_library_keeps_its_content` ; `server/tests/gifs_storage.rs` `the_library_state_lives_in_the_configuration` ; `server/src/chat/store/tests/gifs.rs` `disabled_or_removed_wins_in_sqlite` ; `server/src/config/engine_tests/gifs.rs` `the_library_state_is_read_and_rendered`, `a_library_change_is_described_and_patched` ; modèle `gifs/mod.rs` `gif_tab_is_absent_when_the_library_is_disabled` ; modèle `gifs/admin.rs` `a_disabled_library_empties_the_admin_tab`. Bascule envoyée depuis le client : sans test. « Un admin peut encore en retirer » : impossible sans lister (à trancher, X2) | T84.3, T84.4 |
| F253 banque dans le quota total et la vue du stockage, hors quota des membres, hors rétention et nettoyages | `server/tests/gifs_storage.rs` `the_library_counts_in_the_total_quota`, `the_library_counts_for_no_member`, `the_library_outlives_the_messages_it_came_from` ; `server/src/files/quota.rs` `a_stored_file_counts_for_the_member_only` ; modèle `storage.rs` `figures_are_shown_with_the_limits`. Banque épargnée par un nettoyage de l'onglet « Stockage » : sans test direct | T85.1 |
| F254 le client ne voit qu'un nom, une miniature et un identifiant opaque | `server/tests/gifs_edges.rs` `a_gif_id_reveals_nothing`, `a_forged_cursor_is_malformed` ; `protocol/src/types/tests_v6.rs` `gif_id_and_cursor_alphabet_and_lengths` ; `server/src/gifs/cursor.rs` `a_cursor_resumes_its_own_listing_only`, `unreadable_cursors_resume_nothing` ; `protocol/src/messages/tests_v6/shapes.rs` `gif_requests_shapes` | T84.1 |
| F255 onglet « Stockage » : tailles, quotas, par canal, 20 plus gros, « Actualiser » | `server/tests/storage_cleanup.rs` `the_storage_report` ; `server/tests/gifs_storage.rs` `the_library_counts_in_the_total_quota` ; modèle `storage.rs` `figures_are_shown_with_the_limits`, `answers_are_tied_to_their_request` ; moteur `storage.rs` `figures_read_then_cleanup_cancelled_then_confirmed` ; `client-core/src/i18n/storage_tests.rs` `quotas_and_disk_read_plainly`. Usage par membre : non fait (le protocole ne le donne pas, T85) | T85.1 |
| F256 quatre nettoyages, aperçu puis confirmation, messages gardés, membre refusé | `server/tests/storage_cleanup.rs` `files_of_a_channel_leave_and_their_messages_stay`, `a_single_file_edits_then_deletes_its_message`, `files_older_than_n_days`, `refusals` ; `server/src/cleanup/plan/tests.rs` `emptying_a_channel_takes_everything_of_it`, `files_older_than_n_days_on_the_whole_server`, `a_single_file` ; modèle `storage_cleanup.rs` `a_cleanup_is_shown_then_confirmed`, `a_cancelled_cleanup_sends_nothing` ; modèle `storage_stale.rs` `a_preview_outdated_by_a_new_file_is_asked_again`, `a_renewed_preview_is_not_confirmed_by_a_double_click` ; `client-core/src/i18n/storage_tests.rs` `amounts_read_like_the_specification` ; moteur `storage_settings.rs` `a_channel_is_emptied` | T85.2, T85.3 |
| F257 sauvegarde avant de vider un canal, changement vu sans relancer | `server/tests/storage_cleanup.rs` `emptying_a_channel_saves_the_database_first` ; `server/src/cleanup/store/tests.rs` `a_failed_backup_removes_nothing_on_both_stores`, `unread_counts_that_change_on_both_stores` ; modèle `pictures.rs` `history_reset_reloads_the_displayed_thread` | T83.7, T85.2 |
| F258 rétention par canal : démarrage puis toutes les heures, épinglés épargnés, aperçu, suppression par le fichier | `server/tests/storage_retention.rs` `retention_of_seven_days`, `shortened_retention_in_the_configuration` ; `server/tests/storage_edges.rs` `the_startup_pass_removes_what_aged_while_stopped` ; `server/src/cleanup/plan/tests.rs` `the_retention_spares_pinned_messages` ; `server/src/cleanup/store/tests.rs` `retention_spares_pinned_messages_on_both_stores`, `retention_by_pages_on_both_stores` ; `server/src/config/engine_tests/plan.rs` `a_shortened_retention_that_removes_is_a_deletion` ; `server/src/storage/migrations/tests_0010.rs` `existing_channels_keep_everything_forever` ; modèle `storage_settings.rs` `a_shorter_retention_is_shown_first`, `a_longer_or_same_retention_is_applied_at_once`, `a_retention_preview_follows_the_choice_and_the_pins` ; moteur `storage_settings.rs` `a_shorter_retention_is_shown_then_applied`. Passe horaire sur un serveur longtemps allumé : sans test | T80.2, T80.3, T85.4 |
| F259 quotas : taille de 1 Mo à 1 Go, total, par membre, admins hors quota par membre, textes des refus | `server/tests/storage_quotas.rs` `the_total_quota_counts_pending_uploads`, `the_member_quota_spares_admins`, `two_uploads_at_once_under_a_quota_for_one`, `the_maximum_size_is_set_by_an_admin` ; `server/tests/storage_edges.rs` `the_total_quota_counts_received_bytes_and_thumbnails`, `a_quota_beyond_the_database_is_refused` ; `server/src/files/quota.rs` `quotas_refuse_one_byte_too_many` ; `protocol/src/types/tests_v6.rs` `size_bounds` (taille de 1 Mo à 1 Go), `storage_value_bounds` (quotas) ; `server/src/config/engine_tests/roundtrip.rs` `storage_and_retention_round_trip` ; modèle `storage_limits.rs` `limits_wait_for_the_current_ones`, `limits_are_checked_then_sent` ; moteur `storage_settings.rs` `limits_are_set_then_read_back` ; `client-core/src/i18n/files/transfer.rs` `a_refusal_says_its_reason`, `a_quota_refusal_keeps_the_specification_words` (textes de F259 mot pour mot) | T85.5, T88.3 |
| F260 alerte à 80 % (quota ou disque), admins seuls, lien, ligne de journal, levée | `server/tests/storage_retention.rs` `alert_at_eighty_percent` ; `server/src/files/quota.rs` `the_alert_starts_at_80_percent` ; `server/src/files/alert.rs` `a_late_reading_is_ignored` ; `protocol/src/types/tests_v6.rs` `near_limit_needs_a_share_at_the_threshold` ; `server/src/rights/storage.rs` `only_admins_see_the_alert` ; modèle `storage_limits.rs` `the_alert_banner_is_for_admins_only`, `the_alert_banner_follows_its_server` ; `client-core/src/i18n/storage_tests.rs` `the_alert_keeps_the_specification_words`. Ligne de journal, vrai disque : sans test | T80.1, T85.6 |
| F261 le bot lit le nom des fichiers, ne télécharge ni n'envoie rien | `bot/src/conversation.rs` `files_are_read_by_their_name` ; `bot/src/run/tests.rs` `files_of_a_heard_message_enter_the_context`, `a_file_name_never_confirms`. « Ni téléchargement ni envoi » : étape de CI « No file transfer in the MCP and the bot ». Vrai LLM : sans test | T86.1 |
| F262 MCP et bot : réglages V1.6 par la configuration, trois outils, `allow_deletions`, confirmation du bot (2 minutes) | `mcp/tests/storage.rs` `cleanup_is_planned_refused_then_done`, `storage_tools_refuse_a_non_admin_identity`, `storage_settings_go_through_the_configuration` ; `client-core/src/admin_tools/storage_tests.rs` `cleanup_plan_says_what_would_leave`, `cleanup_needs_explicit_permission`, `a_file_cleanup_names_the_file` ; `client-core/src/admin_tools/spec.rs` `configuration_tools_name_the_storage_settings` ; `bot/tests/confirmation.rs` `cleanup_is_applied_only_after_confirmation` ; `bot/tests/storage.rs` `emptying_a_channel_is_confirmed_once_despite_new_messages`, `the_bot_empties_its_own_channel_at_once` ; `bot/src/confirm/tests.rs` `allowed_cleanup_needs_a_confirmation`, `a_changed_file_count_is_refused`, `expired_channel_cleanup_must_be_asked_again` ; `bot/src/config/tests.rs` `minimal_file_takes_the_defaults` (2 minutes). Nettoyage de vrais fichiers par le bot : sans test | T86.2 à T86.4 |
| F263 boutons du partage regardé : icônes seules quand la place manque | `client-core/src/app/buttons_fit.rs` `labels_are_kept_when_they_fit_beside_the_title`, `the_threshold_is_half_a_pixel_under_the_sum`, `the_title_keeps_its_room`, `an_unknown_width_gives_icons`. Rendu et infobulles : sans test | T87.1, T87.2 |
| F264 Windows : boutons de fenêtre 46 × 32 au coin, « fermer » rouge | `client/src/theme/title_bar.rs` `each_drawing_measures_10_px_inside_its_button`, `close_turns_red_on_hover` (lancés sur le Mac). Placement (`client/src/views/window_controls.rs`, Windows seulement) : compilé par la CI seulement | T87.3 à T87.5 |
| F265 Windows : « Plein écran » et Échap | Logique commune : modèle `share_window.rs` `fullscreen_from_the_call_view_returns_to_it`, `fullscreen_from_the_window_returns_to_it` ; modèle `share_back.rs` `leaving_the_fullscreen_shows_the_call_view`. Correctif Windows (`client/src/views/viewer_window.rs`) : compilé par la CI seulement ; cause de RS7 non trouvée | T87.6 à T87.8 |
| F30 (étendue) texte, fichiers ou les deux | `protocol/src/types/tests_v6.rs` `message_content_needs_text_or_a_file`, `attachment_ids_are_bounded_and_unique` ; `protocol/src/messages/tests_v6/reads.rs` `message_without_text_nor_file_is_refused` ; `protocol/src/types/text.rs` `message_body_counts_characters_not_bytes` ; `server/tests/files_messages.rs` `five_files_are_accepted_six_refused` | — |
| F33, F34 (étendues) retirer des fichiers en modifiant ; suppression = fichiers effacés | `server/tests/files_messages.rs` `files_are_removed_by_editing`, `deleting_a_message_erases_its_files` ; modèle `transfers.rs` `a_file_is_removed_by_editing_and_the_last_one_refusal_is_said`. Un admin qui supprime le message d'un autre, avec ses fichiers : sans test dédié | T81.8 |
| F61 (étendue) dossier de téléchargement dans les réglages | modèle `transfers.rs` `download_goes_to_the_chosen_folder_once_at_a_time` ; `client-core/src/app/interface_prefs.rs` `choices_survive_a_restart`. Boîte « Choisir… » : sans test | T81.6 |
| F76 (étendue) fichier de configuration : fichiers, rétention, quotas, banque | `server/src/layout/plan/tests.rs` `the_file_setting_is_saved_on_the_channel`, `the_retention_is_saved_on_the_channel` ; `server/src/config/engine_tests/roundtrip.rs` `storage_and_retention_round_trip` ; `server/src/config/engine_tests/patch.rs` `storage_and_retention_are_written` ; `server/src/config/engine_tests/plan.rs` `storage_limits_are_planned` ; `server/src/config/engine_tests/gifs.rs` `the_library_state_is_read_and_rendered` ; `server/tests/storage_retention.rs` `shortened_retention_in_the_configuration` ; `server/tests/gifs_storage.rs` `the_library_state_lives_in_the_configuration` | T80.3 |
| F83, F84 (étendues) canal supprimé sans ses fichiers ; sauvegarde de la base seule | `server/tests/files_messages.rs` `deleting_a_channel_erases_its_files` (depuis le client) ; `server/tests/mirror.rs` `a_removed_channel_is_deleted_after_a_backup` ; `server/tests/storage_cleanup.rs` `emptying_a_channel_saves_the_database_first`. Canal retiré du fichier qui efface ses fichiers, et « la sauvegarde ne copie pas les fichiers » : sans test direct (même chemin `view::publish_layout` ; sauvegarde par `VACUUM INTO`) | — |
| F87 à F90, F93 (étendues) outils de stockage du MCP et du bot | `mcp/tests/stdio.rs` `serve_speaks_mcp_over_stdio` ; `mcp/tests/storage.rs` `cleanup_is_planned_refused_then_done` ; `client-core/src/admin_tools/storage_tests.rs` `storage_is_told_in_clear_words`, `storage_tools_refuse_a_non_admin`, `member_names_are_quoted_data`, `previews_carry_no_instruction_for_the_llm` ; `client-core/src/admin_tools/spec.rs` `names_round_trip_and_are_unique`, `cleanup_schemas_bound_the_days` ; `bot/tests/confirmation.rs` `cleanup_is_applied_only_after_confirmation` | T86.2 à T86.4 |
| F96 (étendue) le bot lit un fichier par son nom | `bot/src/conversation.rs` `files_are_read_by_their_name` ; `bot/src/run/tests.rs` `files_of_a_heard_message_enter_the_context` ; `bot/tests/storage.rs` `an_emptied_channel_leaves_the_context` | T86.1 |
| F193 (étendue) extrait d'un message sans texte = nom de son premier fichier | modèle `picture_excerpts.rs` `a_message_without_text_is_quoted_by_its_first_file`, `a_pin_without_text_names_its_first_file`, `a_result_without_text_names_its_first_file`, `a_mention_without_text_names_its_first_file` ; `client-core/src/app/view/excerpt.rs` `a_message_without_text_names_its_first_file` ; `server/tests/files_rights.rs` `history_carries_the_files` | T83.8 |
| F200 (étendue) canal sans mise en forme : images et fichiers | voir F246 | T83.8 |
| F203 (étendue) second onglet « GIF » | modèle `gifs/mod.rs` `gif_tab_is_absent_when_the_library_is_disabled`, `gif_tab_is_absent_where_i_may_not_send_files` ; modèle `gifs/pictures.rs` `the_gif_tab_stops_the_gif_of_the_thread`, `closing_the_tab_lets_everything_go` ; moteur `gifs.rs` `pages_search_and_send_as_a_reply`. Rendu : sans test | T84.1, T84.3 |
| F221 (étendue) nom de fichier cherché comme un mot | voir F245 | — |
| Rôles V1.6 | `server/src/rights/files.rs` `the_file_setting_decides_by_role`, `a_file_is_readable_like_its_message` ; `server/tests/files_messages.rs` `the_file_setting_of_a_channel_is_enforced`, `files_are_removed_by_editing`, `the_file_setting_changes_live` ; `server/tests/gifs_send.rs` `a_sent_gif_follows_the_file_right` ; `server/tests/files_rights.rs` `a_guest_does_not_read_the_reserved_files` ; `server/tests/storage_cleanup.rs` `refusals` ; `server/tests/gifs_library.rs` `a_member_does_not_manage_the_library` ; `server/src/rights/gifs.rs` `only_admins_manage_the_library` ; `server/src/rights/tests.rs` `roles_table` ; `server/tests/storage_quotas.rs` `the_member_quota_spares_admins` ; `server/src/rights/storage.rs` `only_members_are_bound_by_the_member_quota` | T81.7, T84.4, T85.5 |

Toutes les exigences F229 à F265 et les exigences étendues ont au moins un test automatique de leur logique, sauf F244 (mémoire), qui n'a que des mesures sur un banc. Sans test automatique, en plus du rendu : « aucun port ajouté » (F229) et « aucune image décodée, aucun site contacté » (F231, F248), vrais par construction et relus ; « le client n'ouvre jamais un fichier » (F243), relu ; « le brouillon ne bouge pas » après un GIF (F250) ; la bascule de la banque envoyée depuis le client (F252) ; la banque épargnée par un nettoyage de l'onglet (F253) ; la ligne de journal de l'alerte (F260) ; un admin qui supprime le message d'un autre avec ses fichiers (F34) ; un canal retiré du fichier qui efface ses fichiers (F83) ; tout le comportement propre à Windows (F264, F265) ; un vrai LLM (F261, F262).

### Messages du protocole 6 → test d'intégration

Tous contre un vrai serveur (`server/tests/`), plus les tests de forme JSON de `crates/protocol`. Messages et champs ajoutés ou modifiés par la version 6.

Requêtes du client :

| Message / champ | Tests |
| --- | --- |
| `auth` (version 6) | `server/tests/protocol_v6.rs` `a_version_5_client_is_refused` ; `protocol/src/messages/tests_v6.rs` `version_is_six` |
| `begin_upload` (cible `channel`) | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical`, `an_image_needs_its_thumbnail` ; `server/tests/files_messages.rs` `the_file_setting_of_a_channel_is_enforced` ; `protocol/src/messages/tests_v6/shapes.rs` `begin_upload_shapes` |
| `begin_upload` (cible `gif_library`) | `server/tests/gifs_intake.rs` `an_import_takes_a_whole_gif_from_an_admin` ; `server/tests/gifs_library.rs` `a_member_does_not_manage_the_library`, `a_disabled_library_keeps_its_content` |
| `cancel_upload` | `server/tests/files_lifecycle.rs` `cancelling_cuts_the_transfer_in_progress` ; `protocol/src/messages/tests_v6/shapes.rs` `begin_upload_shapes` |
| `send_message.attachments`, `body` à `null` | `server/tests/files_messages.rs` `five_files_are_accepted_six_refused`, `an_upload_belongs_to_its_session_and_channel`, `the_file_setting_changes_live` ; `protocol/src/messages/tests_v6/shapes.rs` `message_requests_shapes` ; `protocol/src/messages/tests_v6/reads.rs` `attachment_limits_hold_on_a_frame`, `message_without_text_nor_file_is_refused` |
| `edit_message.remove_attachments`, `body` à `null` | `server/tests/files_messages.rs` `files_are_removed_by_editing` ; `protocol/src/messages/tests_v6/reads.rs` `edit_message_needs_its_body_field` |
| `fetch_gifs` | `server/tests/gifs_library.rs` `the_library_is_read_by_pages` ; `server/tests/gifs_edges.rs` `the_page_follows_its_ack`, `a_forged_cursor_is_malformed` ; `protocol/src/messages/tests_v6/shapes.rs` `gif_requests_shapes` |
| `send_gif` | `server/tests/gifs_send.rs` `a_sent_gif_is_an_ordinary_file`, `a_sent_gif_follows_the_file_right` |
| `import_gif` | `server/tests/gifs_intake.rs` `an_import_takes_a_whole_gif_from_an_admin`, `a_removed_gif_comes_back_by_import_only` |
| `rename_gif` | `server/tests/gifs_library.rs` `a_member_does_not_manage_the_library`, `a_disabled_library_keeps_its_content` ; `protocol/src/messages/tests_v6/reads.rs` `gif_settings_read_shapes` |
| `remove_gif` | `server/tests/gifs_library.rs` `the_gif_routes_serve_the_library` ; `server/tests/gifs_send.rs` `a_removed_gif_stays_in_its_messages` |
| `set_channel_files` | `server/tests/files_messages.rs` `the_file_setting_changes_live` ; `protocol/src/messages/tests_v6/shapes.rs` `settings_shapes` |
| `set_channel_retention` | `server/tests/storage_retention.rs` `retention_of_seven_days`, `history_reset_only_to_readers` ; `server/tests/storage_cleanup.rs` `refusals` |
| `set_storage_limits` | `server/tests/storage_quotas.rs` `the_maximum_size_is_set_by_an_admin` ; `server/tests/storage_edges.rs` `a_quota_beyond_the_database_is_refused` |
| `set_gif_library` | `server/tests/gifs_library.rs` `the_gif_routes_serve_the_library`, `a_disabled_library_keeps_its_content` |
| `fetch_storage` | `server/tests/storage_cleanup.rs` `the_storage_report` ; `server/tests/gifs_storage.rs` `the_library_counts_in_the_total_quota` |
| `plan_cleanup`, `apply_cleanup` | `server/tests/storage_cleanup.rs` `files_of_a_channel_leave_and_their_messages_stay`, `a_single_file_edits_then_deletes_its_message`, `files_older_than_n_days`, `emptying_a_channel_saves_the_database_first`, `refusals` ; `protocol/src/messages/tests_v6/reads.rs` `cleanup_target_shapes`, `retention_target_is_only_for_plan_cleanup` |
| Types ajoutés (`FileName`, tailles, `GifId`, `GifCursor`, `GifName`, `UploadSpec`) | `protocol/src/types/tests_v6.rs` `file_name_bounds`, `file_name_refuses_misleading_characters`, `size_bounds`, `gif_name_bounds`, `upload_spec_thumbnail_iff_image`, `bounds_hold_on_deserialization` |

Messages du serveur et routes HTTP :

| Message / champ | Tests |
| --- | --- |
| `welcome.file_token`, `ServerSnapshot.file_limits`, `.gif_library`, `.storage_alert`, champs de `ChannelInfo` | `server/tests/protocol_v6.rs` `welcome_carries_a_token_and_the_defaults` ; `protocol/src/messages/tests_v6.rs` `version_five_shapes_are_refused` ; `protocol/src/types/token.rs` `encodes_in_43_base64url_characters` |
| `ChatMessage.attachments` (`message_created`, `message_edited`) | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical` ; `server/tests/files_messages.rs` `files_are_removed_by_editing` ; `protocol/src/messages/tests_v6/shapes.rs` `chat_message_and_reply_shapes` |
| `attachments` dans `history`, `pins`, `search_results` | `server/tests/files_rights.rs` `history_carries_the_files`, `pins_carry_the_files`, `files_are_found_by_name` |
| `Reply.attachment`, `Reply.body` à `null` | `server/tests/files_rights.rs` `history_carries_the_files` ; `protocol/src/messages/tests_v6/shapes.rs` `chat_message_and_reply_shapes` |
| `upload_ready` | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical` ; `protocol/src/messages/tests_v6/shapes.rs` `server_messages_shapes` |
| `gifs` | `server/tests/gifs_library.rs` `the_library_is_read_by_pages` ; `server/tests/gifs_edges.rs` `the_page_follows_its_ack` ; `protocol/src/messages/tests_v6.rs` `largest_v6_frames_fit` |
| `file_limits_changed` | `server/tests/storage_quotas.rs` `the_maximum_size_is_set_by_an_admin` |
| `gif_library_changed` | `server/tests/gifs_library.rs` `a_disabled_library_keeps_its_content` ; `server/tests/gifs_storage.rs` `the_library_state_lives_in_the_configuration` |
| `storage` | `server/tests/storage_cleanup.rs` `the_storage_report` ; `protocol/src/messages/tests_v6.rs` `largest_v6_frames_fit` |
| `cleanup_plan`, `cleanup_applied` | `server/tests/storage_cleanup.rs` `files_of_a_channel_leave_and_their_messages_stay`, `files_older_than_n_days` |
| `history_reset` | `server/tests/storage_cleanup.rs` `emptying_a_channel_saves_the_database_first` ; `server/tests/storage_retention.rs` `history_reset_only_to_readers` |
| `message_edited`, `message_deleted`, `view_refreshed` après un nettoyage | `server/tests/storage_cleanup.rs` `a_single_file_edits_then_deletes_its_message`, `emptying_a_channel_saves_the_database_first` ; `server/tests/storage_retention.rs` `retention_of_seven_days` |
| `storage_alert` | `server/tests/storage_retention.rs` `alert_at_eighty_percent` ; `protocol/src/types/tests_v6.rs` `near_limit_needs_a_share_at_the_threshold` |
| `PUT /uploads/<id>`, `/thumbnail` | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical`, `an_image_needs_its_thumbnail` ; `server/tests/storage_edges.rs` `the_total_quota_counts_received_bytes_and_thumbnails` |
| `GET /files/<id>`, `/thumbnail` (en-têtes de réponse compris) | `server/tests/files_transfer.rs` `a_sent_file_downloads_identical`, `an_image_needs_its_thumbnail` ; `server/tests/files_rights.rs` `a_file_is_read_like_its_message` |
| `GET /gifs/<id>`, `/thumbnail` | `server/tests/gifs_library.rs` `the_gif_routes_serve_the_library` ; `server/tests/gifs_storage.rs` `the_library_outlives_the_messages_it_came_from` |

Codes d'erreur et refus :

| Code / cas | Tests |
| --- | --- |
| `files_not_allowed` | `server/tests/files_messages.rs` `the_file_setting_of_a_channel_is_enforced` ; `server/tests/gifs_send.rs` `a_sent_gif_follows_the_file_right` ; `protocol/src/messages/tests_v6/shapes.rs` `error_codes_shapes` |
| `file_too_large` | `server/tests/files_transfer.rs` `the_maximum_size_is_10_mib` ; `server/tests/storage_quotas.rs` `the_maximum_size_is_set_by_an_admin` |
| `storage_quota_reached` (`server`, `member`) | `server/tests/storage_quotas.rs` `the_total_quota_counts_pending_uploads`, `two_uploads_at_once_under_a_quota_for_one`, `the_member_quota_spares_admins` ; `server/tests/gifs_send.rs` `a_sent_gif_is_refused_by_a_total_quota_already_passed`, `a_sent_gif_counts_for_the_member_quota` |
| `too_many_uploads` | `server/tests/files_lifecycle.rs` `ten_uploads_wait_at_most` |
| `unknown_upload` | `server/tests/files_messages.rs` `an_upload_belongs_to_its_session_and_channel` ; `server/tests/files_lifecycle.rs` `an_expired_upload_is_refused_before_the_sweep` |
| `upload_incomplete` | `server/tests/files_transfer.rs` `an_image_needs_its_thumbnail` ; `server/tests/gifs_intake.rs` `an_import_takes_a_whole_gif_from_an_admin` |
| `gif_library_disabled` | `server/tests/gifs_library.rs` `a_disabled_library_keeps_its_content` ; `server/tests/gifs_storage.rs` `the_library_state_lives_in_the_configuration` |
| `not_a_gif` | `server/tests/gifs_intake.rs` `an_import_takes_a_whole_gif_from_an_admin` |
| `forbidden` (réglages, stockage, banque, fichier d'un autre) | `server/tests/storage_cleanup.rs` `refusals` ; `server/tests/gifs_library.rs` `a_member_does_not_manage_the_library` ; `server/tests/files_messages.rs` `files_are_removed_by_editing`, `the_file_setting_changes_live` |
| `deletions_not_allowed` | `server/tests/storage_cleanup.rs` `refusals` ; `server/tests/storage_retention.rs` `shortened_retention_in_the_configuration` |
| `not_found` (nettoyage, GIF, fichier d'un autre message), `invalid_state` (message laissé vide) | `server/tests/storage_cleanup.rs` `a_single_file_edits_then_deletes_its_message` ; `server/tests/gifs_send.rs` `a_sent_gif_follows_the_file_right` ; `server/tests/files_messages.rs` `files_are_removed_by_editing` |
| `malformed_message` (6 fichiers, curseur forgé, quota trop grand) | `server/tests/files_messages.rs` `five_files_are_accepted_six_refused` ; `server/tests/gifs_edges.rs` `a_forged_cursor_is_malformed` ; `server/tests/storage_edges.rs` `a_quota_beyond_the_database_is_refused` |
| HTTP `400`, `405`, `411`, `431` | `server/tests/files_transfer.rs` `malformed_requests_are_refused` |
| HTTP `401` | `server/tests/files_transfer.rs` `a_request_needs_the_token_of_an_open_session` ; `server/tests/files_stalls.rs` `moderation_revokes_the_token` |
| HTTP `404` | `server/tests/files_transfer.rs` `an_unknown_file_is_not_found` ; `server/tests/files_rights.rs` `a_guest_does_not_read_the_reserved_files` ; `server/tests/gifs_library.rs` `the_gif_routes_serve_the_library` |
| HTTP `409`, `413` | `server/tests/files_transfer.rs` `a_body_must_match_the_announced_size` |
| HTTP `429`, `503` | `server/tests/files_access.rs` `refused_tokens_block_the_address`, `four_transfers_at_once_per_session` |
| Délai de 30 s (corps muet, téléchargement non lu) | `server/tests/files_transfer.rs` `a_silent_body_is_cut` ; `server/tests/files_stalls.rs` `a_download_without_progress_is_cut` |

Chaque requête, chaque message et chaque code nouveau a au moins un test contre un vrai serveur. Restent sans test contre un vrai serveur : `plan_cleanup` et `apply_cleanup` avec la cible `retention` (tests de forme seulement) ; les refus `forbidden`, `gif_library_disabled` et `unknown_upload` propres à `import_gif` ; `begin_upload` vers un canal inconnu ou par un invité ; `set_channel_files` sur un canal inconnu ; `keep_files` et `keep_messages` à une autre valeur que le défaut dans un `layout_changed` ; `gif_library` à `disabled` dans un `welcome` ; le `request_id` de `storage`, `cleanup_plan` et `cleanup_applied` ; la part `disk` de l'alerte ; en HTTP, la miniature d'un envoi qui n'est pas une image (`404`), le délai de 10 s sur l'en-tête, le `431` dû à plus de 32 en-têtes, `Range` ignoré.

### Mesures

Seule l'image Docker est mesurée par T88. Les autres chiffres sont ceux des tâches, repris de [decisions.md](decisions.md), [history.md](history.md) et `docs/v1.6/measurements-t83/`, non refaits.

**T75 — prototype de mémoire des images** (10/12/2026, Apple M3 Pro, fenêtre de 1440 × 900, allocateur du système, critères tranchés par Bastien le 11/12) :

| Essai | Mesuré | Critère | Tenu |
| --- | --- | --- | --- |
| (a) Fil de 200 miniatures, notre cache, 400 px | pic +25 à +33 Mo au-dessus du témoin ; retour RSS +8,2 à +12,4 Mo ; p95 10,06 à 10,19 ms ; 0 miniature manquante | pic < 66 Mo, retour < 20 Mo, p95 < 16,7 ms | oui |
| (b) Visionneuse ouverte 20 fois | +1,6 Mo de la 2ᵉ à la 20ᵉ ouverture | < 5 Mo | oui |
| (c) GIF figés 400 × 300 | pic 211,3 à 212,9 Mo (témoin 183 à 196) ; sortis de la vue : RSS +11,9 à +13,5 Mo | retour < 20 Mo | oui |
| (c) Un GIF animé au survol, décodé image par image | RSS +19,9 / +20,6 / +21,6 Mo | retour < 20 Mo | au ras du seuil (remesuré par T83) |

**T76 — prototype HTTP sur le port du WebSocket** (10/12/2026, machine chargée, piste A `hyper` retenue) : 1 000 connexions WebSocket et 1 000 requêtes HTTP mêlées sans échec ; 100 Mio envoyés puis téléchargés, SHA-256 identique ; envoi 273 à 531 Mo/s, téléchargement 959 à 1 774 Mo/s ; mémoire ajoutée pendant 5 envois de 100 Mio : +1,5 à +1,7 Mio ; aller-retour WebSocket p95 pendant ces envois 0,46 à 0,51 ms ; annulation 5,1 à 8,9 ms ; refus `431`, `411`, `413`, délais de 30 s et 10 s tenus. Binaire macOS +331 Ko. Image Docker non mesurée par T76.

**T83 — série 3** (14/12/2026, vrai client en release, feature `measure`, écran à 144 Hz, fenêtre de 900 × 860 au lieu de 1440 × 900, images servies depuis la mémoire ; fichiers bruts dans `docs/v1.6/measurements-t83/series-3/`) :

| Mesure | Trois essais | Médiane (historique) | Seuil | Tenu |
| --- | --- | --- | --- | --- |
| Pic du fil de 200 images / témoin sans image | 144,7 / 145,8 / 144,5 Mo contre 130,2 / 129,3 / 129,1 Mo | +14,9 Mo (médiane des fichiers recalculée par T88 : 144,7 − 129,3 = +15,4 Mo) | < 66 Mo | oui |
| Retour 3 s après avoir quitté le fil | +13,5 / +14,5 / +13,3 Mo | +13,5 Mo | < 20 Mo | oui |
| Visionneuse, croissance de la 2ᵉ à la 20ᵉ ouverture | +1,0 / +0,1 / +1,2 Mo (pic 166,0 à 167,6 Mo) | +1,0 Mo | < 5 Mo | oui |
| GIF survolé, retour 1 s après la sortie | +3,0 / +2,2 / +2,2 Mo | +2,2 Mo | < 20 Mo | oui |
| p95 entre deux dessins pendant le défilement | 7,52 / 8,96 / 7,71 ms | 7,71 ms | < 16,7 ms | oui |

Ces chiffres datent d'avant le second renvoi de T83 et n'ont pas été refaits. Le panneau de mesure est devenu la fenêtre active dans 7 des 20 essais (incident noté dans l'historique) : 5 essais écartés et refaits une fois (`gif-1`, `gif-2`, `viewer-3`, `witness-2`, `witness-3`, fichiers `-discarded.txt`) ; 2 des reprises (`gif-1`, `viewer-3`) sont aussi devenues actives et ont été gardées telles quelles, une seule reprise étant permise (`conditions.txt`).

**Non mesuré** :

- « aucune miniature absente » : le banc n'a regardé que 2 images sur 200, à l'arrêt, servies depuis la mémoire (essai T83.9) ;
- la mémoire de l'onglet GIF, sélecteur et administration (T84 : aucune fenêtre ouverte ; essai T84.5) ;
- la mémoire absolue du client sous 150 Mo : la visionneuse culmine à 166–168 Mo (noté T83, critères jugés sur la croissance) ; la préparation d'une très grande image peut décoder jusqu'à 256 Mio (T79, essai T79.2) ;
- Windows, un écran à l'échelle 1, un vrai réseau (T75.1 à T75.6, T78.1) ;
- la mémoire du vrai serveur pendant des envois de fichiers (cibles de `SPEC.md` : moins de 32 Mo ajoutés pendant 5 envois de 100 Mo à la fois, moins de 256 Mo au total) : seul le prototype T76 l'a mesurée (+1,5 à +1,7 Mio), pas le serveur livré (essai T88.4).

**Image Docker du serveur** (T88, `docker build` du `Dockerfile` de la racine, puis `docker image inspect --format '{{.Size}}'`, image supprimée ensuite, rien poussé) :

| Mesure | Cible | Avant | V1.6 (T88) | Tenu |
| --- | --- | --- | --- | --- |
| Image Docker du serveur | < 50 Mo | 18 704 328 octets (V1.5, T70) | **20 055 119 octets (20,1 Mo)**, `linux/arm64`, binaire qui répond `disvoice-server 0.6.0-beta.1` | oui |

L'image est construite sur le Mac (arm64) ; l'image publiée par la CI est x86_64, non mesurée ici. L'essai T76.1 reste dans la liste, avec ce chiffre.

Test de charge audio, recherche sur un million de messages, mémoire du serveur : **non repassés** par T88 (le vocal, la recherche et la vidéo ne changent pas en V1.6 ; chiffres de la recette V1.5).

### Essais à la main

Aucun essai à la main n'est fait : ni par T88, ni par les tâches T74 à T87. Ils sont tous dans [v1.6/manual-tests.md](manual-tests.md), rangés par tâche (T74.1 à T88.3), avec à la fin les « Choix à valider (V1.6) » ; la liste vivante est [MANUAL-TESTS.md](../MANUAL-TESTS.md), section 11 bis.

### Relecture de la spec contre le code

Chaque puce de `docs/v1.6/spec.md` § 1 à § 7, relue contre `crates/server`, `crates/protocol`, `crates/client-core`, `crates/client`, `crates/bot` et `crates/mcp`. « Noté » : l'écart est déjà dans [decisions.md](decisions.md).

§ 1. Transport et stockage :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| HTTPS sur le port du WebSocket ; 1 TCP + 1 UDP | fait | `server/src/net/http/mod.rs` (même connexion TLS, aiguillage par requête) ; un seul `TcpListener::bind` et un seul `UdpSocket::bind` dans `server/src/server.rs` |
| Jeton de la session WebSocket, jamais dans l'adresse | fait | `server/src/net/http/target.rs` ne lit que `Authorization: Bearer` (`only_a_bearer_token_is_read`) ; jeton mort avec la session (`a_request_needs_the_token_of_an_open_session`) |
| Fichiers sur le disque, informations dans SQLite | fait autrement (noté, « stockage par contenu ») | `server/src/files/disk.rs` : un fichier par SHA-256, partagé par les messages et la banque |
| Un fichier suit les droits de son message ; aucun lien hors du client | fait | `server/src/rights/files.rs` `can_read_file` reprend la règle de lecture d'un message ; `server/tests/files_rights.rs` |
| Le serveur vérifie taille, nombre, droits, quotas | fait | `server/src/files/quota.rs`, `rights/files.rs` ; `five_files_are_accepted_six_refused`, `a_body_must_match_the_announced_size` |
| Le serveur ne décode jamais une image | fait | pas de crate `image` dans les dépendances du serveur ; `server/src/files/signature.rs` lit 6 octets |

§ 2. Envoyer un fichier :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| « Joindre », glisser-déposer, collage d'une capture | fait | `client/src/views/composer_files.rs` (`pick_files` à sélection multiple, `on_drop`, `on_paste` qui ne prend qu'une image) |
| Un fichier copié ne se colle pas | tranché par Bastien le 11/12 | seule l'image collée reste |
| Tout type accepté ; 5 fichiers, texte possible ; 10 Mo par défaut réglable | fait | `MAX_ATTACHMENTS`, `DEFAULT_MAX_FILE_BYTES` ; formulaire des limites dans `client/src/views/admin_storage.rs` ; `max_file_mb` dans le fichier |
| Images : métadonnées retirées, 2 560 px, miniature ; GIF tels quels | fait | `client-core/src/files/picture.rs`, `thumbnail.rs` ; tests de F239 |
| Réglage « Fichiers » par canal, client et fichier | fait | `rights/files.rs` `authorize_files` ; `client-core/src/app/view/admin.rs` ; `server/src/config/parse.rs` |
| Retirer une pièce jointe en modifiant, pas en ajouter ; effacée du disque tout de suite | fait (contenu partagé gardé, noté) | `server/src/chat/mod.rs` `edit` et `delete` puis `files/lifecycle.rs` `collect` ; `deleting_a_message_erases_its_files` |

§ 3. Afficher et télécharger :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| Miniature d'environ 400 px | fait | `client-core/src/files/display/layout.rs` (boîte de 400) |
| Les GIF s'animent | fait autrement (repli tranché par Bastien, T75) | figés dans le fil, animés après 180 ms de survol et dans la visionneuse ; GIF de plus de 512 × 512 figé dans le fil (noté T83) |
| Image en grand seulement dans la visionneuse | fait | le fil ne demande que `/thumbnail` (un GIF survolé est chargé en entier, conséquence du repli) |
| Visionneuse : « Enregistrer sous », flèches, Échap, pas de zoom | fait | `client/src/views/image_viewer.rs` (aucun zoom) ; `viewer_keys.rs`, `save_as_place.rs` |
| Carte : nom, taille, « Télécharger » | fait | `client/src/views/attachments.rs` |
| Dossier Téléchargements, réglage d'un autre dossier | fait (défaut `~/Downloads`, noté T81) | `client-core/src/app/model/transfers/downloads.rs` ; `client/src/views/appearance.rs` |
| Le client n'ouvre jamais un fichier | fait | aucun appel qui ouvre un fichier dans `client` et `client-core` ; le seul « ouvrir » du client (`client/src/views/about.rs`) ouvre le dossier de données et date d'avant |
| Mémoire sous 150 Mo, prototype | fait, avec réserves (noté T75, T83, T84) | critères tranchés tenus par T83 ; visionneuse à 166–168 Mo en absolu ; onglet GIF non mesuré |
| Recherche par nom de fichier | fait (affichage du nom corrigé par T88) | `server/src/chat/attachments.rs` ; `client-core/src/app/view/excerpt.rs` `result_parts` |
| Canal sans mise en forme : images affichées | fait | `a_channel_without_formatting_still_shows_its_pictures` |

§ 4. Banque de GIF :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| Banque propre au serveur, rien d'extérieur | fait | aucun client HTTP dans le serveur (`reqwest` ne sert qu'au LLM du bot) ; aucune banque publique dans le code |
| Remplie seule depuis un canal ouvert, une fois, rien d'un canal réservé | fait (GIF envoyé comme simple fichier : n'entre pas, noté T82) | `server/src/gifs/intake.rs`, `rights/gifs.rs` ; `server/tests/gifs_intake.rs` |
| Import multiple, renommer, retirer ; retiré reste dans les messages | fait (« Retirer » sans confirmation, noté T84) | `client/src/views/admin_gifs.rs`, `server/src/gifs/requests.rs` ; `a_removed_gif_stays_in_its_messages` |
| Onglet « GIF » : plus envoyés, recherche par nom sans extension, clic = pièce jointe, droit du canal | fait | `client-core/src/app/view/gifs.rs`, `server/src/gifs/catalog.rs`, `chat::send_gif` |
| Quota total et vue du stockage, pas le quota des membres, pas la rétention | fait (contournement possible : à trancher, X1) | `gif_library_bytes` ; `server/tests/gifs_storage.rs` |
| Réglage qui la désactive : onglet absent, rien n'entre | fait (admin qui ne peut plus lister : à trancher, X2) | `client-core/src/app/model/gifs/mod.rs` `tab_allowed` ; `intake.rs` `feeds` |
| Trait « source de GIF », deux implémentations, ni droits ni quotas ni SQLite côté appelant | fait | `server/src/gifs/source.rs`, `library.rs`, `test_source.rs` ; `catalog.rs` ne connaît que le trait |
| `GifId` opaque, jamais un `FileId` ; curseur opaque ; client qui n'affiche que nom et miniature | fait (curseur lisible, noté T82) | `protocol/src/types/gifs.rs` ; `a_gif_id_reveals_nothing` |
| Pas de banque externe, de clé, de réglage, de mode « lien » | fait | rien trouvé |

§ 5. Stockage côté admin :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| Onglet « Stockage » : base, fichiers, disque, par canal, plus gros | fait (usage par membre non affiché, noté T85 « non fait ») | `client/src/views/admin_storage.rs`, `client-core/src/app/view/storage.rs` ; `the_storage_report` |
| Quatre nettoyages, aperçu puis confirmation | fait (plan périmé sans garde, noté T80, T85) | `admin_storage.rs` ; `server/src/cleanup/plan.rs` ; tests de F256 |
| Mêmes actions dans le MCP sous `allow_deletions` | fait | `client-core/src/admin_tools/spec.rs` ; le serveur refuse `deletions: refuse` (`cleanup/requests.rs`) |
| Rétention par canal, client et fichier, toujours/7/30/90/365, épinglés épargnés | fait | `Retention` ; `cleanup/plan.rs` ; `the_retention_spares_pinned_messages` |
| Quotas, aucun par défaut, refus clair, rien supprimé sans admin, admins hors quota membre | fait (textes des refus alignés sur F259 par T88) | `rights/storage.rs` ; `client-core/src/i18n/files/transfer.rs` |
| Alerte à 80 % : bandeau admin, lien, ligne de journal | fait (disque non lu hors Unix, noté T80) | `rights/storage.rs`, `admin_storage.rs` `alert_banner`, `server/src/files/alert.rs` |

§ 6. Bot et MCP :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| Le bot lit « [image : capture.png] », ne télécharge ni n'envoie | fait | `bot/src/conversation.rs` ; `bot/Cargo.toml` sans la feature `files` de `client-core` ; étape de CI |
| Code de confirmation de 2 minutes | tranché par Bastien le 14/12 | `bot/src/config.rs` (`confirmation_minutes: 2`) ; `minimal_file_takes_the_defaults` |
| Le MCP lit et règle les réglages de la V1.6, fait les nettoyages, ne gère pas la banque | fait | `admin_tools/spec.rs` (`configuration_tools_name_the_storage_settings`) ; aucun outil de GIF |

§ 7. Droits :

| Puce | Verdict | Preuve et détail |
| --- | --- | --- |
| Membre : envoyer là où le canal le permet, télécharger ce qu'il lit, retirer les fichiers de ses messages | fait | `rights/files.rs` (`SendFiles`, `can_read_file`) ; `EditMessage` dans `chat::edit` |
| Admin : fichiers et rétention d'un canal, quotas, banque, stockage, nettoyage | fait | `ManageChannels`, `ManageStorage`, `ManageGifs` dans `server/src/rights.rs` |
| Droits décidés à un seul endroit | fait | `server/src/rights.rs` et ses sous-modules `rights/{files,gifs,storage}.rs` ; les appelants n'appellent qu'`authorize` |

### Écarts et limites connus

Écarts trouvés par la relecture, **corrigés par T88** (complément demandé par le chef d'orchestre) :

- **Miniature d'une image jointe (F235)** : `DraftFileView.thumbnail` était calculé mais pas dessiné. `client/src/views/composer_files.rs` offre désormais ces octets au cache d'images de la fenêtre (`PictureCache`, clé `disvoice-draft/…`, appelé depuis `attachments::sources`) et les dessine dans une boîte de 48 px par `cached(..)`. Pas de changement du cache : un fichier retiré ou envoyé n'est plus dans la vue, donc plus offert ni demandé, et il quitte le cache au balayage suivant. Rendu sans test automatique ; essai T88.1.
- **Nom du fichier dans un résultat de recherche (F245)** : `client-core/src/app/view/excerpt.rs` `result_parts`, appelé par `app/view/search.rs` : le premier fichier dont le nom contient un mot cherché (règle de F221, par `disvoice_text::matches`) suit l'extrait du texte (« voici les journaux · capture-écran.png »), ou le remplace pour un message sans texte. Tests : modèle `picture_excerpts.rs` `a_result_found_by_a_file_name_shows_that_name`, `a_result_found_by_its_text_names_no_file`. Rendu : essai T88.2.
- **Textes des refus de quota (F259)** : `client-core/src/i18n/files/transfer.rs` `quota` dit mot pour mot « Le serveur n'a plus de place pour les fichiers. » et « Vous avez atteint votre quota de fichiers sur ce serveur. » (anglais : « The server has no more room for files. », « You have reached your file quota on this server. »). Un GIF refusé passe par le même texte. Tests : `a_refusal_says_its_reason`, `a_quota_refusal_keeps_the_specification_words`.
- **`docs/SPEC.md`** : F236 (collage d'une image seulement), F240, F241 et F244 alignés sur les décisions du 11/12/2026, avec cette date ; rien de neuf.
- **Numéros d'exigence des commentaires de tests** : `files_transfer.rs` `a_request_needs_the_token_of_an_open_session` et `files_stalls.rs` `moderation_revokes_the_token` disent F230, `files_messages.rs` `deleting_a_channel_erases_its_files` dit F83, `storage_edges.rs` `a_shared_content_stays_for_the_other_message` dit F256.

Limites et choix déjà notés dans [decisions.md](decisions.md), repris sans ajout :

- **Banque de GIF hors quota par membre** (F253, T82) et **banque désactivée que l'admin ne peut pas lister** (F252, T82, T84) : à trancher par Bastien (X1, X2).
- **Capture d'écran sous Windows** (T81) : GPUI ne lit ni `CF_DIB` ni `CF_BITMAP` ; à essayer (T81.3, X3). Un Ctrl+V d'un fichier copié écrit son chemin dans la saisie.
- **Plan de nettoyage périmé** (T80, T85) : pas de garde dans le protocole ; le client recalcule un aperçu de plus de 30 s ou rendu faux.
- **Mémoire** : visionneuse à 166–168 Mo en absolu (T83) ; préparation jusqu'à 256 Mio décodés (T79) ; PNG 16 bits de 4 096 × 4 096 à environ 190 Mo en pointe dans la visionneuse (T83, correctif connu) ; onglet GIF non mesuré (T84).
- **Images préparées** (T79) : une image lisible qui ne peut pas être préparée est refusée au lieu de partir comme fichier ; une image opaque qui grossit devient un JPEG ; WebP animé et APNG envoyés figés ; profil de couleur perdu.
- **Jeton refusé = tentative ratée** (T76, T78) : une session qui tombe pendant des téléchargements peut faire bloquer l'adresse 60 s.
- **Limites de T83, T84, T85, T86** : celles de leurs sections « Limites connues » de [decisions.md](decisions.md) (miniature en échec gardée jusqu'à la reconnexion, `PictureCache` sans test, résultat d'un premier nettoyage perdu après un second, horloge de `admin_tools/execute.rs` lue en direct, etc.).
- **RS7** (T87) : cause non trouvée ; la correction ne vaut que si la fenêtre s'ouvrait derrière ou sans le clavier (T87.6).
- **Non fait** : consommation par membre dans l'onglet « Stockage » (T85, le protocole ne la donne pas) ; cible d'une réponse non rendue après un échec si l'on a changé de canal (T81).
- **Limites du protocole 6** : « Limites connues (V1.6) » de [PROTOCOL.md](../PROTOCOL.md).
- **Image Docker du README** : `0.6.0-beta.1` n'existera qu'au push du tag `v0.6.0-beta.1`, que T88 ne crée pas.
- **Choix « à valider par Bastien »** : tous dans [decisions.md](decisions.md), repris à la fin de [v1.6/manual-tests.md](manual-tests.md) (« Choix à valider (V1.6) »), aucun validé.

### Corrections de `PROTOCOL.md`

La section « V1.6 — prévu (protocole 6) » est fondue dans le corps du document (types, types composés, constantes, `welcome`, droits, chat, erreurs ; sections « Fichiers », « Banque de GIF », « Stockage et nettoyage » ; « Ordre de livraison » réparti en précisions et en historique des versions ; « Limites connues (V1.6) » ajoutée). Corrigé d'après `crates/protocol` et le serveur :

- exemples `auth` et `hello` en version 6 (ils disaient 5) ;
- le serveur lit chaque requête d'une connexion, pas seulement la première ; un refus ferme la connexion, une connexion sans requête se ferme après 10 s (`server/src/net/http/mod.rs`) ;
- refus : `429` ajouté, `431` aussi au-delà de 32 en-têtes, `400` pour une demande de WebSocket mal formée ;
- ordre des vérifications HTTP : passage en WebSocket, adresse bloquée, puis chemin (`handle`, `server/src/net/http/mod.rs`) ;
- `begin_upload` : refus `forbidden` de l'invité du vocal d'un canal réservé (`server/src/rights/files.rs`) ;
- `send_message` avec fichiers : canal et message cité, puis droit de fichiers, puis envois (`server/src/chat/store.rs`, `chat/attachments.rs`) ; `body` omis vaut `null` dans `send_message`, obligatoire dans `edit_message` ;
- entrée d'un GIF : il doit aussi être annoncé image `gif` (`chat/attachments.rs`) ;
- alerte recalculée aussi après `set_storage_limits` (`server/src/cleanup/requests.rs`) ;
- passe de rétention demandée avant l'`ack`, ses diffusions peuvent le précéder (`server/src/layout/mod.rs`) ;
- « État d'implémentation » passé à la version 6 ; `delete_channel` et F83 : le canal perd aussi ses fichiers.

### Vérifié par la CI seulement

Le code `#[cfg(target_os = "windows")]` de `crates/client` et `crates/platform` ne se compile pas sur le Mac. Le job Windows de la CI fait un `cargo build -p disvoice-client` (sans clippy ni tests) : boutons de la fenêtre de RS6 (`client/src/views/window_controls.rs`), correctif de RS7 (`client/src/views/viewer_window.rs`), et tout le code Windows traduit par T74. État de la CI, lu par le chef d'orchestre (pas par T88) : rouge sous Linux sur `5281787`, au test `thumbnails_and_whole_gifs_come_from_the_server` (moteur `gifs.rs`). C'était un vrai défaut du client : le statut « connecté » qui suit le `welcome` refermait un sélecteur tout juste ouvert. Corrigé par `1b6f21c` (`client-core/src/app/reactions.rs`, `app/model/events.rs`), avec le test du modèle `gifs/mod.rs` `the_connected_status_after_the_welcome_keeps_the_picker`. CI verte sur `1b6f21c` et sur `3274a59`.

### Non vérifié ou non vérifiable

- **Tout le client de la V1.6 n'a jamais été vu à l'écran** : fichiers joints, barres de progression, miniatures, cartes, visionneuse, onglet GIF, onglets « GIF » et « Stockage » de l'administration, bandeau d'alerte, réglage du dossier ; vrais clics, dépôts, collages, survols ; Windows en entier ([v1.6/manual-tests.md](manual-tests.md)).
- Mémoire de l'onglet GIF ; « aucune miniature absente » ; mémoire dans un vrai usage sur un vrai serveur.
- Un vrai réseau, un proxy, un vrai disque presque plein, la passe horaire sur un serveur longtemps allumé.
- Le bot avec un vrai LLM ; un nettoyage de vrais fichiers par le bot ou le MCP.
- L'image Docker x86_64 publiée.

### Résultats

Commandes passées par T88 dans le worktree, avec la version `0.6.0-beta.1`, les corrections des écarts et `main` (`3274a59`) fusionné (charge moyenne sur 1 min : 2,21 avant, 1,64 après) :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | code 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | code 0 (avertissement « future incompatibility » de `block` et `proc-macro-error2`, dépendances de GPUI, sans effet sur `-D warnings`) |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | code 0 |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | code 0 |
| `cargo clippy -p disvoice-client --features measure --all-targets -- -D warnings` | code 0 |
| `cargo clippy -p disvoice-platform --features share --all-targets --locked -- -D warnings` | code 0 |
| `cargo test --workspace --no-fail-fast` | code 0 : **2 615 réussis, 0 échec, 1 ignoré** (somme des lignes « test result ») ; aucun test de délai vocal relancé |
| `docker build` puis `docker run --rm … --version` (avant les corrections, qui ne touchent pas le serveur) | `disvoice-server 0.6.0-beta.1`, image de 20 055 119 octets, supprimée |

## Recette des retours du 15/12/2026 (R1 à R11)

Passe T94, le 17/12/2026 sur macOS 27.2.1 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `adc30a7` (T89, T90, T91, T92 et T95 fusionnées), plus le passage en `0.6.0-beta.3`. Seuls changements de code de T94 : des commentaires traduits en anglais dans `client-core/src/app/focus.rs` et `client-core/src/app/view/types.rs`. Le client graphique n'a pas été lancé, aucun essai à la main n'est fait : tout ce qui demande un écran, un clic ou Windows est dans [manual-tests.md](manual-tests.md), cité par son numéro. Exigences F266 à F276 de [SPEC.md](../SPEC.md), retours R1 à R11 de [spec.md § 8](spec.md#8-retours-dessais-du-15122026).

### Traçabilité F266 à F276 → tests

Mêmes conventions que plus haut : chemins relatifs à `crates/`, « modèle » = `client-core/src/app/model/tests/`, `server/tests/` = vrai serveur sur des ports libres. **93 noms de tests cités, tous retrouvés** : un script lit chaque paire fichier / nom et cherche `fn <nom>(` dans le fichier, précédé d'un attribut `#[test]` ou `#[tokio::test]` (0 absent). Tous ont réussi au passage de T94 (« Résultats » plus bas).

| Exigence | Tests | À la main (non fait) |
| --- | --- | --- |
| F266 « + » pour joindre, à côté de l'émoticône (R1) | `client/src/views/tests.rs` `attach_is_a_plus_beside_the_emoji_button` (lit le texte source : « Joindre » n'est plus parmi les fichiers joints, `attach_button` est dans `tools` avec `emoji_button`) ; modèle `transfers.rs` `attach_is_offered_only_where_i_may_send_files` (absent sans droit de fichiers). Rendu et clic : sans test | T92.1, T92.2 |
| F267 bandeau fermé 7 jours sauf seuil changé ; seuil réglé par les admins (client, fichier, MCP) (R2) | Serveur : `server/tests/storage_settings.rs` `the_threshold_is_set_by_the_admins`, `threshold_bounds_on_the_server`, `the_threshold_is_in_the_configuration` ; `server/src/files/quota/tests.rs` `the_alert_starts_at_80_percent`, `the_alert_follows_the_threshold` ; `server/src/storage/migrations/tests_0012.rs` `the_alert_threshold_is_80_percent_and_bounded` ; `mcp/tests/storage.rs` `storage_settings_go_through_the_configuration`. Protocole : `protocol/src/types/tests_v6.rs` `alert_threshold_bounds`, `near_limit_needs_a_share_at_the_threshold` ; `protocol/src/messages/tests_v6/shapes.rs` `settings_shapes`, `server_messages_shapes`. Client : `client-core/src/app/storage_alert/tests.rs` `a_closed_banner_stays_hidden_seven_days`, `a_new_threshold_shows_the_banner_again`, `no_banner_without_an_alert_and_a_returning_one_stays_closed`, `a_date_before_the_closing_shows_the_banner`, `closings_are_kept_per_server` ; modèle `storage_alert.rs` `a_closed_banner_comes_back_after_seven_days`, `a_closed_banner_comes_back_when_the_threshold_changes`, `a_returning_alert_stays_closed`, `closing_one_server_leaves_the_others`, `only_a_shown_banner_closes`, `a_closing_survives_a_restart` ; modèle `storage_limits.rs` `the_alert_threshold_is_typed_from_1_to_100` ; `client-core/src/app/interface_prefs.rs` `closed_alert_banners_survive_a_restart` | T89.3, T91.1 à T91.4, T94.1 |
| F268 visionneuse : image centrée, barre hors de la bande du haut, « Enregistrer sous » qui enregistre (R3) | `client-core/src/app/viewer_frame.rs` `the_bar_stays_below_the_title_strip_on_macos_and_windows`, `a_native_title_bar_leaves_the_top_free`, `the_image_is_centred_below_the_bar` ; `client/src/views/tests.rs` `the_viewer_bar_stays_below_the_title_strip` (texte source : la barre et l'image sont placées par `viewer_insets`) ; écriture du fichier, d'avant : modèle `pictures.rs` `save_as_downloads_the_image_shown_to_the_chosen_path`, modèle `save_as_place.rs` `save_as_answered_in_another_channel_saves_the_picture` ; `client-core/src/files/display/layout.rs` `the_viewer_fits_and_centres_a_picture`. Le vrai clic sur « Enregistrer sous » et la boîte du système : sans test ; image ajustée à la fenêtre (T97) : `viewer_frame.rs` `a_huge_portrait_photo_fits_the_window_centred`, `a_huge_landscape_photo_fits_the_window_centred`, `a_small_picture_is_not_enlarged_and_is_centred`, `the_picture_follows_the_window_size`, `a_tiny_window_or_an_empty_picture_stays_in_bounds`, `client/src/views/tests.rs` `the_viewer_picture_is_sized_by_picture_frame` | T97.1 à T97.6, T92.3, T92.4 |
| F269 « afficher dans le dossier », jamais ouvrir le fichier (R4) | `client-core/src/files/reveal_tests.rs` `macos_reveals_the_file_then_its_folder`, `windows_selects_the_file_then_opens_its_folder`, `other_systems_open_the_folder`, `a_missing_file_falls_back_to_its_folder_then_to_nothing`, `an_odd_name_stays_one_argument`, `no_plan_opens_the_file`, `only_an_absolute_file_path_is_planned` ; modèle `reveal.rs` `a_downloaded_file_is_shown_where_it_was_written`. Lancement réel du Finder ou de l'Explorateur : sans test (`reveal.rs` sous Windows compilé par la CI seulement) | T92.5, T92.6 |
| F270 canal exclu du nettoyage automatique ; rétention toujours visible (R5) | `server/tests/storage_settings.rs` `forever_means_no_automatic_cleanup` ; `client-core/src/i18n/storage_tests.rs` `forever_twice_reads_as_no_automatic_cleanup` ; `mcp/tests/storage.rs` `storage_settings_go_through_the_configuration` (rétention par la configuration). Visibilité de la ligne : voir F272 | T91.7, T91.8, T94.2 |
| F271 quota total par variable d'environnement, non modifiable, affiché en lecture seule (R6) | `server/tests/storage_environment.rs` `the_variable_wins_then_leaves_its_value`, `the_protocol_cannot_change_it`, `the_mirror_file_cannot_change_it`, `an_invalid_value_stops_the_server` ; `server/src/config/mod.rs` `total_quota_of_the_environment` ; `server/src/files/quota/tests.rs` `the_environment_locks_the_total_quota` ; `protocol/src/messages/tests_v6/shapes.rs` `server_messages_shapes`, `error_codes_shapes` ; modèle `storage_limits.rs` `a_total_quota_set_by_the_environment_is_read_only` (texte français et anglais, champ hors de l'ordre de Tab), `a_total_quota_set_by_the_admins_is_typed`. L'option `--total-quota-mb` : sans test (les tests passent par `ServerOptions` ou par la variable) | T89.1, T89.2, T91.5 |
| F272 confirmations et ligne d'un canal sans débordement (R7) | `client/src/views/tests.rs` `admin_texts_wrap_instead_of_overflowing` : **lit le texte source seulement** (retour à la ligne, largeurs minimales, ellipses présents dans `modals.rs`, `admin_storage.rs`, `admin_lists.rs`) ; il ne prouve pas qu'à l'écran rien ne déborde | T91.6, T91.7, T91.9, T91.10, T94.3 |
| F273 GIF animés par défaut ; réglage qui les limite au survol (R8) | modèle `gif_autoplay.rs` `a_gif_near_the_visible_zone_plays_by_itself`, `without_the_setting_a_gif_plays_only_under_the_pointer`, `the_size_guard_holds_just_above_the_limit`, `the_viewer_stops_the_gifs_of_the_thread_until_it_closes`, `nothing_plays_offline`, `the_setting_is_in_the_appearance_tab` ; `client-core/src/app/model/transfers/thread_gifs.rs` `gifs_play_by_themselves_unless_the_setting_is_off`, `the_size_guard_and_the_viewer_stop_every_gif` ; `client-core/src/app/interface_prefs.rs` `gifs_play_automatically_unless_saved_off`. Mémoire : **non mesurée** (T93) | T92.7, T92.8 |
| F274 dossier de dépôt `<données>/gifs/`, règles de R9 | `server/tests/gifs_drop.rs` `dropped_gifs_enter_the_library_once`, `a_removed_gif_does_not_come_back`, `a_disabled_library_lets_nothing_in_until_enabled`, `a_full_quota_lets_nothing_in_until_freed`, `a_gif_above_the_maximum_size_stays_out`, `a_stop_cuts_a_long_sweep` ; `server/src/gifs/deposit/tests.rs` `a_dropped_gif_is_named_after_its_path`, `hidden_entries_are_left_out`, `a_file_is_looked_at_once_it_stops_changing`, `each_settled_state_has_its_verdict`, `a_blocked_file_is_not_read_again_while_unchanged`, `the_rules_of_an_upload_apply_to_a_dropped_gif`, `a_sweep_screens_without_the_quota`, `a_sweep_logs_one_summary_line_at_most`, `admission_journey_in_memory`, `admission_journey_in_sqlite` ; `server/src/gifs/deposit/placeholder.rs` `the_placeholder_is_a_png_of_its_announced_side` ; `server/src/gifs/intake/tests.rs` `a_gif_of_a_sub_folder_is_sent_under_its_file_name` ; `server/src/files/quota/tests.rs` `a_library_import_counts_in_the_total_quota_only`. Liens symboliques sous Windows, volume Docker : sans test ; miniature de la première image (T98) : `a_dropped_gif_gets_the_thumbnail_of_its_first_frame`, `the_quota_counts_the_thumbnail_of_the_first_frame`, `server/src/gifs/deposit/first_frame_tests.rs`, `preview_tests.rs` | T98.1 à T98.5, T90.1 à T90.4 |
| F275 curseur qui clignote avec le focus et la fenêtre active (R10) | `client-core/src/app/caret_blink.rs` `the_caret_switches_at_each_phase`, `typing_pauses_the_blinking`, `no_blinking_without_focus_or_active_window`. Câblage GPUI (minuterie, focus, activation de la fenêtre, `client/src/text_input/blink.rs`) : sans test | T95.1 à T95.5, T95.10 |
| F276 Tab et Maj+Tab sélectionnent la valeur ; un clic ne sélectionne rien (R11) | modèle `focus_arrival.rs` `tab_and_shift_tab_arrive_by_tab`, `tab_that_stays_in_place_selects_nothing` ; `client-core/src/app/text_field/tests/arrival.rs` `tab_selects_a_filled_field_and_typing_replaces_it`, `tab_into_an_empty_field_changes_nothing`, `placed_focus_and_clicks_select_nothing`. Le clic réel (GPUI) : sans test | T95.6 à T95.9 |
| F243 (hors tâche, corrigé par T92) « Choisir… » du dossier de téléchargement | modèle `gif_autoplay.rs` `the_download_folder_is_taken_from_the_settings_page` | T92.9 |

Toutes les exigences F266 à F276 ont au moins un test automatique de leur logique. F266, F268 (côté placement et clic) et F272 n'ont qu'un test qui lit le texte source du client, sans fenêtre.

Noms cités plus haut par la recette de T88 et renommés depuis par T89 : `server/tests/protocol_v6.rs` `a_version_5_client_is_refused` est devenu `older_clients_are_refused` (versions 5 et 6 refusées), `protocol/src/messages/tests_v6.rs` `version_is_six` est devenu `version_is_seven`. La table de T88 reste telle qu'elle a été vérifiée le 14/12.

### Protocole 7 → tests

T89 passe le protocole en version 7 : trois champs obligatoires s'ajoutent à des messages de la version 6 déjà publiée. Contre un vrai serveur (`server/tests/`), plus les tests de forme de `crates/protocol` :

| Message / champ | Tests |
| --- | --- |
| `auth` (version 7 ; 5 et 6 refusées par `unsupported_version`) | `server/tests/protocol_v6.rs` `older_clients_are_refused` ; `protocol/src/messages/tests_v6.rs` `version_is_seven` |
| Type `AlertPercent` (1 à 100, 80 par défaut) | `protocol/src/types/tests_v6.rs` `alert_threshold_bounds` ; `server/tests/storage_settings.rs` `threshold_bounds_on_the_server` ; `server/src/storage/migrations/tests_0012.rs` `the_alert_threshold_is_80_percent_and_bounded` |
| `set_storage_limits.alert_percent` | `server/tests/storage_settings.rs` `the_threshold_is_set_by_the_admins`, `threshold_bounds_on_the_server` ; `protocol/src/messages/tests_v6/shapes.rs` `settings_shapes` (champ obligatoire, `null` refusé) |
| `storage.alert_percent`, `storage.total_quota_source` (type `QuotaSource`) | `server/tests/storage_settings.rs` `the_threshold_is_set_by_the_admins` (`settings`) ; `server/tests/storage_environment.rs` `the_variable_wins_then_leaves_its_value`, `the_protocol_cannot_change_it` (`environment`) ; `protocol/src/messages/tests_v6/shapes.rs` `settings_shapes`, `server_messages_shapes` |
| `StorageAlert.threshold` (`storage_alert`, `welcome`) | `server/tests/storage_settings.rs` `the_threshold_is_set_by_the_admins` (alerte diffusée aux admins avec son seuil, `welcome` d'un admin, rien pour un membre) ; `protocol/src/types/tests_v6.rs` `near_limit_needs_a_share_at_the_threshold`, `alert_threshold_bounds` |
| Erreur `total_quota_locked` | `server/tests/storage_environment.rs` `the_protocol_cannot_change_it` (un octet de plus, de moins, `null` : refusé ; même valeur avec d'autres limites : accepté) ; `protocol/src/messages/tests_v6/shapes.rs` `error_codes_shapes` |
| `[storage] alert_percent` (fichier, `plan_config`, `apply_config`, MCP) | `server/tests/storage_settings.rs` `the_threshold_is_in_the_configuration` ; `mcp/tests/storage.rs` `storage_settings_go_through_the_configuration` |
| `invalid_config` pour `total_quota_mb` tant que la variable est définie | `server/tests/storage_environment.rs` `the_protocol_cannot_change_it` (`apply_config`), `the_mirror_file_cannot_change_it` (fichier miroir) |

Sans test contre un vrai serveur : `plan_config` qui change `total_quota_mb` sous la variable (seul `apply_config` l'est) ; la part `disk` de l'alerte avec un seuil réglé (déjà sans test en version 6) ; l'option `--total-quota-mb`.

**`PROTOCOL.md` relu contre `crates/protocol`** : version 7 (`PROTOCOL_VERSION`), `AlertPercent` (1 à 100, 80 par défaut, `DEFAULT_STORAGE_ALERT_PERCENT`), `alert_percent` dans `set_storage_limits`, `storage` et `[storage]`, `threshold` dans `StorageAlert`, `QuotaSource` (`settings`, `environment`), `total_quota_source` dans `storage`, `total_quota_locked` et l'ordre des refus de `set_storage_limits` (`forbidden`, `total_quota_locked`, `malformed_message`, comme `server/src/cleanup/requests.rs`) : tout concorde. Deux phrases complétées dans « État d'implémentation » :

- `client-core` envoie et lit aussi les champs du protocole 7 et montre `total_quota_locked` (T91) ; le texte ne parlait que du protocole 6 ;
- ce qui n'a pas de test contre un vrai serveur est listé ici pour les versions 6 **et 7**.

### Relecture de R1 à R11 contre le code

Chaque puce de [spec.md § 8](spec.md#8-retours-dessais-du-15122026), relue dans le code (`crates/server`, `crates/protocol`, `crates/client-core`, `crates/client`, `crates/mcp`). « Noté » : l'écart est déjà dans [decisions.md](decisions.md), à valider par Bastien. Rien n'est vu à l'écran.

| Retour | Verdict | Fichier et détail |
| --- | --- | --- |
| R1 « + » à côté de l'émoticône et du GIF | tenue, avec une limite (notée, T92) | `client/src/views/composer.rs` `tools` : « + » (`composer_files::attach_button`, icône et infobulle « Joindre ») à gauche du bouton des emojis. Il n'y a pas de bouton GIF à part : le GIF est un onglet du sélecteur d'emojis. Absent là où le canal n'accepte pas les fichiers |
| R2 bandeau fermable, masqué 7 jours par serveur, revient si le seuil change | tenue, avec des limites (notées, T91) | `client-core/src/app/storage_alert.rs` `banner_shown`, `close` ; fermetures gardées dans `interface.json` par **adresse** de serveur ; bouton « Fermer » dans `client/src/views/admin_storage.rs`. Un seuil qui revient à sa valeur de la fermeture laisse le bandeau masqué |
| R2 seuil réglé par les admins (client, fichier, MCP) | tenue | `protocol/src/types/storage.rs` `AlertPercent` ; `server/src/files/quota.rs` ; `[storage] alert_percent` (`server/src/config/parse/fields.rs`, `render/blocks.rs`) ; champ « Seuil d'alerte (%) » de l'onglet « Stockage » ; MCP par `read_config` et `apply_config` |
| R3 image centrée | tenue (non vue) | `client/src/views/image_viewer.rs` `render` : scène entre `stage_inset` en haut et en bas (`viewer_insets`), contenu centré, image en `ObjectFit::ScaleDown` |
| R3 « Enregistrer sous » et « Fermer » hors de la barre du haut (Windows, macOS) | tenue (non vue) | `client-core/src/app/viewer_frame.rs` `viewer_insets` : la barre commence sous la rangée de 60 px dessinée par le client sous macOS et Windows ; cause trouvée par T92 (la bande qui déplace la fenêtre captait le clic) |
| R3 « Enregistrer sous » ne faisait rien : corrigé | tenue (non vue) | même correctif : le bouton reçoit de nouveau le clic ; l'écriture (`PictureIntent::SaveAs`, `client-core/src/files/transfer/replace.rs`) n'a pas changé |
| R4 flèche qui montre le fichier sélectionné, sinon son dossier ; jamais ouvert | tenue, avec des limites (notées, T92) | `client-core/src/files/reveal.rs` `plan` : `open -R` (macOS), `explorer.exe /select,` (Windows), `xdg-open` du dossier ailleurs ; aucun shell ; aucun plan ne passe le fichier à une commande qui l'ouvrirait. Limites : sous macOS, le repli montre le dossier sélectionné dans son parent au lieu de l'ouvrir ; la flèche n'existe que pour un fichier téléchargé depuis le lancement du client (`client/src/views/attachments/card.rs`) |
| R5 désactiver le nettoyage automatique d'un canal (client, fichier, MCP) | tenue, sans réglage ajouté (noté, T89, T91) | « toujours » pour les fichiers et pour les messages vaut déjà « aucun nettoyage automatique » ; le bouton le dit (`client-core/src/i18n/storage.rs`, « Rétention : aucun nettoyage automatique ») et l'éditeur l'explique (`i18n/storage/labels.rs`) |
| R5 corriger d'abord l'affichage de la ligne d'un canal | tenue (non vue) | `client/src/views/admin_lists.rs` `channel_settings`, `channel_actions` : réglages sur plusieurs lignes, nom et catégorie coupés par une ellipse |
| R6 quota total par variable, prioritaire | tenue | `DISVOICE_TOTAL_QUOTA_MB` (même préfixe que `DISVOICE_DATA_DIR`, `DISVOICE_PUBLIC_AUDIO_ADDRESS`), option `--total-quota-mb` ; écrit dans les réglages au démarrage (`server/src/server/environment.rs`) |
| R6 refus de le modifier par le protocole | tenue | `server/src/cleanup/requests.rs` `set_storage_limits` → `TotalQuota::allows` (`server/src/files/quota.rs`) ; fichier et `apply_config` refusés par `server/src/provisioning/quota_lock.rs` |
| R6 client : valeur sans champ, « défini par l'environnement du serveur » | tenue (non vue) | `client-core/src/app/view/storage.rs` `TotalQuotaView::Locked` ; `client/src/views/admin_storage.rs` `locked` |
| R7 confirmation d'un nettoyage et ligne d'un canal dans leur cadre | tenue (non vue ; test sur le texte source seulement) | `client/src/views/modals.rs` `confirmation` (texte qui se replie, boutons qui passent dessous), utilisé par `admin_storage.rs` et `admin.rs` ; `admin_lists.rs` |
| R8 GIF animés seuls dans le fil ; réglage « Animer les GIF automatiquement », activé par défaut ; sinon au survol | tenue ; **mémoire non mesurée** (T93) | `client-core/src/app/model/transfers/thread_gifs.rs` `plays_now` ; `GifAutoplay` dans `client-core/src/app/interface_prefs.rs` ; case dans `client/src/views/appearance.rs`. Garde de taille de F241 gardée ; aucun plafond du nombre de GIF animés (relevé pour T93) |
| R9 `<données>/gifs/` créé au démarrage, import sans le client | tenue | `server/src/server.rs` (`create_dir_all` du dossier) ; `server/src/gifs/deposit/` (balayage toutes les 30 s, `DEFAULT_GIF_DROP_INTERVAL`) |
| R9 fichier laissé dans le dossier ; import retenu par contenu | tenue | `server/src/gifs/deposit/import.rs`, `store.rs` : rien n'est effacé du dossier ; la banque garde le hash |
| R9 GIF retiré par un admin : ne revient pas | tenue | ligne `removed = 1` gardée par contenu ; import en mode `Removed::StaysOut` (`server/src/gifs/admin.rs`) |
| R9 sous-dossiers ; nom « memes/chat-qui-danse » | tenue | `server/src/gifs/deposit/scan.rs`, `rules.rs` (nom coupé à 64 caractères) |
| R9 quota atteint ou banque désactivée : rien n'entre, une ligne de synthèse par balayage, entrée dès que possible | tenue | `server/src/gifs/deposit/task.rs` (ligne de synthèse), `rules.rs` |
| R9 choix de l'agent (six octets, taille maximale, une fois par contenu, fichier invalide journalisé, quota total seul, balayage de 30 s, liens symboliques non suivis) | tenue, à valider (notée, T90) | `rules.rs` ; `import.rs` ouvre avec `O_NOFOLLOW` sous Unix ; `scan.rs` lit le type de chaque entrée sans suivre les liens. Miniature grise fixe (le serveur ne décode rien) : à regarder en premier |
| R10 curseur qui clignote dans tous les champs, macOS et Windows | tenue (non vue) | `client-core/src/app/caret_blink.rs` ; `client/src/text_input/blink.rs` : un seul composant de champ (`TextInput`) pour tous les champs |
| R10 arrêt pendant la frappe, rien sans focus ni fenêtre en arrière-plan | tenue (non vue) | `CaretScene::new(focus, fenêtre active, sélection)` ; la minuterie est lâchée quand le curseur ne clignote plus. Fenêtre active et champ en focus : redessin de toute la fenêtre 2 fois par seconde (noté, T95), consommation non mesurée |
| R11 Tab et Maj+Tab sélectionnent la valeur ; taper la remplace ; clic sans sélection ; champ vide inchangé | tenue (non vue) | `client-core/src/app/text_field.rs` `arrive` (`FocusArrival::Tab` et texte non vide → `select_all`) ; `FocusArrival` dans `client-core/src/app/focus.rs`, porté par `AppView.focus_arrival` |

**Écart réel entre la spec et le code : aucun** qui ne soit déjà noté dans [decisions.md](decisions.md). Écart de document relevé, non corrigé par T94 (hors de ses fichiers) : `docs/SPEC.md` F235 (« le bouton « Joindre » »), F241 (« GIF figés dans le fil ») et F260 (« à partir de 80 % ») ne renvoient pas à F266, F273 et F267 qui les modifient.

### Écarts et limites connus (R1 à R11)

- **Non vérifié** : tout le rendu du client des retours R1 à R11, sur les deux systèmes (bouton « + », visionneuse, flèche des cartes, bandeau et champs de l'onglet « Stockage », lignes de l'onglet « Canaux », GIF animés, curseur, sélection par Tab) ; Windows hors compilation par la CI (`reveal.rs`, placement de la barre de la visionneuse sous les boutons de la fenêtre, curseur) ; le serveur livré lancé avec `DISVOICE_TOTAL_QUOTA_MB` (Docker) ; un vrai dossier `gifs/` rempli à la main, sous Docker.
- **Tests sur le texte source seulement** : F266 (place du « + »), F268 côté clic (la barre placée par `viewer_insets`), F272 (retour à la ligne, largeurs, ellipses). Ils échouent si le code change de forme, ils ne prouvent rien à l'écran.
- **Miniature grise des GIF déposés** (T90) : le serveur ne décode rien, donc chaque GIF du dossier a la même miniature grise de 240 × 240 et ces dimensions annoncées. Dans l'onglet GIF, ce sont des carrés gris ; dans le fil, avec R8, le client croit le GIF petit, le télécharge en entier, et un GIF au-delà de la garde de taille reste un carré gris (visible dans la visionneuse). À trancher d'abord.
- **Mémoire des GIF animés** (R8) : **non mesurée**. Tous les GIF des lignes dessinées jouent, sans plafond ; les GIF entiers passent avant les miniatures dans la file des transferts. Mesure : T93.
- **Redessin deux fois par seconde** (R10) : fenêtre active et champ en focus, toute la fenêtre se redessine 2 fois par seconde ; consommation **non mesurée** (essai T95.10).
- **Protocole 7** : un client `beta.2` est refusé par un serveur `beta.3`, et inversement ; client et serveur se mettent à jour ensemble.
- **Choix « à valider par Bastien »** des tâches T89 à T95 : repris dans « Choix à valider (V1.6) » de [manual-tests.md](manual-tests.md) (X6 à X8, N, D, L, M, U, V9, Y1), aucun validé.

### Mesures

| Mesure | Résultat |
| --- | --- |
| T93 — mémoire des GIF animés par défaut, puis réglage désactivé (critères et protocole de T75 et T83) | **non faite, non mesuré** ; à compléter quand T93 sera faite, par son propre `/goal`, machine libre |
| Consommation du clignotement du curseur (R10) | non mesuré |
| Durée d'un balayage d'un gros dossier `gifs/` (R9) | non mesuré |

### Résultats

Commandes passées par T94 dans son worktree, avec la version `0.6.0-beta.3` et les commentaires traduits (charge moyenne sur 1 min : 2,44 avant, 1,85 après) :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all`, puis `cargo fmt --all --check` | code 0, rien à reformater |
| `cargo clippy --workspace --all-targets -- -D warnings` | code 0 (avertissement « future incompatibility » de `block` et `proc-macro-error2`, dépendances de GPUI, sans effet sur `-D warnings`) |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | code 0 |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | code 0 |
| `cargo test --workspace --no-fail-fast` | code 0 : **2 695 réussis, 0 échec, 1 ignoré** (somme des 99 lignes « test result ») ; les deux tests de délai (`software_delay_of_the_voice_chain_stays_under_80_ms`, `eight_clients_on_two_channels_pass_the_load_test`) ont réussi du premier coup, aucun relancé |

`Cargo.lock` : passé par `cargo update --workspace --offline` ; le diff ne touche que la version des neuf crates du projet (18 lignes), aucune autre dépendance. Aucun tag posé. CI non lue par T94.
