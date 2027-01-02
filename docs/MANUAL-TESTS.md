# Disvoice — Essais à la main

Liste unique de ce qui reste à essayer sur la version actuelle (`0.17.0-beta.1` ; passe de fixes du 20/12/2026 : 17 essais T135 à T138), triée le 10/12/2026 (section V1.6 rangée le 14/12/2026, complétée le 17/12/2026 et le 18/12/2026 ; section V1.7 ajoutée le 19/12/2026, essais profil faits sous Windows le 19/12/2026 ; section V1.8 ajoutée le 20/12/2026 ; sections V1.9 et V1.10 ajoutées le 22/12/2026 ; sections V1.12 et V1.13 ajoutées le 25/12/2026 ; section V1.14 ajoutée le 26/12/2026 et rangée le 29/12/2026 ; section V1.15 ajoutée le 30/12/2026 et triée le 31/12/2026 ; section V1.16 ajoutée et triée le 01/01/2027, avec le [retrait d'essais plus anciens](#annexe--essais-retirés) ; section V1.17 ajoutée le 02/01/2027) à partir des pages par version, dans l'ordre d'une séance. Une ligne par essai (parfois plusieurs essais d'origine fusionnés) : dans « Fait », écrire « fait le JJ/MM » ou ce qu'on voit ; « à confirmer » signale un essai qui ne colle peut-être plus au produit.

Sources (commandes, détail, anciennes cases) : [V1.2](v1.2/manual-tests.md) (avec la V1 et la V1.1), [V1.3](v1.3/manual-tests.md), [V1.4](v1.4/manual-tests.md), [V1.5](v1.5/manual-tests.md), [V1.6](v1.6/manual-tests.md), [V1.7](v1.7/manual-tests.md) (en cours), [V1.8](v1.8/manual-tests.md) (rangée le 20/12/2026 par T134 : soixante-six essais, aucun fait, dont T116.6, T116.7 et T118.5 à T118.9 avec les exemples des prototypes ; ses choix à valider y sont), [V1.9](v1.9/manual-tests.md) (rangée le 22/12/2026 par T152 : trente et un essais, aucun fait ; ses choix à valider y sont), [V1.10](v1.10/manual-tests.md) (rangée le 22/12/2026 par T163 : vingt-huit essais, aucun fait ; ses choix à valider y sont), [V1.12](v1.12/manual-tests.md) (rangée le 25/12/2026 par T183 : cent quarante essais, aucun fait), [V1.13](v1.13/manual-tests.md) (rangée le 25/12/2026 par T201 : cinquante et un essais, aucun fait), [V1.14](v1.14/manual-tests.md) (rangée le 29/12/2026 par T227, complétée par T251 ; 183 lignes d'essais, dont 10 faites et 29 en partie le 29/12/2026, plus T202.1, fait), [V1.15](v1.15/manual-tests.md) (triée le 31/12/2026 par T264 : cinquante-cinq essais, aucun fait), [V1.16](v1.16/manual-tests.md) (triée par T281), [V1.17](v1.17/manual-tests.md) (rangée par T293).

## Essentiels avant la stable `0.17.0`

Une séance, dans cet ordre, puis quelques jours d'usage. Le reste de cette page ne bloque pas la stable. Préparation et texte entier : [V1.17](v1.17/manual-tests.md#essentiels-avant-la-stable).

| Réf. | Essai | Fait |
| --- | --- | --- |
| **T291.1** | Mettre à jour un vrai conteneur au fichier annoté plus ancien : options ajoutées avec leur commentaire, le reste identique, ligne `options added to …` ; un second redémarrage n'écrit rien. | |
| **T283.1** | Nouvelle application, compte existant : même identité, mêmes rôles, anciens messages, voix à deux. | |
| **T283.2** | Application `0.16.0-beta.1` devant ce serveur : version incompatible annoncée, sans insister. | |

## Préparation

**Machines** : le Mac (macOS 14 ou plus) avec un écran externe ; un PC sous Windows 11, réglable à 100 %, 125 % et 150 % ; si possible un PC sous Windows 10 (1903 ou plus) et un Mac sous macOS 13. Une webcam USB en plus de celle du Mac. Un jeu en plein écran sur chaque système, dont un lancé en administrateur sous Windows. Micro, casque, haut-parleurs, une souris à boutons latéraux, claviers QWERTY et AZERTY (ou les deux dispositions du système). Un navigateur pour les maquettes de `docs/design/v1.4/`.

**Binaires** (commit de `main`, version `0.17.0-beta.1` ; protocole 18 : un client ou un serveur `0.16.0-beta.1` ou plus ancien ne se connecte pas) :

- macOS : `scripts/bundle-macos.sh` donne `dist/Disvoice.app` et le `.dmg`, signés ad hoc.
- Windows : workflow « Release » lancé à la main sur GitHub, artefacts `client-windows` (`disvoice.exe`) et `deepfilter_bench-windows`.
- Serveur, sur le Mac : `cargo build --release -p disvoice-server -p disvoice-client-cli`, puis `./target/release/disvoice-server --config essais.toml --data-dir essais-data` ; `public_audio_address` à l'IP du Mac, `bind_address = "0.0.0.0"`, ports 7443/tcp et 7444/udp ouverts. Jeton admin et empreinte dans les logs. Détail : [V1.2, « Préparation »](v1.2/manual-tests.md#préparation).

**Comptes et serveurs** :

- alice (admin) sur le Mac, bob (membre) sur le PC, un troisième client sur le Mac (`--data-dir`, membre), carol par `disvoice-cli`.
- **Principal**, protégé par mot de passe : au moins quatre canaux texte et deux salons vocaux, une catégorie vide, des canaux hors catégorie, un canal « depuis l'arrivée » où bob arrive après des messages, un canal réservé aux admins (« Voir et rejoindre » sans aucun rôle). Depuis la V1.16, donner Membre à bob et aux autres : sans rôle, ils sont visiteurs.
- **Second** et **troisième** serveurs (autre `--data-dir`, autres ports) pour les cartes et les tris, arrêtés ensuite pour les serveurs hors ligne.
- Un fil de 300 messages avec spoiler (dont un avec emoji), code, lien, liste, `@bob` dans du code et hors du code : commande dans [V1.5, « Mesure de la mémoire »](v1.5/manual-tests.md#mesure-de-la-mémoire-du-client-t702).

## 1. Premier lancement et installation (Mac)

Client jamais lancé (ou dossier vidé), depuis le `.app` ou le `.dmg`, système en français et en clair.

| Réf. | Essai | Fait |
| --- | --- | --- |
| C1, C2 | Journal : « fenêtre ouverte N ms après le lancement » (< 2 s, au premier lancement puis à un lancement ordinaire) ; mémoire sur l'accueil après 1 min, en clair et en sombre (< 150 Mo). | |
| T47.4, T48.1 | Pas d'éclair sombre à l'ouverture ; accueil avec la barre du haut (logo, point corail, onglets, engrenage). | |
| T48.11, T49.10 | Écran sans serveur : « Bienvenue. », la phrase et « Ajouter un serveur » ; pas de ligne « Depuis votre dernier passage ». | |
| T46.1, T46.2 | Icône nette dans le Dock (tuile claire, trois barres, point corail), dans le Finder (icônes, liste, colonnes) et dans le `.dmg`. | |
| T39.1, T44.2 | Onglets « Audio et micro », « Raccourcis », « Apparence », « Identité », « À propos » ; « English » change les textes sans relance ; revenir sur « Système ». | |
| T44.1 | Système en français : interface en français ; système en anglais : en anglais dès le premier écran, bandeau compris. | |
| T39.2 | « Audio et micro » replié, puis « Afficher les réglages avancés » (gain, réduction de bruit, écho, « Tester mon micro », sons) ; état gardé après relance. | |
| T39.5, T39.6 | « À propos » : version, commit, date (comparer à `git log -1`), licence, système, architecture ; lien du dépôt et « Ouvrir le dossier » marchent. | |
| T39.8 | Triple clic sur la version : vue des journaux (filtre, suivi), cachée après fermeture des réglages. | |
| T20.5 | Nouvelle version de `Disvoice.app` installée par-dessus : macOS redemande-t-il « Enregistrement de l'écran » et « Surveillance des saisies » ? (à confirmer : repris du prototype) | |

## 2. Serveurs, mot de passe et liens (Mac)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T35 point 1, T35 point 2 | Serveur protégé ajouté, relance sans demande de mot de passe ; `passwords.json` en `-rw-------`, rien dans `servers.json`. | |
| T48.2, T50.11 | « Vos serveurs » ouvre un serveur sans les onglets du haut, la maison ramène ; « Voir tous vos serveurs » ouvre l'onglet ; menu du serveur au-dessus des salons. | |
| T50.1 | Onglet comparé à `Serveurs` et `ServeursSombre` : sections, cartes, résumé, fenêtre étroite. | |
| T50.2, T50.8 | Favori : dans « Favoris » et dans son dossier ; dossier replié ; les deux gardés après relance. | |
| T50.3, T50.9 | « Nouveau dossier » : Entrée, Échap, nom vide ou trop long refusé ; renommage fermé si on change d'onglet. | |
| T50.4 | Menu « … » d'un dossier au-dessus des cartes, sans ouvrir la carte dessous ; couleur (renommer et supprimer : T253.1, T253.3). | |
| T50.5, T50.6 | Glisser une carte vers un dossier, « Sans dossier », la zone de création ; ordre manuel gardé après relance. | |
| T26.4, T26.5, T26.6 | Lien `disvoice://` cliqué dans Safari, app fermée puis ouverte (confirmation < 2 s), puis pendant la saisie d'un pseudo ; lien à mauvaise empreinte refusé. | |
| R3 (V1.2) | Lien cliqué depuis une messagerie (Signal, Discord, courriel), sur les deux systèmes. | |

## 3. Raccourcis et push-to-talk (Mac, alice seule en vocal)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T36.12 | Première entrée en vocal, activation vocale, autorisation jamais demandée : la demande apparaît-elle ? Noter ce qu'affiche Disvoice. | |
| T26.1, T36.1, T36.13 | Refuser « Surveillance des saisies » : raccourcis inactifs, la voix part, noter le texte ; l'accorder (Réglages système), rejoindre : ils marchent. | |
| T39.3, T39.4 | « Changer la touche » ouvre « Raccourcis » ; « Modifier » avec touche ou bouton de souris, doublon refusé, « Effacer », marche hors de la fenêtre. | |
| T36.3, T36.4, T36.16 | « ⌘⇧M » tenu 2 s : une bascule ; « M », « ⌘M », « ⌃⇧M » : rien ; hors du vocal : rien. | |
| T36.5, T36.14 | « ⌃⌥K » marche dès le premier appui ; « Ctrl+Maj+1 » en QWERTY puis AZERTY (« ⌃1 ») bascule, Ctrl seul non. | |
| T36.15 | Bouton de souris avec Maj : Maj + bouton bascule, le bouton seul non. | |
| T26.3 | Touche tenue puis écran verrouillé : micro fermé en moins d'une seconde. | |
| R2 (V1.2) | Boutons latéraux d'une seconde souris comme touche de push-to-talk. | |

## 4. Son et micro (Mac, bob à l'écoute)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T33.1, T33.4 | Réglages avancés : trois niveaux de réduction de bruit, mention de latence ; « Tester mon micro » suit chaque niveau. | |
| T33.2, T33.3 | En parlant, « Standard » → « Avancée » → « Standard » → « Désactivée » : ni coupure ni claquement ; ventilateur ou clavier effacés en « Avancée ». | |
| T33.5, T33.6, T33.7 | « Avancée » gardée après relance ; micro saturé sans flot d'avertissements dans `disvoice.log` ; noter « Avancée indisponible » s'il s'affiche. | |
| T48.6 | Volume des voix à 50 % puis 0 % : les voix baissent puis se taisent. | |
| T28.4 | Son de mention hors vocal (sans ouvrir le micro) puis en vocal ; silence si « Sons d'interface » décoché ou casque coupé. | |

## 5. Deux postes en vocal (alice sur le Mac, bob sur le PC)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T26.2, T36.7 | Push-to-talk (F13, « a », Maj seule, bouton latéral) dans un jeu en plein écran : bob entend, le jeu reçoit la touche. | |
| T36.2 | Dans le jeu : « ⌘⇧M » coupe et rétablit le micro, « ⌘⇧D » le son. | |
| T51.11, T48.4, T48.5 | Hors appel, micro et casque en bas du panneau des salons ; en appel, barre d'appel sur tous les écrans sauf les réglages ; « salon / serveur » ramène au salon. | |
| T48.9 | La barre d'appel ne cache ni la zone d'écriture ni une fenêtre bloquante. | |
| T51.1, T51.2, T47.11 | Comparé à `Appel` et `AppelSombre` ; anneau corail sur celui qui parle ; états micro, casque, « Coupé par un admin », « Partage son écran » ; teinte d'avatar stable. | |
| T51.3, T51.4, T51.5 | Salon texte pendant l'appel puis retour ; chat du salon vocal et « Revenir à l'appel » ; quitter : chat sans non-lus. | |
| T38.5 | Bob coupé avant d'arriver : alice le voit coupé dès l'arrivée ; bascule au raccourci = au clic. | |
| T36.6, T38.3, T48.7, T28.5 | Bob, nommé admin, coupe le micro d'alice : bouton inactif (« Micro coupé par un modérateur »), avis, plus de voix même en push-to-talk, « ⌘⇧M » sans effet, « ⌘⇧D » marche ; rétabli, la voix repart. | |
| T51.6, T28.6 | Déplacé par un admin (dont vers un canal réservé) : vue d'appel et audio suivent ; sorti du vocal : on reste connecté. | |
| T28.7, T51.8 | Membre : aucune modération dans une fiche ; menu et fiche depuis la vue d'appel. | |
| T51.9, T51.7 | Catégories, hors catégorie, catégorie vide : rien ne manque ; colonne des membres (« En ligne », « En vocal », clic pour la fiche). | |
| T51.10, T48.8 | Fenêtre étroite : centre utilisable ; avec un partage en erreur, « Quitter » visible. | |
| T37 point 1 | Trois clients : chaque son se distingue (arrivée, départ, déplacé, coupé ou rétabli par un admin, expulsé, banni, partage, rôle, mes bascules) ; noter les paires qui se confondent. | |
| T37 point 2 | Chaque action d'un admin sur moi affiche son bandeau, même sur un autre serveur ou sur la page hors ligne. | |
| T37 point 3, T37 point 4, T37 point 5 | « Casque coupé » s'entend en entier puis plus rien ; sons décochés : bandeaux seuls ; hors vocal, le son sort sans ouvrir le micro. | |

## 6. Accueil et mentions (deux postes)

Bob mentionne alice (`@alice`, `@tous`) dans quatre salons du principal et écrit sur le second.

| Réf. | Essai | Fait |
| --- | --- | --- |
| T28.1, T28.2 | `@` : liste au-dessus, flèches en boucle, Entrée et Tab complètent, Échap ferme, clic ; pseudo à espaces ; au milieu du texte, la suite est gardée. | |
| T28.3 | Mention reçue : fond et bord du message, mention en gras, pastille « @1 » sur le canal et la carte du serveur, partie à la lecture (à confirmer : plus de barre d'icônes des serveurs depuis la V1.4). | |
| T49.5, T49.6 | Mention en direct : entrée avec auteur, heure, texte, le clic ouvre le salon ; plus de trois salons : « Voir les n autres mentions ». | |
| T49.2, T50.7 | Accueil comparé à `Main` et `MainSombre`, noms longs ; tris « Activité », « Nom », « Ordre manuel ». | |
| T49.4 | « Rejoindre » sur une carte et « Rejoindre l'appel » sur l'accueil calme : on entre, sans perte de non-lus. | |
| T49.3, T49.7 | Accueil calme comparé à `Calme` et `CalmeSombre` ; retour à l'ordinaire au 11ᵉ non-lu ou à la première mention. | |
| T48.3, T49.8 | Second et troisième serveurs arrêtés : ouverts sur leur état avec la maison en haut, absents des chiffres, en dernier dans les tris. | |

## 7. Partage d'écran (Mac qui partage, PC qui regarde, puis l'inverse)

Le choix de la source, le partage sous Windows et le plein écran se font en section 11 septies.

| Réf. | Essai | Fait |
| --- | --- | --- |
| T29.2, T29.3 | 1080p à 30 images/s, curseur visible, 4K réduit sans bandes ; écran immobile, nouveau spectateur : image en moins d'une seconde. | |
| T29.4, T29.5 | Son d'un écran sans les voix Disvoice ; son d'une fenêtre seul, même si une autre application joue. | |
| T29.7 | Couleurs justes chez un spectateur Windows. | |
| T31.2, T52.1 | « Arrêter » visible chez le partageur, « Regarder » dans la liste des salons ; image au centre de la vue d'appel, petits avatars, colonne des membres. | |
| T31.3, T52.2 | Image nette ; plein écran et Échap ; redimensionner, faire défiler les avatars : l'image suit. | |
| T52.5, T52.6 | Fiche, réglages, fenêtre bloquante : place vide puis image ; chat puis accueil : le son continue, « Revenir à l'appel » remontre l'image. | |
| T41.1, T52.7, T41.2 | « Ouvrir dans une fenêtre » (vidéo, volume, plein écran, « Ramener », « Arrêter de regarder ») sur le second écran ; plein écran puis Échap ou fermeture système : retour dans la fenêtre ; « Ramener » depuis l'accueil et un chat. | |
| T52.8, T41.4 | Fenêtre fermée par sa croix (Alt+F4 sous Windows), même avec une popup : retour dans la vue d'appel. | |
| T41.5, T41.5b | Taille et place gardées après trois « Ramener » et une relance, sans grandir d'une barre de titre ; quitter fenêtre ouverte ; glisser + raccourci sans latence. | |
| T41.7 | Arrêt du partage, sortie du vocal, coupure réseau, « Arrêter de regarder » ferment la fenêtre (aussi en plein écran). | |
| T47.2, T45.4 | Thème puis langue changés, partage ouvert en fenêtre puis en plein écran : tout suit tout de suite. | |
| T31.5, T31.6 | Volume du partage gardé après relance ; source sans son : « sans son » des deux côtés. | |
| T31.8 | Arrêt par un admin (avis) ; canal où « Partager son écran » est fermé et quatrième partage : refus clairs. | |
| T31.9 | Réseau du spectateur coupé 10 s : l'image revient ; celui du partageur : arrêt avec avis. | |
| T52.11, T52.9 | Fenêtre très basse ou étroite ; fin du partage, déplacement, sortie du vocal : avatars en grand. | |
| R4 (V1.2), R5 (V1.2) | Spectateur sur haut-parleurs : pas d'écho chez les autres ; partage regardé depuis Internet : image, son, débit du serveur. | |
| T29.8, T30.11, T31.12 | Sans capture (macOS 13, Windows N), si une machine existe : client lancé, « Partager » grisé avec la raison, « Regarder » marche. | |

## 8. Windows (bob)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T46.3, T46.4, T46.5 | Icône aux quatre tailles de l'explorateur (marge trop grande ?), barre des tâches, Alt+Tab, barre de titre, fenêtre du partage. | |
| T47.1, T47.6, T47.5 | Échelle 100, 125, 150 %, clair et sombre : écrans lisibles, fond sans couture ; Geist Medium, SemiBold et Consolas. | |
| T35 point 5 | Mot de passe gardé : même parcours que sur le Mac. | |
| T26.7, T26.8 | Registre `HKCU\Software\Classes\disvoice\shell\open\command` = `"<exe>" -- "%1"` ; lien client fermé puis ouvert : un seul `disvoice.exe`. | |
| T26.9, T26.10 | Deux clients avec deux `--data-dir` ; client lancé en administrateur, puis lien cliqué. | |
| T26.11, T36.11 | Push-to-talk dans un jeu ordinaire puis lancé en administrateur, raccourcis actifs. | |
| T26.12, T26.13, T26.14 | Ctrl+Alt+Suppr pendant l'appui ; Maj gauche et droite, une relâchée ; « a » et « é » en AZERTY. | |
| T36.8, T36.10 | « Ctrl+Maj+M » et « Ctrl+Maj+D » en jeu, tenus, sans un modificateur ; Ctrl et Maj droits marchent. | |
| T36.9 | Même essai dans un jeu lancé en administrateur : noter ce qui marche. | |
| T36.17, T36.18, T36.19 | « Ctrl+Maj+1 » QWERTY et AZERTY (« Ctrl+1 ») ; bouton de souris avec Ctrl ; hors du vocal, rien. | |
| R1 (V1.2) | Push-to-talk dans un jeu sous anti-triche (Vanguard, EAC, BattlEye), si installé. | |
| T30.7 | Partage du son d'une application du Store : passe-t-il ? | |
| T30.8, T30.9 | Windows 10 : partage sans son, dit à l'écran ; débit montant limité : cadence en baisse sans image figée. | |
| T30.10, T52.10 | Couleurs justes entre macOS et Windows dans les deux sens ; pas de clignotement quand l'image revient. | |
| T52.4 | Menu du serveur et infobulles par-dessus l'image, sur Windows et macOS. | |
| R6 (V1.2) | Autre marque de carte graphique : partage et affichage. | |
| T56.4, T66.9 | Emojis en couleur, drapeaux, teintes de peau, italique et police du code, sous Windows puis macOS. | |

## 9. Interface, thème et anglais (Mac)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T47.1 | Clair puis sombre : chaque écran lisible (accueil, serveur, chat, réglages, administration, fenêtres bloquantes, sélecteur de partage). | |
| T47.3, T44.4 | Thème « Système » : apparence de macOS (puis Windows) changée client ouvert ; il suit. | |
| T47.6, T47.7, T47.10 | Fond (taches corail et pervenche, grain) comparé à la maquette, net sur l'écran externe ; survols lisibles dans les deux thèmes. | |
| R1 (V1.4), R2 (V1.4), R3 (V1.4), R4 (V1.4) | Revoir après T54 : barre d'appel alignée sur les colonnes ; bouton réglages de 44 px et avatar ; bouton du chat et « Plus d'options » ; « Retirer » dans le menu du serveur. | |
| R5 (V1.4), R6 (V1.4) | Revoir après T54 : micro et casque coupés par soi en corail ; curseurs en barre continue (en sombre, dans la fenêtre du partage) ; barre d'appel à 860 × 600 ; infobulles de l'avatar et de « Plus d'options ». | |
| R7 (V1.4) | Revoir après T55 : « Revenir à l'appel » dans l'en-tête du chat vocal, en sombre, au survol, à 860 points de large. | |
| T45.1, T45.2 | En « English » : chaque écran et chaque fenêtre (ajout, lien, certificat, mot de passe, retrait, fiche, menu) sans mot français ni texte qui déborde. | |
| T45.3 | Partage en anglais : « Screen 1 (primary) — 2560 × 1440 » (Windows), « Open in a window », « Dock back », « Esc: exit full screen ». | |
| T44.5, T48.10, T49.9 | Mot de passe refusé, « 2 servers unreachable », heure « 9:40 PM », réglage hors bornes, partage interrompu, barre d'appel et accueil : tout en anglais. | |
| T44.6 | MCP et bot répondent en français ; journaux et `resume.txt` restent en français. | |
| T44.7, T45.5 | Relire l'anglais de `crates/client-core/src/i18n/en/` (sans le client). | |

## 10. Chat texte V1.5 (alice et bob)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T61.1, T56.1, T56.2 | Gras, italique (bien penché), barré, code (Geist Mono), citation, liste, spoiler : tout se distingue, en clair et en sombre. | |
| T61.2 | Marge à gauche, « Début du canal » centrée ; fil court en bas : dire si cela convient. | |
| T61.3, T61.4 | Spoiler révélé seul, lien masqué inactif, remasqué au changement de canal ; lien ouvert dans le navigateur, main au survol. | |
| T61.8 | `@bob` dans du code pas en évidence, hors du code si. | |
| T63.1, T63.2 | Repli au mot, Maj+Entrée, Entrée envoie ; à la 9ᵉ ligne le champ défile, curseur visible. | |
| T63.3, T63.4, T56.3 | ↑ / ↓ gardent la colonne, Maj sélectionne, glisser ; collage `\r\n` propre ; accent mort au bon endroit ; double-clic sur un mot. | |
| T63.5, T63.6 | Boutons de la barre : ajout puis retrait, liste gardée, focus gardé ; ⌘B / ⌘I dans la zone d'écriture seulement. | |
| T63.7, T63.9 | `@` en début de 2ᵉ ligne ; sombre : barre, sélection, curseur ; sept icônes comparées à Lucide. | |
| T61.5, T63.8 | « Mise en forme » désactivée sur le canal : texte brut chez bob, pas de barre, ⌘B sans effet ; réactivée, elle revient. | |
| T66.7, T70.3 | Bouton emoji avec et sans mise en forme ; sans mise en forme, `` `:sm `` ouvre la liste : dire si cela convient. | |
| T61.6, T61.7 | Fil lu plus haut : bascule, modification, spoiler ne le font pas sauter ; « Charger plus ancien » garde le message lu. | |
| T66.1 | En premier : infobulle « qui a réagi », reste ouverte sur elle sans clignoter, « Retirer » pour alice seule. | |
| T66.2 | Pastilles, la mienne en avant ; clic ajoute ou retire, la nouvelle à la fin. | |
| T66.3, T66.4 | Sélecteur : catégories, recherche (« broken heart »), « Aucun emoji trouvé », Échap, clic dehors ; focus de recherche gardé. | |
| T66.5, T66.6 | 5 emojis : limite affichée, 6ᵉ refusé ; `:sm` complète, rien après « 10:10 » ni dans du code. | |
| T68.1, T68.8 | « Répondre » : bande « Réponse à {pseudo} » retirée par « Annuler », Échap (après liste et modification), changement de canal. | |
| T68.2, T68.3 | Ligne citée, clic qui saute au message même non chargé ; cité modifié puis supprimé : « Message supprimé ». | |
| T68.4, T68.5 | Chez alice : surlignage, son, pastille, accueil ; case « Me prévenir… » décochée : tout part sauf une mention. | |
| T68.6, T68.7 | Réponse à soi ou à carol : rien pour alice ; message visé supprimé avant ou pendant l'envoi. | |
| T65.1, T65.2, T65.3 | « Revenir aux derniers messages » ; saut à un ancien message en haut, sur fond de couleur ; saut récent : fil en bas, lu. | |
| T65.4, T65.5 | Fil détaché : rien ne bouge, non-lus gardés ; « Charger les messages suivants ». | |
| T65.6, T65.7, T65.8 | Rouvert en bas (chat vocal compris) ; suivi en bas seulement ; message supprimé : « Ce message n'est plus disponible. ». | |
| T67.1, T67.2 | « Épingler » pour alice ; marque et ligne « Un message a été épinglé. » ; bouton de l'en-tête bascule membres ↔ épinglés. | |
| T67.3, T67.4 | Liste (auteur, date, extrait, spoiler masqué, liste vide, sombre) ; clic : saut et mise en évidence. | |
| T67.5, T67.6 | Épinglé modifié, supprimé, désépinglé : la liste suit ; canal « depuis l'arrivée » filtré. | |
| T67.7, T67.8 | 51ᵉ refusé, suite chargée ; fil remonté, pas de ligne chez bob : dire si cela convient. | |
| T71.1, T71.2 | **En premier.** Mac : glisser la fenêtre par la rangée du haut, double-clic, boutons du système, plein écran. | |
| T71.3 | Windows : glisser, double-clic, réduire, agrandir, restaurer, fermer, bords et ombre. | 10/12 : boutons de la fenêtre qui flottent, hors du coin (RS6) ; reste à voir |
| T71.4, T71.5, T71.6 | Champ et onglets cliquables sans déplacer ; modales ouvertes : la fenêtre se déplace encore ; fenêtre étroite, thèmes. | |
| T71.7, T71.8, T71.9 | Barre de recherche du haut : invite, absente de l'accueil, pastilles en haut des résultats qui relancent ; Échap et « Fermer » ; long glisser en appel sans plantage. | |
| T69.2, T69.3 | Résultats (auteur, date, canal, extrait, mots en évidence), sans accents ni majuscules ; « Tapez au moins deux caractères. », « Aucun résultat. ». | |
| T69.4, T69.5, T69.6 | « Voir plus de résultats » sans doublon ; saut vers un autre canal ; spoiler jamais révélé. | |
| T69.7, T69.8 | Résultats suivent modification et suppression ; « Fermer » et Échap ; changement de serveur ferme. | |
| T69.9 | Arrivée tardive : rien d'avant ; canal réservé absent de « Tout le serveur ». | |
| T70.1 | `@alice voici ||secret 😀||` cité, épinglé, cherché, dans « On parle de vous » : spoiler masqué partout. | |
| T66.8, T69.10, T70.4 | Fin de séance, réseau coupé : « Liste indisponible » ; résultats et épinglés reviennent ; bouton emoji caché hors ligne : dire si cela convient. | |

| T72.1, T72.2, T72.3 | Raccourcis d'un champ texte ordinaire dans tous les champs : par mot, par ligne, par texte, sur Mac puis sous Windows. | |
| T72.4, T72.5 | Annuler et rétablir : frappe d'un seul coup, gras, complétions, accent mort ; rien après l'envoi. | |
| T72.6, T72.7, T72.8 | Double et triple clic, mot de passe ; raccourcis d'avant gardés ; ⌘⌫ dans un paragraphe replié : dire si cela convient. | |

| T73.1, T73.2, T73.3 | Actions d'un message : barre d'icônes au survol, menu au clic droit et par « … », contenu selon le rôle. | |
| T73.4, T73.5 | Fermeture du menu (clic à côté, Échap, molette, changement de canal) ; pavé tactile : il reste ouvert. | |
| T73.6, T73.7, T73.8 | « Copier le texte » ; clics d'avant gardés ; rien ne se redessine au repos ; Windows. | |

Les retours RS1 à RS7 de la séance du 10/12/2026 ne sont pas des essais (RS1, RS3 et RS4 corrigés par T71 à T73 ; RS5 à RS7, relevés sous Windows, à corriger) : voir [V1.5, « Retours de la séance »](v1.5/manual-tests.md#retours-de-la-séance-10122026).

## 11. Fin de séance (relances, fichiers abîmés)

| Réf. | Essai | Fait |
| --- | --- | --- |
| T39.7 | « Exporter les journaux » : zip avec `disvoice.log` et `resume.txt`, sans clé ni mot de passe ; erreur en lecture seule ; annulation. | |
| T49.1, T44.3, T48.6 | Relance en « Sombre » et « English » : thème, langue et volume des voix gardés, « Depuis votre dernier passage » à l'heure de fermeture ; `interface.json` abîmé : « Système », sans bandeau. | |
| T41.8 | Fenêtre du partage sur l'écran externe, écran débranché, relance : au centre de l'écran principal. | |
| T50.10 | `library.json` abîmé : rangement vide, `library.json.bak` présent. | |
| T35 point 3, T35 point 4 | Mot de passe changé : « incorrect », saisie, puis plus de demande ; serveur retiré : plus d'entrée dans `passwords.json`. | |
| R7 (V1.2) | Facultatif : MCP dans un vrai Claude Code ([MCP.md](MCP.md)), bot avec un vrai fournisseur ([BOT.md](BOT.md)). | |

## 11 bis. Fichiers et stockage V1.6 (alice et bob)

Séance macOS du 18/12/2026 en cours : trois écarts B1 à B3, corrigés dans `0.6.0-beta.4` (T96 à T98) et à rejouer, voir [V1.6](v1.6/manual-tests.md#retours-du-18122026-séance-macos-060-beta3). Détail et commandes : [V1.6](v1.6/manual-tests.md).

| Réf. | Essai | Fait |
| --- | --- | --- |
| T74.1 | Serveur lancé sur un dossier vide : jeton admin dans les journaux, en anglais (« one-time admin token »), accepté par le client. | |
| T74.2 | Windows : le client démarre et affiche un partage regardé (code traduit compilé par la CI seulement). | |
| T75.1 à T75.3 | Windows : mémoire du fil de 200 miniatures, GIF et WebP affichés, visionneuse ouverte 20 fois. À faire dans le vrai client, après T83. | |
| T75.4 à T75.6 | macOS : netteté des miniatures sur Retina, GIF animé au vrai survol, mesure sur un écran à l'échelle 1. | |
| T76.1 | Image Docker du serveur construite avec `hyper` : taille sous 50 Mo. | Mesurée par T88 le 14/12 sur le Mac : 20 055 119 octets (arm64) ; x86_64 à refaire si voulu |
| T78.1, T78.2 | Fichier proche de 10 Mo envoyé puis téléchargé sur un vrai réseau ; serveur derrière un proxy ou un pare-feu. À faire après T81. | |
| T79.1 à T79.3 | Photo de téléphone affichée droite et reçue sans EXIF ni GPS ; mémoire pendant la préparation d'une image de 8 000 px ; taille d'un WebP photo envoyé. À faire après T81 et T83. | |
| T80.1 à T80.3 | Alerte de stockage à 80 % dans les journaux, rétention raccourcie par le fichier de configuration refusée sans `allow_deletions`, fichier de configuration réécrit lisible. | |
| T82.1, T82.2 | GIF d'un canal ouvert qui entre dans la banque une seule fois, rien depuis un canal réservé ; import d'un gros GIF réel, renommage, retrait. À faire après T84. | |
| T81.1 à T81.8 | Joindre, glisser-déposer, coller une capture (Windows : Impr. écran seule à essayer), progression et annulation d'un envoi, serveur coupé, dossier de téléchargement, canal sans fichiers, retrait d'un fichier en modifiant. | 18/12 macOS : T81.1 à T81.3, T81.6 à T81.8 faits ; T81.4 en écart (B1) ; T81.5 pas essayé |
| T83.1 à T83.12 | Miniatures et cartes, GIF au survol, visionneuse (flèches, Échap, clic à côté, modale par-dessus), « Enregistrer sous » (remplacement, changement de canal ou de serveur), mémoire fenêtre recouverte, reconnexion, extraits sans texte, miniatures absentes après un défilement rapide (non mesuré), image trop grande, Windows. | 18/12 macOS : T83.1 fait ; T83.3 en écart (B3, B1) ; onglet GIF : carrés gris, envoi par clic OK (B2, X7) |
| T84.1 à T84.6 | Onglet GIF (pages, recherche, envoi en réponse, survol), onglet absent (banque désactivée, canal sans droit), import d'un GIF trop grand, banque désactivée puis réactivée, mémoire (non mesurée), Windows. Le reste de l'onglet des admins : T261.1 à T261.4. | |
| T85.1 à T85.3, T85.5 à T85.7 | Onglet « Stockage », quatre nettoyages (aperçu, annulation, confirmation), aperçu périmé et double clic, quotas, bandeau d'alerte, anglais, Windows. | |
| T86.1 à T86.4 | Bot avec un vrai LLM : noms des fichiers joints, canal du bot vidé en une confirmation, code expiré après 2 minutes, fichier nommé à la confirmation ; MCP : nettoyage refusé sans `allow_deletions`, nom de fichier qui contient une consigne. | |
| T88.1 à T88.3 | Écarts de la recette, corrigés : miniature d'une image jointe au-dessus de la saisie (F235), nom du fichier trouvé dans un résultat de recherche (F245), texte des refus de quota (F259) ; regarder le rendu. | |
| T88.4 | Mémoire du serveur pendant 5 envois de 100 Mo à la fois : moins de 32 Mo ajoutés, moins de 256 Mo au total (seul le prototype T76 l'a mesurée). | |
| T89.1 à T89.3 | Quota total par `DISVOICE_TOTAL_QUOTA_MB` (valeur invalide, fichier refusé, variable retirée), seuil d'alerte par le fichier et le MCP, client `beta.2` refusé (protocole 7). | |
| T90.1 à T90.4 | Dossier `<données>/gifs/` : GIF déposés qui entrent dans la banque (sous-dossier compris), miniature grise des GIF déposés à regarder, GIF retiré qui ne revient pas, banque désactivée et quota atteint, Docker. | |
| T91.1 à T91.10 | Bandeau d'alerte fermé (redémarrage, seuil changé, deux serveurs), champ du seuil, quota total « défini par l'environnement du serveur », confirmations et ligne d'un canal sans débordement (noms très longs), « aucun nettoyage automatique », anglais, Windows. | |
| T92.1 à T92.9 | macOS et Windows : bouton « + » pour joindre, visionneuse (image centrée, « Enregistrer sous » et « Fermer » qui répondent, rien sous la barre de la fenêtre), flèche « afficher dans le dossier » (fichier sélectionné, jamais ouvert), GIF animés par défaut et réglage décoché, « Choisir… » du dossier de téléchargement. Mémoire des GIF non mesurée (T93). | 18/12 macOS : T92.3 en écart (B3), reste à faire |
| T95.1 à T95.10 | macOS et Windows : curseur qui clignote dans tous les champs, plein pendant la frappe, absent sans focus ou fenêtre en arrière-plan ; Tab et Maj+Tab qui sélectionnent la valeur du champ d'arrivée, clic qui ne sélectionne rien ; consommation au repos (non mesurée). | |
| T94.1 à T94.3 | Retours du 15/12 rejoués tels que décrits : bandeau qui revient après 7 jours (R2), « toujours » réglé par le fichier et le MCP (R5), fenêtre étroite sans débordement (R7). | |
| T96.1 à T96.3 | Retour B1 : dire si le serveur du 18/12 tournait sous Docker ; image, autre image, gros fichier sur le même montage ; 50 images d'affilée sous Docker ; puis T81.4, T81.5 et T83.3 (flèches). | |
| T97.1 à T97.6 | Retour B3, macOS et Windows : `IMG_8529.jpeg` entière et centrée, boutons visibles ; paysage, petite image ; fenêtre redimensionnée ; clic sur l'image et à côté, Échap, flèches ; GIF animé. | |
| T98.1 à T98.5 | Retour B2, banque vide : GIF déposés qui montrent leur première image (petit, large, transparent, grand) ; grand GIF envoyé ; faux GIF et GIF trop grand en carré gris avec une ligne de journal ; place de la banque. | |
| T87.1 à T87.5 | Windows : boutons du partage réduits à leur icône (RS5), boutons de la fenêtre au coin en 46 × 32 px (RS6). | |

## 11 ter. Profil V1.7 (alice et bob)

Rien de la V1.7 n'a été vu à l'écran, entendu, ni lancé sous Windows. Ordre de la séance, préparation (photos PNG, JPEG en portrait, WebP, GIF, image de plus de 2 Mo ; un second serveur) et texte entier de chaque essai : [V1.7](v1.7/manual-tests.md). Les mesures sont dans la section 12.

| Réf. | Essai | Fait |
| --- | --- | --- |
| T109.6, T110.1 à T110.5 | Premier ajout d'un serveur (formulaire fermé, empreinte gardée) ; onglet « Profil » : ordre des parties en français et en anglais, sélecteur de photo du système, aperçu, photo de téléphone droite, refus (plus de 2 Mo, GIF, pseudo pris, quota), liens collés, absence automatique grisée là où le système ne la donne pas. | T110.1 à T110.4 faits le 19/12 (Windows) ; reste T109.6 et T110.5 |
| T114.3, T114.10, T109.1 | « Masquer les photos de profil » coché puis décoché ; photo transparente sur fond gris ; menu de statut sur mon avatar. | faits le 19/12 (Windows) |
| T105.3, T105.4, T107.1 à T107.3 | Un membre se renomme : anciens messages, citations, épinglés, bande « Réponse à », mentions (gras, spoiler, pseudo long), copie et modification d'un message suivent sans recharger. | |
| T109.2, T109.3, T115.1, T106.1 | Pastilles de statut ; « Ne pas déranger » sans aucun son, bandeaux gardés, voix et son d'un partage gardés ; Invisible qui part, réapparaît en vocal, disparaît en sortant. | T109.2, T109.3 faits le 19/12 (Windows) ; reste T115.1 et T106.1 |
| T108.1, T114.4, T114.9, T114.2, T100.1, T100.2 | Photos PNG, JPEG, WebP vues par l'autre ; changées et retirées sans relancer ; au lancement et à la reconnexion ; rondes et nettes partout (écran intégré et externe) ; fil de 200 messages défilé. | T114.9, T114.2, T100.2 faits le 19/12 (Windows) ; reste le reste (deux clients, T100.1) |
| T114.6, T114.11, T114.8, T114.7 | Défilement rapide (initiales, jamais de rond vide), menu ouvert qui reste ouvert, serveur retiré, serveur qui répond 503. | |
| T111.1 à T111.5, T112.2, T112.3, T115.2, T112.4 | Fiche d'un membre : ouverte près du clic depuis chaque endroit, fermeture (clic à côté, Échap, croix), clic droit qui garde le menu, aspect clair et sombre, accroche affichée telle quelle, lien ouvert après l'avertissement, « Modifier mon profil », deux serveurs et « {n} en ligne · {m} membres ». | faits le 19/12 (Windows), sauf T112.3 et T112.4 |
| T105.1, T105.2, T111.6, T111.7, T108.2, T108.3, T110.6 | Admin : renommage hors ligne et en ligne (ligne, bandeau, son), actions de la fiche (expulser, bannir, pseudo, accroche, lien, photo), micro hors vocal, photos et autres parties désactivées puis réactivées. | |
| T99.1 à T99.3, T99.5, T99.6, T99.8, T109.4 | macOS : absent après la durée, écran verrouillé, écran en veille, rien en vocal, aucune permission demandée (client lancé depuis le Finder), `caffeinate -u`. | |
| T113.1 | MCP dans Claude Code : `list_users` rend les profils, une accroche qui contient une consigne reste une donnée. | |
| T99.4, T99.7, T109.5, T100.4, T114.5 | Windows : absence automatique (durée, verrouillage, écran éteint sans verrouillage), photos rondes et nettes, mesure du dessin. | |

## 11 quater. Rester joignable V1.8 (alice et bob)

Rien de la V1.8 n'a été vu à l'écran, entendu, ni lancé sous Windows, et aucune notification réelle n'a été émise. Ordre de la séance, préparation et texte entier de chaque essai : [V1.8](v1.8/manual-tests.md). Les essais qui valent pour macOS et Windows se refont sous Windows (ligne « Windows, client »).

| Réf. | Essai | Fait |
| --- | --- | --- |
| T118.1, T130.1 | macOS, client en paquet, premier lancement : demande d'autorisation une seule fois ; refusée, « Ouvrir les réglages du système » ; notification muette fenêtre cachée, clic qui ouvre le lieu. | |
| T123.1, T116.1, T123.2, T116.2, T123.11 | macOS : icône de la barre des menus (clic, menu ; son image et l'absence de point se voient avec T249.2 et T249.5) ; croix pendant un appel, fenêtre ramenée par le Dock, l'icône, un second `open`, un lien ; Dock et partage regardé (limite connue). | |
| T123.4, T116.4, T125.7, T123.5, T116.5, T123.12, T123.10 | macOS : pastille du Dock (nombre, « 99+ », point, rien ; message privé non lu) ; lancement au démarrage et « Démarrer réduit » ; refus du système ; sans icône. | |
| T121.1, T121.2, T130.4 | Sons « Message privé » et « Message » à l'oreille ; cinq catégories et 21 sons ; cloche barrée, menus des niveaux, onglet « Notifications ». | |
| T133.1 à T133.3, T129.3, T132.4 | Profil enregistré à la sortie du champ, refus ; « Refuser les messages privés » et « Membres bloqués » ; « Masquer les photos ». | |
| T125.1 à T125.6 | Deux clients : section « Messages privés », « Masquer », en-tête, participants, bouton de la fiche, accueil. | |
| T127.1 à T127.8 | Trois clients : choix des membres, groupe, gestionnaire, quitter, « écrit… », « Vu », retrait, lignes discrètes. | |
| T129.1, T129.2, T129.4, T133.4, T133.5, T133.7, T118.2, T118.3 | Refus et bannissement sur la fiche, bloqué, lignes grisées ; « Amis en ligne » ; notification d'un message privé et « Concentration ». | |
| T132.1 à T132.3, T129.5 | Admin : photo du serveur sur les tuiles, fenêtre « Photo du serveur », onglet « Stockage » et purge ; désactivation à chaud. | |
| T123.3 | macOS : « Quitter » du menu, Cmd+Q, Dock, fermeture de session. | |
| T116.7, T118.5, T118.6, T118.9 | macOS, machine libre, exemples du prototype (`proto/v1.8`) : élément de connexion ; autorisation et 20 notifications (< 1 s au p95), clic, « Concentration ». | |
| T123.6, T116.3, T123.7, T116.9, T123.8, T123.9, T116.8, T118.4, T130.2, T130.3 | Windows, client : zone de notification (deux écrans, `HIDING`), pastille, `Run` et `StartupApproved`, Explorateur redémarré, toast (nom, clic, centre), repli bulle (`DELIVERY`) ; et les essais des deux systèmes : T116.4, T116.5, T118.2, T118.3, T123.10, T123.12, T125.7. Depuis la `0.14.0-beta.3`, l'icône près de l'horloge n'a plus de point : T116.9 n'a plus d'objet, ni la fin de T123.7 (voir T249.5). | |
| T116.6, T118.7, T118.8 | Windows, machine libre, exemples du prototype : icône (a) à (d), `--minimize`, `--login-item` ; toasts (< 1 s au p95, clic) puis bulles, à comparer ; T118.9 sous Windows. | |

## 11 quinquies. Aperçus de liens V1.9 (alice et bob)

Rien de la V1.9 n'a été vu à l'écran ni essayé contre un vrai site. Ordre de la séance, préparation et texte entier de chaque essai : [V1.9](v1.9/manual-tests.md). Préparation : un serveur lancé par l'image Docker `0.10.0-beta.1`, qui sort sur les ports 80 et 443, et quelques vrais liens (article avec image, YouTube, image directe, site lent).

| Réf. | Essai | Fait |
| --- | --- | --- |
| T152.1, T146.1 | Serveur de l'image Docker : un vrai lien de page, un lien YouTube et une image directe, dans un canal puis en message privé : aperçu en moins de 3 s chez deux clients ; ligne « Aperçus de liens » du stockage qui grossit ; journal sans chemin ni titre. | |
| T145.1 à T145.3, T147.1 à T147.3, T147.9 | La carte : arrivée sans saut de lecture, nom du site, titre, 3 lignes, hôte, miniature à droite ; YouTube ; image directe sous le message ; miniature en échec sans message ; thèmes clair et sombre. | |
| T145.4, T145.5, T147.4, T147.5, T147.8 | « Ouvrir ce lien dans votre navigateur ? » (Annuler, Échap, clic dehors, Ouvrir) ; lien de profil inchangé ; visionneuse de l'image directe (domaine en titre, ni flèches ni « Enregistrer sous… ») ; même lien posté deux fois. | |
| T145.6, T145.10, T147.6, T145.7, T147.7, T145.9 | Spoiler qui cache l'aperçu jusqu'au clic, rien téléchargé avant ; canal sans mise en forme ; « Masquer les aperçus de liens » gardé au redémarrage, visionneuse fermée ; titre piégé affiché tel quel. | |
| T149.4 à T149.6 | « Retirer l'aperçu » dans le menu (auteur ; admin dans un canal et dans une conversation dont il est participant) ; bandeau et son chez bob ; refus. | |
| T145.8, T150.2 à T150.4, T150.6 à T150.8 | Admin : onglet « Aperçus de liens » (interrupteur, « Café.FR » → `xn--caf-dma.fr`, « Domaine invalide. », liste longue, deux fenêtres admin) ; désactivation et retour chez tous ; ligne du stockage. | |
| T151.1 | MCP branché sur un vrai serveur et un vrai LLM : lire, désactiver, réactiver `[link_previews]`, lire le stockage. | |

## 11 sexies. Vocal V1.10 (alice et bob, un troisième poste pour la parole prioritaire)

Rien de la V1.10 n'a été entendu ni vu à l'écran. Ordre de la séance, préparation et texte entier de chaque essai : [V1.10](v1.10/manual-tests.md). Préparation : trois postes (Mac et Windows) dont deux admins, un partage avec son, un micro Bluetooth, un jeu en plein écran.

| Réf. | Essai | Fait |
| --- | --- | --- |
| T156.1 à T156.3 | Micro fermé étanche : micro Bluetooth rouvert aussitôt après un mot, rien d'avant ne passe ; première syllabe à l'ouverture aux trois niveaux de réduction de bruit ; « Avancée » en push-to-talk sans trou dans les voix reçues. | |
| T158.1 à T158.5 | Alerte micro coupé : le son, le clignotement et le texte dans la barre d'appel (thèmes, petite fenêtre, partage), coupé par un admin, les deux cases de « Audio et micro », l'appui de push-to-talk qui efface le visuel. | |
| T159.1 à T159.4 | Touche de parole prioritaire : depuis un jeu en plein écran (Mac, Windows, clavier, souris, deux modes), avec la touche de push-to-talk, casque débranché touche tenue, ligne de l'onglet « Raccourcis ». | |
| T160.1 à T160.6 | Baisse chez l'auditeur : à l'oreille à 70 %, avec un partage, deux prioritaires, atténuation changée en cours, 0 % et 100 %, arrivée en cours et changement de périphérique. | |
| T161.1 à T161.5 | Anneau doublé et mégaphone (liste, vue d'appel, petits avatars, thèmes) ; simple « parle » vu d'ailleurs ; ligne « Atténuation de la parole prioritaire » de l'onglet « Serveur », second admin et fichier. | |
| T163.1 à T163.5 | Ce que la recette ne prouve pas : délais réels de la touche et de la baisse, alerte à la voix réelle (phrase, toux, rire), réseau coupé pendant une parole prioritaire, touche sur un serveur où l'on est simple membre, atténuation réglée par le MCP avec un vrai LLM. | |

## 11 septies. Partage, mosaïque et webcam V1.12

Gestes de base essayés sous Windows, à deux, le 26/12/2026 : bons, avec trois points à corriger ([résultats](v1.12/manual-tests.md#séance-du-26122026-windows-à-deux)). Rien n'a été essayé sous macOS ni à trois. Chaque essai, son texte entier et la préparation : [V1.12](v1.12/manual-tests.md). Cette section reprend T29.1, T29.6, T30.1 à T30.6 et T87.6 à T87.8. S'il faut choisir : T169.1, T174.1, T174.12, T176.4, T175.4, T177.3, T184.1.

| Réf. | Essai | Fait |
| --- | --- | --- |
| **macOS, seul** | Un second client sur le même Mac sert à regarder. | |
| T174.2, T169.1, T29.1, T176.1, T176.2, T176.8, T182.3 | Lanceur : le sélecteur du système s'ouvre depuis Disvoice, l'aperçu suit, annuler ne change rien, jamais de demande « Enregistrement de l'écran ». | |
| T174.4, T174.5, T174.3, T176.3, T174.1, T186.1, T186.2, T174.6 à T174.8, T174.10 | Caméra : question posée au premier clic seulement, voyant allumé au choix et éteint à chaque fin, refus, caméra prise ou débranchée, gestes sans effet. | |
| T169.2, T29.6, T169.3, T176.7, T178.4, T171.1, T171.5, T173.1, T173.2 | Partage : fenêtre redimensionnée, réduite, fermée ; écran et webcam ensemble ; rien d'envoyé sans spectateur ; image fluide. | T176.7 fait le 26/12 sous Windows |
| T175.1, T87.8, T175.5 à T175.7, T175.9, T177.1, T177.3, T183.3, T177.4 à T177.7, T177.9 à T177.11 | Appel, fenêtres à part et plein écran : ce qui est caché se coupe et revient, le reste continue. | |
| T187.1 à T187.5 | L'écran reste allumé pendant un partage regardé, et se met en veille sinon. | |
| T167.1 à T167.4, T180.1, T180.3, T172.2, T172.3 | Menus déroulants et réglages d'admin, fichier de configuration compris. | |
| **Windows, seul** | Refaire aussi les essais du Mac marqués « macOS et Windows ». | |
| T30.1, T176.5, T169.4 à T169.7 | Lanceur : liste des fenêtres et vignettes justes, rafraîchies, sans bordure jaune. | en partie le 26/12 : liste, vignettes et aperçu bons |
| T30.2 à T30.6 | Partage d'un écran puis d'une fenêtre : image, son, encodeur, charge du processeur. | en partie le 26/12 : image et son bons ; **T30.3 : fermer la fenêtre n'arrête pas le partage** |
| T174.12 à T174.14, T176.6, T174.15 à T174.17, T174.19, T174.20 | Caméra : voyant, accès coupé, caméra prise ou débranchée, couleurs et fluidité. | |
| T87.6, T87.7, T177.8 | Plein écran, second écran, bureaux virtuels. | T87.6 fait le 26/12 |
| **À deux** | Un Mac et un PC. | |
| T166.1, T168.1, T183.2, T168.3, T173.4, T175.2, T175.8, T178.1 à T178.3, T178.6, T171.4, T171.6 | Partager, regarder, changer de source ou de qualité sans rien couper chez l'autre ; image d'une fenêtre immobile en moins d'une seconde. | en partie le 26/12 : changement de source bon chez l'autre |
| T179.1 à T179.5, T176.4, T174.9, T174.11, T179.7 à T179.16, T178.7, T186.3 | Webcam dans l'appel : miroir pour moi seul, masquer, en grand, bulle sur le partage, son à l'allumage. | en partie le 26/12 : T179.1, T179.2, T179.9, T179.12, T179.14 bons |
| T179.17 | Webcam éteinte par un admin. | Fait le 26/12 |
| T171.2, T164.3, T184.3 | Ligne montante lente : la voix reste nette. | |
| T183.4 | Client `0.10` et serveur `0.12` : refus clair. | |
| **À trois ou plus** | Dont un poste en Wi-Fi faible. | |
| T175.4, T175.11, T171.3, T173.3, T175.3, T177.2, T179.6, T182.1, T183.1 | Mosaïque de deux puis trois partages, « Tout regarder », deux plein écrans, mémoire sur 10 minutes. | |
| T178.5, T179.18 | Qui regarde : le partageur et qui a « Modérer le vocal » seulement. | |
| T168.2, T175.10, T184.1, T164.2, T184.2, T184.4 | Un spectateur lent : « Connexion lente », puis retour ; les autres ne voient rien. | |
| **Mesures facultatives** | | |
| T182.2, T165.4, T165.5, T164.1 | Décodage et encodage sous Windows, charge d'un vrai serveur. | |

## 11 octies. Thèmes V1.13

Thèmes vus par Bastien sous Windows le 26/12/2026 : pas assez gaming, fond animé invisible, à reprendre ([retour](v1.13/manual-tests.md#retour-du-26122026-windows)). Aucun essai ci-dessous n'est fait en entier. Chaque essai, son texte entier et la préparation : [V1.13](v1.13/manual-tests.md). S'il faut choisir : T188.1, T190.1, T191.1, T192.1, T201.4, T200.3.

| Réf. | Essai | Fait |
| --- | --- | --- |
| **T188.1** (Windows, **à faire en premier**) | Coût du fond animé, avec l'artefact `proto-t188-windows`, gardé jusqu'au 24/01/2027 : lancer `1-mesurer.cmd`, renvoyer `resultat.txt`. **Le résultat décide si le fond est fixe par défaut sous Windows.** | |
| T188.4, T188.2 | Même artefact : aucun dessin fenêtre derrière ou réduite ; à l'œil, 12 images par seconde contre 8. | |
| **macOS, seul** | | |
| T190.1 à T190.4 | « Clair » et « Sombre » comme en `0.12.0-beta.1` ; « Système » suit le système sans éclair (avec T47.3) ; second écran ; choix inconnu dans `interface.json`. | |
| T191.1 à T191.6, T195.7, T201.3 | Les trois thèmes sur tous les écrans : lisibles, titres entiers, halo de parole, alertes orange en « Noir et rouge », barre des fenêtres à part ; changement immédiat, mémoire stable. | |
| T192.1, T188.3, T192.2, T192.3, T195.6, T193.1, T193.3, T192.6 | Fond : dérive douce, arrêt et reprise sans saut, « Fond fixe », « Réduire les animations », processeur avec plusieurs webcams. | |
| T196.1, T196.2, T195.4, T194.1, T192.5, T194.4, T195.1 à T195.3, T195.5, T194.2 | Importer un thème : l'exemple de la documentation, une image, un fichier plein de fautes, remplacer, fichier abîmé. | |
| T200.1, T200.2, T199.1, T199.2, T201.4, T199.4 à T199.6, T200.4 | Thème d'un serveur : le donner, chacun ses couleurs, réglages et accueil au membre, sortir d'un thème illisible, « Ignorer », hors ligne, quota atteint. | |
| **Windows, seul** | Refaire aussi les essais du Mac marqués « macOS et Windows ». | |
| T193.2, T192.4, T194.3 | « Effets d'animation » coupé ; traits et dérive à 125 % et 175 % ; remplacer puis retirer le thème appliqué. | |
| **À deux** | | |
| T200.3, T199.3, T200.5 | Donner, remplacer, retirer un thème pendant que l'autre regarde ; connexion coupée. | |
| T201.1 | Mauvaise passe du réseau pendant un partage regardé : l'image revient en une quinzaine de secondes. | |
| T201.2 | Client `0.12.0-beta.1` et serveur `0.13.0-beta.2`, puis l'inverse : refus clair. | |

## 11 nonies. Musique et vidéos YouTube, corrections et interface V1.14

**Première séance dans le vrai client le 29/12/2026**, avec la `0.14.0-beta.2`, sous Windows 11 surtout : ce qui reste de chaque essai et les [retours corrigés dans la `0.14.0-beta.3`](v1.14/manual-tests.md#retours-à-corriger-dans-la-0140-beta3) sont dans la page de la version. Rien de la `0.14.0-beta.3` n'a encore été essayé. Chaque essai, son texte entier et la préparation : [V1.14](v1.14/manual-tests.md), dans le même ordre. T202.1 est fait et bon. S'il faut choisir : les premières lignes, en gras.

| Réf. | Essai | Fait |
| --- | --- | --- |
| **T247.1** à **T247.3** | `0.14.0-beta.3`, musique en fond : à 50 %, on comprend quelqu'un qui parle ; morceaux fort et doux, Windows et macOS ; à 100 %, pas de grésillement. | |
| **T249.1** à T249.5 | `0.14.0-beta.3`, icône près de l'horloge : cinq images, toutes les échelles, barres claire et sombre, Windows et macOS ; aucune notification dessus. | |
| **T248.1** à T248.4 | `0.14.0-beta.3`, lignes des files : croix toujours visible, titre long qui défile, glisser, moins d'animations, client fluide. | |
| **T250.1** à T250.4 | `0.14.0-beta.3`, sur le NAS : réseau de la machine en suivant le guide, avec Compose puis Portainer ; effacer une attente ; revenir en arrière. | |
| T246.1, T246.2 | `0.14.0-beta.3`, journal du programme de musique : redémarrage pendant une attente, phrase d'un vrai refus. | |
| **T213.1**, T216.1 | Premier « Regarder » : fenêtre d'accord et ses trois liens ; « Annuler » n'ouvre rien ; la page de confidentialité dit vrai. | 29/12, Windows, en partie : T213.1, T216.1 |
| **T226.1** | Installer la musique en suivant la documentation à la lettre : « Connecté » dans l'administration. | |
| **T224.1**, **T224.3**, **T222.1** | Écouter un vrai morceau ; parler pendant la musique, au casque puis sur haut-parleurs ; la même chose à deux. | 29/12, Windows, en partie : T224.1, T222.1 |
| **T244.1** | À deux, une musique et une vidéo en même temps : on entend les deux, chacune a son contrôle. | 29/12, Windows, en partie : T244.1 |
| **T230.1** (Windows 10, testeur) | Partager un écran : image reçue, sans le son. | |
| **T229.1** (Windows) | Réduire, agrandir, fermer, déplacer la fenêtre : un seul clic, quoi que l'écran affiche. | 29/12, Windows, en partie : T229.1 |
| **T215.5** | Fenêtre principale devant la vidéo à part : pause ; dégagée : reprise ; une autre application devant : elle continue. | 29/12, Windows, en partie : T215.5 |
| **T228.1**, **T228.2**, **T228.3** (Windows) | Fenêtre partagée fermée : arrêt en 2 s au plus, message et son. Réduite, déplacée ou agrandie : le partage continue. Application qui reste près de l'horloge : arrêt. | 29/12, Windows, en partie : T228.1 |
| **macOS, seul** | | |
| T212.1, T211.1, T212.2, T214.1, T211.2, T214.2, T238.1, T238.3, T214.3, T214.4, T214.7, T217.1 | Lancer une vidéo : liste de `!`, `!watch <lien>`, message dans le chat, vidéo refusée, message supprimé, « Regarder ensemble », bouton grisé, son « Vidéo lancée », `!play` sans programme de musique. | 29/12, Windows, en partie : T211.1, T212.2, T214.1 |
| T213.3, T213.4, T213.2, T236.1, T236.2, T236.3, T213.6 | Lecteur : chaque menu ouvert, chat et réglages, accord retiré, fenêtre à 860 × 600, barre avant et après « Regarder », pause chez soi. | 29/12, Windows, faits : T236.3 ; en partie : T213.4 |
| T241.3, T241.4, T241.5 | Volume du lecteur YouTube gardé, son coupé, casque coupé. | |
| T202.3, T208.1, T210.3, T202.5, T208.2, T210.2, T210.4, T208.3, T210.5, T208.4, T210.9, T208.5, T208.6 | Souris et clavier dans la vidéo, puis dans le chat ; touche pour parler et Échap ; lien vers YouTube ; fichier déposé ; taille et écran changés ; réseau coupé. | |
| T202.6, T208.7, T210.10, T241.6 | Première publicité : elle s'affiche, aucun onglet ne s'ouvre seul ; garder le journal. Casque coupé pendant une publicité. | |
| T213.8, T236.6 | « On ne vous entend pas » pendant une vidéo ; textes au survol de l'en-tête. | |
| T241.1, T241.2, T215.1 à T215.4, T215.6 à T215.11, T236.4, T236.5 | Fenêtre à part et plein écran : barre qui part et revient sans image noire (D18), ouvrir, ramener, Échap, deux écrans, réduire, fermer, taille minimale, place gardée. | 29/12, Windows, en partie : T241.1, T215.2, T215.3, T215.6 |
| T212.3, T212.5, T243.1 à T243.3, T243.5 à T243.8, T212.6, T212.7, T214.6, T205.1 | Barre et files : glisser une ligne, longue file, retour à la vidéo depuis le chat, clavier seul ; droit d'un canal, interrupteur du serveur, fichier de configuration. | 29/12, Windows, en partie : T243.1 |
| T229.2 à T229.5, T231.1 à T231.7, T230.5 | Curseurs, avatars centrés, rangée des webcams ; durée et couleur de chaque bandeau, retour du message important ; webcam allumée pendant un redémarrage. | 29/12, Windows, faits : T231.1 ; en partie : T229.3, T229.4, T229.5, T231.3 |
| T228.6, T228.7 | macOS 15.2 ou plus : fenêtre partagée fermée, réduite, « Arrêter le partage » du système. | |
| T233.1 à T233.7, T233.9 | Sélection du texte : geste, défilement, liens, mots, copie, changement de canal. | 29/12, Windows, faits : T233.1, T233.2, T233.9 ; en partie : T233.4 |
| **Musique (avec le programme de musique)** | | |
| T225.1 à T225.3, T227.1 | Recherche par titre au clavier et à la souris ; messages d'un morceau, d'une playlist et d'un refus. | 29/12, Windows, faits : T225.1 ; en partie : T225.2, T227.1 |
| T224.2, T224.5 à T224.7, T221.1, T219.2, T220.1 | Écouter : pause et saut, casque, changement de canal, morceau long, plus d'une heure ; rien de privé dans le journal. | 29/12, Windows, faits : T224.2 ; en partie : T224.5, T224.6 |
| T242.1 à T242.5, T244.3 à T244.5 | Le bot et sa carte : affichage, passage à droite, boutons, sans le contrôle ; à côté d'une vidéo, commandes qui demandent laquelle. | 29/12, Windows, faits : T242.5 ; en partie : T242.4, T244.4 |
| T225.4, T235.1 à T235.4, T225.5, T242.6, T240.3 | État vu par l'admin ; programme coupé 5 s, 30 s, 2 minutes, 11 minutes ; refus de YouTube et décompte. | 29/12, Windows, faits : T242.6 ; en partie : T235.1, T240.3 |
| T226.2, T226.3, T240.1, T240.2, T245.1, T222.2, T221.2, T227.3 | Autre machine, x86_64, NAS : 8 demandes à la fois, sans Internet pour les conteneurs, playlist de plus de 200 titres, charge de 50 clients, place des sons. | |
| T223.1, T223.2, T240.4, T220.2, T205.2, T219.1, T219.3, T237.3, T227.2 | Mises à jour de `yt-dlp`, ancien volume, clé retirée ou fausse, moteur JavaScript, anciens messages gardés, ancienne version refusée. | |
| **Windows, seul** | | |
| | Refaire les lignes du Mac, sauf T215.8, T229.2, T228.6 et T228.7. | |
| T230.4, T228.4, T228.5 | Windows 11 : partage comme avant ; jeu qui passe en plein écran ; application du Store fermée. | |
| T210.1, T202.2, T210.6, T210.7, T210.8, T213.9 | « Regarder » 10 fois ; échelles 125 à 200 % ; dossier temporaire vidé ; ni menu ni outil du navigateur ; sans WebView2. | |
| T233.8, T243.9 | Sélection du texte et files sous Windows. | |
| T239.1 à T239.3 | Réduction de bruit « Avancée » : ordinateur chargé, arrêt et reprise, relance. | |
| **Le testeur** | | |
| T230.2, T230.3 (Windows 10), T239.4 | Fenêtre partagée réduite puis fermée ; changer de source ; cause de l'arrêt d'« Avancée » dans son journal. | |
| **À deux** | | |
| T213.10, T212.4, T214.5, T211.3, T215.1 | Barre d'avancement, un seul son pour trois vidéos, vidéo bloquée chez un seul, ouvrir à part sans arrêter l'autre. | |
| T202.4, T213.7, T212.8, T228.8, T228.9 | Partage et vidéo ensemble : son du partage coupé puis rendu, barre hors de l'image, « Changer de source », changer de canal en partageant. | 29/12, Windows, en partie : T228.8 |
| T232.1 à T232.3 | Anneau de parole seulement dans son vocal, juste en arrivant et en partant ; bouton des épinglés seulement s'il y en a. | 29/12, Windows, faits : T232.1 ; en partie : T232.3 |
| T244.2, T224.4, T234.1 | Parole prioritaire et casque avec une musique et une vidéo ; canal vidé moins de 30 secondes. | |
| T238.2, T245.3 | Playlist de vidéos : un seul message ; pseudo changé dans la file. | |
| **À trois** | | |
| T213.5, T245.2 | Vidéo avec un, puis trois partages et une webcam ; même file chez les trois. | |

## 11 decies. Administration et gestes communs V1.15

Premiers essais de la `0.15.0-beta.1` par Bastien le 31/12/2026, sous Windows, sans défaut. Préparation et texte entier : [V1.15](v1.15/manual-tests.md). S'il faut choisir : les essais en gras.

| Réf. | Essai | Fait |
| --- | --- | --- |
| **T252.1** à T252.3 | Voix : qui sort et revient s'entend toujours, sous son nom ; une soirée sur le NAS. | |
| **T253.1**, **T253.2**, T253.3 à T253.7 | Crayon et corbeille : clic ailleurs, double-clic, 4 secondes, Échap, clavier, cinq thèmes, ordre de Tab. | T253.1 et T253.2 faits le 31/12 (Windows), bons |
| **T254.1** à T254.5 | Maison à gauche de la loupe, en-têtes alignés, Windows et macOS, 860 pixels, hors ligne, clavier, menus. | T254.1 fait le 31/12 (Windows), bon |
| **T256.1** à T256.6 | Page d'administration : largeurs, vocal, Échap, coupure du serveur, fiche, vidéo. | T256.1 fait le 31/12 (Windows), bon |
| T258.1 à T258.8 | Seconds clics hors administration : message, aperçu, groupe, photos, thème, files, fiche ; croix en un clic. | |
| T259.1 à T259.5, **T260.1** à T260.6 | Canaux : créer, régler, glisser, clavier, deux admins à la fois. | T260.1 fait le 31/12 (Windows), bon |
| T261.1 à T261.4 | GIF : recherche, place gardée, grille fluide. | |
| **T262.1**, T262.2, **T262.3**, T262.4, T262.6, T262.7 | Membres : hors ligne, bannis, Invisible, deux admins, ma ligne. | T262.1 fait en partie le 31/12 (Windows), bon ; reste « Voir plus » |
| T263.1, T263.2 | Autres onglets : nom du serveur, domaines, thème, « Rendre public ? », largeurs. | |
| T264.1 | Serveur tué net : dernière connexion. | |

## 11 undecies. Rôles et droits V1.16

Onze essais faits le 01/01/2027 et un en partie, sous Windows, sans défaut bloquant ([retours](v1.16/manual-tests.md#retours-de-la-séance-du-01012027)). Préparation et texte entier : [V1.16](v1.16/manual-tests.md). S'il faut choisir : les essais en gras.

| Réf. | Essai | Fait |
| --- | --- | --- |
| **T267.1**, T269.1, T267.3, T267.4 | Mise à jour d'une copie d'un vrai serveur : messages gardés, visiteurs, ancien fichier mis de côté ; ancienne version refusée des deux côtés. | |
| T270.1, T270.2 à T270.8 | Onglet « Rôles » : créer, glisser, droits venus du parent, refus clairs, 860 pixels. | |
| **T272.1**, T272.2 à T272.5 | Donner et retirer des rôles, filtre « Visiteurs », page d'administration d'un non-admin. | T272.1 fait le 01/01 (Windows) |
| **T276.1**, T276.2 à T276.5, T268.1 à T268.3 | « Qui peut ? » et réglages aux trois niveaux, clavier, deux admins à la fois ; glisser comme avant. | T276.1 fait le 01/01 (Windows) |
| **T274.1**, T274.2, T274.3, T271.1 | Fenêtre d'accord : ce qui s'ouvre, ce qui se ferme, ce qui est gardé moins longtemps. | |
| **T274.4**, T274.5 | « Voir comme » : raisons lisibles, en anglais, fenêtre étroite. | |
| **T269.2**, **T277.1**, T277.2 à T277.4, T280.5 | Visiteur : ce qu'il voit, ce qu'il apprend, messages privés. | T269.2, T277.1, T277.3 faits le 01/01 (Windows) |
| **T275.1**, T275.2, T275.3, T265.1, T265.2, T269.3, T269.4, T266.1 | À deux : un droit retiré agit tout de suite, en vocal comme dans le chat. | T275.1 fait le 01/01 (Windows) |
| T273.1 à T273.3 | Lire depuis l'accès au canal, et non depuis l'arrivée. | T273.2 fait le 01/01 (Windows) |
| **T280.1**, T280.2 à T280.4, T281.1 | Ce que dit l'application quand on n'a pas un droit ; bandeau d'un modérateur. | T280.1, T280.2, T280.3, T281.1 faits le 01/01 (Windows) |
| **T278.1**, T278.2 à T278.6 | Couleur des pseudos : thèmes, image de fond, fluidité. | T278.1 en partie le 01/01 (Windows) : deux thèmes sombres ; restent les trois autres |
| T269.6, T279.2 à T279.5 | Fichier, bot, MCP et ligne de commande. | |

## 11 duodecies. Versions et compatibilité V1.17

Les trois essais essentiels sont [en haut de cette page](#essentiels-avant-la-stable-0170). Texte entier : [V1.17](v1.17/manual-tests.md).

| Réf. | Essai | Fait |
| --- | --- | --- |
| T287.1 à T287.4 | À chaque publication : passage à blanc, `beta`, puis `stable` et `latest`. | T287.1 et T287.2 faits le 02/01 |
| T289.2 | Nouvelle application devant un serveur `0.16` : le serveur est à mettre à jour, et c'est dit. | |
| T288.1, T289.3, T288.2 | Réglages changés un par un, puis à deux admins : rien d'autre ne bouge. | |
| T286.1 | Docker, fichier impossible à écrire : le serveur démarre, avertit, un seul canal. | |
| T286.2 | Docker, fichier réservé (`0600`) : il le reste après une réécriture, au même propriétaire. | |
| T283.3 | Seulement avec un proxy : la connexion passe en TCP direct. | |
| T284.1, T293.1 | Plus tard : revenir à la version d'avant, pour la base puis pour le fichier. | |
| T289.1, T290.1 | Plus tard : application trop ancienne ; musique en `0.17.0` avec un serveur `0.18`. | |

## 12. Mesures chiffrées

À relever pendant les sections précédentes, sur le Mac puis sous Windows. Méthodes : [V1.2, « Mesures du produit »](v1.2/manual-tests.md#4-mesures-du-produit), [V1.4, « Mesures du client »](v1.4/manual-tests.md#mesures-du-client-t53), [V1.5, T70.2](v1.5/manual-tests.md#mesure-de-la-mémoire-du-client-t702).

| Réf. | Essai | Fait |
| --- | --- | --- |
| C3, T47.9 | « taches du fond calculées en N ms » et « grain du fond calculé en N ms », au lancement et sur l'écran externe : < 100 ms chacun. | |
| C5, T47.8 | Fenêtre au repos sur l'accueil, 1 min : processeur proche de zéro. | |
| C4, T52.3, T31.11 | Partage animé regardé 1 min, chat qui défile : fluide, charge de Disvoice (% d'un cœur). | |
| T137.1 à T137.4 | Passe de fixes, Windows et macOS : icône « je parle » en vocal, appuyer-pour-parler, micro et casque coupés qui l'emportent. | Windows fait le 21/12 : T137.1, T137.2, T137.4 ; T137.3 (point de non-lus) n'a plus d'objet depuis la `0.14.0-beta.3` ; reste macOS, avec T249.2 |
| T138.1 à T138.4 | Passe de fixes, Windows : « Ne pas déranger » actif, aucun son de message (Windows 11 d'abord), case décochée, sons du vocal gardés ; macOS : case grisée. | Windows fait le 21/12 (Windows 11) : T138.1 à T138.3 ; reste T138.4 (macOS) |
| T135.1 à T135.5 | Passe de fixes : groupe invisible des invités jusqu'au premier message, groupe vide quitté ; « Refuser les messages privés » ferme la saisie de l'autre à chaud, admin épargné, groupes gardés. | faits le 21/12 (Windows) |
| T136.1 à T136.4 | Passe de fixes : « Ajouter » et « Quitter le groupe » dans l'en-tête, crayon de renommage, « Retirer du groupe » au clic droit avec confirmation. | faits le 21/12 (Windows) ; le renommage et la confirmation ont changé depuis : T253.1 et T258.1 |
| M1, M2 | Partage 1080p à 30 images/s, 10 min : mémoire < 300 Mo ; sur le Mac, Disvoice, `VTEncoderXPCService` et `replayd` < 15 % d'un cœur. | |
| M3 | Partage « Fluide » regardé en fenêtre puis en plein écran : 60 images/s à l'œil, < 15 % d'un cœur. | |
| M4, M5 | Chronomètre partagé, photo des deux écrans, trois fois : < 150 ms ; clic sur « Regarder » → image, cinq fois : < 1 s. | |
| T31.10, T41.9 | Partage 1440p regardé 10 min, vue d'appel puis fenêtre : mémoire < 300 Mo, pas de hausse avec la fenêtre. | |
| M6 | En vocal avec deux autres, 5 min : mémoire < 150 Mo. | |
| M7 | Deux spectateurs : débit sortant du serveur ≈ 2 × un spectateur, sous 8 Mbit/s chacun. | |
| T70.2 | Fil de 300 messages et sélecteur d'emojis (A à D) : B − A < 30 Mo, C − B < 20 Mo, C < 150 Mo. | |
| T114.1, T100.3 | Machine libre, fenêtre visible, binaire `--features measure` : `--measure-pictures initials`, puis `photos` ([V1.7](v1.7/manual-tests.md)). p95 entre deux dessins < 16,7 ms ; pic des photos < 20 Mo au-dessus des initiales, retour à moins de 5 Mo ; aucune photo absente. Ferme T100. | |
| T112.1 | Machine libre : `--measure-pictures witness` (fil avec avatars en initiales) : `p95_ms` < 16,7 ; de 16,7 à 20,0 à valider. | |
| T22.1 | Windows, `deepfilter_bench.exe` : médiane < 2 ms, p99 < 4 ms, `hosted.abandoned` à `null`, latence ≤ 40 ms ; sinon « Avancée » retirée sous Windows. | |

## Choix à valider

Ce ne sont pas des essais : répondre « gardé » ou « à changer » sur chaque page.

- V1.2 : 9 choix, [« Choix à valider »](v1.2/manual-tests.md#6-choix-à-valider).
- V1.3 : 53 choix, [« Choix à valider (V1.3) »](v1.3/manual-tests.md#choix-à-valider-v13).
- V1.4 : 56 choix, [« Choix à valider (V1.4) »](v1.4/manual-tests.md#choix-à-valider-v14).
- V1.5 : 95 choix (V1 à V7, M1 à M16, S1 à S7, L1 à L2, E1 à E17, R1 à R12, P1 à P9, C1 à C15, J1 à J6, X1 à X4), [« Choix à valider (V1.5) »](v1.5/manual-tests.md#choix-à-valider-v15) ; R10, C1 et C13 changés par T71 et T73 ; s'y ajoutent les choix de T71 à T73 dans [v1.5/decisions.md](v1.5/decisions.md).
- V1.6 : 189 choix ouverts (X7 tranché le 18/12/2026 ; X1 à X8, K1 à K28, A1 à A8, P1 à P7, S1 à S9, I1 à I13, Q1 à Q12, E1 à E9, G1 à G9, V1 à V9, H1 à H7, C1 à C6, B1 à B6, W1 à W5, N1 à N7, D1 à D12, L1 à L9, M1 à M10, U1 à U5, Y1, Z1 à Z10), [« Choix à valider (V1.6) »](v1.6/manual-tests.md#choix-à-valider-v16), détail dans [v1.6/decisions.md](v1.6/decisions.md) ; en premier, les trois points des retours du 15/12 (X6 protocole 7, X7 miniature grise des GIF déposés, X8 redessin deux fois par seconde), puis les deux points sur la banque de GIF (X1, X2).
- V1.7 : 46 choix de cadrage (N1 à N7, S1 à S13, L1 à L7, P1 à P7, C1 à C7, G1 à G5) et les choix pris en cours de route (X1 à X14 ; X1 à X3 validés le 18/12/2026, X4 à X14 en attente), [« Choix à valider (V1.7) »](v1.7/manual-tests.md#choix-à-valider-v17), détail dans [v1.7/decisions.md](v1.7/decisions.md).
- V1.8 : 59 choix de cadrage (M1 à M20, B1 à B8, N1 à N8, A1 à A5, S1 à S4, P1 à P5, G1 à G5, H1 à H4), [« Choix à valider (V1.8) »](v1.8/manual-tests.md#choix-à-valider-v18), détail dans [v1.8/decisions.md](v1.8/decisions.md) ; s'y ajoutent les choix pris en route, notés « à valider par Bastien » dans [v1.8/decisions.md](v1.8/decisions.md) : replis Windows `HIDING` (T123) et `DELIVERY` (T130), menu des niveaux sans « hériter » et conversation sur « Rien » avec son serveur (T130), textes hors spec de T127, T129, T130, T132 et T133.
- V1.9 : 34 choix de cadrage (A1 à A11, R1 à R4, S1 à S12, L1 à L7), [« Choix à valider (V1.9) »](v1.9/manual-tests.md#choix-à-valider-v19), détail dans [v1.9/decisions.md](v1.9/decisions.md) ; s'y ajoutent P1, P2, P4, P6 (après le prototype T140), X1 à X20 (pris en route), dont la mémoire résidente au plafond de décodage, au-dessus de la cible pour un JPEG progressif CMYK ([v1.9/acceptance.md](v1.9/acceptance.md#mesures)).
- V1.10 : 34 choix de cadrage (P1 à P16, M1 à M14, E1 à E4), [« Choix à valider (V1.10) »](v1.10/manual-tests.md#choix-à-valider-v110), détail dans [v1.10/decisions.md](v1.10/decisions.md) ; s'y ajoutent X1 à X25 (pris en route), dont X12 (alerte visible dans la barre d'appel seulement) et X20 (mégaphone et sa licence).
- V1.12 : 30 choix de cadrage (C1 à C33 sans C3, C19 ni C30 ; C5 et C17 validés le 24/12/2026) et X1 à X54 (pris en route, X53 et X54 étant des mesures), résumés des plus visibles aux plus techniques dans la [recette](v1.12/acceptance.md#choix-pris-en-route-à-valider), détail dans [v1.12/decisions.md](v1.12/decisions.md). À regarder en premier : X13 et le retard de 200 ms après un à-coup, qui attendent une réponse.
- V1.13 : 18 choix de cadrage (C1 à C18, présentés à Bastien le 24/12/2026 ; C9 et C12 changés par ses réponses) et X1 à X36 (pris en route), résumés des plus lourds aux plus techniques dans la [recette](v1.13/acceptance.md#choix-pris-en-route-à-valider), détail dans [v1.13/decisions.md](v1.13/decisions.md). À regarder en premier : X6, X8, X10, X18, X29, X30 et X31 ; le fond animé sous Windows attend T188.1.
- V1.14 : 21 choix de cadrage (C1 à C21), X1 à X76 (pris en route pour les vidéos), X77 à X91 (acceptés le 28/12/2026, sauf X80 et X87, annulés) et X92 à X145 (pris en codant la `0.14.0-beta.2`), plus X146 à X163 (pris en préparant puis en codant la `0.14.0-beta.3` ; X154 est déjà tranché), résumés des plus visibles aux plus techniques dans la recette : [vidéos](v1.14/acceptance.md#choix-pris-en-route-à-valider), [musique, corrections et interface](v1.14/acceptance.md#choix-de-la-0140-beta2-à-valider), puis [retours d'essais](v1.14/acceptance.md#choix-de-la-0140-beta3-à-valider) ; détail dans [v1.14/decisions.md](v1.14/decisions.md). À regarder en premier : X146, X147, X162 et X150, puis X66, X73, X75, X70, X71 et X18, puis X135, X142, X99, X139, X134, X97 et X103.
- V1.15 : 15 choix de cadrage (D46 à D60) et X167 à X172 sont déjà acceptés. Restent X173 à X192 (pris en codant), résumés des plus visibles aux plus techniques dans la [recette](v1.15/acceptance.md#choix-pris-en-route-à-valider), détail dans [v1.15/decisions.md](v1.15/decisions.md#choix-pris-pendant-le-développement). À regarder en premier : X184, X181, X185, X178 et X189.
- V1.16 : X193 à X219 sont acquis, et onze autres validés le 01/01/2027 (X222, X226, X227, X231, X235, X236, X237, X240, X242, X254, X257). Restent les 27 autres de X220 à X256 (pris en codant), résumés des plus visibles aux plus techniques dans la [recette](v1.16/acceptance.md#choix-pris-en-route-à-valider), détail dans [v1.16/decisions.md](v1.16/decisions.md).
- V1.17 : X258 à X284 (pris en codant), dans [v1.17/decisions.md](v1.17/decisions.md#choix-pris-pendant-le-développement). Aucun ne bloque.

## Annexe — essais retirés

| Raison | Essais |
| --- | --- |
| Prototypes de la V1.2 (`proto/v1.2`, jamais fusionnée), repris sur le produit par T26, T29, T30, M1 à M5 et T22.1 | T20.1 à T20.4, T18.1, T18.2, T21.A à T21.I et leurs replis |
| Prototype du fond de la V1.4 (`proto/v1.4`), repris par T47.1, T47.6, T47.7 et C3 | T43.1 à T43.5 |
| Prototype du chat de la V1.5 : le point mémoire est le choix V1 et la mesure T70.2 | T56.5 |
| Accueil de la V1.3 (barre d'icônes, récap, rappel au-dessus de l'accueil) refait en V1.4 : T48, T49, T52.6 | T40.1 à T40.8 |
| Boutons et icônes micro/casque de la V1.3 refaits en V1.4 : T48.7, T51.2, T51.11, R5 (V1.4) | T38.1, T38.2, T38.4, T38.6 |
| Curseurs à cases remplacés par une barre continue (R6 de la V1.4) | T41.10 |
| Rappel « ouvert dans une fenêtre » au-dessus du chat, remplacé par la vue d'appel (T52.6, T52.7) | T41.3, T41.6b |
| Remplacés par la V1.12 : on regarde maintenant plusieurs partages à la fois (T175.4), et la source se choisit dans le lanceur | T41.6, T31.4, T31.1, T31.7 |
| Prototype de la V1.12 (`proto/v1.12-t165`), repris dans le client : voir [V1.12](v1.12/manual-tests.md#essais-du-prototype-remplacés) | T165.1 à T165.3, T165.6 à T165.12 |
| Remplacés par la V1.15, réglages d'un canal dans leur panneau (T259.1, T259.2, T259.4) ; le menu « Catégorie » a disparu (T260.1) | T28.8, T85.4, T180.2, T181.1, T181.2, T181.3 |
| Impossibles depuis la V1.15 : la croix d'un aperçu est devenue une entrée du menu du message (T258.1) | T149.1, T149.2, T149.3, T149.7 |
| Impossibles depuis la V1.15 : plus de question avant de retirer une photo (T258.2) ni de vider une file (T258.4) | T133.6, T243.4 |
| Remplacés par la V1.15 : l'administration est une page (T263.2), un domaine se retire à la corbeille (T263.1), la page se ferme avec le rôle (T256.4) | T150.1, T150.5, T200.6 |
| Remplacés par la V1.16 : un canal n'a plus de menus d'accès, mais des listes de rôles (T269.4, T276.1) | T172.1, T180.4 |
| Remplacés par la V1.16 : rôles d'un absent (T272.2), ancienne version refusée (T267.4) | T262.5, T264.2 |
