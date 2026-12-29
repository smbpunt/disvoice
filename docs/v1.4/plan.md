# Disvoice V1.4 — Plan d'implémentation

Partie V1.4 de [PLAN.md](../PLAN.md).

## V1.4

Identité visuelle, navigation et traduction. Choix fonctionnels arrêtés : `docs/v1.4/spec.md`. Maquette : `docs/design/v1.4/`. Version visée à la fin : `0.4.0-beta.1`.

### Reprise — état au 09/12/2026

V1.4 terminée côté code : T43 à T55 sont cochées et sur `main`, version `0.4.0-beta.1` (détail dans [v1.4/history.md](history.md), recette dans [v1.4/acceptance.md](acceptance.md)). T54 a corrigé les six écarts relevés par Bastien ([v1.4/manual-tests.md](manual-tests.md), « Retours de la séance », R1 à R6), T55 le septième (R7 : retour à l'appel depuis le chat d'un salon vocal). Aucune tâche en cours, aucune tâche bloquée.

**Reste à Bastien** : revoir R1 à R7 à l'écran (« Revu après T54 » et « Revu après T55 » dans [v1.4/manual-tests.md](manual-tests.md), avec les points non vérifiés à l'écran listés juste dessous) ; le reste de la séance d'essais à la main (déroulé en tête du § 8, mesures du client « non mesuré ») ; les « Choix à valider (V1.4) » à la fin du même § 8. Le tag `v0.4.0-beta.1` est posé (09/12/2026).

### Architecture V1.4

Pas de nouveau crate ni de nouveau binaire. `crates/protocol` et `crates/server` ne changent pas.

- **Thème** : `crates/client/src/theme.rs` devient un type `Theme` (couleurs, tailles de texte, graisses, rayons, espacements, ombres, polices), avec deux valeurs, claire et sombre, relevées sur la maquette. Il est tenu par GPUI comme valeur globale et passé aux vues ; une vue ne contient plus ni `rgb(`, ni `px(` avec un littéral, ni raccourci de taille (`p_2`, `text_sm`, `rounded_md`…). Quel thème s'applique (choix « Système », « Clair », « Sombre » et apparence du système) est une fonction pure de `client-core` ; `crates/client` lit `Window::appearance`, s'abonne à ses changements et les envoie au modèle.
- **Fond** : une entité à part dessine le fond (taches et grain) sous le reste, avec la technique retenue par T43. Elle ne se redessine que si la taille de la fenêtre ou le thème change.
- **Police et logo** : fichiers Geist et SVG du logo dans `crates/client/assets/`, embarqués par l'`AssetSource` existante (`include_bytes!`), polices chargées par `TextSystem::add_fonts` au lancement.
- **Teintes** : une fonction pure de `client-core` rend, pour un nom, ses initiales et une teinte (`enum` à cinq valeurs) ; le thème en fait deux couleurs (fond et encre).
- **Réglages d'interface** : un fichier `interface.json` du dossier du client (thème, langue, date de la dernière visite), lu avec tolérance et écrit par `files::write_atomic`, sur le modèle de `audio_prefs.rs`. Le volume des voix (F182) va dans `audio.json`.
- **Traduction** : un module `client-core/src/i18n/`. `Lang` (`Fr`, `En`) et `LanguageChoice` (`System`, `Fr`, `En`) ; un type de message par domaine (accueil, serveurs, appel, chat, réglages, administration, partage, erreurs…), variantes avec leurs paramètres typés ; une fonction par langue, dans son fichier, avec un `match` exhaustif sans `_ =>`. Le modèle tient la langue et fabrique ses textes avec ; les vues de `crates/client` demandent les leurs au même module. `describe.rs` et les erreurs affichées (`thiserror`, `ValidationError`) passent par là. `admin_tools` (bot, MCP) demande toujours le français. La langue du système est lue dans `crates/client` (crate `sys-locale`) et donnée au modèle ; le choix de la langue est une fonction pure.
- **Navigation** : `selected: Option<ServerId>` devient un écran, `Screen::{Home, Servers, Server(ServerId)}`. `MainView` suit. La barre du haut, les onglets et la barre d'appel sont des vues de `crates/client` sans logique.
- **Rangement des serveurs** : un fichier `library.json` à côté de `servers.json` (favoris, dossiers, tri, ordre manuel), les serveurs désignés par leur adresse. Un module de `client-core` le lit et l'écrit ; ranger, trier et déplacer sont des fonctions pures sur un type `Library`, testées sans disque. `FolderName` et `FolderColor` sont validés à la construction. Le glisser-déposer GPUI (`on_drag`, `on_drop`) ne fait qu'envoyer un intent.
- **Accueil** : `app/home.rs` gagne les fonctions pures de F168 à F171 (calme ou non, salons en direct, entrées de « On parle de vous », phrase de la dernière visite). L'horloge passe par le trait existant.
- **Vue d'appel** : ce qu'on regarde dans un serveur (chat d'un salon, vue d'appel, partage) est un état du modèle. La vidéo reste dans sa propre entité (`VideoSurface`), placée au centre au lieu du panneau de droite.
- **Icône** : un SVG source dans `crates/client/assets/app-icon/`, d'où un script tire `disvoice.icns` et `disvoice.ico`, commités. `Info.plist` et `scripts/bundle-macos.sh` pour macOS ; ressource embarquée par `crates/client/build.rs` pour Windows. La CI construit le client sous Windows pour le prouver.

