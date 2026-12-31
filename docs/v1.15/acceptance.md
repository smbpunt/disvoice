# Disvoice V1.15 — Recette

Partie V1.15 de [ACCEPTANCE.md](../ACCEPTANCE.md).

Passe T264, le 31/12/2026 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `90e877b9` (T252 à T263 comprises), plus le passage de version (`0.15.0-beta.1`, protocole 16, migration 0028).

- **Aucun défaut du produit trouvé.** Les phrases tenues plus faiblement que leur texte sont dites dans les tableaux.
- **F569, F586 et F591, exigées avec leurs tests, les ont tous** : la liste demandée est [comparée un à un](#les-trois-exigences-à-tests-imposés).
- **Rien n'a été vu à l'écran**, ni sous macOS ni sous Windows. T264 n'a pas ouvert le client. Une partie des tests d'interface met les vues en page sans fenêtre, avec des lettres toutes de même largeur ; les autres lisent le code.
- **Voix** : prouvé sur un serveur local, sans son joué. Ni le NAS, ni un vrai réseau, ni l'oreille.
- Deux tests renforcés ou ajoutés par T264, [plus bas](#tests-ajoutés-par-t264).

## Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité, n'est pas ignoré (script en bas de page) et a été lu en face du texte de l'exigence. Chemins relatifs à `crates/`.

- `client-core/src/app/model/tests/` joue le modèle du client, sans fenêtre ni serveur.
- `client-core/src/app/runtime/tests/`, `client-core/tests/` et `server/tests/` démarrent un vrai serveur.
- `client/src/views/tests/`, `client/src/views/*/tests.rs` et `client/src/root/` mettent en page de vraies vues sans fenêtre, ou lisent le texte du code quand c'est écrit.

### Les gestes communs

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F568** crayon | Ouverture, texte sélectionné : `client-core/src/app/model/tests/gesture_name.rs` `the_pencil_opens_the_name_in_place` ; `client-core/src/app/text_field/tests/arrival.rs` `a_pencil_selects_the_name_it_opens` ; Entrée, clic ailleurs, Échap, nom inchangé : `client-core/src/app/model/tests/gesture_name.rs` `enter_and_a_press_elsewhere_save`, `an_unchanged_or_cancelled_name_sends_nothing` ; `client-core/src/app/inline_edit.rs` `an_unchanged_name_sends_nothing` ; refus : `client-core/src/app/model/tests/gesture_name.rs` `an_invalid_name_stays_at_enter_and_is_given_up_elsewhere`, `a_refusal_of_the_server_stays_under_the_field` ; un seul champ : `client-core/src/app/model/tests/gesture_name.rs` `another_pencil_saves_the_first_name` ; changé par un autre : `client-core/src/app/model/tests/gesture_name.rs` `a_name_changed_by_another_keeps_my_typing` ; **cas demandés**, vide : `client/src/views/tests/gestures.rs` `a_press_in_the_void_leaves_the_field`, autre commande : `client/src/views/tests/gestures.rs` `a_press_on_a_command_leaves_then_runs_it`, autre onglet : `client-core/src/app/model/tests/gesture_name.rs` `a_press_on_another_place_saves_and_goes_there` ; `client-core/src/app/model/tests/admin_server_name.rs` `leaving_the_tab_saves`, refus après un autre champ : `client-core/src/app/model/tests/gesture_name.rs` `a_refusal_after_another_field_opened_goes_to_the_banner`, ligne disparue : `client-core/src/app/model/tests/gesture_name.rs` `a_gone_row_closes_the_field_and_says_so` ; `client-core/src/app/model/tests/admin_names.rs` `a_gone_channel_closes_its_field` ; hauteur : `client/src/views/tests/gestures.rs` `the_row_keeps_its_height` | La sélection n'avait pas de test dans le champ lui-même : ajouté par T264 | T253.1, T253.6 |
| **F569** corbeille | [Tableau à part](#les-trois-exigences-à-tests-imposés) | | T253.2 à T253.5 |
| **F570** même règle sans corbeille | `client-core/src/app/model/tests/gesture_arm.rs` `the_menu_stays_open_after_the_first_press`, `a_closed_menu_waits_no_more` ; `client-core/src/app/model/tests/direct/participants.rs` `what_waited_goes_with_the_right_or_the_group` ; `client/src/views/tests/gestures.rs` `the_menu_stays_open_after_the_first_press`, `a_named_button_and_an_icon_ask_in_place` ; `client-core/src/app/model/tests/gesture_lines.rs` `one_press_sends_nothing_and_the_second_sends_once` ; `client-core/src/app/model/tests/playback/queue_orders.rs` `emptying_and_stopping_take_two_presses` ; `client-core/src/app/model/tests/admin.rs` `server_password` | Les textes « Vider ? », « Tout arrêter ? », « Rendre public ? », « Expulser ? » sont comparés ligne par ligne | T253.3, T258.1, T258.4 |
| **F571** croix | `client/src/views/tests/takeaways.rs` `a_cross_acts_in_one_press`, `what_goes_in_one_click_has_a_cross` ; `client-core/src/app/model/tests/gifs/library/renewed.rs` `an_import_waits_for_the_end_of_a_name` | La présence de la croix à chaque endroit est lue dans le code | T258.7, T258.8, T261.4 |
| **F572** clavier | `client-core/src/app/model/tests/gesture_lines.rs` `tab_reaches_what_takes_away` ; `client-core/src/app/model/tests/gesture_name.rs` `the_pencil_of_a_group_is_reached_by_tab` ; `client/src/root/keyboard/tests.rs` `tab_stays_on_the_settings_page`, `tab_stays_on_the_administration_page` ; `client/src/views/tests/gestures.rs` `a_held_enter_opens_the_field_and_does_not_submit_it`, `a_held_enter_presses_a_trash_once`, `tab_and_escape_know_the_gestures` ; `client/src/views/admin_moves/tests.rs` `the_arrows_move_the_row_of_the_handle` | **Plus faible** : le cadre visible n'est pas dessiné par les tests. Après Entrée, le focus ne revient pas sur le crayon | T253.4, T253.7, T259.4 |
| **F573** où renommer | Canal, catégorie : `client-core/src/app/model/tests/admin_names.rs` `a_channel_and_a_category_are_renamed` ; GIF : `client-core/src/app/model/tests/gifs/library.rs` `a_renamed_gif_keeps_its_place` ; serveur : `client-core/src/app/model/tests/admin_server_name.rs` `the_server_is_renamed` ; pseudo, onglet et fiche : `client-core/src/app/model/tests/admin_members.rs` `the_pencil_renames` ; `client-core/src/app/model/tests/member_card_name.rs` `enter_renames_the_member` ; dossier et groupe : `client-core/src/app/model/tests/gesture_name.rs` `a_folder_is_renamed_by_its_pencil`, `the_pencil_opens_the_name_in_place` ; un seul composant : `client/src/views/tests/gestures.rs` `no_view_draws_its_own_pencil_or_trash` | | T253.1, T258.5, T263.1 |
| **F574** où supprimer | Message, aperçu, participant, trois photos, accroche, lien et expulsion d'un membre, thème importé, file, tout arrêter, mot de passe, domaines, thème du serveur : une ligne chacun, `client-core/src/app/model/tests/gesture_lines.rs` `one_press_sends_nothing_and_the_second_sends_once`, `what_was_given_up_is_pressed_twice_again`, `what_is_gone_waits_no_more` ; canal, catégorie : `client-core/src/app/model/tests/admin_names.rs` `the_second_press_deletes` ; lien de mon profil, dossier : `client-core/src/app/model/tests/gesture_arm.rs` `the_second_press_deletes`, `the_menu_stays_open_after_the_first_press` ; GIF : `client-core/src/app/model/tests/gifs/library.rs` `a_removed_gif_leaves_its_place_alone` ; expulser depuis l'onglet : `client-core/src/app/model/tests/admin_members.rs` `the_second_press_kicks` ; **fenêtres gardées** : `client-core/src/app/model/tests/admin_members.rs` `a_ban_is_prepared_under_the_row` ; `client-core/src/app/model/tests/member_card_admin.rs` `an_admin_kicks_bans_and_promotes_from_the_card` ; `client-core/src/app/model/tests/storage_cleanup.rs` `a_cleanup_is_shown_then_confirmed` ; `client-core/src/app/model/tests/storage_settings.rs` `a_shorter_duration_is_shown_first` ; `client-core/src/app/model/tests/navigation.rs` `the_server_menu_removes_the_server` ; `client-core/src/app/model/tests/direct/groups.rs` `leaving_asks_first_and_cancel_sends_nothing` ; `client-core/src/app/model/tests/themes.rs` `a_theme_of_the_same_name_is_replaced_only_once_confirmed` ; `client-core/src/app/model/tests/identity.rs` `export_and_import_with_warning` | « Un seul clic n'envoie rien » est vérifié pour chaque ligne de l'exigence | T258.1 à T258.6 |

### La page d'administration

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F575** page plein écran | Réservée aux admins : `client-core/src/app/model/tests/admin.rs` `admin_menu_only_for_admins` ; onglets, dans l'ordre : `client/src/root/keyboard/tests.rs` `tab_stays_on_the_administration_page` ; non lus, fond, vidéo, bandeau : `client-core/src/app/model/tests/admin_page.rs` `a_message_behind_the_page_stays_unread`, `the_backdrop_stops_behind_the_page`, `the_banner_closes_on_the_page` ; `client-core/src/app/model/tests/playback/visibility.rs` `each_window_over_the_call_hides_it` ; `client-core/src/app/model/tests/notices.rs` `the_time_runs_on_the_administration_page` ; `client-core/src/app/model/tests/admin_page.rs` `another_tab_starts_clean` | L'ordre des sept onglets n'était vérifié que pour le premier et le dernier : renforcé par T264 | T256.1, T256.6 |
| **F576** largeurs | `client/src/views/tests/admin_channels.rs` `the_width_of_the_settings`, `nothing_is_cut_at_any_width`, `without_a_channel_nothing_covers_the_list`, `a_refusal_is_said_over_the_list` ; `client/src/views/tests/admin_gifs.rs` `a_cell_holds_its_commands`, `the_grid_takes_the_height_left` ; `client/src/views/tests/admin_members.rs` `a_row_holds_its_commands`, `the_ban_opens_under_the_row` ; `client/src/views/tests/admin_theme/placed.rs` `the_trash_of_the_theme_does_not_move` | Les cinq largeurs demandées, pour « Canaux ». « Serveur », « Stockage » et « Aperçus de liens » n'ont pas de test de largeur | T256.1, T259.3, T263.2 |
| **F577** vocal | `client-core/src/app/model/tests/admin_page.rs` `my_voice_is_on_the_page` | **Plus faible** : que le partage et les raccourcis continuent n'a pas de test propre | T256.2 |
| **F578** Échap | `client-core/src/app/model/tests/admin_page_escape.rs` `a_dropdown_before_a_field`, `what_waits_then_the_ban`, `the_ban_then_the_card`, `a_step_of_the_card_before_the_card`, `the_card_before_the_shown_deletion`, `the_shown_deletion_before_the_settings` ; `client-core/src/app/model/tests/admin_names.rs` `escape_goes_from_the_field_to_the_settings` ; `client/src/views/admin_moves/tests.rs` `escape_gives_up_the_drag` | Chaque paire voisine de la liste | T256.3 |
| **F579** rôle perdu, coupure | `client-core/src/app/model/tests/admin_page_away.rs` `the_page_closes_with_the_role`, `the_page_closes_when_thrown_out`, `the_page_waits_for_its_server`, `the_page_is_up_to_date_after_a_cut` ; `client-core/src/app/model/tests/admin_server_name.rs` `a_page_lost_while_typing_sends_and_says_nothing`, `a_page_lost_while_preparing_a_ban_bans_nobody` ; `client-core/src/app/model/tests/gifs/library/renewed.rs` `the_grid_stays_during_a_cut` ; `client-core/src/app/model/tests/gesture_lines/tabs.rs` `nothing_is_asked_while_the_server_is_away` | Le gris des commandes n'a pas de test | T256.4 |

### Onglet « Canaux »

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F580** la liste | `client-core/src/app/model/tests/admin_channels.rs` `the_list_follows_the_left_bar`, `a_row_says_what_it_does` ; `client/src/views/tests/admin_channels.rs` `the_rows_and_their_commands` | Le signe et le trait des catégories sont lus dans le code | T259.1, T259.5 |
| **F581** ranger | **Cas demandés**, vers le haut et vers le bas : `client-core/src/app/model/tests/admin_moves.rs` `a_channel_moves_within_its_category`, catégorie vide et « sans catégorie » : `client-core/src/app/model/tests/admin_moves.rs` `a_channel_changes_category`, liste changée pendant le geste : `client-core/src/app/model/tests/admin_moves.rs` `the_place_is_that_of_the_list_when_let_go` ; `client-core/src/app/model/tests/admin_moves.rs` `a_category_moves_with_its_channels`, `the_arrows_go_through_the_categories`, `an_arrow_waits_for_the_move_before`, `nothing_moves_without_the_server_or_the_right` ; au pointeur : `client/src/views/admin_moves/tests.rs` `a_channel_is_dropped_where_the_pointer_is`, `a_category_is_dropped_around_a_whole_group`, `there_is_no_hole_in_the_list`, `the_list_changes_during_the_drag`, `a_long_list_scrolls` ; **vrai serveur** : `client-core/tests/admin_moves.rs` `the_server_puts_each_row_where_the_list_said` | **Plus faible** : aucun test ne voit la ligne qui montre la place ; le défilement au bord est joué image par image | T260.1 à T260.6 |
| **F582** créer | `client-core/src/app/model/tests/admin.rs` `create_categories_and_channels` ; `client-core/src/app/model/tests/admin_channels.rs` `the_field_of_a_new_category`, `the_category_of_a_new_channel` ; `client/src/views/tests/admin_channels.rs` `nothing_is_cut_at_any_width` | | T259.1, T259.3 |
| **F583** réglages d'un canal | `client-core/src/app/model/tests/admin_channels.rs` `the_gear_shows_the_settings`, `a_deleted_channel_empties_its_settings`, `the_settings_follow_the_server`, `nothing_opens_without_its_channel` ; `client/src/views/tests/admin_channels.rs` `the_gear_and_the_cross`, `the_settings_are_in_no_deferred_layer` | La phrase « Ouvrez les réglages d'un canal… » et les titres des groupes n'ont pas de test : lus dans le code par T264 | T259.1, T259.4 |

### Onglets « Membres » et « GIF »

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F584** trois groupes | Serveur : `server/tests/member_lists.rs` `the_last_one_gone_comes_first`, `pages_have_neither_hole_nor_double_while_the_list_moves`, `the_bans_are_listed_from_the_most_recent`, `a_search_filters_both_lists`, `a_member_lists_nobody`, `server/tests/members_changed.rs` `a_departure_is_told_once_its_date_is_written`, `an_admin_who_acts_is_told_with_the_others`, `an_applied_configuration_is_told`, `an_edited_file_is_told`, `a_redeemed_token_is_told`, `server/src/members/bans.rs` `a_ban_is_found_by_what_is_shown_of_it` ; `server/src/rights/members.rs` `only_admins_list_the_members` ; client : `client-core/src/app/member_lists/tests.rs` `moves_during_see_more`, `moves_during_a_reading`, `bans_have_pages`, `client-core/src/app/model/tests/admin_member_lists.rs` `three_groups_with_their_number`, `see_more_while_the_list_moves`, `the_number_follows_a_page_not_loaded`, `client-core/src/app/model/tests/admin_member_groups.rs` `a_search_filters_the_three_groups` ; **vrai serveur** : `client-core/src/app/runtime/tests/members.rs` `the_pages_follow_the_server` | Sans trou ni doublon : prouvé des deux côtés. Qui part peut n'être dans aucun groupe pendant une seconde environ | T262.1, T262.4 |
| **F585** ligne d'un membre | `client-core/src/app/model/tests/admin_members.rs` `only_the_connected_are_kicked`, `the_second_press_kicks`, `the_role_is_a_dropdown`, `the_last_admin_is_not_demoted`, `the_pencil_renames`, `my_row_has_no_command`, `a_ban_is_prepared_under_the_row`, `a_ban_is_lifted_in_one_click`, `timed_and_permanent_bans` ; `client-core/src/app/panels/admin/members.rs` `ban_durations` ; `client/src/views/tests/admin_members.rs` `the_presses_of_a_row`, `the_ban_opens_under_the_row` ; **vrai serveur**, pseudo, rôle et bannissement d'un absent : `client-core/src/app/runtime/tests/members.rs` `an_offline_member_is_changed_banned_and_forgiven` | La photo ne s'ouvre qu'à la souris. Le choix sans fin s'appelle « Définitif », comme avant, et non « définitivement » | T262.2, T262.5 à T262.7 |
| **F586** dernière connexion | [Tableau à part](#les-trois-exigences-à-tests-imposés) | | T262.3, T262.6, T264.1 |
| **F587** fiche sur la page | `client-core/src/app/model/tests/admin_page.rs` `a_card_opens_over_the_page`, `my_profile_leaves_the_page` ; **cas demandés**, ma fiche : `client-core/src/app/model/tests/member_card_name.rs` `my_card_has_neither_pencil_nor_trash`, clic dehors avec un nom valide, invalide, inchangé : `client-core/src/app/model/tests/member_card_name.rs` `a_press_outside_closes_the_card_with_its_name` ; `client-core/src/app/model/tests/member_card_name.rs` `a_refusal_after_the_card_is_said_in_the_banner`, `the_administration_stays_under_the_card` | | T256.5, T258.5 |
| **F588** GIF | `client-core/src/app/model/tests/gifs/library.rs` `the_search_filters_the_whole_library`, `see_more_goes_on_with_the_search`, `a_renamed_gif_keeps_its_place`, `a_removed_gif_leaves_its_place_alone`, `an_emptied_grid_asks_for_the_rest`, `one_letter_shows_the_whole_library` ; **cas demandé** : `client-core/src/app/model/tests/gifs/library.rs` `the_answer_of_an_old_search_is_ignored` ; `client/src/views/tests/admin_gifs.rs` `each_command_names_its_gif` ; **vrai serveur** : `client-core/src/app/runtime/tests/gifs.rs` `three_imports_one_false_then_rename_and_remove` | Ce que fait un autre admin ne se voit qu'à la prochaine lecture | T261.1 à T261.4 |

### En-tête du serveur et vocal

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F589** maison | `client/src/views/home_button/tests.rs` `the_house_is_left_of_the_centred_search`, `the_house_keeps_its_place_offline`, `the_house_leads_home_by_click_and_keyboard` ; `client-core/src/app/model/tests/navigation.rs` `the_keyboard_reaches_the_house_of_a_server` | À 860 pixels, avec les boutons du système de la plate-forme qui lance le test : macOS ici, Windows en CI. Qu'elle ne déplace pas la fenêtre est lu dans le code | T254.1, T254.2, T254.4 |
| **F590** bandeaux de 68 pixels | `client/src/views/tests/banners.rs` `the_banners_have_one_height`, `the_call_banner_cuts_nothing` | **Plus faible** : les mesures et le code des vues sont lus, rien n'est mis en page | T254.1, T254.3, T254.5 |
| **F591** voix | [Tableau à part](#les-trois-exigences-à-tests-imposés) | | T252.1 à T252.3 |

## Les trois exigences à tests imposés

**F569 : la corbeille**

| Demandé | Test |
| --- | --- |
| 499 et 500 ms | `client-core/src/app/arming.rs` `the_second_press_counts_from_500_ms`, `a_press_too_soon_does_not_start_the_wait_again` ; `client-core/src/app/model/tests/gesture_arm.rs` `a_press_before_500_ms_does_not_count` |
| 4 secondes | `client-core/src/app/arming.rs` `it_waits_four_seconds` ; `client-core/src/app/model/tests/gesture_arm.rs` `it_goes_back_to_normal_after_four_seconds` |
| Autre cible | `client-core/src/app/arming.rs` `another_target_takes_the_place` ; `client-core/src/app/model/tests/gesture_arm.rs` `only_one_target_waits` |
| Liste réordonnée entre les deux clics | `client-core/src/app/model/tests/gesture_arm.rs` `a_list_in_another_order_loses_the_right_one` |
| Entrée maintenue | `client/src/views/tests/gestures.rs` `a_held_enter_presses_a_trash_once` |
| Le reste du texte : Échap, clic ailleurs, élément disparu, déjà supprimé, même endroit, coche à droite de la question | `client-core/src/app/model/tests/gesture_arm.rs` `escape_gives_it_up_first`, `a_press_elsewhere_gives_it_up`, `another_action_or_another_tab_gives_it_up`, `a_gone_element_waits_no_more` ; `client-core/src/app/model/tests/admin_names.rs` `already_deleted_is_no_error` ; `client-core/src/app/model/tests/gifs/library.rs` `a_gif_already_gone_leaves_the_grid` ; `client/src/views/tests/gestures.rs` `the_second_press_is_at_the_same_place`, `the_question_is_on_the_left_of_the_check`, `a_command_beside_an_armed_trash_runs` |

**F586 : la dernière connexion**

| Demandé | Test |
| --- | --- |
| Pour un admin, un Invisible et un hors ligne : mêmes messages | `server/tests/members_invisible.rs` `an_invisible_member_is_told_like_one_who_left`, `leaving_voice_invisible_is_told_like_leaving_the_server`, la même histoire jouée sur deux serveurs ; `server/tests/member_lists.rs` `an_invisible_member_is_offline_unless_in_voice` |
| Même forme de ligne | `client-core/src/app/model/tests/admin_member_groups.rs` `an_invisible_member_is_a_member_gone`, `an_invisible_member_in_voice_is_online` |
| Tous les passages d'un statut à l'autre | `server/tests/last_seen.rs` `both_ways_between_shown_and_invisible_are_dated`, `the_last_of_fast_passages_is_kept`, `a_replaced_session_is_dated_through_the_new_one` ; `server/src/hub/roster/entries/tests.rs` `turning_invisible_is_a_departure`, `an_invisible_session_is_never_seen`, `every_way_out_is_a_departure`, `every_way_out_of_sight_makes_someone_offline` ; `client-core/src/app/runtime/tests/members.rs` `an_invisible_member_moves_with_the_voice` |
| Départ après une longue connexion | `server/tests/last_seen.rs` `a_departure_after_a_long_connection_is_dated` |
| Arrêt du serveur | `server/tests/last_seen_stop.rs` `the_stop_of_the_server_is_a_departure`, `the_stop_waits_for_its_dates` |
| Le reste du texte : expulsion, première venue en Invisible, membre d'avant la mise à jour, connexion refusée, rien de gardé d'un Invisible, mots affichés | `server/tests/last_seen.rs` `a_kick_and_a_ban_are_dated`, `a_newcomer_in_invisible_has_their_arrival_date`, `a_member_without_a_date_gets_one_once_shown`, `a_refused_connection_is_not_dated`, `an_invisible_visit_leaves_no_trace` ; `server/src/storage/migrations/tests_0028.rs` `members_already_there_have_no_date_and_new_ones_do` ; `server/tests/last_seen_log.rs` `the_logs_say_nothing_of_an_invisible_session` ; `client-core/src/i18n/admin_members.rs` `last_time_seen_in_words` ; `client-core/src/app/last_seen.rs` `each_unit_starts_where_the_former_ends`, `yesterday_starts_after_half_a_day` |

« Si le serveur s'arrête brutalement, il reste la date de sa connexion » : le premier contrôle de `a_departure_after_a_long_connection_is_dated` lit cette date en base, la personne encore connectée. **Aucun test ne tue vraiment le serveur** (T264.1).

**F591 : la voix**

| Demandé | Test |
| --- | --- |
| 100 arrivées sur la négociation | `server/src/voice/peer/tests/arrivals.rs` `a_hundred_arrivals_are_all_heard` |
| 70 sur un vrai serveur | `server/tests/voice_arrivals.rs` `seventy_arrivals_are_all_heard`, qui vérifie aussi qu'aucune voix n'arrive sous un autre nom |
| Canal plein dont tout le monde change | `server/src/voice/peer/tests/arrivals.rs` `a_full_channel_changes_entirely_while_the_answers_are_late`, 50 personnes et une musique |
| Le reste : offre abandonnée, repos d'une ligne, plafond | `server/src/voice/peer/tests/arrivals.rs` `a_line_reopened_by_an_abandoned_offer_is_reopened_again`, `a_line_put_to_rest_by_an_abandoned_offer_is_put_to_rest_again`, `a_full_channel_of_large_identifiers_fits_in_an_offer` ; `server/src/voice/tracks/tests.rs` `a_line_rests_before_it_carries_another_voice`, `rollback_puts_the_lines_back_in_the_session`, `at_the_limit_the_oldest_free_line_serves_without_rest`, `beyond_the_limit_an_arrival_waits_for_a_free_line` |

## Exigences plus anciennes, modifiées par la V1.15

| Exigence | Tests | À savoir |
| --- | --- | --- |
| F40, F65 page au lieu d'une fenêtre | `client-core/src/app/model/tests/admin.rs` `admin_menu_only_for_admins` ; `client-core/src/app/model/tests/settings_page.rs` `server_menu_follows_the_role` | |
| F41 bannir un absent, lever | `client-core/src/app/runtime/tests/members.rs` `an_offline_member_is_changed_banned_and_forgiven` ; `client-core/src/app/model/tests/admin_members.rs` `timed_and_permanent_bans`, `a_ban_is_lifted_in_one_click` | |
| F68 aucun clic ne ferme la page | `client-core/src/app/model/tests/popups.rs` `no_outside_click_closes_the_administration` | |
| F165 maison | `client/src/views/tests/banners.rs` `the_house_replaces_the_back_link` ; `client/src/views/home_button/tests.rs` `the_house_leads_home_by_click_and_keyboard` ; `client-core/src/app/model/tests/home.rs` `back_to_home_opens_home` | Le premier lit le code |
| F166 pas de barre d'appel sur la page | `client-core/src/app/model/tests/admin_page.rs` `my_voice_is_on_the_page` | |
| F176 dossier | `client-core/src/app/model/tests/gesture_name.rs` `a_folder_is_renamed_by_its_pencil` ; `client-core/src/app/model/tests/gesture_arm.rs` `the_menu_stays_open_after_the_first_press` ; `client-core/src/app/model/tests/library.rs` `a_new_folder_opens_in_rename`, `the_folder_menu_and_deletion` | |
| F180 en-tête en haut du panneau | `client-core/src/app/model/tests/call.rs` `the_channel_panel_keeps_categories_and_counts_voice` ; `client/src/views/tests/banners.rs` `the_banners_have_one_height` | L'ordre à l'écran n'est pas testé (T254.1) |
| F251 GIF | `client-core/src/app/model/tests/gifs/library.rs` `a_removed_gif_leaves_its_place_alone` ; `server/tests/gifs_send.rs` `a_removed_gif_stays_in_its_messages` | |
| F258 durées sans « Appliquer » | `client-core/src/app/model/tests/storage_settings.rs` `a_longer_duration_is_applied_at_once`, `a_shorter_duration_is_shown_first`, `a_refused_duration_goes_back` ; `client-core/src/app/runtime/tests/storage_settings.rs` `a_shorter_retention_is_shown_then_applied` | |
| F283, F310 fiche | `client-core/src/app/model/tests/member_card_name.rs` `enter_renames_the_member`, `a_refusal_stays_under_the_nickname` ; `client-core/src/app/model/tests/member_card_admin.rs` `an_admin_kicks_bans_and_promotes_from_the_card` ; `client-core/src/app/model/tests/gesture_lines.rs` `one_press_sends_nothing_and_the_second_sends_once` | |
| F286 expulser un Invisible en vocal seulement | `server/tests/profile_invisible.rs` `kicking_an_invisible_member_outside_voice_is_not_found` ; `client-core/src/app/model/tests/member_card_admin.rs` `kick_and_voice_follow_what_is_seen` ; `client-core/src/app/model/tests/admin_members.rs` `only_the_connected_are_kicked` | |
| F302, F362, F377 photos sans boîte | `client-core/src/app/model/tests/profile_autosave.rs` `the_trash_removes_my_picture` ; `client-core/src/app/model/tests/server_photo.rs` `the_trash_removes_the_picture`, `the_trash_stays_after_a_refused_file_or_during_a_preparation` ; `client-core/src/app/model/tests/gesture_lines.rs` `one_press_sends_nothing_and_the_second_sends_once` | |
| F379, F380 groupe | `client-core/src/app/model/tests/gesture_name.rs` `the_pencil_opens_the_name_in_place`, `an_unnamed_group_opens_empty_and_only_its_manager_renames` ; `client-core/src/app/model/tests/direct/participants.rs` `the_right_click_opens_the_entry_on_that_participant`, `what_waited_goes_with_the_right_or_the_group` | |
| F394, F395 aperçu, dans le menu | `client-core/src/app/model/tests/link_previews/removal.rs` `the_author_has_the_entry`, `an_admin_has_the_entry_in_a_channel`, `an_admin_has_the_entry_in_a_conversation`, `another_member_has_no_entry`, `the_second_press_sends_the_request` ; `client-core/tests/link_preview_admin.rs` `the_author_and_an_admin_remove_a_preview` | |
| F504, F506 thèmes | `client-core/src/app/model/tests/themes.rs` `a_theme_is_removed_once_confirmed` ; `client-core/src/app/model/tests/admin_theme.rs` `a_theme_removed_by_another_admin_takes_its_trash_away` ; `client-core/src/app/runtime/tests/server_theme/import.rs` `an_admin_gives_replaces_and_removes_a_theme` | |
| F562 files | `client-core/src/app/model/tests/playback/queue_orders.rs` `emptying_and_stopping_take_two_presses`, `what_waits_goes_with_its_queue` | « Retirer mes demandes », en un clic, est dans le premier |

## Mesures non fonctionnelles

Refaites par T264 le 31/12/2026 sur ce Mac, serveur et clients sur la même machine. La machine était chargée par d'autres programmes pendant les mesures de pages.

| Exigence | Cible | Mesuré |
| --- | --- | --- |
| Offre d'une session vocale après 1 000 arrivées, une à la fois | moins de 16 Kio | **14 089 caractères** (13,8 Kio) |
| Voix d'un nouveau venu entendue par un résident | moins de 500 ms, serveur local | **91 ms** une fois sur deux, **226 ms** au pire, sur ces 1 000 arrivées |
| Page de membres, 1 000 identités en base | moins de 100 ms | sans recherche 10,8 ms (12,7 au pire) ; recherche précise 22,1 (24,3) ; recherche large 19,8 (21,7) |
| Page de 50 membres, pseudos les plus longs | sous 48 Kio | **24 636 octets** pour une page, 18 300 pour l'autre liste |

En plus de la liste demandée :

| Mesure | Résultat |
| --- | --- |
| Offre la plus longue d'un canal plein, plus grands identifiants | 47 474 caractères, réponse 42 561 |
| Voix perdue, 50 clients, 5 canaux, 60 s, versions compilées pour la publication | 0 sur 675 000 trames, 0 mal attribuée ; délai 0,56 ms une fois sur deux, 1,75 ms 95 fois sur 100 |
| Ports ouverts par le serveur, 50 clients en vocal (`lsof`) | 1 TCP et 1 UDP, comme avant |
| Réponse à un admin, membre parti puis Invisible (médiane de 80) | promouvoir 7,4 et 8,0 ms ; rétrograder 7,4 et 8,0 ; expulser, refusé, 1,7 et 1,4 |

La dernière ligne n'a pas de cible. L'écart d'environ 0,6 ms sur les rôles est plus petit que l'étendue des mesures ; il est du même sens dans les deux cas.

Commandes, préfixées par `export PATH=/opt/homebrew/opt/rustup/bin:$PATH` :

```bash
cargo test -p disvoice-server --test voice_arrivals a_thousand_arrivals_leave_a_small_offer -- --ignored --nocapture
cargo test -p disvoice-server --test member_lists a_page_among_a_thousand_identities_is_quick -- --ignored --nocapture
cargo test -p disvoice-protocol --lib the_heaviest_pages_fit -- --nocapture
cargo test -p disvoice-server --lib a_full_channel_of_large_identifiers_fits_in_an_offer -- --nocapture
cargo test -p disvoice-server --test members_invisible answers_take_the_same_time -- --ignored --nocapture
cargo build --release -p disvoice-server -p disvoice-client-cli
./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest --server-bin ./target/release/disvoice-server --seconds 60
```

**Non mesuré**

- **Tout sur le NAS** : pas d'accès depuis cette tâche (T252.3).
- **Fluidité de la grille de GIF et de la liste des membres, et coût du client** : demandent une fenêtre ouverte, interdite ici (T261.2, T262.4).
- **Ce qui vient de la V1.13 et de la V1.14** (fond animé, changement de thème, écart entre deux personnes qui regardent, premières images, musique et recherche YouTube, voix avec musique) : demande une fenêtre, YouTube ou le NAS. Les chiffres restent ceux de la [V1.13](../v1.13/acceptance.md) et de la [V1.14](../v1.14/acceptance.md) ; ils ne sont pas repris comme des mesures de cette version.

## Écarts entre la spec et le code

[spec.md](spec.md) et [server-header.md](server-header.md) comparés au code section par section. Les écarts voulus sont déjà dans [decisions.md](decisions.md) (X167 à X189, et « Deux demandes plutôt qu'une »). **Ce qui n'y était pas**, noté depuis en X190 à X192 :

- **« Définitif »** au lieu de « définitivement » dans la durée d'un bannissement : le mot d'avant, gardé dans l'onglet et dans la fiche.
- **La photo d'un membre**, dans l'onglet « Membres », ne s'ouvre pas au clavier. La spec ne demande le clavier que pour le crayon, la corbeille et la croix ; le reste de la page l'a.
- **Après Entrée**, le focus ne revient pas sur le crayon. La spec n'en dit rien.
- **Documents en retard, corrigés ici** : la spec et l'en-tête disaient « Rien n'est codé » ; la liste des fichiers de `decisions.md` citait `admin_retention.rs`, qui n'existe plus ; `PROTOCOL.md` disait que les clients ne demandent pas encore les listes de membres.

## Choix pris en route, à valider

D46 à D60 et X167 à X172 sont déjà acceptés par Bastien. Restent X173 à X192, les plus visibles d'abord ; détail dans [decisions.md](decisions.md#choix-pris-pendant-le-développement).

**À regarder en premier**

- **X184** : la recherche de GIF n'attend pas : une demande à la fois, la dernière frappe gagne. Un GIF renommé reste affiché même s'il ne répond plus à la recherche.
- **X181** : l'engrenage du canal ouvert referme ses réglages. Raccourcir une durée pendant un nettoyage est refusé.
- **X185** : glisser un canal : la moitié survolée décide du côté. Échap annule le glisser et ne ferme rien d'autre.
- **X178** : « Retour au serveur » ferme tout d'un coup ; changer d'onglet abandonne ce qui est en cours, sauf le texte tapé.
- **X189** : sous 12 heures, la dernière connexion se dit en heures, même si c'était la veille.

**Visibles**

- **X182** : les corbeilles disent « Supprimer ? », un aperçu et un participant « Retirer ? ». La photo a sa ligne dans la fiche.
- **X186** : « Rendre public » n'est plus affiché quand le serveur l'est déjà.
- **X188** : pendant une recherche de membres, les lignes déjà là restent, filtrées et sans nombre, jusqu'à la réponse.
- **X174** : une ligne qui quitte l'écran sans clic enregistre le nom s'il est valide.
- **X175** : Entrée déclenche crayon et corbeille, pas Espace.
- **X183**, **X187** : ce que devient un nom en cours de saisie quand une fenêtre arrive, que le serveur s'arrête ou qu'on perd la page.
- **X180** : le début de la clé ne trouve qu'un banni jamais venu.

**Techniques**

- **X176** : le journal du serveur ne dit plus rien de la connexion d'un Invisible.
- **X177**, **X179** : quand `members_changed` part, pour ne pas trahir un Invisible.
- **X173** : l'étiquette d'une ligne vocale ne nomme plus personne.

## Limites connues

**Pas encore vu ni entendu**

- Rien de la version n'a été regardé à l'écran, sous aucun système ; la grille animée de 50 GIF et une longue liste de membres ne sont pas mesurées (T261.2).
- La voix n'a été essayée ni sur le NAS, ni sur un réseau qui perd des paquets, ni à l'oreille.

**Voix**

- Au-delà de 50 personnes dans un canal, la voix des suivantes peut manquer ; le journal du serveur le dit (X172).
- Au plafond de 50 lignes, un paquet très en retard peut sortir sous un autre nom. Il faut un canal plein qui change vite.
- Des arrivées très rapprochées peuvent monter une session à 50 lignes jusqu'à la sortie : tout s'entend, avec des offres de 48 Ko.

**Membres**

- Un Invisible qui sort du vocal se devine : tout le monde l'a vu, puis sa ligne dit une date plus ancienne. C'est la règle de la spec.
- Changer le rôle d'un Invisible ne prend pas exactement le même temps que pour un absent ([mesure](#mesures-non-fonctionnelles)).
- Si la base refuse encore d'écrire au dernier essai de l'arrêt, ces dates sont perdues, avec un avertissement au journal.
- Un admin nommé dans le fichier mais jamais venu n'est pas dans la liste. Le pseudo d'un banni n'est pas libéré.

**Interface**

- Page refermée puis rouverte avant la réponse à une durée de garde : le choix suivant part de l'ancienne valeur.
- Ce que fait un autre admin dans la banque de GIF ne se voit qu'à la prochaine lecture.
- Flèche tenue sur une poignée, la ligne avance au rythme des réponses du serveur.

Les limites de la [`0.14.0-beta.3`](../v1.14/acceptance.md#limites-connues-de-la-0140-beta3) ne changent pas, sauf la voix perdue après de nombreuses arrivées, corrigée.

## Essais à la main

Aucun n'est fait. Les 55 essais T252.1 à T264.2 sont dans [manual-tests.md](manual-tests.md). T264 en ajoute deux : le serveur tué net, et l'ancienne version refusée des deux côtés. 15 essais plus anciens sont retirés : [liste et raisons](../MANUAL-TESTS.md#annexe--essais-retirés).

## Vérifié par la CI seulement

- Le client sous Windows : compilation et tests, dont la place de la maison à côté des boutons de la fenêtre.
- Les images Docker du serveur et de la musique, sous Linux.

T264 n'a pas de CI à elle : la sienne est à lire après la fusion.

## Tests ajoutés par T264

| Exigence | Test | Ce qui manquait |
| --- | --- | --- |
| F568 | `client-core/src/app/text_field/tests/arrival.rs` `a_pencil_selects_the_name_it_opens` | Rien ne vérifiait que le champ ouvert par un crayon sélectionne vraiment son texte |
| F575 | `client/src/root/keyboard/tests.rs` `tab_stays_on_the_administration_page`, renforcé | Seuls le premier et le dernier onglet étaient vérifiés ; maintenant les sept, dans l'ordre |

Aucun code du produit n'a changé, hors le numéro de version.

## Résultats

Commandes passées par T264 sur l'arbre complet, avec la version `0.15.0-beta.1` :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | aucun avertissement sur notre code |
| `cargo nextest run --workspace --no-fail-fast`, sans le test du délai de la voix | 6 935 réussis, 0 échec, 7 ignorés |
| `cargo test -p disvoice-client-core --lib software_delay_of_the_voice_chain_stays_under_80_ms`, seul comme en CI | réussi, 67,4 ms |
| `cargo test --doc --workspace` | réussi |
| Script des tests cités (ci-dessous) | 278 citations, 245 couples fichier et test distincts, tous trouvés, aucun ignoré |
| Liens et ancres de toute la documentation | tous bons, hors trois exemples de syntaxe dans les pages V1.5 |

Les 7 ignorés sont des mesures : les trois du serveur ont été lancées [plus haut](#mesures-non-fonctionnelles), les quatre du partage d'écran et des webcams ne l'ont pas été.

Script, lancé depuis la racine du dépôt :

```python
import re, os
cited, missing, ignored = [], [], []
for line in open("docs/v1.15/acceptance.md", encoding="utf-8"):
    if not line.startswith("| "):
        continue
    path = None
    for name in re.findall(r"`([^`]+)`", line):
        if name.endswith(".rs"):
            path = name
            full = os.path.join("crates", path)
            src = open(full, encoding="utf-8").read() if os.path.exists(full) else ""
        elif path and re.fullmatch(r"[a-z0-9]+(_[a-z0-9]+)+", name):
            cited.append((path, name))
            m = re.search(r"((?:[^\n]*\n){0,4})[^\n]*\bfn " + re.escape(name) + r"\s*\(", src)
            if not m or not re.search(r"#\[((tokio|gpui)::)?test\b", m.group(1)):
                missing.append((path, name))
            elif "#[ignore" in m.group(1):
                ignored.append((path, name))
print(len(cited), len(set(cited)), "missing", missing, "ignored", ignored)
```
