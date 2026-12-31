# Disvoice V1.15 — Tâches terminées

Partie V1.15 de [HISTORY.md](../HISTORY.md).

## Étape 144

- [x] **T252** — Serveur : voix perdue (dev senior, sensible).
  - **Fait le 30/12/2026** : lignes de l'offre réutilisées (`voice/tracks.rs`), repos d'une seconde, plafond de 50, avertissement au journal, abandon d'une offre défait aussi dans str0m (`voice/peer.rs`, `abandon_offer`). L'heure est passée en paramètre. `PROTOCOL.md` dit qu'un `mid` est réutilisé.
  - **La panne d'abord** : les deux tests, écrits avant la correction, échouaient à la 61e arrivée.
  - **F591** : `a_hundred_arrivals_are_all_heard`, `a_full_channel_changes_entirely_while_the_answers_are_late`, `a_line_reopened_by_an_abandoned_offer_is_reopened_again`, `a_line_put_to_rest_by_an_abandoned_offer_is_put_to_rest_again`, `rollback_puts_the_lines_back_in_the_session`, `a_line_rests_before_it_carries_another_voice`, `a_full_channel_of_large_identifiers_fits_in_an_offer`, `at_the_limit_the_oldest_free_line_serves_without_rest`, `beyond_the_limit_an_arrival_waits_for_a_free_line` ; vrai serveur : `seventy_arrivals_are_all_heard`. Mesure, ignorée par défaut : `a_thousand_arrivals_leave_a_small_offer`.
  - **Mesures** : [decisions.md](decisions.md#mesures-de-t252-30122026).
  - **Limites** : au plafond, un paquet très en retard peut sortir sous un autre nom ; la règle de repos est prouvée avec une horloge fausse, pas avec un paquet retardé sur un réseau.
  - **Revue** : `code-review medium`, aucune remarque ; lignes, abandon d'offre et protocole lus par l'orchestrateur.
- [x] **T254** — Client : en-tête et maison (dev junior, simple).
  - **Fait le 30/12/2026** : maison dans la barre du haut (`views/home_button.rs`), posée à part de la recherche ; « ← Accueil » supprimé du panneau des canaux et de l'écran hors ligne ; bandeaux du serveur, du canal, d'un message privé et de la vue d'appel à 68 pixels (mesure `banner`).
  - **Exigences** : F165 : `the_house_replaces_the_back_link`, `the_keyboard_reaches_the_house_of_a_server` ; F589 : `the_house_is_left_of_the_centred_search`, `the_house_keeps_its_place_offline`, `the_house_leads_home_by_click_and_keyboard` ; F590 : `the_banners_have_one_height`, `the_call_banner_cuts_nothing`.
  - **Limites** : rien vu à l'écran ; les tests de hauteur lisent les mesures et le texte des vues, pas un rendu ; la maison ne déplace pas la fenêtre d'après le code seulement (T254.2).
  - **Revue** : `code-review medium` par un agent Opus, deux remarques, corrigées : Tab faisait sortir de la saisie vers la maison (`tab_stays_in_the_composer_of_a_channel_alone`).

## Étape 145

- [x] **T253** — Client : crayon et corbeille (dev senior, normale).
  - **Fait le 30/12/2026** : `inline_edit.rs` et `arming.rs` dans `client-core/app`, `model/gestures.rs`, composants `inline_name` et `confirm` dans `client/views/widgets`. Premiers usages : nom d'un groupe et d'un dossier, lien de mon profil, « Supprimer le dossier ». La fenêtre du nom de groupe n'existe plus.
  - **Preuves de départ** : clic ailleurs et menu ouvert tiennent sans repli ; Entrée tenue a demandé le repli pour le champ, qui lit la touche à l'appui.
  - **F568** : `a_press_in_the_void_leaves_the_field`, `enter_and_a_press_elsewhere_save`, `a_press_on_a_command_leaves_then_runs_it`, `a_press_on_another_place_saves_and_goes_there`, `a_refusal_after_another_field_opened_goes_to_the_banner`, `a_gone_row_closes_the_field_and_says_so`, `a_name_changed_by_another_keeps_my_typing`, `the_row_keeps_its_height`.
  - **F569** : `a_press_before_500_ms_does_not_count`, `it_goes_back_to_normal_after_four_seconds`, `only_one_target_waits`, `a_list_in_another_order_loses_the_right_one`, `a_held_enter_presses_a_trash_once`, `escape_gives_it_up_first`, `a_press_elsewhere_gives_it_up`, `a_gone_element_waits_no_more`.
  - **F570, F572, F176, F379** : `the_menu_stays_open_after_the_first_press`, `a_closed_menu_waits_no_more`, `a_named_button_and_an_icon_ask_in_place`, `the_keyboard_reaches_the_folders_and_my_links`, `the_pencil_of_a_group_is_reached_by_tab`, `a_held_enter_opens_the_field_and_does_not_submit_it`, `a_folder_is_renamed_by_its_pencil`. `no_view_draws_its_own_pencil_or_trash` garde les deux composants uniques.
  - **Limites** : rien vu à l'écran ; après Entrée, le focus ne revient pas sur le crayon.
  - **Revue** : `code-review medium`, quatre remarques, toutes corrigées.
- [x] **T255** — Serveur : dernière connexion (dev senior, sensible).
  - **Fait le 30/12/2026** : toute entrée, sortie ou changement de statut passe par `hub/roster/entries.rs` ; la règle « noté ou non » est `noted` (`visibility.rs`) ; le registre date et envoie sans attendre la base (`hub/sightings.rs`) ; une seule tâche écrit, dans l'ordre du registre (`members/last_seen.rs`) ; l'arrêt attend ses dates. Migration `0028`. Une session admise après l'ordre d'arrêt est refusée.
  - **F586 (dates)** : `members_already_there_have_no_date_and_new_ones_do`, `an_invisible_visit_leaves_no_trace`, `a_newcomer_in_invisible_has_their_arrival_date`, `both_ways_between_shown_and_invisible_are_dated`, `a_refused_connection_is_not_dated`, `a_replaced_session_is_dated_through_the_new_one`, `a_departure_after_a_long_connection_is_dated`, `a_kick_and_a_ban_are_dated`, `every_way_out_is_a_departure`, `the_stop_of_the_server_is_a_departure`, `the_stop_waits_for_its_dates`, `the_last_of_fast_passages_is_kept`, `a_date_refused_by_the_database_is_written_later`, `the_logs_say_nothing_of_an_invisible_session`.
  - **Reste à T257** : la liste, `members_changed`, et la preuve qu'un admin reçoit les mêmes messages pour un Invisible et un hors ligne.
  - **Limite** : si la base échoue encore au dernier essai de l'arrêt, ces dates sont perdues, avec un avertissement au journal.
  - **Revue** : `code-review medium`, trois remarques, deux corrigées, une écartée (une connexion qui échoue après l'entrée au registre est datée : les autres l'ont vue). Registre, écriture et arrêt lus par l'orchestrateur.

## Étape 146

- [x] **T256** — Client : page d'administration (dev senior, normale).
  - **Fait le 30/12/2026** : page plein écran sur le modèle des réglages, onglets et bloc vocal à gauche (`views/admin.rs`, `views/admin_nav.rs`, `model/admin/page.rs`), fiche par-dessus la page, Tab, Échap, fermeture et reconnexion. `admin.rs` est découpé par onglet dans `view`, `model`, `panels` et `intent`.
  - **F68, F575** : `no_outside_click_closes_the_administration`, `a_message_behind_the_page_stays_unread`, `the_backdrop_stops_behind_the_page`, `the_banner_closes_on_the_page`, `tab_stays_on_the_page`, `another_tab_starts_clean`, `each_window_over_the_call_hides_it`.
  - **F577, F166** : `my_voice_is_on_the_page`. **F578** : `admin_page_escape` (six tests ; les réglages du canal viennent avec T259).
  - **F579** : `the_page_closes_with_the_role`, `the_page_closes_when_thrown_out`, `the_page_waits_for_its_server`, `the_page_is_up_to_date_after_a_cut`.
  - **F587, X171** : `a_card_opens_over_the_page`, `my_profile_leaves_the_page`.
  - **Au passage** : un message arrivé derrière la page ou les réglages est marqué lu à leur fermeture.
  - **Limites** : page jamais vue à l'écran ; Tab n'atteint encore que les champs et la colonne de gauche.
  - **Revue** : `code-review medium`, quatre remarques, toutes corrigées.
- [x] **T257** — Protocole 16 et membres au serveur (dev senior, sensible).
  - **Fait le 30/12/2026** : `fetch_offline_members`, `fetch_bans`, `offline_members`, `bans`, `members_changed` ; `server/members/` (`offline`, `bans`, `page`), droit dans `rights/members.rs` ; règle de F321 dans `crates/text` (`matches_nickname`). Pas de migration.
  - **F586** : `an_invisible_member_is_told_like_one_who_left` et `leaving_voice_invisible_is_told_like_leaving_the_server` jouent la même histoire sur deux serveurs et comparent tout ce que reçoit l'admin ; `someone_is_offline_once_the_others_no_longer_see_them`, `every_way_out_of_sight_makes_someone_offline`, `the_admins_are_told_once_the_date_is_written`.
  - **F584** : `tests/member_lists.rs` (ordre, pages qui bougent, bannis jamais venus ou expirés, recherche, refus d'un membre, messages privés coupés), `tests/members_changed.rs` (chaque origine).
  - **Mesures** (build de développement) : page sur 1 000 identités, 11 ms, 20 à 22 ms avec recherche ; pire page, 18 300 octets (hors ligne) et 24 636 (bannis).
  - **Fuite trouvée et fermée** : avec un long historique, `set_role` répondait en 140 ms pour un absent et 3 ms pour un Invisible. Le serveur fait maintenant le même travail pour les deux (6,6 et 7,2 ms) : `answers_take_the_same_time`, à lancer avec `--ignored`.
  - **Limites** : environ 0,7 ms d'écart restent sur `set_role` ; l'annonce d'un rôle changé par la configuration quand une étape précédente échoue n'a pas de test propre.
  - **Revue** : `code-review medium`, trois remarques, toutes corrigées ; protocole, droits, listes et annonces lus par l'orchestrateur.

## Étape 147

- [x] **T259** — Client : onglet « Canaux » (dev senior, normale).
  - **Fait le 30/12/2026** : liste par catégorie avec crayon, engrenage et corbeille ; création sur une ligne ; panneau de réglages à droite, par-dessus la liste sous 1 140 pixels ; durées de garde sans « Appliquer ».
  - **F258** : `a_longer_duration_is_applied_at_once`, `a_shorter_duration_is_shown_first`, `another_choice_gives_up_what_is_shown`, `a_refused_duration_goes_back`, `a_change_of_another_admin_is_not_undone` ; vrai serveur : `a_shorter_retention_is_shown_then_applied`.
  - **F573, F574** : `a_channel_and_a_category_are_renamed`, `a_refused_name_says_why`, `the_second_press_deletes`, `already_deleted_is_no_error`.
  - **F576** : `the_width_of_the_settings`, `nothing_is_cut_at_any_width` (cinq largeurs), `without_a_channel_nothing_covers_the_list`. **F578** : `escape_goes_from_the_field_to_the_settings`, `the_shown_deletion_before_the_settings`, `a_dropdown_before_a_field`.
  - **F580** : `the_list_follows_the_left_bar`, `the_rows_and_their_commands`. **F582** : `create_categories_and_channels`, `the_field_of_a_new_category`, `the_category_of_a_new_channel`. **F583** : `the_gear_shows_the_settings`, `a_deleted_channel_empties_its_settings`, `the_settings_are_in_no_deferred_layer`.
  - **Défauts trouvés par les tests** : la page refusait le crayon ; l'onglet plantait en développement (deux survols sur un bouton).
  - **Limites** : vu seulement par un rendu hors écran ; page refermée et rouverte avant la réponse à une durée, le choix suivant part de l'ancienne valeur.
  - **Revue** : `code-review medium`, huit remarques, toutes corrigées.
- [x] **T258** — Client : gestes hors administration (dev senior, normale).
  - **Fait le 30/12/2026** : fiche (crayon, corbeilles, « Expulser ? »), message, aperçu et « Retirer du groupe » dans leur menu, ma photo et celle du serveur, thème importé, « Vider la file », « Tout arrêter », croix à la place des textes. Les fenêtres et questions remplacées n'existent plus.
  - **F569, F570, F574** : chaque ligne du § 6 est un cas de `gesture_lines/table.rs`, passé par `one_press_sends_nothing_and_the_second_sends_once`, `what_was_given_up_is_pressed_twice_again` et `what_is_gone_waits_no_more`. Dessin : `the_second_press_is_at_the_same_place`, `each_screen_draws_its_gestures_with_the_components`.
  - **F571** : `a_cross_acts_in_one_press`, `what_goes_in_one_click_has_a_cross`. **F572** : `tab_reaches_what_takes_away`.
  - **F283, F587** : `enter_renames_the_member`, `a_refusal_stays_under_the_nickname`, `a_press_outside_closes_the_card_with_its_name`, `a_refusal_after_the_card_is_said_in_the_banner`, `the_administration_stays_under_the_card`, `my_card_has_neither_pencil_nor_trash`.
  - **Fusion avec T259** : une commande à gauche d'une corbeille en attente se décalait entre l'appui et le relâchement ; la question s'en va maintenant au relâchement (`a_command_beside_an_armed_trash_runs`). `model/gestures.rs` est découpé en `names`, `waits` et `admin`.
  - **Limites** : rien vu à l'écran ; le clavier rendu à la saisie après la croix d'un fichier n'a qu'un test qui lit le code.
  - **Revue** : `code-review medium`, cinq remarques, toutes corrigées.

## Étape 148

- [x] **T261** — Client : onglet « GIF » (dev senior, normale).
  - **Fait le 30/12/2026** : grille (2 colonnes sous 1 000 pixels, 3 au-delà), recherche dans toute la banque, crayon et corbeille sous chaque GIF, place gardée, croix des résultats d'import.
  - **F588, X169** : `the_search_filters_the_whole_library`, `the_answer_of_an_old_search_is_ignored`, `one_letter_shows_the_whole_library`, `see_more_goes_on_with_the_search`, `a_renamed_gif_keeps_its_place`, `a_removed_gif_leaves_its_place_alone`, `an_emptied_grid_asks_for_the_rest`, `the_picker_keeps_its_ways` ; mise en page : `a_cell_holds_its_commands`, `the_grid_takes_the_height_left`.
  - **F251, F568, F569** : `a_refused_name_says_why`, `a_gif_already_gone_leaves_the_grid`, `a_gif_scrolled_away_gives_up` ; vrai serveur : `three_imports_one_false_then_rename_and_remove`. **F571** : `an_import_waits_for_the_end_of_a_name`.
  - **F579** : `the_grid_stays_during_a_cut`, `a_search_typed_during_a_cut_leaves_at_the_return`.
  - **Limites** : rien vu à l'écran ; ce que fait un autre admin ne se voit qu'à la prochaine lecture, comme avant.
  - **Revue** : `code-review medium`, cinq remarques, toutes corrigées.
- [x] **T260** — Client : ranger les canaux (dev senior, normale).
  - **Fait le 30/12/2026** : poignée sur chaque canal et catégorie, ligne qui montre la place, flèches du clavier, défilement au bord (`widgets/edge_scroll.rs`, sorti de la file de lecture et commun aux deux). Les boutons ↑ ↓ et le menu « Catégorie » du panneau ont disparu.
  - **F581, règles** : `a_channel_moves_within_its_category`, `a_channel_changes_category`, `a_category_moves_with_its_channels`, `the_arrows_go_through_the_categories`, `an_arrow_waits_for_the_move_before`, `the_place_is_that_of_the_list_when_let_go`, `a_move_gives_up_the_trash_that_waits`, `a_name_in_progress_is_saved_before_the_move`. **Vrai serveur** : `the_server_puts_each_row_where_the_list_said`.
  - **Interface** : `a_channel_is_dropped_where_the_pointer_is`, `a_category_is_dropped_around_a_whole_group`, `the_list_changes_during_the_drag`, `a_long_list_scrolls`. **F578** : `escape_gives_up_the_drag`. **F572** : `the_arrows_move_the_row_of_the_handle`.
  - **Limites** : aucun test ne vérifie que la ligne est bien dessinée ; le défilement au bord est testé image par image ; flèche tenue, la ligne avance au rythme des réponses du serveur.
  - **Revue** : `code-review medium`, trois remarques, toutes corrigées.

## Étape 149

- [x] **T263** — Client : autres onglets (dev junior, simple).
  - **Fait le 31/12/2026** : nom du serveur au crayon, « Rendre public ? » en deux clics, domaines d'aperçus et thème du serveur à la corbeille, contenu borné en largeur sur la page.
  - **F569, F570, F574** : quatre lignes dans `gesture_lines/tabs.rs`, passées par les trois tests de T258 ; `a_tab_of_the_administration_left_keeps_nothing_armed`, `nothing_is_asked_while_the_server_is_away`, `a_member_cannot_arm_them`, `the_trash_of_the_theme_does_not_move`.
  - **F568, F573** : `model/tests/admin_server_name.rs`. **F579** : `a_page_lost_while_typing_sends_and_says_nothing` (nom du serveur et canal ; expulsé, banni, rôle perdu).
  - **Limite** : largeurs non vues à l'écran.
  - **Revue** : `code-review medium` par un agent Opus, trois remarques, corrigées en un renvoi : corbeille du thème qui changeait de ligne à 860 pixels au premier clic ; fausse raison dans le bandeau après une expulsion pendant la saisie ; nom envoyé après la perte du rôle. Les deux dernières touchaient aussi les canaux (T259).
- [x] **T262** — Client : onglet « Membres » (dev senior, normale).
  - **Fait le 31/12/2026** : trois groupes avec leur nombre, recherche, « Voir plus », rôle dans un menu, bannissement sous la ligne, levée en un clic, dates en français et en anglais. Les pages sont relues par un automate pur (`app/member_lists/`), une lecture à la fois.
  - **F584** : `pages_follow_each_other`, `moves_during_see_more`, `moves_during_a_reading`, `a_burst_is_one_reading`, `the_total_follows_a_page_not_loaded`, `bans_have_pages`, `a_page_older_than_a_rename_is_read_again`, `three_groups_with_their_number`, `a_search_filters_the_three_groups`, `see_more_waits_for_retry_after_a_refusal` ; vrai serveur : `the_pages_follow_the_server` (120 absents).
  - **F585, F40, F41, F65** : `the_second_press_kicks`, `only_the_connected_are_kicked`, `the_role_is_a_dropdown`, `the_last_admin_is_not_demoted`, `the_pencil_renames`, `my_row_has_no_command`, `a_ban_is_prepared_under_the_row`, `a_ban_is_lifted_in_one_click`, `the_end_of_a_ban_empties_its_row` ; vrai serveur : `an_offline_member_is_changed_banned_and_forgiven`.
  - **F586** : `an_invisible_member_is_a_member_gone` (même ligne, même place, mêmes commandes), `an_invisible_member_in_voice_is_online`, `the_last_connection_in_words` ; vrai serveur : `an_invisible_member_moves_with_the_voice`.
  - **Mise en page**, de 860 à 1 750 pixels : `a_row_holds_its_commands`, `the_ban_opens_under_the_row`.
  - **Limites** : onglet jamais vu à l'écran ; qui part peut n'être dans aucun groupe pendant une seconde environ ; toutes les lignes chargées sont dessinées, non mesuré avec plusieurs centaines ; la photo ne s'ouvre qu'à la souris.
  - **Revue** : `code-review medium`, six remarques, toutes corrigées.

## Étape 150

- [x] **T264** — Recette et version `0.15.0-beta.1` (dev senior, normale).
  - **Fait le 31/12/2026** : F568 à F591 et les exigences qu'elles modifient sont reliées à leurs tests dans [acceptance.md](acceptance.md). F569, F586 et F591 ont tous les tests demandés. Mesures refaites, spec comparée au code, version, index et README à jour. Aucun défaut du produit trouvé.
  - **Tests** : `a_pencil_selects_the_name_it_opens` ajouté (F568, texte sélectionné) ; `tab_stays_on_the_administration_page` vérifie maintenant l'ordre des sept onglets (F575).
  - **Essais** : 55, dont T264.1 et T264.2 nouveaux ; 15 essais plus anciens retirés, [liste](../MANUAL-TESTS.md#annexe--essais-retirés).
  - **Plus faible que le texte** : cadre visible au clavier (F572), ligne qui montre la place (F581), hauteur des bandeaux (F590), partage et raccourcis sur la page (F577).
