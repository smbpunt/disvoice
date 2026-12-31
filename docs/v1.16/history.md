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
