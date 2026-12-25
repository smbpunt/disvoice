# Disvoice V1.13 — Tâches terminées

Partie V1.13 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.13 — tâches terminées

### Étape 105

- [x] **T189** — `crates/theme` (dev senior, sensible).
  - **Fait le 25/12/2026** : crate pur, dépendances `toml_edit` et `thiserror`. `Theme::parse` ; `Reading` en deux temps pour joindre le problème de l'image à ceux du fichier (T194) ; `contrast_warnings`, `BuiltIn`, `check_image_weight`, `check_image_pixels`, `prepared_size`, `format_outline` (T196, T197).
  - **Trouvé** : `toml_edit` accepte 80 niveaux de tables aux clés de 80 parties ; un fichier de 12 Kio fait déborder la pile et tue le processus. `scan.rs` refuse avant l'analyse plus de 8 crochets imbriqués, plus de 8 points dans une clé, les textes sur plusieurs lignes et les caractères de contrôle.
  - **Exigences** : F493 : `tests/identity.rs`, au bit près contre `tests/frozen/` ; F492, F501 : `contrast/tests.rs` ; F499, F502 : `tests/refusals.rs`, `name.rs`, `image.rs` ; F500 : `tests/listing.rs` ; F513 : `read/tests.rs`, liste des clés figée avec le numéro de format. Entrées hostiles : `tests/hostile.rs`, 9 000 fichiers à graine fixe sur une pile de 512 Kio. Onze mutations, toutes attrapées.
  - **Pour la suite** : T190 compare les couleurs gpui, les taches et le grain ; T191 garde le bord des pastilles d'état et ajoute à `contrast/pairs.rs` tout texte posé sur un nouveau fond ; le calcul de contraste prend jusqu'à 62 ms, à faire hors du fil de l'interface.
  - **Revue** : `code-review medium`, huit remarques, sept corrigées, une écartée (X6). Diff relu par l'orchestrateur.
