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