### Prototype et replis

Code jetable, dans `crates/client/examples/` sur une branche `proto/v1.4` qui n'est pas fusionnée. Seules ses mesures entrent dans [v1.4/decisions.md](decisions.md). Relevé du 08/12/2026 : GPUI 0.2.2 n'a ni dégradé radial (linéaire à deux arrêts seulement), ni flou d'élément, ni image répétée, ni mode de fusion.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T43** — fond dans GPUI | Fond clair et sombre (deux taches, grain 0,22), un panneau translucide et un titre par-dessus, fenêtre de 1440×900 et de 2560×1440. Pistes : (A) une image entière calculée hors du fil de l'interface ; (B) taches calculées en basse résolution puis étirées, et une tuile de grain répétée dans un `canvas` ; (C) dégradés linéaires de GPUI superposés, sans grain | Calcul du fond à 2560×1440 en moins de 100 ms, hors du fil de l'interface ; mémoire ajoutée de moins de 20 Mo ; aucune image redessinée fenêtre au repos ; pendant un redimensionnement continu, intervalle p95 entre deux images sous 33 ms | Dans l'ordre : fond sans grain ; piste D (taches en ombres floues, ajoutée par T43 et préférée à C, qui donne des bandes) ; fond uni `#F6F5F2` / `#101115` |

**Résultat (08/12/2026)** : piste B retenue (taches calculées en basse résolution et étirées, tuile de grain de 256 pixels répétée). Elle tient les quatre critères sur le Mac de l'essai ; la piste A échoue sur la mémoire. Chiffres, réserves et consignes d'intégration pour T47 dans [v1.4/decisions.md](decisions.md).

Les mesures sont prises sous macOS par l'agent. La ressemblance avec la maquette et le rendu sous Windows sont des essais à la main ([v1.4/manual-tests.md](manual-tests.md)) : la V1.4 ne les attend pas, et changer de piste après coup reste un changement de la seule entité du fond.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 27 | T43 — prototype du fond | T44 — traduction : cœur et réglages d'interface |
| 28 | T45 — traduction : vues du client | T46 — icône de l'application |
| 29 | T47 — thème, police, fond, composants | — |
| 30 | T48 — navigation et barre d'appel | — |
| 31 | T49 — accueil | T50 — Vos serveurs |
| 32 | T51 — dans un serveur : salons, appel, membres | — |
| 33 | T52 — partage dans la vue d'appel | — |
| 34 | T53 — recette V1.4 et version 0.4.0-beta.1 | — |
| 35 | T54 — corrections après les essais (R1 à R6) | — |
| 36 | T55 — retour à l'appel depuis le chat d'un salon vocal (R7) | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.4/tNN`), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Étape 31 : T49 et T50 ajoutent chacun des intents et un écran ; `intent.rs`, `model/mod.rs` et `views/main_area.rs` se croisent sur quelques lignes.

### Refus à la relecture

Ceux de la V1.2 et de la V1.3 s'appliquent (sauf « un changement visuel hors des icônes », levé), avec `docs/v1.4/spec.md` et la maquette comme périmètre, plus :

- Un changement dans `crates/protocol`, `crates/server`, la chaîne audio ou la chaîne vidéo.
- Une couleur, une taille, un rayon, un espacement ou une police écrits dans une vue au lieu du thème (à partir de T47).
- Un texte d'interface écrit hors des catalogues, un `match` de catalogue avec `_ =>`, ou un texte français qui change sans décision écrite (à partir de T44).
- Un élément de la maquette que le protocole ne donne pas (liste dans [v1.4/decisions.md](decisions.md)), ou un réglage d'accent ou de grain.
- Une fonction de la V1.3 qui disparaît de l'interface (menu du serveur, administration, fiche utilisateur, volumes, raccourcis, partage, journaux) sans décision écrite.
- Un comportement décidé dans `crates/client` (thème appliqué, langue choisie, accueil calme ou non, tri et rangement des serveurs, état affiché sous un avatar) au lieu d'une fonction pure testée de `client-core`.
- Quelque chose qui se redessine en continu fenêtre au repos (fond, animation).
- Une dépendance ajoutée sans ligne dans [v1.4/decisions.md](decisions.md).
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été : essais dans [v1.4/manual-tests.md](manual-tests.md), chiffres « non mesuré » sinon.
