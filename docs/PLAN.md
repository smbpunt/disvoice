# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées (V1, V1.1, V1.2, V1.3, puis V1.4), avec l'architecture de la V1.1 |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes |
| [ESSAIS.md](ESSAIS.md) | Tout ce que Bastien doit essayer à la main, avec les commandes et les chiffres à relever |
| [RECETTE.md](RECETTE.md) | Recettes V1 et V1.1, et ce qui ne se vérifie pas automatiquement |

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
| `crates/client-cli` | Binaire `disvoice-cli` : client sans interface pour les tests d'intégration, les bots et le test de charge. |
| `crates/client` | Binaire `disvoice` : interface GPUI, ne contient que de l'UI au-dessus de `client-core`. |

Décisions :

- **Signalisation** : WebSocket sur TLS (rustls), messages JSON typés par un champ `type`. JSON pour rester lisible et compatible avec le futur client web.
- **TLS** : certificat auto-signé généré au premier démarrage et gardé dans le dossier de données. Le client épingle l'empreinte (comme SSH).
- **Identité** : paire de clés Ed25519. Le serveur envoie un défi aléatoire, le client le signe. Pas de mot de passe utilisateur.
- **Stockage** : SQLite via `rusqlite` (feature `bundled`), migrations numérotées embarquées dans le binaire.
- **Vocal** : SFU str0m, un seul port UDP, offre/réponse SDP échangées sur le WebSocket. Le serveur ne décode jamais l'Opus, il relaie les paquets RTP aux autres membres du canal.
- **Audio client** : cpal → gain → annulation d'écho → réduction de bruit → détection de voix → Opus → RTP. En réception : tampon de gigue adaptatif (20–60 ms) par locuteur → Opus → volume par utilisateur → mixage → cpal.
- **Bannissement** : par identité seule. **Licence** : AGPL-3.0-or-later (choisie le 28/11/2026, fichier `LICENSE`).
- **Docker** : build multi-étapes, binaire statique (musl), image finale minimale, données dans un volume `/data`.

## V1.4

Identité visuelle, navigation et traduction. Choix fonctionnels arrêtés : `SPEC-V1.4.md`. Maquette : `docs/design/v1.4/`. Version visée à la fin : `0.4.0-beta.1`.

### Reprise — état au 09/12/2026

V1.4 terminée côté code : T43 à T53 sont cochées et sur `main`, version `0.4.0-beta.1` (détail dans [HISTORIQUE.md](HISTORIQUE.md), recette dans [RECETTE.md](RECETTE.md)). Bastien a lancé le client et relevé six écarts avec la maquette ([ESSAIS.md](ESSAIS.md) § 8, « Retours de la séance », R1 à R6). **À faire : T54** (étape 35, ci-dessous). Aucune tâche en cours, aucune tâche bloquée.

**Reste à Bastien** : revoir R1 à R6 après T54 ; le reste de la séance d'essais à la main ([ESSAIS.md](ESSAIS.md) § 8 : déroulé en tête, mesures du client « non mesuré ») ; les « Choix à valider (V1.4) » à la fin du même § 8 ; le tag `v0.4.0-beta.1`, qui publie les binaires, posé après T54 (la version ne change pas).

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

Code jetable, dans `crates/client/examples/` sur une branche `proto/v1.4` qui n'est pas fusionnée. Seules ses mesures entrent dans [DECISIONS.md](DECISIONS.md). Relevé du 08/12/2026 : GPUI 0.2.2 n'a ni dégradé radial (linéaire à deux arrêts seulement), ni flou d'élément, ni image répétée, ni mode de fusion.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T43** — fond dans GPUI | Fond clair et sombre (deux taches, grain 0,22), un panneau translucide et un titre par-dessus, fenêtre de 1440×900 et de 2560×1440. Pistes : (A) une image entière calculée hors du fil de l'interface ; (B) taches calculées en basse résolution puis étirées, et une tuile de grain répétée dans un `canvas` ; (C) dégradés linéaires de GPUI superposés, sans grain | Calcul du fond à 2560×1440 en moins de 100 ms, hors du fil de l'interface ; mémoire ajoutée de moins de 20 Mo ; aucune image redessinée fenêtre au repos ; pendant un redimensionnement continu, intervalle p95 entre deux images sous 33 ms | Dans l'ordre : fond sans grain ; piste D (taches en ombres floues, ajoutée par T43 et préférée à C, qui donne des bandes) ; fond uni `#F6F5F2` / `#101115` |

