# Disvoice V1.16 — Recette

Partie V1.16 de [ACCEPTANCE.md](../ACCEPTANCE.md).

Passe T281, le 01/01/2027 sur macOS 27.2 (Apple M3 Pro, 11 cœurs, 18 Go), branche partie de `main` à `07821bb7` (T265 à T280 comprises), plus le passage de version (`0.16.0-beta.1`, protocole 17, migrations 0029 à 0031, fichier de configuration version 3).

- **F592 à F618 sont faites, et chacune a ses tests.** Aucun défaut trouvé dans le serveur ni dans les droits.
- **Un vrai défaut corrigé dans le client** : il pouvait se figer, webcam allumée, quand une connexion se terminait. Plus ancien que la V1.16 ([détail](#défaut-trouvé-dans-le-client)).
- **Un défaut de texte corrigé dans le client** : il disait encore « un admin » là où un modérateur peut agir ([détail](#écarts-entre-la-spec-et-le-code)).
- **F594, F598, F602, F605, F607 et F608, exigées avec leurs tests, les ont tous** : [comparées une à une](#les-six-exigences-à-tests-imposés). Un test a été renforcé pour F598.
- **Rien n'a été vu à l'écran**, ni sous macOS ni sous Windows. T281 n'a pas ouvert le client. Une partie des tests d'interface met les vues en page sans fenêtre ; les autres lisent le code.
- **La mise à jour d'un vrai serveur `0.15`** n'est prouvée que sur des bases et un fichier de test (T267.1, T269.1).

## Traçabilité exigence → test

Chaque test cité existe sous ce nom dans le fichier cité et n'est pas ignoré (script en bas de page). Chemins relatifs à `crates/`. Une référence d'essai à la main dit ce qui ne se juge qu'à l'œil, à l'oreille ou à deux.

- `client-core/src/app/model/tests/` joue le modèle du client, sans fenêtre ni serveur.
- `client-core/src/app/runtime/tests/`, `client-core/tests/`, `client-cli/tests/` et `server/tests/` démarrent un vrai serveur.
- `server/src/server/races/` arrête un vrai serveur au milieu d'une demande pour changer les droits à ce moment-là.
- `client/src/views/` met en page de vraies vues sans fenêtre, ou lit le texte du code.

### Les rôles (§ 2)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F592** un rôle | cycles : `server/src/roles/plan/tests.rs` `no_role_descends_from_itself` ; `server/src/rights/roles/tests.rs` `a_loop_of_parents_ends` ; `server/tests/role_edits.rs` `what_the_roles_cannot_be_is_refused` ; deux parents simultanés : `server/src/server/races/ranks.rs` `two_crossed_parents_make_no_loop` ; `server/src/roles/store/tests.rs` `of_two_crossed_parents_the_second_is_refused` ; 51e rôle : `server/src/roles/plan/tests.rs` `the_fifty_first_role_is_refused` ; `server/tests/role_edits.rs` `the_fifty_first_role_is_refused` ; nom et couleur : `protocol/src/types/tests_v17.rs` `a_role_has_a_short_name_compared_without_case`, `a_role_has_one_of_nine_colors` ; `server/src/roles/plan/tests.rs` `a_name_is_taken_whatever_its_case` ; droits du parent : `server/src/rights/roles/tests.rs` `a_role_has_the_rights_of_its_parents` ; admins seuls : `server/tests/role_edits.rs` `only_the_admins_change_the_roles` |  | T270.1, T270.5 |
| **F593** rôles d'office | `server/src/rights/roles/tests.rs` `whoever_has_no_other_role_is_a_visitor`, `an_admin_has_every_right`, `everybody_has_the_rights_of_everyone`, `two_roles_add_up` ; `server/src/roles/plan/tests.rs` `a_built_in_role_only_changes_name_and_color` ; `server/tests/role_gifts.rs` `two_roles_are_never_given` ; `server/src/rights/gestures/tests.rs` `the_visitor_and_everyone_are_never_given` |  | T270.4 |
| **F594** donner et retirer | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) |  | T267.3, T272.1 à T272.3 |
| **F595** ordre | `server/src/roles/plan/tests.rs` `a_new_role_comes_just_above_its_parent`, `a_role_moves_among_the_created_ones` ; `client-core/src/app/model/tests/admin_roles/moves.rs` `a_role_is_dropped_where_the_line_is`, `the_arrows_move_a_role_by_one_place` ; `client/src/views/tests/admin_roles.rs` `a_role_is_dragged_by_its_handle`, `the_arrows_push_the_role_of_the_handle` ; `client-core/tests/admin_roles.rs` `the_server_makes_of_the_roles_what_the_tab_says` | Deux glissers très rapprochés peuvent poser un rôle une place à côté | T270.2 |
| **F596** supprimer un rôle | serveur : `server/src/roles/plan/tests.rs` `the_children_of_a_deleted_role_go_to_its_parent` ; `server/tests/role_edits.rs` `a_deleted_role_leaves_its_children_to_its_parent` ; `server/tests/channel_settings.rs` `a_deleted_role_leaves_the_lists` ; `server/tests/agreements.rs` `a_deleted_role_says_what_it_closes` ; `server/src/server/races/agreed.rs` `a_role_given_while_it_is_deleted_is_asked_again` ; client : `client-core/src/app/model/tests/admin_agreement/cases.rs` `a_deleted_role_asks_too` ; `client-core/src/app/model/tests/admin_roles/names.rs` `a_role_is_deleted_in_two_presses` | Les bannis sont comptés, mais pas listés | T274.2 |
| **F597** serveur neuf | `server/tests/newcomer.rs` `a_newcomer_reads_and_writes_in_the_welcome_channel_and_nothing_else` ; `server/src/config/mod.rs` `only_the_welcome_channel_of_the_default_file_is_open` ; `server/tests/channel_rights.rs` `a_newcomer_only_has_the_welcome_channel` ; `server/src/storage/migrations/tests_0029.rs` `a_new_server_has_the_initial_roles` ; `server/src/storage/sqlite/channel_settings/tests.rs` `a_new_server_starts_with_its_settings` | Joué depuis le fichier fourni, action par action | T269.2, T279.1 |

### Droits sur le serveur (§ 3)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F598** sept droits | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) |  | T272.3 |
| **F599** gérer les canaux | place parmi les canaux vus : `server/src/layout/plan/seen/tests.rs` `a_place_is_counted_among_what_is_seen` ; ouvrir est refusé : `server/src/layout/tests.rs` `a_manager_opens_no_channel` ; `server/tests/channel_rights.rs` `whoever_manages_the_channels_opens_none` ; même avec l'accord : `server/src/layout/tests/agreement.rs` `a_manager_who_agrees_still_opens_nothing` ; `server/tests/agreements.rs` `the_agreement_of_a_manager_opens_nothing` ; canal caché : `server/src/layout/tests.rs` `a_manager_reaches_nothing_hidden` ; `server/src/layout/plan/seen/tests.rs` `a_category_that_hides_a_channel_stays` ; réglages aux admins : `server/tests/channel_settings.rs` `the_settings_are_for_the_admins_alone` |  | T272.4 |
| **F600** modérer où l'on voit | `server/tests/lost_moderation.rs` `a_moderator_moderates_only_where_they_see` ; `server/tests/role_rights.rs` `the_voice_is_moderated_where_it_is_seen` ; `server/src/rights/table/tests.rs` `a_moderator_acts_only_in_the_channels_they_see` ; `server/src/rights/video.rs` `watchers_are_told_to_the_sharer_and_the_moderators` ; `server/src/rights/playback.rs` `the_queue_is_for_those_inside_and_the_moderators` |  | T275.2 |
| **F601** page d'un non-admin | chaque droit seul : `client-core/src/app/model/tests/admin_rights.rs` `each_right_opens_its_own_tabs`, `the_tabs_add_up` ; perdu pendant une saisie : `client-core/src/app/model/tests/admin_rights.rs` `a_tab_lost_while_typing`, `a_tab_lost_during_a_cut` ; rôles et commandes : `client-core/src/app/model/tests/admin_member_roles.rs` `a_row_offers_what_i_may_do` ; `client/src/views/tests/admin_members.rs` `a_row_without_any_command` ; `client/src/views/tests/admin_channels.rs` `a_channel_without_a_gear` ; `client-core/src/app/model/tests/admin_rights.rs` `the_settings_of_a_channel_are_for_the_admins` |  | T272.3, T272.4 |

### Le visiteur (§ 2)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F602** ce qu'il apprend | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) | Temps de réponse non mesuré | T277.1 à T277.3, T280.5 |
| **F603** messages privés | à deux, en groupe : `server/tests/visitor_conversations.rs` `in_a_conversation_of_two_a_visitor_only_reads`, `in_a_group_a_visitor_only_reads_and_leaves` ; un admin lui écrit : `server/tests/visitor_conversations.rs` `an_admin_writes_to_a_visitor_who_cannot_answer` ; refus qui ne dit rien : `server/tests/visitor_conversations.rs` `a_refusal_says_nothing_of_who_is_named` ; droit perdu, puis retrouvé : `server/src/server/races/visitors.rs` `a_member_who_stops_seeing_the_others_writes_to_nobody` ; `client-core/src/app/model/tests/visitor.rs` `a_conversation_is_read_only_then_opens_again` ; `client-core/src/app/runtime/tests/my_rights.rs` `a_visitor_reads_what_is_written_to_them` |  | T277.4, T280.3 |

### « Qui peut ? » dans un canal (§ 4)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F604** dix actions | rôle × action × canal : `server/src/rights/channels/tests.rs` `each_action_is_for_the_roles_of_its_list`, `a_list_holds_the_descendants`, `the_admins_do_everything` ; Visiteur non proposé : `server/src/layout/tests.rs` `a_list_names_only_the_roles_that_it_may` ; interrupteur : `server/src/rights/playback.rs` `nobody_launches_while_switched_off` ; à l'écran : `client-core/src/app/model/tests/scope_settings/who.rs` `the_roles_in_short`, `what_a_ticked_role_gives_is_greyed` |  | T269.4, T276.1 |
| **F605** voir pour agir | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) |  | T275.1, T275.2, T280.1, T280.2 |
| **F606** contrôler celle des autres | `server/tests/playback_control.rs` `the_list_of_the_channel_lets_its_roles_control` ; `client-core/src/state/tests/rights.rs` `the_list_lets_its_roles_control_from_inside` ; `server/src/rights/playback.rs` `an_entry_is_controlled_by_its_requester_the_list_or_those_left` | La liste à Membre est le cas de [#22](https://github.com/smbpunt/disvoice/issues/22) | T269.3 |
| **F607** effet immédiat | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) |  | T265.1, T275.1, T275.3, T280.4 |
| **F608** lire depuis l'accès | Comparée [phrase par phrase](#les-six-exigences-à-tests-imposés) |  | T273.1 à T273.3 |
| **F609** demander d'abord | chaque cas : `server/src/layout/tests/agreement.rs` `each_way_to_open_a_channel_is_asked_first` ; `client-core/src/app/model/tests/admin_agreement/cases.rs` `every_change_asks_in_the_same_window` ; deux admins en même temps : `server/src/server/races/agreed.rs` `of_two_openings_the_second_is_asked_again` ; `client-core/src/app/model/tests/admin_agreement/cases.rs` `a_state_that_changed_is_asked_again` ; annuler : `client-core/src/app/model/tests/admin_agreement/cases.rs` `a_move_given_up_leaves_the_row_in_place` ; ligne de commande : `client-cli/tests/agreement.rs` `a_channel_that_opens_moves_once_agreed_to`, `a_category_whose_channels_open_is_deleted_once_agreed_to` | Le canal qui a sa propre liste est dans la table du premier test | T274.1, T279.5 |
| **F610** voir comme | la réponse d'une vraie demande : `server/tests/see_as.rs` `what_is_explained_is_what_requests_get` ; `server/tests/see_as.rs` `the_switch_of_the_server_is_explained`, `a_guest_is_explained_where_they_were_moved`, `only_an_admin_sees_as_someone` ; `client-core/src/app/runtime/tests/members/see_as.rs` `a_role_is_followed_by_see_as` |  | T274.4, T274.5 |

### Réglages du serveur et d'une catégorie (§ 5)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F611** trois niveaux | chaque réglage, chaque niveau : `server/src/storage/sqlite/channel_settings/tests.rs` `each_setting_is_read_back_at_each_level` ; `server/tests/channel_settings.rs` `a_list_is_set_at_each_level_then_given_back` ; `client-core/src/app/model/tests/scope_settings/levels.rs` `each_setting_is_set_and_given_back_at_each_level` ; `client-core/src/app/runtime/tests/scope_settings.rs` `a_setting_goes_down_the_three_levels` ; liste vide : `server/src/channel_settings/tests.rs` `an_empty_list_does_not_follow` |  | T276.2 |
| **F612** le panneau | largeurs : `client/src/views/tests/admin_settings.rs` `the_two_parts_fit_at_any_width` ; `client-core/src/app/model/tests/scope_settings/levels.rs` `a_followed_value_says_where_it_comes_from`, `the_exceptions_are_named_or_counted`, `nothing_is_inherited_on_screen` ; `client/src/views/tests/admin_settings.rs` `the_keyboard_reaches_every_list` | Une liste dépliée se referme si un autre admin change ce réglage | T276.1, T276.3, T276.5 |
| **F613** changer de place | `server/tests/channel_settings.rs` `a_moved_channel_follows_its_new_place` ; `client-core/src/app/model/tests/scope_settings/reading.rs` `a_moved_channel_follows_its_new_place` |  | T276.2 |
| **F614** garde plus courte | total sans le canal à durée propre : `server/tests/agreements.rs` `what_leaves_the_channels_that_follow_is_added_up` ; `server/src/layout/tests/agreement.rs` `each_way_to_keep_for_less_time_is_asked_first` ; `server/src/server/races/agreed.rs` `of_two_shorter_durations_the_second_is_asked_again` ; `client-core/src/app/model/tests/storage_settings.rs` `a_shorter_duration_is_shown_first` | Les nombres sont une estimation | T271.1, T274.3, T276.4 |

### La page, les pseudos et le fichier (§ 2, 6 et 7)

| Exigence | Tests | À savoir | À la main |
| --- | --- | --- | --- |
| **F615** onglet « Rôles » | `client-core/src/app/model/tests/admin_roles.rs` `escape_closes_one_thing_at_a_time`, `a_role_that_disappears_closes_its_settings` ; `client/src/views/tests/admin_roles.rs` `the_arrows_push_the_role_of_the_handle` ; `client/src/root/keyboard/tests.rs` `tab_stays_on_the_administration_page` |  | T270.3, T270.6, T270.7 |
| **F616** rôles dans « Membres » | `client-core/src/app/model/tests/admin_member_roles.rs` `roles_come_and_go_by_their_pill`, `the_visitors_alone`, `the_number_follows_a_role_at_once`, `the_filter_with_a_search_and_see_more` ; `server/tests/role_gifts.rs` `the_visitors_alone_are_listed`, `those_who_have_a_role_are_listed` |  | T272.1, T272.2 |
| **F617** couleur des pseudos | 4,5:1 : `theme/src/contrast/roles/tests.rs` `the_roles_are_readable_on_the_themes_of_the_application`, `the_roles_are_readable_on_an_imported_theme`, `the_roles_are_readable_over_a_background_image`, `a_theme_nobody_can_read_gets_the_best_there_is` ; `client/src/theme/colors.rs` `a_nickname_has_the_color_of_the_dot_of_its_role` ; `client-core/tests/nickname_colors.rs` `the_nickname_of_someone_gone_follows_their_roles` | Dans un groupe, un absent pas vu depuis la connexion n'a pas de couleur | T278.1 à T278.6 |
| **F618** fichier, MCP, bot, commandes | fichier : `server/src/config/engine_tests/roles.rs` `each_field_of_a_role_is_read_planned_and_patched`, `inconsistent_roles_are_refused_with_their_line` ; `server/tests/first_start.rs` `every_setting_of_the_file_applies_and_stays` ; `server/tests/mirror.rs` `a_renamed_role_is_renamed_in_the_lists` ; `server/tests/roles_file.rs` `the_roles_of_the_file_are_those_of_the_clients`, `what_a_client_does_to_the_roles_is_written_in_the_file` ; plan : `client-core/tests/admin_tools.rs` `a_plan_says_what_it_shows_to_more_roles` ; `server/tests/roles_file.rs` `a_plan_says_what_it_opens_and_deletes` ; commandes : `client-cli/tests/agreement.rs` `a_role_is_managed_from_the_command_line` | Jamais essayé avec un vrai LLM | T279.2 à T279.4 |

### Les six exigences à tests imposés

[requirements.md](requirements.md) les dit « exigées avec leurs tests », parce que c'est de la sécurité. Chaque cas demandé, et son test.

**F594 — donner et retirer un rôle**

| Demandé | Test |
| --- | --- |
| Membre absent | `server/tests/role_gifts.rs` `a_gift_is_told_the_same_to_whoever_is_away` |
| Membre Invisible | `server/tests/role_gifts.rs` `a_gift_is_told_the_same_to_whoever_is_away` ; `client-core/src/app/runtime/tests/members/roles.rs` `an_invisible_member_is_given_a_role` |
| Premier rôle reçu, dernier rôle perdu | `server/tests/role_gifts.rs` `a_newcomer_is_a_visitor_until_their_first_role` ; `server/src/roles/store/tests.rs` `a_newcomer_is_a_visitor_until_given_a_role` |
| Non-admin × chaque refus | `server/src/rights/gestures/tests.rs` `every_role_given_and_taken_against_every_rank`, `inherited_rights_count_when_a_role_is_given`, `only_an_admin_changes_their_own_roles` ; `server/tests/role_gifts.rs` `whoever_gives_roles_gives_no_more_than_they_have` |
| Le dernier admin | `server/src/roles/store/tests.rs` `the_last_admin_keeps_their_role` ; `server/tests/role_gifts.rs` `the_last_admin_stays` |
| Rôle qui gagne un droit pendant qu'on le donne | `server/src/server/races/ranks.rs` `a_role_grown_meanwhile_is_not_given` ; `server/src/roles/store/tests.rs` `a_role_that_gained_a_right_is_no_longer_given`, `no_sequence_of_gifts_adds_a_right` ; `client-core/src/app/model/tests/admin_member_roles.rs` `a_role_gains_a_right_while_it_is_given` |

**F598 — on n'agit pas sur plus haut que soi**

| Demandé | Test |
| --- | --- |
| Table complète, geste × rang de la cible | `server/src/rights/gestures/tests.rs` `every_gesture_against_every_rank`, `every_gesture_against_oneself` |
| Chaque droit, sur un vrai serveur | `server/tests/role_rights.rs` `each_right_opens_its_own_gestures`, `whoever_manages_the_members_is_protected_from_their_peers` |
| Admin Invisible ou absent, même réponse | `server/tests/role_rights.rs` `nobody_acts_on_an_admin_nor_learns_where_they_are`, `an_invisible_member_answers_like_one_who_is_gone` ; `client-core/src/app/model/tests/member_card_admin.rs` `an_admin_who_is_away_is_protected_too` |
| Rang changé pendant le geste | `server/src/server/races/ranks.rs` `a_target_promoted_meanwhile_is_left_alone`, `a_right_taken_from_the_role_meanwhile_is_gone` |

**F602 — ce qu'apprend un visiteur**

| Demandé | Test |
| --- | --- |
| Tout ce qui est reçu, sur un scénario complet | `server/tests/visitor_scenario.rs` `a_visitor_hears_of_nobody_else_all_along` |
| Un Invisible et un absent, mêmes messages | `server/tests/visitor_presence.rs` `a_visitor_cannot_tell_an_invisible_member_from_one_who_left` |
| Droit gagné et perdu à chaud | `server/tests/visitor_rights.rs` `the_members_are_given_then_taken_back_live` |
| Modérateur nommé et retiré | `server/tests/visitor_rights.rs` `a_moderator_named_is_shown_and_a_former_one_is_forgotten` |
| Session coupée net | `server/tests/visitor_rights.rs` `a_session_cut_in_voice_is_told_to_those_who_see_the_channel` ; `server/src/hub/roster/surroundings/tests.rs` `a_session_cut_short_is_told_to_those_who_saw_it` |

**F605 — voir un canal pour y agir**

| Demandé | Test |
| --- | --- |
| Chaque chemin d'écriture | `server/tests/writing_rights.rs` `every_path_that_writes_needs_the_right` ; `server/src/rights/there/tests.rs` `a_file_and_everyone_need_to_write` ; `server/tests/playback_notes_rights.rs` `no_note_without_the_right_to_write` |
| « Réagir » à part | `server/tests/writing_rights.rs` `reacting_has_its_own_right` |
| Sans voir, rien | `server/src/rights/there/tests.rs` `nothing_is_done_where_one_does_not_see` |
| Aucune trame relayée sans « Parler » | `server/tests/voice_speech.rs` `a_voice_is_relayed_only_with_the_right` ; `server/src/voice/peer/tests.rs` `a_frame_needs_the_right_to_speak_and_no_cut` |
| Le passage de F110 | `server/tests/voice_speech.rs` `a_guest_is_heard_for_the_passage_only` |
| À l'écran | `client-core/src/app/model/tests/lost_rights.rs` `a_draft_waits_behind_the_reason_until_i_may_write_again` ; `client-core/src/app/model/tests/listen_only.rs` `a_cut_comes_before_listening_only` |

**F607 — effet immédiat**

| Demandé | Test |
| --- | --- |
| Chaque droit perdu, par chaque cause : neuf causes, dix actions, un test par cause | `server/tests/lost_rights.rs` `a_role_taken_back`, `the_parent_of_a_role_changed`, `a_role_deleted`, `the_list_of_the_channel_changed`, `the_list_of_the_category_changed`, `the_list_of_the_server_changed`, `the_channel_moved`, `the_category_deleted`, `the_configuration_applied` |
| « Modérer le vocal » perdu : rôle repris, parent, droit décoché, rôle supprimé | `server/tests/lost_moderation.rs` `the_priority_and_the_lists_end_with_the_right` |
| Au même moment : écrire, réagir, fichier | `server/src/server/races/lists.rs` `nothing_is_written_behind_a_list_just_closed` ; `server/src/server/races/closed.rs` `nothing_is_written_in_a_channel_just_lost` |
| Au même moment : parler, partager, webcam, entrer | `server/src/server/races/lists.rs` `nothing_goes_on_in_a_voice_just_closed_to_it` ; `server/src/server/races/closed.rs` `an_entry_in_a_channel_just_lost_ends`, `a_share_in_a_channel_just_closed_to_them_stops` |
| Au même moment : parole prioritaire | `server/src/server/races/lists.rs` `a_priority_taken_during_a_demotion_ends` |
| Lancer, dans l'ordre de la file, sans serveur | `server/src/playback/channels/tests/rights.rs` `a_lost_right_removes_the_entry_and_refuses_the_next`, `a_hidden_channel_removes_what_was_launched` |
| Canal affiché qui se ferme | `client-core/src/app/model/tests/lost_rights.rs` `the_channel_i_read_closes`, `no_channel_is_open_to_me` |

**F608 — lire depuis l'accès**

| Demandé | Test |
| --- | --- |
| Chaque cause, personne absente : rôle | `server/tests/access_causes.rs` `a_role_given_then_taken_back`, `the_parent_of_a_role_changed`, `a_role_deleted`, `a_change_of_role_that_keeps_the_access` |
| Chaque cause : liste et place | `server/tests/access_causes.rs` `the_list_of_the_server_changed`, `the_list_of_a_category_changed`, `the_list_of_a_channel_changed`, `a_channel_moved`, `a_category_deleted`, `a_channel_created`, `the_configuration_applied` |
| Chaque cause : connexion et bannissement | `server/tests/access_causes.rs` `a_first_connection`, `a_ban`, `the_guest_of_a_voice_channel_has_no_access` ; `server/src/storage/sqlite/access/tests.rs` `a_ban_ends_with_the_return_of_the_person` |
| De complet à « Depuis l'arrivée » | `server/tests/access_causes.rs` `a_full_history_becomes_since_arrival` |
| Chaque chemin de lecture | `server/tests/access_paths.rs` `the_pages`, `the_pins_the_search_and_the_unread_counts`, `the_downloads`, `the_quotes`, `the_requests_that_name_a_message`, `the_live_events` |
| Au même moment | `server/src/server/races/reading.rs` `what_waits_behind_an_access_given_reads_from_there`, `what_waits_behind_an_access_taken_back_is_refused`, `a_message_sent_around_an_access_given` |

### Exigences plus anciennes, modifiées

Leur nouveau texte est dans [requirements.md](requirements.md#exigences-modifiées) ; l'ancien, dans le dossier de sa version, dit maintenant « Modifiée en V1.16 » ou « Remplacée en V1.16 ». Toutes sont faites, rien n'en a été vu à l'écran.

| Exigence | Tests | À savoir |
| --- | --- | --- |
| **F33, F34** | `server/src/rights/tests.rs` `a_message_is_deleted_by_its_author_or_a_moderator` ; `client-core/src/state/tests/rights.rs` `a_message_is_its_author_s_and_an_admin_s` ; `server/tests/writing_rights.rs` `every_path_that_writes_needs_the_right` |  |
| **F40, F575, F579** | `client-core/src/app/model/tests/admin_rights.rs` `each_right_opens_its_own_tabs` ; `client-core/src/app/model/tests/admin_see_as.rs` `a_cut_keeps_the_page` ; `client-core/src/app/model/tests/admin_agreement/cases.rs` `the_window_outlives_a_cut` |  |
| **F41, F585** | `server/tests/role_rights.rs` `each_right_opens_its_own_gestures` ; `client-core/src/app/model/tests/admin_members.rs` `a_role_is_given_by_the_plus`, `the_last_admin_is_not_demoted` |  |
| **F54, F55, F56** | `server/tests/access_causes.rs` `a_full_history_becomes_since_arrival` ; `server/tests/history_mode.rs` `newcomer_pages_stop_at_his_arrival` ; `server/tests/replies.rs` `each_reader_gets_the_quote_he_may_read` ; `server/tests/access_paths.rs` `the_pins_the_search_and_the_unread_counts` |  |
| **F73, F74 (remplacées par F604)** | `server/src/rights/channels/tests.rs` `each_action_is_for_the_roles_of_its_list` ; `server/tests/admin_channels.rs` `a_member_receives_nothing_from_a_reserved_channel` | « Réservé » veut dire : liste « Voir et rejoindre » vide |
| **F76, F87 à F90, F262, F475** | `server/tests/first_start.rs` `every_setting_of_the_file_applies_and_stays` ; `client-core/tests/admin_tools.rs` `configuration_tools_read_plan_and_apply`, `deletions_are_refused_without_allow` ; `server/src/config/engine_tests/video.rs` `each_limit_is_planned_and_patched_alone` ; `mcp/tests/storage.rs` `storage_settings_go_through_the_configuration` |  |
| **F108, F109, F111, F477** | `server/tests/role_rights.rs` `the_voice_is_moderated_where_it_is_seen` ; `server/tests/voice_moderation.rs` `muted_user_is_not_heard_even_after_reconnection_and_restart` ; `server/tests/webcam_signaling.rs` `an_admin_turns_off_the_webcam_of_another` |  |
| **F110** | `server/src/rights/table/tests.rs` `an_admin_moves_a_member_as_a_guest_of_a_reserved_channel` ; `server/src/voice/tests/speech.rs` `a_guest_speaks_for_the_passage_only` ; `server/src/playback/channels/tests/rights.rs` `what_a_guest_launched_leaves_with_them` |  |
| **F114** | `server/src/rights/there/tests.rs` `a_file_and_everyone_need_to_write` ; `server/tests/mentions.rs` `everyone_is_for_admins_and_reserved_channels_mention_only_readers` |  |
| **F119, F236, F469, F541** | `client-core/src/state/tests/rights.rs` `each_list_of_a_channel_decides_for_its_action` ; `server/src/rights/files.rs` `the_list_of_the_channel_names_who_sends_files` ; `server/src/rights/playback.rs` `the_list_of_the_channel_names_who_launches` ; `server/src/rights/table/tests.rs` `videos_and_launches_follow_the_channel` |  |
| **F124, F460** | `server/tests/share_signaling.rs` `shares_stop_by_their_owner_an_admin_or_leaving_voice` ; `server/src/rights/video.rs` `watchers_are_told_to_the_sharer_and_the_moderators` |  |
| **F199, F258** | `server/src/storage/sqlite/channel_settings/tests.rs` `each_setting_is_read_back_at_each_level` ; `client-core/src/app/runtime/tests/storage_settings.rs` `a_shorter_retention_is_shown_then_applied` |  |
| **F210, F217, F395** | `server/src/rights/tests.rs` `clearing_reactions_and_pinning_are_forbidden_to_members` ; `server/tests/role_rights.rs` `each_right_opens_its_own_gestures` ; `server/tests/link_preview_removal.rs` `in_a_conversation_an_admin_removes_only_their_own` |  |
| **F249, F250, F251** | `server/src/rights/channels/tests.rs` `the_library_is_fed_by_what_all_see` ; `server/tests/gifs_send.rs` `a_sent_gif_follows_the_file_right` ; `server/src/rights/gifs.rs` `the_gifs_are_managed_by_right_and_the_library_by_the_admins` ; `client-core/src/app/model/tests/admin_rights.rs` `the_library_is_switched_by_the_admins` |  |
| **F283, F296, F302, F312** | `server/tests/role_rights.rs` `each_right_opens_its_own_gestures` ; `server/src/rights/profile.rs` `a_picture_is_removed_by_its_owner_or_a_moderator` |  |
| **F310** | `client-core/src/app/model/member_card/rights.rs` `actions_follow_rights_owner_and_presence` ; `client-core/src/app/model/tests/member_card_admin.rs` `a_member_sees_no_admin_action` |  |
| **F316, F330** | `server/tests/link_preview_removal.rs` `in_a_conversation_an_admin_removes_only_their_own` ; `server/src/rights/direct/tests.rs` `the_role_gives_nothing_in_a_conversation` ; `server/tests/direct_rights.rs` `strangers_and_admins_find_nothing` |  |
| **F321, F375, F378** | `client-core/src/app/model/tests/visitor.rs` `nobody_to_write_to_and_no_group_to_manage`, `no_friends_online_without_the_members`, `a_visitor_opens_the_card_of_an_admin` |  |
| **F429** | `server/src/voice/tests/speech.rs` `the_priority_ends_with_the_right_to_speak` ; `server/tests/voice_priority.rs` `members_are_refused_until_promoted` ; `server/tests/lost_moderation.rs` `the_priority_and_the_lists_end_with_the_right` |  |
| **F522, F536, F562** | `server/src/rights/playback.rs` `an_entry_is_controlled_by_its_requester_the_list_or_those_left` ; `server/src/playback/channels/tests.rs` `who_passes_a_refused_video` ; `server/tests/playback_control.rs` `the_list_of_the_channel_lets_its_roles_control` |  |
| **F543** | `server/src/rights/playback.rs` `the_queue_is_for_those_inside_and_the_moderators` ; `server/src/hub/roster/playback.rs` `a_queue_reaches_those_inside_and_the_admins` |  |
| **F580, F581, F583** | `client-core/src/app/model/tests/scope_settings.rs` `every_place_has_its_gear` ; `client/src/views/tests/admin_channels.rs` `the_rows_and_their_commands` ; `client-core/src/app/model/tests/admin_agreement/cases.rs` `a_move_given_up_leaves_the_row_in_place` |  |
| **F584** | `server/tests/visitor_rights.rs` `whoever_lists_without_seeing_reads_the_staff_alone` ; `server/tests/role_gifts.rs` `the_visitors_alone_are_listed` |  |

## Mesures non fonctionnelles

Faites par T281 le 01/01/2027 sur ce Mac, serveur et clients sur la même machine, avant la correction de l'[application figée](#défaut-trouvé-dans-le-client). Seul le délai de la voix vient d'après.

| Exigence | Cible | Mesuré |
| --- | --- | --- |
| Droits recalculés après un changement, version compilée pour la publication | moins de 10 ms | **3,5 ms** une fois sur deux, **4,3 ms** au pire |
| « Voir et rejoindre » du serveur changé, 1 000 identités et 100 canaux, base sur disque | moins de 500 ms | ouvert à tous **49 à 54 ms**, refermé aux admins **53 à 56 ms** |
| État reçu à la connexion, le plus lourd prévu | moins de 131 072 octets | **100 128 octets** avec des noms en émojis, 76 576 avec des accents, 64 800 sans |
| Réglages d'un canal, 50 rôles | moins de 32 Kio | **24 037 octets** |
| Délai logiciel de la voix | moins de 80 ms | **67,0 ms** |
| Offre d'une session vocale après 1 000 arrivées, une à la fois | moins de 16 Kio | **14 087 caractères** |
| Voix d'un nouveau venu entendue par un résident | moins de 500 ms, serveur local | **91 ms** une fois sur deux, **227 ms** au pire, sur ces 1 000 arrivées |
| Page de membres, 1 000 identités en base | moins de 100 ms | sans recherche 20,3 ms (23,1 au pire) ; recherche précise 29,8 (31,8) ; recherche large 27,5 (29,5) |

Les pages de membres prennent environ 10 ms de plus qu'en V1.15, toujours loin de la cible.

Sans cible :

| Mesure | Résultat |
| --- | --- |
| Conséquences d'un rôle supprimé, le message le plus lourd | 39 664 octets |
| Offre la plus longue d'un canal plein, plus grands identifiants | 47 474 caractères, réponse 42 563 |
| Voix perdue, 50 clients, 5 canaux, 60 s, versions compilées pour la publication | 0 sur 675 000 trames, 0 mal attribuée ; délai 0,51 ms une fois sur deux, 1,54 ms 95 fois sur 100 |
| Réponse à un admin, membre parti puis Invisible | promouvoir 8,5 et 9,5 ms ; rétrograder 8,9 et 9,4 ; expulser, refusé, 2,2 et 1,8 |

Commandes, préfixées par `export PATH=/opt/homebrew/opt/rustup/bin:$PATH` :

```bash
cargo test --release -p disvoice-server --lib the_rights_are_rebuilt_in_time -- --ignored --nocapture
cargo test --release -p disvoice-server --test access_scale -- --ignored --nocapture
cargo test -p disvoice-protocol --lib v17 -- --nocapture
cargo test -p disvoice-client-core --lib software_delay_of_the_voice_chain_stays_under_80_ms -- --nocapture
cargo test -p disvoice-server --test voice_arrivals a_thousand_arrivals_leave_a_small_offer -- --ignored --nocapture
cargo test -p disvoice-server --test member_lists a_page_among_a_thousand_identities_is_quick -- --ignored --nocapture
cargo test -p disvoice-server --lib a_full_channel_of_large_identifiers_fits_in_an_offer -- --nocapture
cargo test -p disvoice-server --test members_invisible answers_take_the_same_time -- --ignored --nocapture
cargo build --release -p disvoice-server -p disvoice-client-cli
./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest --server-bin ./target/release/disvoice-server --seconds 60
```

**Non mesuré**

- **Tout sur le NAS** : pas d'accès depuis cette tâche.
- **L'affichage du client** (page d'administration, couleur des pseudos, fluidité) : demande une fenêtre ouverte.
- **Le temps de réponse du serveur à un visiteur**, selon que la personne demandée existe ou non.
- **Les quatre mesures du partage d'écran et des webcams**, et celles de la [V1.13](../v1.13/acceptance.md) et de la [V1.14](../v1.14/acceptance.md).

## Défaut trouvé dans le client

**L'application pouvait se figer quand une connexion se terminait.** Une demande envoyée à l'instant précis où la connexion au serveur se ferme pouvait rester sans réponse. L'application l'attendait alors pour toujours : plus rien ne répondait, et une webcam allumée le restait.

- **Vu en CI** : `a_video_link_lost_with_its_server_is_not_said` en échec sous Linux, étape 158. Pas lié à la V1.16 : le cas existe depuis le partage d'écran de la V1.2.
- **Jamais reproduit tel quel** : 175 passages ici, dont 160 à 40 en même temps, tous réussis. L'instant est trop court.
- **Prouvé autrement** : un petit programme à part montre des demandes oubliées, et en élargissant cet instant à 2 ms le test échoue 17 fois sur 20, avec le même message qu'en CI.
- **Corrigé** : une tâche qui se termine ferme sa file, puis la vide jusqu'à la dernière demande en route (`client-core/src/inbox.rs`). Même correction pour la session vocale et celle de la vidéo, qui avaient le même défaut.

## Écarts entre la spec et le code

[spec.md](spec.md) comparée au code section par section. Les écarts voulus sont dans [decisions.md](decisions.md) (X193 à X256). **Ce qui n'y était pas** :

- **Corrigé : « un admin » à la place de « un modérateur ».** Depuis la V1.16, un rôle peut expulser, couper un micro ou déplacer. Les bandeaux, les sons et les refus disaient encore « un admin », « seul un admin peut le rétablir », « Action réservée aux admins ». C'est [X257](decisions.md#choix-pris-pendant-le-développement). Textes du client, en français et en anglais ; aucun droit ne change.
- **Non corrigé** : dans les réglages, la catégorie de sons s'appelle encore « Actions d'admin ».
- **Documents en retard, corrigés ici** : des droits de `PROTOCOL.md` (aperçu d'un message, déplacement dans la file, groupes, lecture d'une fiche), `BOT.md` et `MCP.md` qui parlaient de « promouvoir », le commentaire de la parole prioritaire dans le fichier de configuration.

## Choix pris en route, à valider

D61 à D83 et X193 à X219 sont déjà acquis. Sur X220 à X257, onze sont validés le 01/01/2027 : X222, X226, X227, X231, X235, X236, X237, X240, X242, X254 et X257 ; détail dans [decisions.md](decisions.md#choix-pris-pendant-le-développement).

**À regarder en premier**

- **X236** : accès perdu puis retrouvé, on ne relit plus ses propres anciens messages dans un canal « Depuis l'arrivée », donc on ne peut plus les supprimer.
- **X235** : un bannissement retire l'accès ; après la levée, ce qui s'est dit entre-temps reste illisible.
- **X237** : un nouvel admin lit un canal « Depuis l'arrivée » à partir de sa promotion seulement.
- **X226** : plus moyen d'interdire une action à un admin dans un canal ; seul l'interrupteur du serveur arrête la musique et les vidéos pour tous.
- **X257** : « un modérateur » à la place de « un admin », et « Vous n'avez pas ce droit ».

**Visibles**

- **X240** : un invité du vocal parle pendant tout son passage, et ce qu'il a lancé part avec lui.
- **X222** : un modérateur invité dans un vocal qu'il ne voit pas n'y modère pas.
- **X242** : choisir la valeur qu'on suit déjà la rend propre : elle ne suivra plus.
- **X231** : supprimer un rôle ne demande rien si personne ne perd la vue d'un canal.
- **X227** : qui peut parcourir la banque de GIF.
- **X247** : un visiteur qui gérait un groupe garde le titre, mais ne peut que le quitter.
- **X249**, **X250** : couleur des pseudos illisible sur un thème, et où elle s'applique.
- **X255**, **X256** : ce qui s'affiche quand on perd « Parler » ou un canal.
- **X225**, **X229**, **X233**, **X234**, **X238**, **X239**, **X243** : détails de la page d'administration.
- **X244**, **X246**, **X248** : ce qu'un visiteur voit de ceux qu'il croise, et de ceux qu'il bloque.

**Techniques**

- **X254** : en ligne de commande, l'accord se donne par un code ; pour une ouverture, le bot a seulement la consigne de demander.
- **X228**, **X251** à **X253** : ce que le serveur fait d'un rôle inconnu, sans numéro ou supprimé dans le fichier.
- **X230**, **X232** : ce que vaut un accord, et l'ordre des raisons de « Voir comme ».
- **X220**, **X221**, **X223**, **X224**, **X241**, **X245** : ordre des messages du serveur et réponses de refus.

## Limites connues

**Pas encore vu**

- Rien de la version n'a été regardé à l'écran, sous aucun système.
- La mise à jour n'a pas été essayée sur une copie du vrai serveur, ni sur le NAS.
- Aucun vrai LLM n'a changé des droits par le bot ou le MCP.

**Droits et visiteurs**

- Des numéros qui se suivent, un pseudo déjà pris ou un serveur plein laissent deviner qu'un membre existe, jamais qu'il est là. Le temps de réponse n'est pas mesuré.
- Un téléchargement commencé va au bout après la perte de l'accès.
- Un admin banni ou jamais venu compte pour « le dernier admin » : un serveur peut rester sans admin utilisable.
- Refuser de supprimer une catégorie dit qu'elle contient un canal caché.
- Chez un visiteur, la fiche d'un simple auteur s'ouvre un instant, puis se ferme (T280.5).
- Quelqu'un seulement cité ou qui a réagi, puis renommé, n'est à jour qu'à la page suivante.

**Interface**

- Les listes déroulantes de l'administration ne s'atteignent pas par Tab, sauf celles de « Qui peut ? » et des réglages.
- Une liste dépliée se referme si un autre admin change ce réglage précis.
- Deux glissers très rapprochés peuvent poser un rôle une place à côté.
- Les bannis qui portent un rôle sont comptés à sa suppression, mais pas listés.
- Les fichiers joints au brouillon d'un canal qui disparaît sont oubliés ; le texte reste.
- Dans un groupe, un absent pas vu depuis la connexion n'a pas de couleur.

**Serveur et outils**

- Au-delà de 150 canaux environ, l'état de connexion peut dépasser sa limite.
- Le fichier modifié pendant les quelques millisecondes où le serveur le réécrit peut perdre ce changement. Deux enregistrements rapides peuvent créer deux fois un canal sans `id` (lu dans le code, pas reproduit).
- L'exemple `search_bench` ne démarre plus, défaut plus ancien.

## Essais à la main

Onze sont faits le 01/01/2027 sous Windows, et un en partie. Les 64 essais, de T265.1 à T281.1, sont triés dans [manual-tests.md](manual-tests.md). Quatre autres de la version sont remplacés ou fondus, et quatre plus anciens sont retirés : [liste et raisons](../MANUAL-TESTS.md#annexe--essais-retirés).

## Vérifié par la CI seulement

- Le client sous Windows : compilation et tests.
- Les images Docker du serveur et de la musique, sous Linux.

T281 n'a pas de CI à elle : la sienne est à lire après la fusion.

## Tests ajoutés par T281

| Exigence | Test | Ce qui manquait |
| --- | --- | --- |
| F598 | `server/src/server/races/ranks.rs` `a_target_promoted_meanwhile_is_left_alone`, renforcé | Son commentaire annonçait un micro coupé pendant la promotion, sans l'essayer |
| F476 | `client-core/src/inbox.rs` `a_request_on_its_way_when_the_queue_closes_is_dropped`, `the_requests_already_there_are_dropped_and_the_next_refused` | Une demande en route quand une tâche se termine |
| F476 | `client-core/src/voice/screen_transport/transport/tests.rs` `an_order_given_as_the_session_ends_is_let_go` | Le même cas pour la session vidéo ; échouait sans la correction |
| F476 | `client-core/src/voice/transport/tests.rs` `a_request_made_as_the_session_ends_is_let_go` | Le même cas pour la session vocale ; échouait sans la correction |

La connexion au serveur utilise la même fermeture que les deux sessions, mais n'a pas de test à elle : sa file ne permet pas de provoquer cet instant à coup sûr.

Le reste du code du produit n'a changé que dans les textes du client (X257), un commentaire du fichier de configuration et le numéro de version.

## Résultats

Commandes passées par T281 sur l'arbre complet, avec la version `0.16.0-beta.1` :

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement |
| `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings` | aucun avertissement |
| `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings` | aucun avertissement |
| `cargo nextest run --workspace --no-fail-fast`, sans le test du délai de la voix | 7 510 réussis, 0 échec, 10 ignorés |
| `cargo test -p disvoice-client-core --lib software_delay_of_the_voice_chain_stays_under_80_ms`, seul comme en CI | réussi, 67,0 ms |
| `cargo test --doc --workspace` | réussi |
| Le test rouge en CI, 80 passages dont 40 en même temps, avec la correction | 80 réussis |
| Script des tests cités (ci-dessous) | 285 citations, 262 couples fichier et test distincts, tous trouvés, aucun ignoré |
| Liens et ancres de toute la documentation | tous bons, hors des exemples de syntaxe dans les pages V1.5 |

Les 10 ignorés sont le délai de la voix, lancé à part, et neuf mesures : les cinq du serveur ont été lancées [plus haut](#mesures-non-fonctionnelles), les quatre du partage d'écran et des webcams ne l'ont pas été.

Script, lancé depuis la racine du dépôt :

```python
import re, os
cited, missing, ignored = [], [], []
for line in open("docs/v1.16/acceptance.md", encoding="utf-8"):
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
