# Disvoice V1.16 — Tâches terminées

Partie V1.16 de [HISTORY.md](../HISTORY.md).

## Étape 151

- [x] **T265** — Serveur : un seul chemin pour les droits (dev senior, sensible).
  - **Fait le 31/12/2026** : `RightsTable` immuable et numérotée (`rights/table.rs`), publiée par le fil de la base au registre, au vocal, puis à la lecture, avant la réponse au demandeur (`storage/publication.rs`). Rôle, canaux, fichier, première connexion, jeton admin et interrupteur de la musique y passent. `Caller.role`, `LayoutRevision` et les `Role::Member` par défaut ont disparu. Ce qui s'écrit se juge dans le travail de base (`net/judged.rs`), le vocal et la lecture dans leur tâche. Un changement de canaux tient dans une transaction.
  - **Arrêt prévu** : sans objet, une seule publication ordonnée tient.
  - **Courses, sur un vrai serveur** (`server/races/`, fil de la base retenu, aucun délai comme preuve) : `a_demoted_admin_changes_nothing`, `an_admin_who_stays_one_acts`, `a_demoted_admin_no_longer_mentions_everyone`, `nothing_is_written_in_a_channel_just_lost`, `an_entry_in_a_channel_just_lost_ends`, `a_demotion_during_an_entry_ends_it`, `an_entry_never_outlives_the_right_to_it`, `a_share_in_a_channel_just_closed_to_them_stops`, `a_share_never_outlives_the_right_to_it`, `a_role_and_a_channel_change_together`, `a_first_connection_finds_the_rights_of_now` ; ordre : `storage/publication/tests.rs`.
  - **Limites** : un envoi de fichier commencé n'est pas coupé (T275) ; chaque première connexion republie la table entière ; le nettoyage par pages arrêté par une rétrogradation n'a pas de test propre.
  - **Revue** : `code-review medium`, deux remarques, corrigées ; table, publication, vocal, registre et modération lus par l'orchestrateur.
