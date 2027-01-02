# Disvoice V1.17 — Tâches terminées

Partie V1.17 de [HISTORY.md](../HISTORY.md).

## Préparation

- [x] **T282** — Règle de compatibilité, spec, exigences et méthode de publication (orchestrateur).
  - **Fait le 01/01/2027** : `CLAUDE.md`, `WORKFLOW.md` (« Publier »), dossier `v1.17` ; les invitations passent dans `v1.18`, les versions suivantes se décalent.

## Étape 160

- [x] **T287** — Publication et CI (dev senior, normale).
  - **Fait le 02/01/2027** : `scripts/release/` (règles pures dans `channels.py`, contrôle de branche, création d'une release, `promote.sh`, seul à déplacer les tags mobiles) ; `promote` et son passage à blanc dans `release.yml` ; noms de fichiers fixes ; CI sur `stable`, caches écrits par `main` seule ; travail « release scripts » dans la CI.
  - **Tests** : 25, avec de faux `gh` et `docker`. F619 : `test_semver_order`, `test_a_channel_never_goes_back`, `test_an_incomplete_version_neither_moves_nor_blocks_a_channel`, `test_stopped_anywhere_then_run_again_it_ends_right`. F620 : `test_a_stable_version_comes_from_stable`, `test_a_beta_comes_from_main`. F621 : `test_a_file_of_beta_is_missing_only_between_two_requests`.
  - **Non vérifié avant une vraie publication** : la file d'attente entre deux `promote`, la copie des images vers les tags mobiles, la préversion `beta`, la bascule en « dernière version ».
  - **Limite** : GitHub peut refuser au workflow de déplacer le tag git `beta` (d'après des tickets, pas sa documentation). Il bouge donc en dernier, et le travail affiche la commande à lancer à la main.
  - **Revue** : `code-review medium`, aucune remarque ; `promote.sh` et le diff de `release.yml` lus par l'orchestrateur.
- [x] **T285** — Options absentes du fichier (dev senior, sensible).
  - **Fait le 02/01/2027** : `config/complete.rs`, pur : `absent_options` donne ce qui manque, `complete` rend le texte complété. Valeurs et commentaires viennent du rendu de l'état de la base : une option ajoutée au rendu est complétée sans code de plus. Insertion dans le texte d'origine (`toml_edit` perdrait les CRLF et le BOM). `[storage]` et `[profile]` entrent dans le modèle. Rien n'est branché avant T291.
  - **F627** : `each_option_taken_out_comes_back_as_the_database_has_it` (chaque option, en LF, en CRLF et sans fin de ligne), `a_file_with_nothing_but_its_blocks_is_completed`, `what_the_file_writes_stays`, `complete_shapes.rs`, `complete_roles.rs`. **F628** : `an_option_not_asked_for_stays_absent`. **F632** : `engine_tests/model.rs`.
  - **Limites** : la réécriture existante (`patch`) change encore les CRLF en LF ; l'en-tête du fichier, écrit deux fois, n'est pas comparé.
  - **Revue** : `code-review medium`, une remarque, corrigée ; code lu par l'orchestrateur.
