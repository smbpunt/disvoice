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

### Étape 106

- [x] **T190** — Client : les thèmes actuels en fichiers (dev senior, normale).
  - **Fait le 25/12/2026** : `AppView::theme` remplace `appearance` ; une seule règle, `client-core/src/app/themes/shown.rs` ; choix gardé étendu aux cinq thèmes intégrés, trois boutons seulement (`ThemeChoice::OFFERED`) ; tables en dur supprimées ; taches et grain lus dans le thème.
  - **Exigences** : F493 : `client/src/theme/identity.rs` (couleurs, teintes et ombres gpui, au bit près), `client-core/tests/f493_backdrop.rs` (octets des taches et du grain contre l'ancien code recopié dans `tests/f493/`), `themes/tests.rs`, `interface_prefs/tests.rs`. Sept mutations, toutes attrapées. Tests relus par l'orchestrateur.
  - **Pour la suite** : essai d'un nouveau thème avec `"theme": "neon"` dans `interface.json` ; T191 : clés dédoublées par `ColorKey` dans `Colors::new`, dossiers à sortir de `tints` ; T192 : `BackdropPaint` à compléter, images de chaque thème vu gardées en mémoire, à libérer ; T194 : `Themes` reçoit les thèmes importés ; T195 : `OFFERED` devient le menu ; T196 : un grain `dark` ne se voit pas si une composante du fond vaut 0.
  - **Limite** : le client n'a pas été lancé.
  - **Revue** : `code-review medium`, quatre remarques, une écartée (`Colors::new`, table plate de 56 lignes).