- [x] **T266** — Client : les droits lus à un seul endroit (dev senior, normale).
  - **Fait le 31/12/2026** : `state/rights.rs` (`may`, `may_in`, `may_on`) remplace toutes les décisions d'après un rôle ou une politique. « Réagir » et « Écrire » sont deux droits distincts.
  - **Tests** : table des droits (`state/tests/rights.rs`), garde `tests/rights_in_one_place.rs` (15 fichiers d'affichage permis, ligne par ligne), `reacting_and_writing_do_not_depend_on_each_other`, `reacting_and_replying_need_two_rights`.
  - **Limite** : la garde ne voit pas une politique passée d'une fonction à l'autre sans citer de variante.
  - **Revue** : `code-review medium`, une remarque, corrigée.

## Étape 152

- [x] **T267** — Protocole 17, rôles et droits du serveur (dev senior, sensible).
  - **Fait le 31/12/2026** : migration `0029` (`roles`, `role_rights`, `role_holders` par clé publique) ; masques `u64` étendus aux descendants (`rights/roles.rs`), décision et raison (`rights/powers.rs`), `act_on` (`rights/gestures.rs`) ; module `roles/` (règles pures, écriture en une transaction) ; `roles_changed`, rôles et protections dans les membres et les fiches, rôle affiché dans les messages, filtre « visiteurs ». `set_role` et `admin_keys` n'existent plus. `PROTOCOL.md` à jour.
  - **F592, F593, F595, F596** : `roles/plan/tests.rs` (`no_role_descends_from_itself`, `the_fifty_first_role_is_refused`, `the_children_of_a_deleted_role_go_to_its_parent`…), `tests/role_edits.rs`, `two_crossed_parents_make_no_loop`, `the_admins_stay_and_the_others_become_visitors`.
  - **F594** : `no_sequence_of_gifts_adds_a_right`, `every_role_given_and_taken_against_every_rank`, `inherited_rights_count_when_a_role_is_given`, `the_last_admin_keeps_their_role`, `tests/role_gifts.rs`, `a_role_grown_meanwhile_is_not_given`.
  - **F598, F600** : `every_gesture_against_every_rank`, `each_right_opens_its_own_gestures`, `nobody_acts_on_an_admin_nor_learns_where_they_are`, `an_invisible_member_answers_like_one_who_is_gone`, `whoever_manages_the_members_is_protected_from_their_peers`, `the_voice_is_moderated_where_it_is_seen`, `a_target_promoted_meanwhile_is_left_alone`, `a_right_taken_from_the_role_meanwhile_is_gone`.
  - **Mesure** : table reconstruite (50 rôles, 200 canaux, 1 000 identités) en 0,78 ms, 0,91 au pire (release) ; `the_rights_are_rebuilt_in_time`, à lancer avec `--ignored`.
  - **D'ici T269** : « Tout le monde » vaut pour toute identité connue, visiteurs compris ; « Admins » pour le rôle Admin.
  - **Revue** : `code-review medium`, huit remarques, sept corrigées, une écartée (couper le micro de qui quitte le vocal au même instant : même résultat qu'une coupure juste avant) ; rôles, gestes, écriture, migration et tests lus par l'orchestrateur.
- [x] **T268** — Client : composants de la page (dev senior, normale).
  - **Fait le 31/12/2026** : cadre de droite (`views/admin_panel.rs`), glisser commun (`views/moves.rs`), liste à cocher (`check_list.rs`), pastille (`role_pill.rs`), neuf couleurs (`color_choice.rs`, `app/palette.rs`), fenêtre de confirmation (`admin_question.rs`, `AdminPanel::ask`).
  - **Tests**, clavier, Échap et 860 pixels : `views/tests/admin_parts.rs`, `model/tests/admin_question.rs`, `views/moves/tests.rs`, `the_question_is_over_the_page`, `tab_stays_in_the_question`. Gestes de T260 inchangés.
  - **Limites** : couleurs provisoires jusqu'à T278 ; `Question::confirm` est un `AdminIntent`.
  - **Revue** : `code-review medium`, quatre remarques, corrigées.

## Étape 153

- [x] **T269** — Serveur : « Qui peut ? » et réglages hérités (dev senior, sensible).
  - **Fait le 01/01/2027** : migration `0030` sans reconstruire `channels` ; dix listes et cinq réglages à trois niveaux (`channel_settings/`), résolus à un seul endroit (`rights/channels.rs`) ; `fetch_settings`, `set_setting`, `reset_setting`, `reset_settings`, `settings_changed` ; `can` par canal ; fichier en version 3, celui de la `0.15` copié en `.v2` puis réécrit ; le bot vérifie que son canal est « Admin seulement ».
  - **Arrêt prévu** : survenu, tranché par D83. `MAX_STATE_FRAME_BYTES` (128 Kio) pour l'état reçu par le client ; 64 Kio pour tout le reste. Testé sur un vrai serveur : `a_client_receives_a_state_above_an_ordinary_frame`.
  - **F597** : `a_newcomer_only_has_the_welcome_channel`, `a_new_server_starts_with_its_settings`. **F599** : `whoever_manages_the_channels_opens_none`, `a_manager_opens_no_channel`, `a_manager_reaches_nothing_hidden`, `a_manager_changes_what_opens_nothing`.
  - **F604, F606** : `each_action_is_for_the_roles_of_its_list`, `a_list_holds_the_descendants`, `the_admins_do_everything`, `a_list_names_only_the_roles_that_it_may`, `the_settings_are_for_the_admins_alone`, `the_list_of_the_channel_lets_its_roles_control`.
  - **F611, F613** : `each_setting_is_read_back_at_each_level`, `a_list_is_set_at_each_level_then_given_back`, `an_empty_list_does_not_follow`, `a_moved_channel_follows_its_new_place`.
  - **Migration et fichier** : `no_message_is_lost_and_everything_follows_the_server`, `the_file_of_the_previous_version_is_replaced`, `the_synchronized_version_of_the_previous_version_still_serves`, `a_list_with_an_unknown_role_does_not_stop_the_startup`.
  - **Mesures** : état de connexion 98 978 octets au pire (limite 131 072) ; réglages d'une portée 24 037 (limite 32 768) ; table des droits 1,39 ms en médiane, 1,50 au pire (release, limite 10).
  - **Limites** : écrire, réagir et parler gardés mais pas appliqués (T275) ; un déplacement ou une suppression de catégorie qui raccourcit la garde efface sans confirmation jusqu'à T271 ; l'accès ne se règle que par le fichier, le MCP ou le bot jusqu'à T276.
  - **Revue** : `code-review medium`, quatre remarques, trois corrigées, la quatrième est la confirmation de T271 ; droits, migration, réglages, rangement et démarrage lus par l'orchestrateur.
- [x] **T270** — Client : onglet « Rôles » (dev senior, normale).
  - **Fait le 01/01/2027** : création, liste, ordre au glisser et aux flèches, crayon, corbeille, réglages à droite, porteurs.
  - **Tests** : `model/tests/admin_roles*.rs`, `views/tests/admin_roles.rs`, `client-core/tests/admin_roles.rs`.
  - **Limites** : porteurs hors ligne seulement si « Membres » a été ouvert, jusqu'à T274 ; deux glissers très rapprochés peuvent poser un rôle une place à côté, comme dans « Canaux ».
  - **Revue** : `code-review medium`, cinq remarques, trois corrigées, deux écartées.

## Étape 154

- [x] **T271** — Serveur : accord, durées de garde, « Voir comme » (dev senior, sensible).
  - **Fait le 01/01/2027** : `confirmation_required { impact }` pour sept demandes ; l'accord porte l'identifiant de l'effet, recalculé dans la transaction (`agreement.rs`) ; il couvre les rôles qui gagnent ou perdent la vue et les gardes raccourcies. Nettoyage lancé après tout changement qui raccourcit. `explain_access` (`rights/explain.rs`), raison tirée de `decide`. Membres absents filtrés par rôle.
  - **F596, F609, F614** : `layout/tests/agreement.rs` (`each_way_to_open_a_channel_is_asked_first`, `each_way_to_keep_for_less_time_is_asked_first`, `a_manager_who_agrees_still_opens_nothing`…), `tests/agreements.rs` (`what_leaves_the_channels_that_follow_is_added_up`, `a_deleted_role_says_what_it_closes`, `the_agreement_of_a_manager_opens_nothing`…).
  - **Deux admins en même temps** (`server/races/agreed.rs`) : `of_two_openings_the_second_is_asked_again`, `of_two_shorter_durations_the_second_is_asked_again`, `a_role_given_while_it_is_deleted_is_asked_again`.
  - **F610** : `what_is_explained_is_what_requests_get`, `the_switch_of_the_server_is_explained`, `a_guest_is_explained_where_they_were_moved`, `only_an_admin_sees_as_someone`.
  - **Limites** : écrire, réagir et parler expliqués d'après leur liste, appliquée par T275 ; la ligne de commande ne peut pas encore donner l'accord (T279).
  - **Revue** : `code-review medium`, deux remarques, une corrigée, l'autre est la limite de la ligne de commande ; accord, rangement, rôles et explications lus par l'orchestrateur.
- [x] **T272** — Client : onglet « Membres » et page d'un non-admin (dev senior, normale).
  - **Fait le 01/01/2027** : pastilles, croix et « + », filtre « Tous » ou « Visiteurs » avec leurs nombres ; onglets selon les droits, repli et bandeau ; fiche en lecture. Menu Membre ou Admin, « Promouvoir » et « Rétrograder » supprimés.
  - **F594** : `roles_come_and_go_by_their_pill`, `what_i_may_not_give_is_not_offered`, `a_role_gains_a_right_while_it_is_given`, `the_roles_that_i_hand`, `roles_are_given_by_whoever_may`, `an_invisible_member_is_given_a_role`.
  - **F601** : `each_right_opens_its_own_tabs`, `the_tabs_add_up`, `a_tab_lost_while_typing`, `the_settings_of_a_channel_are_for_the_admins`, `a_row_without_any_command`. **F616** : `the_visitors_alone`, `the_number_follows_a_role_at_once`, `the_filter_with_a_search_and_see_more`.
  - **Revue** : `code-review medium`, trois remarques, corrigées.

## Étape 155

- [x] **T273** — Serveur : lire depuis l'accès (dev senior, sensible).
  - **Fait le 01/01/2027** : migration `0031` (`channel_access`, `bans.ended`, fin de `users.history_floor`) ; plancher décidé par `rights::readable_floor` seul ; sans date d'accès, rien n'est lisible, même en historique complet et même pour un admin ; `reconcile_access` avant le `COMMIT` de chaque transaction qui touche aux droits, planchers publiés avec eux.
  - **F608, une cause par test** (`tests/access_causes.rs`, vrai serveur, personne absente) : `a_role_given_then_taken_back`, `the_parent_of_a_role_changed`, `a_role_deleted`, `the_list_of_the_server_changed`, `the_list_of_a_category_changed`, `the_list_of_a_channel_changed`, `a_channel_moved`, `a_category_deleted`, `a_channel_created`, `the_configuration_applied`, `a_first_connection`, `a_ban`, `a_ban_ends_with_the_return_of_the_person`, `a_full_history_becomes_since_arrival`, `a_change_of_role_that_keeps_the_access`, `the_guest_of_a_voice_channel_has_no_access`.
  - **F608, un chemin par test** (`tests/access_paths.rs`) : `the_pages`, `the_pins_the_search_and_the_unread_counts`, `the_downloads`, `the_quotes`, `the_requests_that_name_a_message`, `the_live_events`. Mentions à l'envoi : `chat/store/tests/mentions.rs`. Messages de lecture : même filtre, sans scénario propre.
  - **Transaction et courses** : `the_floors_change_with_their_transaction_or_not_at_all`, `the_floors_are_published_with_the_rights`, `the_floors_stay_across_a_restart`, `everyone_keeps_their_date_where_they_see` ; `server/races/reading.rs`.
  - **Mesures** (release, base sur disque) : « Voir et rejoindre » du serveur, 1 000 identités, 100 canaux et 100 000 messages, en 50 à 62 ms (cible 500) ; droits reconstruits, accès compris, en 3,5 ms (cible 10) ; recherche en 40 à 50 ms, 39 avant.
  - **Limite** : l'exemple `search_bench` ne démarre pas (son retour en arrière ignore les migrations depuis la 0009), défaut antérieur, non réparé.
  - **Revue** : `code-review medium`, deux remarques, corrigées ; migration, accès, recherche, non-lus, bannissements et téléchargements lus par l'orchestrateur, avec les deux changements faits après la revue.
- [x] **T274** — Client : demander d'abord et « Voir comme » (dev senior, normale).
  - **Fait le 01/01/2027** : une seule fenêtre pour les sept demandes, garde comprise ; un œil sur chaque rôle, membre et canal, page et raisons du serveur ; porteurs absents lus par le filtre par rôle.
  - **F596, F609, F614** : `model/tests/admin_agreement/` (`every_change_asks_in_the_same_window`, `a_state_that_changed_is_asked_again`, `a_move_given_up_leaves_the_row_in_place`, `a_deleted_role_asks_too`…). **F610** : `admin_see_as.rs`, `admin_see_as/words.rs`. **F592** : `admin_roles/holders.rs`. Vrai serveur : `a_role_is_followed_by_see_as`.
  - **Limites** : les porteurs bannis ne sont pas listés, alors que la suppression d'un rôle les compte ; les listes déroulantes ne s'atteignent pas par Tab, comme le reste de l'administration.
  - **Revue** : `code-review medium`, sept remarques, cinq corrigées, deux écartées (X225 et X230).

## Étape 156

- [x] **T275** — Serveur : écrire, réagir, parler et effet immédiat (dev senior, sensible).
  - **Fait le 01/01/2027** : une seule décision (`rights/there.rs`) pour les vraies demandes, `can` et « Voir comme » ; « Parler » est un état de la session vocale, distinct de la coupure d'un modérateur, lu sans verrou par le relais, fermé par défaut ; `SpeechRight` et `speech_right_changed` ; envois de fichiers coupés à la perte du droit (`files/cuts.rs`, limite de T265 levée) ; éléments de la file retirés.
  - **F605** : `tests/writing_rights.rs` (`every_path_that_writes_needs_the_right`, `reacting_has_its_own_right`, `a_conversation_takes_everything_whatever_the_lists_say`), `no_note_without_the_right_to_write` ; vraies trames : `a_voice_is_relayed_only_with_the_right`, `a_guest_is_heard_for_the_passage_only` (D80).
  - **F607** : `tests/lost_rights.rs`, dix actions × neuf causes, un test par cause ; `the_priority_and_the_lists_end_with_the_right` pour « Modérer le vocal » ; courses : `nothing_is_written_behind_a_list_just_closed`, `nothing_goes_on_in_a_voice_just_closed_to_it`, `a_priority_taken_during_a_demotion_ends` ; `files/cuts/tests.rs`, `a_download_begun_outlives_the_channel`.
  - **F429, F543, F600** : `voice/tests/speech.rs`, `playback/channels/tests/rights.rs`, `a_moderator_moderates_only_where_they_see`. **F610** : les dix actions comparées à de vraies demandes (`what_is_explained_is_what_requests_get`).
  - **Limite** : sans « Écrire », la saisie reste affichée et le bandeau dit « Action réservée aux admins », jusqu'à T280.
  - **Revue** : `code-review medium`, trois remarques, corrigées ; décision, voix, file, envois et publication lus par l'orchestrateur.
- [x] **T276** — Client : panneau des réglages (dev senior, normale).
  - **Fait le 01/01/2027** : un seul panneau pour le serveur, une catégorie ou un canal ; « Qui peut ? » et « Autres réglages », origine, flèche, « Tout reprendre », « Sauf… », nombre de valeurs propres, point sur l'engrenage. Ancien panneau de canal supprimé.
  - **F611 à F614, F604** : `each_setting_is_set_and_given_back_at_each_level` (quinze réglages, trois niveaux), `a_followed_value_says_where_it_comes_from`, `the_exceptions_are_named_or_counted`, `what_a_ticked_role_gives_is_greyed`, `the_roles_in_short`, `nothing_is_inherited_on_screen`, `a_moved_channel_follows_its_new_place`. **F576** : `the_two_parts_fit_at_any_width`, `the_keyboard_reaches_every_list`. Vrai serveur : `a_setting_goes_down_the_three_levels`, `who_sees_a_category_and_what_another_admin_changes`.
  - **Limite** : une liste dépliée se referme si un autre admin change ce réglage précis (F484).
  - **Revue** : `code-review medium`, trois remarques sur des coches rapprochées, corrigées.

## Étape 157

- [x] **T277** — Serveur : ce qu'apprend un visiteur, messages privés en lecture seule (dev senior, sensible).
  - **Fait le 01/01/2027** : une seule décision (`rights/acquaintance.rs`) dit ce qu'on apprend de quelqu'un, pour l'état de connexion, les annonces, les réponses, les mentions, les gestes et les photos ; `members/traces.rs` cherche où on peut le lire. « Ce qu'apprend un visiteur » dans `PROTOCOL.md`. Côté client, « N en ligne » sans nombre de membres.
  - **F602** : `a_visitor_hears_of_nobody_else_all_along` (toutes les trames d'un long scénario, classées sans cas oublié), `a_visitor_cannot_tell_an_invisible_member_from_one_who_left`, `tests/visitor_rights.rs`, courses `server/races/visitors.rs`, `the_shown_role_of_an_author_follows_wherever_they_are`.
  - **F603** : `tests/visitor_conversations.rs` (à deux, en groupe, admin qui écrit, refus qui ne dit rien de la personne). **F112** : `a_visitor_designates_only_whom_they_know`. **F316** : `in_a_conversation_an_admin_removes_only_their_own`.
  - **Limites** : des identifiants qui se suivent, un pseudo déjà pris ou un serveur plein laissent deviner qu'un membre existe, jamais qu'il est là ; temps de réponse non mesuré ; quelqu'un seulement cité ou qui a réagi, puis renommé, n'est à jour qu'à la page suivante.
  - **Revue** : `code-review medium`, quatre remarques, corrigées ; décision, présences, annonces et conversations lues par l'orchestrateur.
- [x] **T278** — Client : couleur des pseudos (dev senior, normale).
  - **Fait le 01/01/2027** : neuf couleurs par thème, lisibles à 4,5:1 (`theme/src/contrast/roles.rs`), calculées une fois par thème et par image de fond ; les messages déjà chargés suivent les changements de rôle ; nom de mon rôle le plus haut sous mon pseudo (X216). `THEMES.md` à jour.
  - **F617** : `the_roles_are_readable_on_the_themes_of_the_application`, `…_on_an_imported_theme`, `…_over_a_background_image`, `a_theme_nobody_can_read_gets_the_best_there_is`, `a_nickname_has_the_color_of_the_dot_of_its_role`, `model/tests/nickname_colors.rs` ; vrai serveur : `the_nickname_of_someone_gone_follows_their_roles`.
  - **Limite** : dans un groupe, un participant absent et pas vu depuis la connexion n'a pas de couleur.
  - **Revue** : `code-review medium`, deux remarques, corrigées.

## Étape 158

- [x] **T279** — Serveur : rôles dans le fichier, MCP, bot et ligne de commande (dev senior, sensible).
  - **Fait le 01/01/2027** : blocs `[[roles]]` lus, comparés et réécrits avec leurs commentaires ; fichier incohérent refusé en entier, avec la ligne. Le plan a une ligne `expose` par canal que plus de rôles verraient (`provisioning/exposure.rs`), jugée par la même décision que l'accord. `disvoice-cli roles`, et `--confirm <code>` là où le serveur demande un accord. `PROTOCOL.md`, `MCP.md`, `BOT.md` et `README.md` à jour.
  - **F618** : `each_field_of_a_role_is_read_planned_and_patched`, `every_setting_of_the_file_applies_and_stays`, `a_renamed_role_is_renamed_in_the_lists`, `inconsistent_roles_are_refused_with_their_line`, `a_built_in_role_missing_or_out_of_place_is_refused_with_a_line` ; vrai serveur : `the_roles_of_the_file_are_those_of_the_clients`, `what_a_client_does_to_the_roles_is_written_in_the_file`. **X212** : `a_plan_says_what_it_shows_*`, `a_plan_says_what_it_opens_and_deletes`. **F89** : `a_role_is_only_deleted_when_allowed_*`.
  - **F597** : `a_newcomer_reads_and_writes_in_the_welcome_channel_and_nothing_else`, action par action, depuis le fichier fourni.
  - **Accord** : `a_channel_that_opens_moves_once_agreed_to`, `a_category_whose_channels_open_is_deleted_once_agreed_to`, `a_role_is_managed_from_the_command_line`.
  - **Limites** : une modification du fichier pendant les quelques millisecondes où le serveur le réécrit peut être perdue (déjà le cas avant) ; deux enregistrements rapides peuvent créer deux fois un canal sans `id` (lu dans le code, pas reproduit).
  - **Revue** : `code-review medium`, quatre remarques, corrigées ; lecture du fichier, plan, écriture et ligne de commande lus par l'orchestrateur.
- [x] **T280** — Client : l'application selon mes droits (dev senior, normale).
  - **Fait le 01/01/2027** : saisie remplacée par sa raison, brouillon, réponse et modification retrouvés au retour du droit ; micro grisé et « Écoute seulement » ; conversation en lecture seule sans « Voir les membres et leur écrire » ; canal fermé pendant qu'on le lit ; aucun canal (X215). La limite de T275 (« Action réservée aux admins ») est levée.
  - **F605, F607** : `lost_rights.rs` (`a_draft_waits_behind_the_reason_until_i_may_write_again`, `writing_and_reacting_are_two_rights`, `a_refusal_on_the_way_gives_the_true_reason`, `the_channel_i_read_closes`, `no_channel_is_open_to_me`), `listen_only.rs`. **F602, F603, F321, F375, F378** : `visitor.rs`. Vrai serveur : `the_rights_of_a_channel_follow_the_admin`, `a_visitor_reads_what_is_written_to_them`.
  - **Limites** : la fiche d'un simple auteur s'ouvre chez un visiteur le temps de la réponse du serveur, puis se ferme ; les fichiers joints au brouillon d'un canal qui disparaît sont oubliés, le texte reste. Rendu non regardé.
  - **Revue** : `code-review medium`, quatre remarques, corrigées.

## Étape 159

- [x] **T281** — Recette et version `0.16.0-beta.1` (dev senior, normale).
  - **Fait le 01/01/2027** : [recette](acceptance.md) de F592 à F618 et des exigences modifiées, mesures refaites, essais triés, index, [notes de version](release-notes.md). `PROTOCOL.md`, `MCP.md`, `BOT.md` et `README.md` relus contre le code.
  - **Écart corrigé** : les bandeaux et les refus disaient encore « un admin » alors qu'un rôle peut agir (X257). Textes du client seulement.
  - **Défaut corrigé, vu en CI** : une demande envoyée à l'instant où une connexion se termine pouvait rester sans réponse ; l'application se figeait, webcam allumée (F476). Plus ancien que la V1.16. `inbox.rs` : `a_request_on_its_way_when_the_queue_closes_is_dropped` ; `an_order_given_as_the_session_ends_is_let_go`, `a_request_made_as_the_session_ends_is_let_go`. Non reproduit tel quel, prouvé en élargissant l'instant ([recette](acceptance.md#défaut-trouvé-dans-le-client)).
  - **F598** : `a_target_promoted_meanwhile_is_left_alone` couvre aussi un micro coupé, que son commentaire annonçait sans le vérifier. Aucun code du serveur changé, hors un commentaire du fichier de configuration.
