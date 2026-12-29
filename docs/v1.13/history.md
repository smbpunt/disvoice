# Disvoice V1.13 — Tâches terminées

Partie V1.13 de [HISTORY.md](../HISTORY.md).

## V1.13 — tâches terminées

### Étape 105

- [x] **T188** — Prototype : fond animé (dev senior).
  - **Fait le 25/12/2026** : branche `proto/v1.13` (`7231b222`), jamais fusionnée ; chiffres bruts dans `proto-t188/mesures-mac/`. Mesures et recettes : décisions, « Prototype T188 ».
  - **Conclusion** : 12 images par seconde, fond non figé pendant une vidéo, tout le fond dans un seul `paint_layer`.
  - **Non mesuré** : tout Windows, le mouvement à l'œil, une vraie vidéo décodée, un Mac entièrement libre (d'autres compilations tournaient).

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
- [x] **T193** — Système : moins d'animations (dev senior, normale).
  - **Fait le 25/12/2026** : `platform/src/motion/` (macOS : `accessibilityDisplayShouldReduceMotion` ; Windows : `SPI_GETCLIENTAREAANIMATION` ; ailleurs ou en cas d'échec : animations normales), trait `MotionSetting`, état `MotionPreference` lu au lancement et à chaque retour au premier plan (`app/runtime/motion.rs`), exposé dans `AppView.desktop.motion` pour T192. Cas ajouté à la liste d'`unsafe` de `CLAUDE.md`.
  - **Exigences** : F497 (système) : `fewer_animations_are_read_at_launch_and_on_each_return` ; vrais systèmes : `the_setting_of_this_mac_is_read`, `the_setting_of_this_windows_is_read`.
  - **Limite** : au retour au premier plan, l'ancienne valeur sert le temps de la lecture ; le fond peut bouger un court instant après un changement du réglage.
  - **Test sensible à la charge** : `alerts::the_deafened_cue_is_heard_in_full`, un échec, puis dix réussites sur dix seul.
  - **Test instable, plus ancien** : `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch` échoue 2 fois sur 100 seul, autant sur le code de la fin de V1.12 : bob écrit peut-être avant qu'alice soit passée en arrière-plan. À corriger avec T192.
  - **Revue** : `code-review medium`, trois remarques corrigées, deux écartées. PR brouillon n° 11, CI verte sous Linux et Windows.

### Étape 107

- [x] **T191** — Client : trois thèmes, clés, polices (dev senior, normale).
  - **Fait le 25/12/2026** : clés dédoublées dans toutes les vues, écrans de la V1.12 compris ; halo de parole, ombre de panneau ; couleurs de dossier à part des initiales ; polices Instrument Serif 400 (1.000, SHA-256 `498efd46…bb88`) et Geist Mono Medium (1.900, `34c08284…cf36`), prises à leur source officielle avec leur licence OFL ; barre du système sombre pour une fenêtre de partage à part (C12, appel simple ; `unsafe` dans `platform/src/window/windows.rs`).
  - **Exigences** : F490, F491, F439, F495 : tests de `client/src/theme/` et `client/src/views/tests/` (`the_split_keys_draw_what_was_there`, `an_error_is_not_a_deletion`, `each_way_to_speak_has_its_ring`, `every_embedded_font_has_the_french_signs`…) ; `f156_style` interdit aussi les ombres et les polices écrites dans une vue ; contraste des cinq thèmes, halo compris (`contrast/pairs.rs`, `contrast/shadows.rs`). F493 : tests de T190 toujours verts. Neuf mutations, toutes attrapées.
  - **À l'écran** : le client a tourné dans les cinq thèmes avec de fausses données, sans plantage ; l'aspect n'a pas été regardé.
  - **Limite** : un thème importé avec un grand halo peut teinter les voisins ou être coupé au bord du défilement.
  - **Revue** : `code-review medium`, neuf remarques, deux écartées (`Colors::new`, mégaphone en accent à cause de F493).

- [x] **T192** — Client : fond (dev senior, normale).
  - **Fait le 25/12/2026** : image et voile, taches qui dérivent (12 pas par seconde au plus, redessin seulement si une tache change de pixel), lignes, grille, horizon, vignette, grain ; préférence `fixed_backdrop` et son intention, la case arrive avec T195 ; surface d'image limitée à 3 686 400 pixels (X8). Code : `client/src/backdrop/`, `client/src/theme/backdrop.rs`, `client-core/src/app/backdrop/`.
  - **Exigences** : F496 (`a_blob_stays_within_its_reach`, `a_shifted_blob_is_drawn_on_its_pixel`, `only_the_new_themes_move`…), F497 (`the_backdrop_moves_only_if_nothing_holds_it`, `a_timer_exists_only_while_the_backdrop_moves`…), F498 (`the_backdrop_moves_unless_saved_fixed`), F502 pour l'affichage (`a_larger_image_is_refused`, `an_image_has_its_veil`…). Images d'un thème rendues une seule fois (`each_value_leaves_once`). F493 : tests de T190 inchangés et verts. Quatorze mutations, toutes attrapées.
  - **Test instable corrigé** : `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch` et trois voisins n'attendaient pas que la fenêtre soit passée derrière. Avant : 4 échecs sur 300 ; après : 0 sur 300.
  - **Essai réel sur ce Mac** : « Néon » bouge, « Sombre » et « Fond fixe » n'ont aucun pas ; 50 changements de thème sans erreur. Lu dans les journaux, aspect non regardé ; fait avant les corrections de la revue.
  - **Limites** : rien sous Windows ; coût de cette version non mesuré (T188 mesurait un seul calque), ni avec plusieurs webcams affichées, dont la couche se redessine à chaque pas.
  - **Revue** : `code-review medium`, quatre remarques, toutes corrigées.

### Étape 108

- [x] **T196** — Documentation : créer un thème (dev junior, simple, revue Opus).
  - **Fait le 25/12/2026** : [docs/THEMES.md](../THEMES.md) (prise en main, exemple à copier, chaque clé avec son usage et ses bornes, image, contraste, erreurs), une ligne dans le README. La CI se lance pour un push qui ne touche que `docs/THEMES.md` (`paths` au lieu de `paths-ignore`, qui n'accepte pas d'exception).
  - **Exigence** : F505, tests de `crates/theme/tests/documentation.rs` (`the_documented_keys_are_those_of_the_code`, `the_example_imports_without_problem_or_warning`, `the_example_of_an_image_goes_at_the_end_of_the_file`). Six mutations, toutes attrapées. Les bornes écrites dans le document ne sont pas comparées au code.
  - **Pour ajouter une clé** : l'écrire dans le tableau qui suit le commentaire `<!-- keys: table -->`, sinon le test échoue.
  - **Revue** : `code-review medium` par un agent Opus ; l'exemple avec image donnait des avertissements de contraste, corrigé et testé ; neuf descriptions précisées.
- [x] **T194** — Client : import (dev senior, normale).
  - **Fait le 25/12/2026** : lecture bornée du fichier et de son image, tous les problèmes d'un coup, image préparée en JPEG de 1 Mio au plus, avertissements de contraste, écriture puis application ; remplacement et retrait après confirmation ; thème illisible listé avec sa raison. Code : `client-core/src/app/themes/`, et `themes.rs` dans `app/intent`, `app/model`, `app/runtime`, `app/view` ; décodage d'image partagé dans `files/decode.rs`.
  - **Exigences** (logique) : F499, F500 (`themes/tests/import.rs`, `model/tests/themes.rs`), F501 (`a_light_image_under_a_thin_veil_warns_without_refusing`), F502 (image absente, lourde, en-tête menteur, lien, tube nommé, métadonnées), F503 et F504 (`themes/tests/disk.rs`, `runtime/tests/themes.rs`). L'exemple de `docs/THEMES.md` s'importe par le chemin complet. F493 : tests de T190 inchangés et verts.
  - **Limites** : deux écritures Unicode d'un même nom vietnamien ou cyrillique comptent pour deux thèmes ; un thème au-delà du 32e n'a pas de nom affichable ; un changement de l'encodeur JPEG peut faire reposer la question de remplacement. Rien sous Windows.
  - **Revue** : `code-review medium`, sept remarques, toutes corrigées.

### Étape 109

- [x] **T195** — Client : menu, aperçu, version (dev senior, normale).
  - **Fait le 25/12/2026** : menu des thèmes, aperçu unique, « Importer un thème » avec ses problèmes et ses avertissements, remplacement et retrait confirmés, « Fond fixe », textes dans les deux langues ; `docs/THEMES.md` avec les vrais noms de boutons et messages ; version `0.13.0-beta.1`. Code : `client/src/views/themes.rs`, `theme_notice.rs`, `theme_preview.rs`, `client-core/src/app/view/themes.rs`, `theme_notice.rs`, `i18n/themes.rs`.
  - **Plantage corrigé** : `one_line` (T191, jamais publié) passait par un défaut de GPUI ; en français, l'onglet « Apparence » faisait tomber le client sur « THÈMES IMPORTÉS », et des titres de section perdaient des lettres. Remplacé par un élément à nous, `client/src/views/widgets/one_line.rs`.
  - **Exigences** (écrans) : F494, F498, F500, F501, F503, F504, F161 étendue : `app/model/tests/theme_menu.rs`, `i18n/themes_tests.rs`, `views/tests/theme_page.rs`. F493 : tests inchangés et verts. Les tests de `crates/client` lisent le code, ils ne dessinent rien.
  - **Essai réel sur ce Mac**, par un scénario temporaire retiré depuis, sans capture : 9 imports, dont un à 60 problèmes et un nom de 64 « W », menu, 6 changements de thème, 15 allers-retours avec une image, dans les deux langues, sans plantage. L'aspect n'a été vu par personne.
  - **Limites** : la molette ne fait rien sur une liste de plus de trois lignes qui tient sans défiler ; deux thèmes abîmés sans nom ont le même libellé. Rien sous Windows.
  - **Revue** : `code-review medium`, aucune remarque bloquante.

- [x] **Correctif avant la bêta 1** — Serveur : spectateur figé (dev senior).
  - **Défaut, présent dans la `0.12.0-beta.1`** : après une mauvaise passe du réseau, quand le serveur avait coupé toutes les vidéos d'un spectateur (F487), il pouvait ne jamais les lui rendre : plus rien ne partait, donc le spectateur ne signalait plus rien et str0m gardait sa connexion pour saturée. L'estimation repart maintenant de sa dernière valeur (`voice/screen/downlink.rs`).
  - **Mesures** : 8 secondes de réseau très mauvais dans la vraie chaîne : 1 figé sur 20 avant, 120 sur 120 reviennent après, en 12,9 s au plus. Son seul, simulé : 8 figés sur 48 avant, 0 après. Une connexion vraiment lente n'est pas poussée au-dessus de son débit.
  - **Trouvé grâce à deux tests instables**, corrigés : `the_image_recovers_after_five_percent_loss` (Windows ; machine lente prise pour une connexion lente, cause reproduite ici par une priorité basse, supposée pour la CI) et `a_webcam_releases_its_camera_however_it_ends` (Linux ; course du test, caméra bien libérée). 202 passages sur 202 pour chacun.
  - **Tests** : `a_link_left_congested_with_nothing_to_send_is_found_again`, `a_link_left_lossy_with_only_a_sound_to_send_is_found_again`, `a_link_that_says_nothing_any_more_is_estimated_again`.

### Étape 110

- [x] **T197** — Protocole 13 (dev senior, sensible).
  - **Fait le 25/12/2026** : types, messages, codes et bornes du thème de serveur, `PROTOCOL_VERSION` à 13, `docs/PROTOCOL.md` ; `messages/auth.rs` et `config_events.rs` sortis des fichiers trop longs, JSON inchangé.
  - **Exigences** (types et messages) : F506, F507, F512 : `crates/protocol` (`tests_v13.rs`), `crates/server/tests/protocol_v13.rs` ; F513 : `crates/server/tests/theme_format.rs` fige les clés et bornes du format avec la version du protocole.
  - **Limites** : le test figé ne voit pas la modification d'une ligne existante, ni les règles sur les noms et les caractères refusés.
  - **Revue** : diff lu en entier par l'orchestrateur ; `code-review medium`, trois remarques, deux corrigées, une notée (X30). Seize mutations, une sans effet possible.

### Étape 111

- [x] **T198** — Serveur : thème du serveur (dev senior, sensible).
  - **Fait le 25/12/2026** : migration `0025`, `server_theme/` (contrôle, transaction, annonces dans le même tour que l'atténuation), `rights/server_theme.rs`, `GET /themes/<ThemeId>`, quota, ligne du stockage dans le client, le MCP et le bot.
  - **Exigences** : F506, F507, F512, F513 : `crates/server/tests/server_theme*.rs` (import, refus, ordre, stockage), `storage/migrations/tests_0025.rs` ; F255, F259, F80 et F81 étendues.
  - **Mesure** (tout sur le même Mac) : 50 clients vocaux et 50 téléchargements de 1 Mio à la fois toutes les 5 secondes : aucune perte, retard inchangé (p95 sous 2 ms). En boucle sans pause, environ 3 500 par seconde : aucune perte, p95 de 20 à 57 ms.
  - **Limites** : le serveur ne décode pas les pixels, une image coupée après son en-tête passe et les clients s'en passent ; le rôle relu juste avant l'écriture n'a pas de test ; pas essayé sur une vraie carte réseau.
  - **Revue** : code et migration lus en entier par l'orchestrateur ; `code-review medium`, six remarques mineures. Vingt mutations, dix-huit attrapées, une sans effet.

### Étape 112

- [x] **T199** — Client : thème de serveur (dev senior, sensible).
  - **Fait le 25/12/2026** : règle du thème affiché dans `app/themes/shown.rs`, copies dans `server-themes/` (`app/themes/server/`), demandes et attente au hasard (`server/session.rs`), « Ignorer les thèmes des serveurs », `docs/THEMES.md`.
  - **Exigences** : F507 à F510 (`model/tests/server_theme*.rs`, `runtime/tests/server_theme.rs` avec le vrai serveur, `server_theme/hostile.rs` avec un faux). **F511** : `the_home_never_takes_the_theme_of_a_server`, `the_settings_never_take_the_theme_of_a_server`, `the_settings_hide_the_image_too`, `the_way_out_of_an_unreadable_theme_stays_readable`, avec un thème dont tous les textes sont invisibles. F493 inchangé et vert.
  - **Limites** : un serveur hostile qui change de thème sans arrêt fait écrire le client sans arrêt, comme pour les photos de serveur ; si le disque refuse l'écriture, l'image est retéléchargée à chaque retour sur le serveur. Rien vu à l'écran.
  - **Revue** : règle, copies, demandes et tests de F511 lus par l'orchestrateur ; `code-review medium`, quatre remarques, une corrigée, une en partie. Vingt-trois mutations attrapées.

### Étape 113

- [x] **T200** — Client : import par l'admin (dev senior, normale).
  - **Fait le 25/12/2026** : onglet « Thème » de l'administration (thème en place, aperçu, import, remplacement, retrait avec confirmation), envoi de l'image puis de `set_server_theme`, « Réessayer », refus du serveur en français et en anglais, `docs/THEMES.md` §9.
  - **Exigences** : F500, F501, F506, F507, F510 (`model/tests/admin_theme*.rs`) ; F512 (`runtime/tests/server_theme/import.rs`, avec un vrai serveur et un second client).
  - **Essai réel** (journaux seulement, avant les corrections de la revue) : import, remplacement, retrait et vingt aperçus de suite sans erreur, mémoire à 251 Mo au plus haut.
  - **Limites** : après un remplacement, l'image arrive avec l'attente étalée de T199 ; menu fermé puis rouvert entre-temps, l'aperçu est sans image. Avec « Ignorer les thèmes des serveurs », l'aperçu d'un thème déjà en copie n'a pas son image.
  - **Au passage** : course corrigée dans `an_invisible_reading_goes_out_at_a_visible_connection`, serveur inchangé.
  - **Revue** : `code-review medium`, sept remarques, cinq corrigées.

### Étape 114

- [x] **T201** — Recette V1.13 et version `0.13.0-beta.2` (dev senior).
  - **Fait le 26/12/2026** : [acceptance.md](acceptance.md), F490 à F513 rapprochées de leurs tests ou de leur essai, F493 et F511 phrase par phrase ; aucune exigence non tenue, aucun test exigé manquant ; 52 essais rangés ; version, README, image Docker construite et démarrée (24,8 Mo arm64).
  - **Au passage** : course corrigée dans l'outil de test de charge (`loadtest/client.rs`), serveur inchangé.
  - **Passage complet** : 5 350 réussis, 4 bancs ignorés, 1 échec sous charge : `the_server_answers_during_a_decode` (V1.9), dont le décodage dépasse le délai d'attente du test quand la machine compile à côté ; réussi seul au calme.
  - **Revue** : `code-review medium`, quatre remarques, une corrigée. Quatorze mutations attrapées.

## État gardé dans le plan jusqu'au 29/12/2026

Textes d'origine, sortis de [PLAN.md](../PLAN.md). Ils datent du moment où ils ont été écrits.

**La V1.13 « Thèmes » est codée et recettée sur papier** : T188 à T201 faites les 25 et 26/12/2026 (étapes 105 à 114), exigences F490 à F513, protocole 13, migration 0025. Versions `0.13.0-beta.1` et `0.13.0-beta.2`. Recette, choix X1 à X36 et limites : [v1.13/acceptance.md](../v1.13/acceptance.md) ; tâches : [v1.13/history.md](../v1.13/history.md). **Dernier passage complet** : 5 350 réussis, 4 bancs ignorés, 1 échec sous charge : `the_server_answers_during_a_decode` (V1.9), dont le décodage dépasse le délai d'attente du test quand la machine compile à côté ; réussi seul au calme. Rien vu à l'écran ni sous Windows : 52 essais dans [v1.13/manual-tests.md](../v1.13/manual-tests.md). À regarder d'abord : T188.1 (fond fixe par défaut sous Windows ou non), l'émoji composé refusé (X6), la mémoire avec une image de fond, 188 Mo pour une cible de 150 (X8). Deux tests instables corrigés pendant T200 et T201, dans les tests et l'outil de charge seulement : `an_invisible_reading_goes_out_at_a_visible_connection` et `eight_clients_on_two_channels_pass_the_load_test`. Défaut corrigé au passage dans la 0.13.0-beta.1 : un spectateur pouvait rester figé après une mauvaise passe du réseau (présent dans la 0.12.0-beta.1).
