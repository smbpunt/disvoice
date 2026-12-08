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

### Reprise — état au 08/12/2026

Cadrage fait : exigences F156 à F189 dans [SPEC.md](SPEC.md), choix « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md) (« V1.4 — choix du cadrage »). Aucune tâche commencée. Prochaine étape : 27 (T43 et T44).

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
| **T43** — fond dans GPUI | Fond clair et sombre (deux taches, grain 0,22), un panneau translucide et un titre par-dessus, fenêtre de 1440×900 et de 2560×1440. Pistes : (A) une image entière calculée hors du fil de l'interface ; (B) taches calculées en basse résolution puis étirées, et une tuile de grain répétée dans un `canvas` ; (C) dégradés linéaires de GPUI superposés, sans grain | Calcul du fond à 2560×1440 en moins de 100 ms, hors du fil de l'interface ; mémoire ajoutée de moins de 20 Mo ; aucune image redessinée fenêtre au repos ; pendant un redimensionnement continu, intervalle p95 entre deux images sous 33 ms | Dans l'ordre : fond sans grain ; piste C ; fond uni `#F6F5F2` / `#101115` |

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

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.4/tNN`), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Étape 31 : T49 et T50 ajoutent chacun des intents et un écran ; `intent.rs`, `model/mod.rs` et `views/main_area.rs` se croisent sur quelques lignes.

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

### Étape 27 — Prototype du fond, traduction du cœur (2 agents)

- [ ] **T43** — Prototype du fond dans GPUI 0.2.2. Risque principal de F157.
  - **Fichiers** : `crates/client/examples/backdrop.rs` (et ses modules), jetable, sur `proto/v1.4`.
  - **Contenu** : les trois pistes du tableau, en clair et en sombre, avec les couleurs et positions de `Main.dc.html` et `MainSombre.dc.html` ; un panneau translucide et un titre en deux tons par-dessus ; mesures écrites sur la sortie standard (temps de calcul, mémoire du processus avant et après, images dessinées au repos sur 10 s, intervalles pendant un redimensionnement piloté par le programme).
  - **Sortie** : le tableau de mesures par piste et par taille, la piste retenue, la façon de l'intégrer (API, fichiers) pour T47, une capture d'écran par thème si le système le permet.
  - **Refusé si** : un chiffre vient d'une estimation ; le repos n'est pas mesuré ; le thème sombre manque.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : comparer le rendu à la maquette et l'essayer sous Windows ([ESSAIS.md](ESSAIS.md), § 8).

- [ ] **T44** — Traduction : cœur et réglages d'interface. F161, F162, F186 à F189 (côté `client-core`).
  - **Fichiers** : `client-core/src/i18n/` (nouveau), tout `client-core/src/app/`, les `label()` de `audio/settings.rs` et `input/shortcut.rs`, `client-core/src/app/interface_prefs.rs` (nouveau) ; dans `crates/client` : `main.rs` (langue et apparence du système), `views/settings.rs` et une vue `views/appearance.rs` pour l'onglet. `sys-locale` s'ajoute à `crates/client`.
  - **Contenu** : `Lang`, `LanguageChoice`, `ThemeChoice`, leurs fonctions pures de résolution ; `interface.json` ; onglet « Apparence » avec « Thème » et « Langue » ; tous les textes fabriqués par `client-core/src/app` et les erreurs affichées passent par les catalogues, en français (inchangé) et en anglais ; la langue change à chaud. Le thème choisi est calculé et exposé dans `AppView`, mais le client reste sombre jusqu'à T47.
  - **Sortie** : tests du modèle (résolution de la langue : `fr-FR`, `fr-CA`, `en-US`, `de-DE`, vide ; résolution du thème ; choix gardés après relance ; `interface.json` abîmé toléré ; changer de langue change les textes de la vue sans relance ; un refus du serveur, un pluriel et une heure rendus dans les deux langues) ; les tests existants qui comparent un texte français passent sans être modifiés.
  - **Refusé si** : un texte français existant change ; un test existant est réécrit pour passer ; `admin_tools`, le bot ou le MCP changent de langue ; un catalogue dépasse 400 lignes au lieu d'être découpé par domaine.
  - **Dépend de** : rien.

### Étape 28 — Traduction des vues, icône (2 agents)

- [ ] **T45** — Traduction : vues du client. F187 (côté `crates/client`).
  - **Fichiers** : `crates/client/src/` (toutes les vues), catalogues de `client-core/src/i18n/`, un test de `client-core` qui lit les sources.
  - **Contenu** : chaque texte écrit dans une vue passe par les catalogues ; le test de F187 parcourt `crates/client/src` et `client-core/src/app` (hors tests et hors `i18n/`) et échoue sur un littéral affichable hors catalogue, avec une liste d'exceptions courte et commentée (identifiants d'éléments, chemins d'icônes, noms de polices, journaux).
  - **Sortie** : le test de F187, et la preuve qu'il échoue quand on remet un texte en dur (essai noté dans le rapport) ; la liste des textes anglais à relire, dans [ESSAIS.md](ESSAIS.md) § 8.
  - **Refusé si** : le test passe par une exception large (un fichier entier, tout littéral avec espace) ; un texte français change.
  - **Dépend de** : T44.

- [ ] **T46** — Icône de l'application. F163.
  - **Fichiers** : `crates/client/assets/app-icon/` (SVG source, `disvoice.icns`, `disvoice.ico`), `crates/client/assets/logo/` (SVG du logo pour le client), `scripts/make-icons.sh`, `crates/client/macos/Info.plist`, `scripts/bundle-macos.sh`, `crates/client/build.rs`, `crates/client/Cargo.toml`, `.github/workflows/ci.yml`.
  - **Contenu** : icône tirée du logo de la maquette (barres sombres et point corail sur une tuile claire arrondie), aux tailles demandées par macOS et Windows ; `CFBundleIconFile` et copie dans `Resources` ; ressource d'icône Windows embarquée sans casser le manifeste de GPUI ; un job de CI qui construit `disvoice-client` sous Windows. Le logo n'est pas encore affiché dans le client (T48).
  - **Sortie** : `scripts/bundle-macos.sh` produit un `.app` qui contient l'icône (vérifié par l'agent sur ce Mac) ; le job Windows passe après le push.
  - **Refusé si** : les fichiers d'icône ne sont pas reproductibles par le script ; le job Windows n'existe pas.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : voir l'icône dans le Dock, le Finder, la barre des tâches et l'explorateur Windows ([ESSAIS.md](ESSAIS.md), § 8).

### Étape 29 — Thème (1 agent)

- [ ] **T47** — Thème, police, fond et composants. F156 à F160, F161 et F162 (application).
  - **Fichiers** : `crates/client/src/theme.rs` (découpé si besoin), `views/widgets.rs`, `views/controls.rs`, nouvelle entité du fond, toutes les vues pour leur style, `icons.rs` et `assets/fonts/` (Geist et sa licence), `README.md` ; dans `client-core` : la fonction des initiales et des teintes.
  - **Contenu** : `Theme` clair et sombre ; Geist embarquée ; fond selon T43 ; composants communs (panneau, bouton plein, bouton discret, pastille, puce, tuile d'initiales, avatar, onglets, titre en deux tons) ; toutes les vues existantes passent par le thème et ces composants, sans changer de disposition (c'est T48 à T52) ; le thème suit le choix et le système à chaud, fenêtres du partage comprises.
  - **Sortie** : un test de `client-core` qui lit `crates/client/src/views` et échoue sur `rgb(`, `rgba(`, `hsla(`, `px(` avec un littéral ou un raccourci de taille ; tests des teintes (même nom, même teinte ; initiales d'un nom d'un mot, de deux mots, vide, avec accents) ; les mesures du fond reprises dans le client (calcul, mémoire), « non mesuré » pour ce qui ne l'est pas.
  - **Refusé si** : une vue garde une valeur en dur ; le fond se redessine au repos ; une police est lue sur le disque ; un texte devient illisible en sombre faute de couleur du thème (contrôle par relecture des couples fond/encre).
  - **Dépend de** : T43, T45.

### Étape 30 — Navigation (1 agent)

- [ ] **T48** — Navigation et barre d'appel. F164 à F166, F182.
  - **Fichiers** : modèle et vue de `client-core` (écran, intents, volume des voix), `crates/client` : `root.rs`, `shell.rs`, `views/main_area.rs`, nouvelles vues de la barre du haut et de la barre d'appel, `views/sidebar.rs` supprimé, `views/user_panel.rs`.
  - **Contenu** : `Screen` ; barre du haut (logo, onglets, « Réglages ») ; « ← Accueil » ; barre d'appel flottante sur tous les écrans ; volume des voix ; l'onglet « Vos serveurs » montre en attendant T50 une liste simple des serveurs, qui les ouvre.
  - **Sortie** : tests du modèle (le client s'ouvre sur l'accueil ; chaque onglet ; ouvrir un serveur et en sortir ; la barre d'appel présente sur chaque écran en vocal et absente sinon ; clic sur le nom du salon ; volume des voix multiplié, borné, gardé après relance, appliqué à un participant qui arrive) ; les tests F150 et F07 existants adaptés à l'écran.
  - **Refusé si** : micro, casque, partage ou « Quitter » ne sont plus atteignables depuis un écran ; le volume des voix touche à la chaîne audio.
  - **Dépend de** : T46, T47.

### Étape 31 — Accueil et Vos serveurs (2 agents)

- [ ] **T49** — Accueil. F167 à F172.
  - **Fichiers** : `client-core/src/app/home.rs` et ses voisins (`view/home.rs`, `model/home.rs`), `interface_prefs.rs` (dernière visite), `state/` pour les mentions reçues ; `crates/client/src/views/home.rs` (découpé : accueil, accueil calme).
  - **Contenu** : bonjour et dernière visite ; bande de cinq chiffres ; cartes ; « On parle de vous » ; accueil calme et ses cartes « En direct » ; pastilles ; accueil sans serveur.
  - **Sortie** : tests purs (seuil du calme à 10 et 11 non-lus, avec et sans mention ; phrase de la dernière visite pour aujourd'hui, hier, six jours, huit jours, jamais, dans les deux langues ; tri et contenu des entrées de mentions, avec et sans texte connu ; salons en direct triés ; noms « et n autres ») ; contre un vrai serveur : une mention reçue en direct apparaît avec son texte et disparaît quand le salon est lu ; « Rejoindre » rejoint le salon.
  - **Refusé si** : un serveur hors ligne compte dans un chiffre ; la date de dernière visite sort du dossier du client ou sert à autre chose que la phrase.
  - **Dépend de** : T48.

- [ ] **T50** — Vos serveurs. F173 à F179.
  - **Fichiers** : nouveau module de rangement dans `client-core` (type `Library`, fichier `library.json`), ses intents et sa vue ; `crates/client/src/views/` : nouvelle vue de l'onglet et de ses cartes.
  - **Contenu** : sections, cartes, étoile, dossiers (créer, renommer, couleur, replier, supprimer), tri, glisser-déposer, persistance.
  - **Sortie** : tests purs de `Library` (chaque opération, les trois tris avec égalités, favori gardé dans son dossier, serveur retiré ou ajouté, dossier supprimé, dépôt sur une carte en ordre manuel et hors ordre manuel, nom de dossier refusé) ; `library.json` relu après relance, abîmé toléré, entrée d'un serveur inconnu ignorée.
  - **Refusé si** : le rangement est décidé dans une vue ; quelque chose du rangement part vers un serveur ; un serveur peut se trouver dans deux dossiers.
  - **Dépend de** : T48.

### Étape 32 — Dans un serveur (1 agent)

- [ ] **T51** — Dans un serveur : salons, appel, membres, chat pendant l'appel. F180, F181, F183, F184.
  - **Fichiers** : `client-core` : vue du serveur (`view/voice.rs`, `view/channels.rs`, types), modèle du salon affiché ; `crates/client/src/views/channels.rs`, `chat.rs`, nouvelles vues de l'appel et des membres.
  - **Contenu** : panneau des salons ; vue d'appel (avatars, anneau, pictogrammes, état sous le nom) ; colonne des membres en ligne ; chat d'un salon textuel sans quitter l'appel et retour par le salon vocal ; chat du salon vocal par un bouton.
  - **Sortie** : tests purs de l'état affiché sous un avatar (priorité : coupé par un admin, casque coupé, micro coupé, partage, parle, vous, écoute — ordre à fixer et à noter) ; tests du modèle (ouvrir un chat garde l'appel ; clic sur le salon vocal ramène la vue d'appel ; membres « En vocal · {salon} ») ; contre un vrai serveur : celui qui parle porte l'anneau, un micro coupé se voit.
  - **Refusé si** : une catégorie du serveur disparaît ; le menu du serveur (F65) ou la fiche utilisateur ne sont plus atteignables ; des membres hors ligne sont inventés.
  - **Dépend de** : T48.

### Étape 33 — Partage (1 agent)

- [ ] **T52** — Partage dans la vue d'appel. F185.
  - **Fichiers** : `crates/client/src/views/viewer.rs`, `shell.rs`, vue d'appel ; `client-core` : `model/share_viewer.rs`, `view/share*.rs`.
  - **Contenu** : la vidéo au centre, les avatars en petit au-dessus, les commandes de F123 et F154 ; le panneau de droite disparaît ; hors de la vue d'appel, la barre d'appel dit qu'un partage est regardé.
  - **Sortie** : tests du modèle (regarder place le partage au centre ; « Ramener » depuis la fenêtre à part ; ouvrir un chat ne coupe pas le partage ; fin du partage rend les avatars) ; les tests F120, F123 et F154 existants adaptés.
  - **Refusé si** : la vidéo fait redessiner tout l'écran à chaque image ; la fenêtre à part ou le plein écran changent.
  - **Dépend de** : T51.

### Étape 34 — Recette (1 agent)

- [ ] **T53** — Recette V1.4 et version `0.4.0-beta.1`.
  - **Fichiers** : `Cargo.toml`, `Cargo.lock`, `README.md`, [RECETTE.md](RECETTE.md), [ESSAIS.md](ESSAIS.md) § 8.
  - **Contenu** : version ; tableau F156 à F189 avec le test de chacune ; déroulé de la séance d'essais à la main ; mesures du client (mémoire, démarrage) relevées ou « non mesuré ».
  - **Sortie** : `cargo fmt`, `clippy -D warnings` et `cargo test --workspace` passent ; chaque exigence a son test ou son essai à la main nommé.
  - **Dépend de** : T43 à T52.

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