**Résultat (08/12/2026)** : piste B retenue (taches calculées en basse résolution et étirées, tuile de grain de 256 pixels répétée). Elle tient les quatre critères sur le Mac de l'essai ; la piste A échoue sur la mémoire. Chiffres, réserves et consignes d'intégration pour T47 dans [DECISIONS.md](DECISIONS.md).

Les mesures sont prises sous macOS par l'agent. La ressemblance avec la maquette et le rendu sous Windows sont des essais à la main ([ESSAIS.md](ESSAIS.md), § 8) : la V1.4 ne les attend pas, et changer de piste après coup reste un changement de la seule entité du fond.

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

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.4/tNN`), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Étape 31 : T49 et T50 ajoutent chacun des intents et un écran ; `intent.rs`, `model/mod.rs` et `views/main_area.rs` se croisent sur quelques lignes.

### Étape 35 — Corrections après les essais (1 agent)

- [ ] **T54** — Corrections après les essais : R1 à R6 de [ESSAIS.md](ESSAIS.md) § 8, « Retours de la séance ». Maquettes de référence : `Main`, `Appel` et leurs versions `Sombre` dans `docs/design/v1.4/`.
  - **Fichiers** : `crates/client/src/theme/` (taille et style du bouton carré, couleur corail d'un micro coupé), `views/controls.rs`, `top_bar.rs`, `call.rs`, `call_bar.rs`, `channels.rs`, `participants.rs`, la vue qui pose la barre d'appel sous la partie principale, `icons.rs` et `assets/` si une icône manque (engrenage, trois points) ; `client-core` : `view/voice_types.rs` (`IconTone`), `view/server_types.rs` (menu F65), le modèle des curseurs (`view/panel_types.rs` : `SliderView`, `Intent::Slide`), les catalogues de `i18n` pour les textes ajoutés.
  - **Contenu** :
    - **R1** : le bas de la barre d'appel est aligné sur le bas des colonnes des salons et des membres, sur tous les écrans où elle s'affiche.
    - **R2 et R3** : un seul composant de bouton carré, tiré de la maquette (44 px, rayon 14, bordure légère, fond du panneau, icône dessinée de 18 px), dans le thème et `controls.rs`. Accueil : engrenage (« Réglages »), puis l'avatar de l'utilisateur (initiales, teinte, pastille verte), sans action. Vue d'appel : bouton du chat, puis « Plus d'options » (trois points), sans action. Les boutons sans action ont leur infobulle traduite et n'envoient aucun intent.
    - **R4** : « Retirer » quitte l'en-tête du serveur et devient une entrée du menu F65, pour tous les rôles, avec la même action qu'avant (`Intent::RemoveServer`).
    - **R5** : `IconTone` gagne une teinte pour un micro ou un casque coupé par l'utilisateur, rendue en corail (`#F08A68` sombre, `#B23A17` clair) dans la colonne des salons et sur les avatars de la vue d'appel ; coupé par un admin reste `Danger`.
    - **R6** : `slider` devient une barre continue avec une poignée qu'on clique ou fait glisser ; la valeur se calcule dans `client-core` par une fonction pure (position → valeur, bornée et arrondie au pas du curseur). Tous les curseurs du client en profitent ; les boutons − et + disparaissent.
  - **Sortie** : tests purs : chaque tonalité d'icône (micro coupé par soi, casque coupé, coupé par un admin) ; le menu F65 contient « Retirer » pour un membre et pour un admin, et l'en-tête n'a plus ce lien ; position → valeur d'un curseur (bords, milieu, hors de la barre, arrondi au pas) ; un glisser envoie la valeur attendue. Les tests existants des curseurs et du menu adaptés. Captures du client en clair et en sombre (accueil, vue d'appel avec un micro coupé, réglages audio) jointes au rapport, prises sous macOS par l'agent ; à défaut, « non vérifié à l'écran ».
  - **Refusé si** : une couleur ou une taille écrite dans une vue ; un bouton sans action qui envoie un intent ou fait semblant de marcher ; cloche, recherche, « Inviter » ou nombre total de membres ajoutés ; un changement dans `crates/protocol`, `crates/server`, la chaîne audio ou vidéo ; un curseur qui se redessine en continu au repos ; « Retirer ce serveur » de l'écran hors ligne qui change.
  - **Dépend de** : T53.

### Refus à la relecture

Ceux de la V1.2 et de la V1.3 s'appliquent (sauf « un changement visuel hors des icônes », levé), avec `SPEC-V1.4.md` et la maquette comme périmètre, plus :

- Un changement dans `crates/protocol`, `crates/server`, la chaîne audio ou la chaîne vidéo.
- Une couleur, une taille, un rayon, un espacement ou une police écrits dans une vue au lieu du thème (à partir de T47).
- Un texte d'interface écrit hors des catalogues, un `match` de catalogue avec `_ =>`, ou un texte français qui change sans décision écrite (à partir de T44).
- Un élément de la maquette que le protocole ne donne pas (liste dans [DECISIONS.md](DECISIONS.md)), ou un réglage d'accent ou de grain.
- Une fonction de la V1.3 qui disparaît de l'interface (menu du serveur, administration, fiche utilisateur, volumes, raccourcis, partage, journaux) sans décision écrite.
- Un comportement décidé dans `crates/client` (thème appliqué, langue choisie, accueil calme ou non, tri et rangement des serveurs, état affiché sous un avatar) au lieu d'une fonction pure testée de `client-core`.
- Quelque chose qui se redessine en continu fenêtre au repos (fond, animation).
- Une dépendance ajoutée sans ligne dans [DECISIONS.md](DECISIONS.md).
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été : essais dans [ESSAIS.md](ESSAIS.md) § 8, chiffres « non mesuré » sinon.

## V1.3

Exigences F130 à F155 de [SPEC.md](SPEC.md), F01, F21, F24, F61, F62, F64 et F109 modifiées. Choix fonctionnels, textes exacts de l'interface et tableau des sons : `SPEC-V1.3.md`. Protocole 4 prévu : section « V1.3 — prévu » de [PROTOCOL.md](PROTOCOL.md). Version visée à la fin : `0.3.0-beta.1`.

La V1.3 est une version d'interface : pas de prototype, pas de changement audio, vidéo ni d'hébergement. Le serveur ne change que dans T34. La V1.2 reste en attente des essais à la main de Bastien (section suivante) : la V1.3 ne les attend pas et n'y touche pas.

### Reprise — état au 05/12/2026

V1.3 terminée côté code : T34 à T42 sont cochées et sur `main`, version `0.3.0-beta.1` (détail dans [HISTORIQUE.md](HISTORIQUE.md), recette dans [RECETTE.md](RECETTE.md)). Aucune tâche en cours.

**Reste à Bastien** : la séance d'essais à la main ([ESSAIS.md](ESSAIS.md) § 7, aucun essai fait) ; les « Choix à valider (V1.3) » à la fin du même § 7 ; le tag `v0.3.0-beta.1`, qui publie l'image et les binaires (changer alors l'image du README, encore en `0.2.0-beta.3`).

### Architecture V1.3

Pas de nouveau crate ni de nouveau binaire.

- **Mots de passe** : un fichier `passwords.json` du dossier du client, écrit par `files::write_atomic` en `Visibility::Private`, à côté de `servers.json` qui n'en contient toujours aucun. Un module de `client-core` le lit et l'écrit ; le gestionnaire de serveurs s'en sert. Le commentaire d'en-tête de `server_list.rs`, qui expliquait l'ancien choix, est mis à jour, et le changement de choix noté dans [DECISIONS.md](DECISIONS.md).
- **Événements → sons** : une fonction pure de `client-core` dit, pour un message du serveur et l'état connu (mon canal vocal, moi ou un autre), quel son jouer et quel bandeau afficher. `CueKind` gagne une variante par son du tableau du § 3 de `SPEC-V1.3.md`, générée comme les sons actuels (`audio/cue.rs`).
- **Raccourcis** : `InputListener` (`client-core/src/input.rs`) suit plusieurs raccourcis à la fois, chacun avec ses modificateurs, au lieu d'une seule touche. Un type `Shortcut` validé à la construction (touche ou bouton, 0 à 3 modificateurs, pas de clic gauche, pas de modificateur seul) ; le push-to-talk garde son type actuel. Les implémentations de `crates/platform` (macOS `CGEventTap`, Windows Raw Input) lisent l'état des modificateurs ; le faux de test suit.
- **Icônes** : fichiers SVG Lucide dans `crates/client/assets/icons/`, avec la licence ISC de Lucide dans le même dossier et une ligne dans le README ; une `AssetSource` du client les embarque (`include_bytes!`), rien n'est lu sur le disque au lancement.
- **Informations de construction** : `crates/client/build.rs` fournit le commit court (`git rev-parse --short=7 HEAD`, « inconnu » sans git) et la date UTC de construction. Système, version et architecture : par `crates/platform` ou une crate, au choix de T39, noté dans [DECISIONS.md](DECISIONS.md).
- **Export de débogage** : contenu du `resume.txt` construit par une fonction pure de `client-core` (testée sans disque, sans secret dedans) ; l'écriture du `.zip` se fait hors d'une tâche Tokio. Nouvelle dépendance du client seulement (`zip`, sans feature de chiffrement) ; le serveur n'en ajoute aucune.
- **Fenêtre du partage** : la fenêtre à part réutilise `VideoSurface` (`views/video.rs`) comme le plein écran de `viewer_window.rs`. Où est regardé le partage (panneau, fenêtre, plein écran) est un état du modèle de `client-core`, pas de l'interface.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 22 | T34 — protocole 4 et serveur | T35 — mot de passe gardé |
| 23 | T36 — raccourcis globaux (cœur et systèmes) | T37 — bandeau et sons des événements |
| 24 | T38 — icônes et état micro/casque | T41 — partage dans une fenêtre, curseurs |
| 25 | T39 — réglages : Raccourcis, Audio, À propos | T40 — accueil |
| 26 | T42 — recette V1.3 et version 0.3.0-beta.1 | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent, les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T34), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser. Deux agents qui ajoutent chacun un champ à un même type de vue de `client-core` : le chef d'orchestre fusionne le second après le premier.

### Refus à la relecture

Ceux de la V1.2 (section suivante) s'appliquent, avec `SPEC-V1.3.md` comme périmètre, plus :

- Un texte de l'interface différent de `SPEC-V1.3.md` ou de [SPEC.md](SPEC.md), ou un texte ajouté qui n'y figure pas sans décision écrite.
- Un son joué alors que « Sons d'interface » est décoché ou le casque coupé (hors « Casque coupé »), ou deux événements qui partagent le même son.
- Un mot de passe écrit ailleurs que dans `passwords.json` : `servers.json`, journaux, export, message d'erreur.
- Un changement visuel hors des icônes prévues (couleurs, polices, espacements, logo) : c'est la V1.4.
- Une dépendance ajoutée au serveur, ou au client sans ligne dans [DECISIONS.md](DECISIONS.md).
- Un comportement décidé dans `crates/client` (tri des serveurs actifs, choix du canal, son d'un événement, validité d'un raccourci) au lieu d'une fonction pure testée de `client-core`.
- Un essai à la main déclaré fait : il va dans [ESSAIS.md](ESSAIS.md), section V1.3.

## V1.2

Exigences F99 à F129 de [SPEC.md](SPEC.md), F01, F20 et F23 modifiées. Choix fonctionnels : `SPEC-V1.2.md`. Changements de protocole prévus : section « V1.2 » de [PROTOCOL.md](PROTOCOL.md).

Les choix techniques viennent de deux études indépendantes (un agent Fable, un agent Opus, même consigne, le 29/11/2026), réconciliées par le chef d'orchestre. Ce qu'aucune ne garantit sans essai est un prototype (T18 à T22), avec un critère chiffré et un repli.

### Reprise — état au 05/12/2026

**Arrêt sur essais.** Toutes les tâches de code de la V1.2 (T19, T22 à T33) sont cochées et sur `main`. Il ne reste que les essais à la main de Bastien, tous dans [ESSAIS.md](ESSAIS.md) (une séance : un Mac, un PC Windows 11, si possible Windows 10). T18, T20 et T21 restent non cochées jusqu'à ces essais ; les choix à valider sont au §6 du même document.

| Tâche | État | Où |
| --- | --- | --- |
| T19, T22 à T33 | cochées | `main`, détail dans [HISTORIQUE.md](HISTORIQUE.md) |
| T21 | relu, corrigé, compilé et lancé (`--help`) par la CI ; **mesures à faire par Bastien** | `proto/v1.2` (poussée), consignes dans [ESSAIS.md](ESSAIS.md) |
| T18 | macOS mesuré ; mesure Windows à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |
| T20 | mesuré sans geste humain ; 5 essais à la main à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |

Ordre de reprise :

1. Essais à la main de Bastien ([ESSAIS.md](ESSAIS.md)).
2. Selon leurs résultats : cocher T18, T20, T21, ou rouvrir la tâche concernée (replis dans « Prototypes et replis »).
3. Trancher les points « à décider » de la recette V1.2 ([RECETTE.md](RECETTE.md), « Écarts et limites connus »).

**Règle levée par Bastien le 29/11/2026** : une tâche peut démarrer sans attendre les mesures à la main du prototype dont elle dépend. On construit sur le choix principal ; Bastien fait tous les essais à la main (Windows T18 et T21, Mac T20, recette) en une seule séance à la fin. Les prototypes T18, T20 et T21 restent non cochés jusqu'à ses mesures, et rien de ce qui se vérifie à la main n'est déclaré vérifié. Si un essai échoue alors, le repli du tableau s'applique à la tâche concernée.

**Ce que T27 laisse aux tâches suivantes** :

- Pour T29 et T30 : traits de `disvoice_client_core::media`, tous `Send`. `ScreenSource::start(CaptureRequest, FrameSink)` pousse depuis son fil (file de 2, jamais bloquant) ; `ShareAudioSource::start(ShareAudioSink)` écrit du stéréo entrelacé à 48 kHz en `f32`, sans allocation ni verrou ; `VideoEncoder::encode` rend de l'Annex B avec SPS et PPS avant chaque IDR (VideoToolbox sort de l'AVCC : à convertir), sans image B, profil `42e01f`, débit jamais demandé sous 250 kbit/s ; `VideoDecoder::decode`. Images en NV12 (`VideoFrame`) ; `VideoFrame::from_planes` exige `lignes × pas` octets par plan.
- Pour T31, côté `crates/platform` (T29) : activer la feature `share` de `disvoice-platform` dans le client ; poser sur le binaire du client le chemin `-rpath /usr/lib/swift` (comme `crates/platform/build.rs`), sans quoi il ne se charge pas ; `share::support()`, `share::pick(done)` sous macOS (sélecteur du système), `share::video_encoder()`, `share::video_decoder()` ; `PreparedShare::start` et la libération d'une source bloquent : hors d'une tâche Tokio.
- Pour T31, sous Windows (T30) : `share::pick` rend « non pris en charge » ; le client dessine sa liste avec `share::sources()` (`SourceEntry { kind, title, process, minimized, choice }`) et ouvre avec `share::open(&choice)` ; `support()` peut rendre `UnavailableReason::MissingComponent` (Media Foundation absente d'une édition N) ; une fenêtre fermée ou un écran débranché arrête la capture sans que la chaîne le sache (il faudrait un rappel « source terminée » dans le trait : à décider en T31).
- Pour T31 : `PreparedShare::start`, puis `start_share`, puis `ScreenShare::start_sharing` après l'`ack` ; `ScreenShare::request_watch` rend le `watch_share`, puis `ScreenShare::watch` après l'`ack` (ou `watch(ancien)` / `unwatch()` si le serveur refuse) ; **`ScreenShare::offer_sent(RequestId)` après chaque offre envoyée**, sinon une offre refusée bloque la session ; chaque message du serveur passe par `handle_server_message` ; `frames()` rend les images ; `send_state()` dit si le partage ne peut pas partir au plafond du serveur ; `AudioEngine::set_share_volume`. Restent à faire en T31 : routage de `sdp_answer` avec `session: "screen"` dans `ServerManager`, réouverture de la session après une perte d'ICE ou une réponse SDP inacceptable, volume du partage conservé dans les réglages.

### Architecture V1.2

Un nouveau crate, pas de nouveau binaire :

| Crate | Rôle |
| --- | --- |
| `crates/platform` | Code propre à chaque système : capture d'écran, son d'une application, encodeur et décodeur vidéo, touche globale, schéma d'URL et instance unique. Un dossier par système (`macos/`, `windows/`), et une implémentation « indisponible » pour les autres. |

- **Traits côté consommateur** : `client-core/src/media/` définit `ScreenSource`, `ShareAudioSource`, `VideoEncoder` et `VideoDecoder`, et `client-core/src/audio/input.rs` définit `InputListener` (la touche de push-to-talk), chacun de 1 à 3 méthodes, chacun avec un faux de test. `crates/platform` les implémente, `crates/client` assemble. `client-core` reste testable sans écran, sans carte graphique et sans système particulier.
- **Images** : elles traversent les traits en mémoire, au format NV12 (`VideoFrame`). Pas de texture partagée entre crates en V1.2.
- **Relais d'écran** : `crates/server/src/voice/screen/`, dans sa propre tâche Tokio, pour que la vidéo ne retarde jamais la voix. Une seule boucle de réception UDP ; `voice/demux.rs` route par (utilisateur, session).
- **Deux sessions WebRTC par participant** : la session vocale ne change pas ; la session « écran » porte les partages émis et regardés, et ne s'ouvre qu'à la demande.
- **Droits** : `rights.rs` reste le seul endroit qui décide : qui partage, qui modère le vocal, qui est mentionnable, et ce que voit un membre invité dans un canal réservé.
- **Features Cargo de `client-core`** : `share` (module `media/`, active par défaut) et `deepfilter` (réduction de bruit « Avancée »). Le MCP et le bot désactivent les deux.
- **`unsafe`** : autorisé dans `crates/platform` pour les appels système, commenté (`CLAUDE.md` mis à jour).

Fichier miroir, champs ajoutés (facultatifs, `config_version` reste à 2) :

```toml
share_max_bitrate_kbps = 8000   # débit maximal d'un partage d'écran

[[categories.channels]]
id = 2
name = "Salon vocal"
type = "voice"
share = "everyone"              # ou "admins", "nobody"
```

### Prototypes et replis

Les prototypes sont du code jetable, dans des `examples/` sur une branche `proto/v1.2` qui n'est pas fusionnée. Seules leurs mesures entrent dans [DECISIONS.md](DECISIONS.md). Les mesures Windows sont faites par Bastien sur sa machine.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T18** — affichage GPUI | Images 1080p générées, affichées 10 min à 30 puis 60 images par seconde, fenêtre et plein écran | macOS : 60 images par seconde, moins de 15 % d'un cœur. Windows : 30 images par seconde avec un intervalle p95 < 40 ms, moins de 30 % d'un cœur, mémoire stable à 20 Mo près | Dans l'ordre : image réduite à la taille de la vue avant l'envoi au GPU ; affichage limité à 720p sous Windows ; surfaces NV12 ajoutées au moteur DirectX dans une copie épinglée de GPUI |
| **T19** — relais str0m | 3 partages synthétiques à 6 Mbit/s, 10 spectateurs chacun, en plus des 50 clients audio du test de charge | 0 perte audio ; p95 du relais audio < 5 ms ; mémoire serveur < 200 Mio ; première image < 1 s après `watch_share` ; SDP de la session écran < 10 Kio | Mode RTP dans la session écran ; tampon de renvoi vidéo réduit ; pistes ajoutées par le serveur (`share_track`) ; plafond de spectateurs par partage |
| **T20** — macOS | Sélecteur du système → ScreenCaptureKit → VideoToolbox → boucle locale → décodage → `surface` ; son d'une fenêtre ; touche globale dans un jeu plein écran ; ouverture d'un lien | 1080p à 30 images par seconde pendant 5 min sans image perdue ; moins de 15 % d'un cœur (M1) ; capture → affichage < 150 ms ; aucune voix de Disvoice dans le son capturé ; son de la seule application pour une fenêtre ; 200 appuis sur 200 vus en moins de 20 ms ; fenêtre de confirmation du lien en moins de 2 s | Sélecteur construit dans le client, avec l'autorisation « Enregistrement de l'écran » ; « process taps » Core Audio, sinon partage de fenêtre sans son ; ajout par lien collé seulement |
| **T21** — Windows | Capture → Media Foundation (encodage et décodage H.264) → affichage ; son par processus dans les deux modes ; touche globale dans un jeu plein écran, dont un lancé en administrateur ; registre et instance unique | Encodage 1080p à 30 images par seconde avec moins de 10 % de processeur ; le jeu partagé ne perd pas plus de 10 % de ses images par seconde ; son de la seule application ; 200 appuis sur 200 vus en moins de 20 ms ; lien ouvert dans l'instance déjà lancée en moins de 2 s | OpenH264 (binaire Cisco téléchargé avec l'accord de l'utilisateur), et 720p par défaut s'il prend plus de 30 % d'un cœur ; partage sans son ; scrutation du clavier (`GetAsyncKeyState`) à la place de Raw Input ; ajout par lien collé seulement |
| **T22** — DeepFilterNet | Compilation macOS et Windows (MSVC) ; temps par bloc de 10 ms ; latence ajoutée ; 5 min de silence numérique ; taille du binaire | Médiane < 2 ms et p99 < 4 ms par bloc ; latence ajoutée ≤ 40 ms ; aucun échantillon invalide (NaN) ; binaire alourdi de 30 Mo au plus (15 Mo à l'origine, relevé par Bastien le 04/12/2026) | « Avancée » n'est pas livrée : feature `deepfilter` désactivée, F128 s'applique, T24 ne garde que deux niveaux et « Tester mon micro » |

Mesure sans critère, en T20 : installer deux versions du client à la suite et noter si macOS redemande ses autorisations (signature ad hoc). Le résultat est documenté dans le README, pas corrigé en V1.2.

Si le partage reste sous ses critères sur un système après tous les replis, il n'y est pas livré en V1.2 : le bouton « Partager » y est signalé indisponible (F129), et regarder reste possible si l'affichage tient.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 13 | T18 — prototype d'affichage | T19 — prototype de relais |
| 14 | T20 — prototype macOS | T22 — prototype DeepFilterNet |
| 15 | T21 — prototype Windows (avec Bastien) | — |
| 16 | T23 — protocole 3 et serveur | T24 — push-to-talk et réduction de bruit (audio) |
| 17 | T25 — relais d'écran | T26 — touche globale et lien d'invitation |
| 18 | T27 — chaîne de partage du client | T28 — interface : mentions et modération vocale |
| 19 | T29 — capture et vidéo macOS | T30 — capture et vidéo Windows |
| 20 | T31 — interface du partage | — |
| 20 bis | T33 — réduction de bruit « Avancée » | — |
| 21 | T32 — recette V1.2 | — |

Les règles des étapes à deux agents de la V1.1 s'appliquent : un worktree par agent, les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol`, seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser.

### Refus à la relecture

Le chef d'orchestre renvoie une tâche, sans la cocher, dans chacun de ces cas. Chaque tâche ajoute les siens.

- `cargo fmt`, `cargo clippy -- -D warnings` ou `cargo test --workspace` échoue, ou un test est ignoré sans raison écrite.
- Une exigence F de la tâche n'a pas de test, ou son test d'intégration ne démarre pas un vrai serveur.
- Un appel propre à un système, ou un `unsafe`, hors de `crates/platform` ; un `unsafe` sans commentaire.
- Une règle métier (droits, limites, résolution des mentions, état d'un partage) écrite dans une couche d'entrées/sorties au lieu d'une fonction pure testée.
- Un droit décidé ailleurs que dans `rights.rs`, ou une valeur du client crue sans validation (tailles, débit, nombre de pistes, état).
- Le protocole modifié hors de `crates/protocol`, ou sans `docs/PROTOCOL.md` dans le même changement ; un `match` sur un message avec `_ =>`.
- Une allocation ou un verrou dans un rappel audio ; un appel bloquant dans une tâche Tokio.
- De la logique dans `crates/client` ; un trait sans son faux de test.
- Une mesure de la V1.1 qui régresse (test de charge, mémoire du serveur, image Docker) sans décision écrite.
- Un prototype rendu sans ses chiffres, ou une tâche commencée alors que le prototype dont elle dépend a échoué sans que son repli soit choisi.
- Quelque chose hors du périmètre de `SPEC-V1.2.md`.

### Étape 13 — Prototypes d'affichage et de relais (2 agents)

- [ ] **T18** — Prototype d'affichage vidéo dans GPUI 0.2.2. Risque principal de F123.
  - **Fichiers** : `crates/client/examples/video_view.rs`, jetable.
  - **Contenu** : images NV12 générées (mire animée, compteur d'images incrusté). macOS : `surface()` avec un `CVPixelBuffer`. Windows : conversion en BGRA, `RenderImage`, `img()`, et `drop_image` de l'image précédente à chaque trame. Vue vidéo dans sa propre entité, plein écran dans une fenêtre à part.
  - **Sortie** : le tableau de mesures de T18 rempli pour les deux systèmes, et le repli retenu s'il y en a un.
  - **Refusé si** : la mesure Windows manque ; la mémoire n'est pas relevée sur 10 min ; le compteur d'images affichées n'est pas comparé au compteur d'images produites.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [ ] **T20** — Prototype macOS : capture, son, encodeur, touche, lien.
  - **Fichiers** : squelette de `crates/platform` et ses `examples/macos_*.rs`, jetables.
  - **Contenu** : `SCContentSharingPicker`, ScreenCaptureKit en NV12 avec curseur, VideoToolbox en encodage et décodage sans images B, son d'un écran et d'une fenêtre avec exclusion du processus, `CGEventTap` en écoute seule (touches et boutons de souris), `CFBundleURLTypes` et `on_open_urls` dans un bundle signé ad hoc.
  - **Sortie** : mesures de T20, versions exactes des crates à épingler (`screencapturekit`, liaisons VideoToolbox), autorisations demandées par macOS et leur tenue après une seconde version.
  - **Refusé si** : le son d'une fenêtre n'est pas vérifié avec une autre application qui joue du son en même temps ; l'essai de la touche n'est pas fait dans un jeu en plein écran.
  - **Dépend de** : T18 (affichage par `surface`).
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T20.

### Étape 15 — Prototype Windows (1 agent, mesures par Bastien)

- [ ] **T21** — Prototype Windows : capture, son, encodeur, touche, lien.
  - **Fichiers** : `crates/platform/examples/windows_*.rs`, jetables. L'agent écrit et fait compiler par la CI ; Bastien lance et relève les chiffres.
  - **Contenu** : Windows.Graphics.Capture avec une liste d'écrans et de fenêtres construite à la main (pour garder la fenêtre choisie, donc son processus), conversion en NV12, Media Foundation en encodage et décodage H.264, bouclage WASAPI par processus (« inclure » pour une fenêtre, « exclure Disvoice » pour un écran), Raw Input et scrutation du clavier côte à côte, clé `HKCU\Software\Classes\disvoice` et instance unique.
  - **Sortie** : mesures de T21, système et carte graphique de l'essai, choix entre Raw Input et scrutation, repli retenu pour l'encodeur s'il y en a un.
  - **Refusé si** : un chiffre vient d'une estimation et pas de la machine ; le jeu lancé en administrateur n'est pas essayé.
  - **Dépend de** : T18, T20 (squelette du crate).
  - **État au 04/12/2026** — relu par un agent indépendant, corrigé (double libération dans le bouclage audio par processus, chiffres qui pouvaient être flatteurs), fusionné dans `proto/v1.2` (commit `75ce2ec`) et poussé. Prouvé par la CI : compilation, édition de liens et lancement `--help` des quatre exemples sous Windows. **Rien n'est mesuré.**
    - Écart avec le plan : l'API `windows` 0.62.2 est utilisée directement, pas `windows-capture` 2.0.1 (qui rend des images BGRA en mémoire et ne partage pas le périphérique D3D11 avec Media Foundation). La chaîne reste sur le GPU : texture capturée → conversion NV12 par le processeur vidéo D3D11 → encodeur.
    - OpenH264 (repli de l'encodeur) n'est pas prototypé.
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T21.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans [HISTORIQUE.md](HISTORIQUE.md), note les décisions dans [DECISIONS.md](DECISIONS.md) et les essais à la main dans [ESSAIS.md](ESSAIS.md), commite, pousse sur `main`, puis lance la tâche suivante.
