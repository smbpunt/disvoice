# Disvoice V1.4 — Essais à la main

Partie V1.4 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 8. V1.4

Une séance, à faire sur la V1.4 complète (`0.4.0-beta.1`). Rien ici n'est vérifié.

### Déroulé de la séance (T53)

Les essais T43 à T52 ci-dessous, enchaînés dans un ordre pratique, sans revenir en arrière. Chaque étape renvoie aux essais par leur numéro. Rien n'est fait.

**Matériel** : le Mac (macOS 14 ou plus), avec un écran externe pour T43.3 et T47.7 ; un PC sous Windows 11, réglable à 100 %, 125 % et 150 % ; un navigateur sur chacun pour ouvrir les maquettes de `docs/design/v1.4/` (`Main`, `Calme`, `Serveurs`, `Appel` et leurs versions `Sombre`).

**Comptes et serveurs** : deux comptes, Alice (admin) sur le Mac et Bob (membre) sur le PC. Trois serveurs sur le Mac, préparés comme au début de ce fichier (« Préparation », binaires du produit en version `0.4.0-beta.1`), chacun avec son `--data-dir` et ses ports :

- **Principal** : au moins quatre salons textuels et deux salons vocaux, une catégorie vide et des salons hors catégorie (T51.9).
- **Second** : quelques salons ; il sert aux cartes et aux tris (T49, T50), puis, arrêté, aux serveurs hors ligne (T48.3, T49.8, T50.7).
- **Troisième** : ajouté par Alice puis arrêté avec le second, pour avoir deux serveurs injoignables (T44.5).

1. **Prototype du fond, Mac** (branche `proto/v1.4` ; l'exemple n'écrit rien dans le dossier du client) : T43.1, T43.2, T43.3, puis T43.5 si la piste B ne convient pas.
2. **Premier lancement, Mac, sans serveur**, avant tout autre lancement du client (sinon, vider d'abord son dossier : la dernière visite s'écrit dès le premier lancement), depuis le `.app` construit par `scripts/bundle-macos.sh` ou le `.dmg`, système en français et en clair : relever C1 et C2 (tableau plus bas) ; la seconde phrase de T49.1 (pas de ligne de dernière visite) ; T46.1, T46.2, T47.4, T48.1, T48.11, T49.10. Garder les journaux pour C3.
3. **Langue, Mac** : T44.1 (système en français, puis en anglais, relance), T44.2, puis revenir sur « Système » en français.
4. **Serveurs, Mac** (les trois serveurs tournent) : Alice ajoute les trois. T48.2 ; T50.1 à T50.6, T50.8, T50.9, T50.11.
5. **Accueil, deux postes** (Bob se connecte sur le PC au principal et au second ; Alice hors vocal) : Bob mentionne Alice dans quatre salons du principal, avec `@alice` et `@tous`, et écrit sur le second ; T49.5, T49.6, T49.2 (comparer à `Main` et `MainSombre`) ; T50.7 avec ces non-lus et mentions (tris « Activité », « Nom », « Ordre manuel ») ; Bob entre en vocal : T49.4, première moitié (« Rejoindre » sur la carte, puis Alice quitte le vocal) ; Alice lit tout sur les deux serveurs : T49.3 (comparer à `Calme`, pastilles des autres serveurs) ; T49.4, seconde moitié (« Rejoindre l'appel » : accueil calme, Alice hors vocal, Bob en vocal ; Alice quitte ensuite) ; T49.7.
6. **Serveurs hors ligne, Mac** : arrêter le second et le troisième serveur ; T48.3, T49.8, partie hors ligne de T50.7 (serveur hors ligne en dernier). Ils restent arrêtés jusqu'à la fin.
7. **Appel, deux postes** (principal) : avant de rejoindre, T51.11 ; puis Alice et Bob dans le même salon vocal : T48.4, T48.5, T48.6 (sans la relance), T48.9 ; T51.1 (comparer à `Appel`), T51.2, T51.3, T51.4, T51.5, T51.6 (Alice nomme Bob admin, Bob la déplace ; Bob garde le rôle pour la suite), T48.7 (Bob coupe le micro d'Alice, puis le rétablit), T51.8, T51.9, T51.10 ; T47.11.
8. **Partage, deux postes** (Bob partage, Alice regarde ; puis l'inverse pour Windows) : T52.1, T52.2, T52.3 avec C4, T52.5, T52.6, T52.7, T52.8, T52.11, T51.7 (la colonne des membres), T48.8 (partage en erreur, fenêtre étroite) ; T47.2 (changer de thème, partage ouvert dans une fenêtre, puis en plein écran) ; T52.9 en dernier, en relançant le partage et en le regardant de nouveau entre chaque fin (Bob arrête son partage ; Bob quitte le vocal ; Bob, admin, déplace Alice ; Alice quitte le vocal).
9. **Thème et fond, Mac** : T47.1 (tous les écrans, clair puis sombre), T47.3 et T44.4 (apparence de macOS changée client ouvert), T47.5, T47.6, T47.7 (écran externe), T47.8 avec C5, T47.10, et T47.9 (relever C3 dans les journaux).
10. **Anglais, Mac** : passer en « English ». T45.1, T45.2, T45.3 (partie macOS), T45.4 (avec un partage de Bob), T44.5 (les deux serveurs arrêtés donnent « 2 servers unreachable »), T48.10, T49.9 ; T44.6 (MCP ou bot préparés comme dans [MCP.md](../MCP.md) et [BOT.md](../BOT.md), export des journaux) ; revenir en « Système ».
11. **Windows** (Bob) : relever C1 au premier lancement du client sous Windows, puis C2 et C3 ; T46.3, T46.4, T46.5 ; T43.4 (prototype construit sous Windows) ; T45.3, partie Windows (« Screen 1 (primary) — 2560 × 1440 » en anglais) ; T47.3 et T44.4 pour Windows, T47.5 pour Windows, T52.4 (macOS et Windows), T52.10 ; refaire T47.1 sous Windows en clair et en sombre.
12. **Relectures, sans le client** (à tout moment) : T44.7, T45.5.
13. **Fin, Mac** (essais qui relancent ou abîment les fichiers) : choisir « Sombre » et « English », quitter le client, le relancer : T49.1 (heure de la fermeture), T44.3 (thème et langue gardés), fin de T48.6 (volume gardé) ; puis T44.3, partie `interface.json` abîmé, et T50.10 (abîmer `library.json`), en dernier.

Les résultats vont dans la case « Résultat » de chaque essai, et les chiffres dans le tableau ci-dessous. Les choix « à valider par Bastien » de la V1.4 sont listés à la fin de ce §, avec leur détail dans [v1.4/decisions.md](decisions.md), sections « V1.4 — choix du cadrage » et « V1.4 — en cours de route ».

### Mesures du client (T53)

Critères de la V1.4 : mémoire du client sous 150 Mo et démarrage sous 2 s, fond et police compris ; fond calculé en moins de 100 ms hors du fil de l'interface (T43). Aucune n'est mesurée : le client n'a pas été lancé pendant la V1.4.

| N° | Mesure | Comment | Critère | macOS | Windows |
| --- | --- | --- | --- | --- | --- |
| C1 | Délai de démarrage | Journal du client : « fenêtre ouverte N ms après le lancement », au premier lancement (étape 2) puis à un lancement ordinaire (étape 13) | < 2 s | non mesuré | non mesuré |
| C2 | Mémoire avec le fond | Moniteur d'activité (macOS) ou Gestionnaire des tâches (Windows), client ouvert sur l'accueil depuis 1 min, en clair puis en sombre | < 150 Mo | non mesuré | non mesuré |
| C3 | Calcul des taches et du grain | Journaux : « taches du fond calculées en N ms » et « grain du fond (×s) calculé en N ms », au lancement et après un passage sur l'écran externe | < 100 ms chacun | non mesuré | non mesuré |
| C4 | Processeur pendant un partage regardé | Partage animé de Bob regardé au centre de la vue d'appel pendant 1 min (T52.3) ; charge de Disvoice en % d'un cœur, comparée à la même mesure sur la V1.3 si possible | — (relevé) | non mesuré | non mesuré |
| C5 | Processeur au repos | Fenêtre au repos sur l'accueil, 1 min (T47.8) | proche de zéro | non mesuré | non mesuré |

### T43 — fond (prototype, branche `proto/v1.4`)

`git switch proto/v1.4`, puis `cargo run --release -p disvoice-client --example backdrop -- --track b --theme light --size 1440x900` (`--theme dark`, `--track d` pour le repli). Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T43.1 | Mac : comparer la piste B, en clair puis en sombre, à `Main.dc.html` et `MainSombre.dc.html` ouverts dans un navigateur (taches, grain, panneaux sans flou d'arrière-plan). Dire si le grain et les taches conviennent. | |
| T43.2 | Mac : redimensionner la fenêtre à la souris pendant 10 s. Aucune saccade, aucune couture dans le grain. | |
| T43.3 | Mac avec un écran externe : fenêtre en 2560×1440, puis la glisser d'un écran à l'autre. Le grain garde sa finesse. | |
| T43.4 | Windows 11, échelle 100 %, 125 % et 150 % : même essai que T43.1 et T43.2. Noter une couture, un liseré ou une couleur différente. | |
| T43.5 | Si B ne convient pas sur un système : essayer `--track d` et dire si ce repli suffit. | |

### T44 — langue et réglages d'interface

Rien n'est fait. Tant que T47 n'est pas là, le client reste sombre.

| N° | Essai | Résultat |
| --- | --- | --- |
| T44.1 | Système en français, « Système » choisi : interface en français. Système en anglais : interface en anglais dès le premier écran, bandeau du lancement compris. | |
| T44.2 | Réglages, onglet « Apparence » entre « Raccourcis » et « Identité » : choisir « English » change les textes tout de suite, sans relance ; revenir sur « Système ». | |
| T44.3 | Relancer : thème et langue choisis sont gardés. Abîmer `interface.json` à la main : le client démarre avec « Système », sans bandeau. | |
| T44.4 | « Système » choisi, changer l'apparence de macOS puis de Windows pendant que le client tourne : le client suit (visible à partir de T47). | |
| T44.5 | En anglais : mot de passe refusé, serveur injoignable sur l'accueil (« 1 server unreachable », « 2 servers unreachable »), heure d'un message en 12 h, réglage hors bornes, partage interrompu. Aucun mot français dans ces phrases. | |
| T44.6 | Client en anglais : le MCP et le bot répondent en français, les journaux et le `resume.txt` de l'export restent en français. | |
| T44.7 | Relire toute la traduction anglaise (`crates/client-core/src/i18n/en/`). | |

### T45 — vues traduites

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T45.1 | Passer en « English » et parcourir chaque écran : accueil, canaux, chat, réglages (tous les onglets), identité, administration (les trois onglets). Aucun mot français, aucun texte qui déborde d'un bouton, d'un onglet ou d'un titre en majuscules. | |
| T45.2 | En anglais, ouvrir chaque fenêtre : ajout d'un serveur, lien d'invitation, certificat changé, mot de passe, retrait d'un serveur, fiche d'un utilisateur avec la modération vocale, menu du serveur. | |
| T45.3 | En anglais, partage : choix de la source (sous Windows, « Screen 1 (primary) — 2560 × 1440 »), image en attente, « Open in a window », « Dock back », plein écran (« Esc: exit full screen »). | |
| T45.4 | Changer de langue pendant qu'un partage est regardé dans une fenêtre à part, puis en plein écran : titre et textes suivent tout de suite. | |
| T45.5 | Relire l'anglais des vues : `crates/client-core/src/i18n/en/` — `common.rs`, `identity.rs` (trois paragraphes), `settings.rs` (`SettingsPageLabel`), `audio.rs`, `servers.rs` (`HomeLabel`, `DialogLabel`, et les deux longs textes du certificat et du lien), `chat.rs`, `voice.rs`, `share.rs` (`ViewerLabel`), `admin.rs`. | |

### T46 — icône

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T46.1 | macOS, Dock : `Disvoice.app` lancée depuis le `.dmg` ou `/Applications` montre la tuile claire, les trois barres et le point corail, nette sur un écran Retina. | |
| T46.2 | macOS, Finder : icône en vues icônes, liste et colonnes, et dans le `.dmg` monté. | |
| T46.3 | Windows, explorateur : `disvoice.exe` aux tailles petite, moyenne, grande et très grande. Dire si la marge autour de la tuile la rend trop petite. | |
| T46.4 | Windows, barre des tâches : icône du client lancé, puis épinglé ; Alt+Tab ; barre de titre. | |
| T46.5 | Windows : même icône sur la fenêtre du partage d'écran. | |

### T47 — thème, police, fond

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T47.1 | Thème clair puis sombre : chaque écran lisible (accueil, serveur, chat, réglages et ses onglets, administration, fenêtres bloquantes, sélecteur de partage). | |
| T47.2 | Changer « Thème » dans les réglages : la fenêtre principale, la fenêtre du partage, le plein écran et les infobulles changent tout de suite. | |
| T47.3 | « Système » : changer le thème de macOS puis de Windows pendant que le client est ouvert ; le client suit. | |
| T47.4 | Lancer le client avec un système en clair : pas d'éclair sombre à l'ouverture. | |
| T47.5 | Police Geist partout, y compris en graisses moyenne et demi-grasse ; sous Windows, vérifier ces deux graisses (familles « Geist Medium » et « Geist SemiBold » dans les fichiers) et la police à chasse fixe Consolas. | |
| T47.6 | Fond : taches corail et pervenche, grain léger, comparés à la maquette, en clair et en sombre ; pas de couture entre les tuiles. | |
| T47.7 | Fond : déplacer la fenêtre d'un écran Retina à un écran non Retina ; le grain reste net. | |
| T47.8 | Fond : fenêtre au repos, aucun redessin (processeur du client proche de zéro). | |
| T47.9 | Mesures : relever dans les journaux « taches du fond calculées en N ms », « grain du fond calculé en N ms » et le délai de démarrage ; mémoire du processus. | |
| T47.10 | Survol : suggestion choisie après `@`, « Fermer » du bandeau d'erreur, boutons et liens, lisibles dans les deux thèmes. | |
| T47.11 | Tuiles d'initiales et avatars : même nom, même teinte ; anneau d'accent sur celui qui parle. | |

### T48 — navigation et barre d'appel

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T48.1 | Lancement : accueil avec la barre du haut (logo, point corail, onglets, engrenage), en clair et en sombre. | |
| T48.2 | « Vos serveurs » : la liste s'affiche ; un clic ouvre le serveur, sans les onglets du haut ; la maison, à gauche de la loupe, ramène à l'accueil. | |
| T48.3 | Serveur hors ligne : il s'ouvre sur son état, avec la maison dans la barre du haut. | |
| T48.4 | Rejoindre un vocal : la barre d'appel apparaît ; elle reste sur l'accueil, « Vos serveurs », un autre serveur et un salon textuel, avec « salon / serveur » ; elle disparaît dans les réglages. | |
| T48.5 | Clic sur « salon / serveur » : retour au salon vocal. | |
| T48.6 | Volume des voix à 50 % puis 0 % : les voix baissent puis se taisent ; valeur gardée après relance. | |
| T48.7 | Micro, casque, « Partager », « Arrêter » et « Quitter » dans la barre ; micro inactif quand un admin l'a coupé. | |
| T48.8 | Fenêtre très étroite en vocal, avec un partage en erreur : « Quitter » reste visible. | |
| T48.9 | La barre d'appel ne cache ni la zone d'écriture ni une fenêtre bloquante. | |
| T48.10 | Client en anglais : nouveaux textes traduits. | |
| T48.11 | Écran sans serveur : phrase et bouton « Ajouter un serveur ». | |

### T49 — accueil

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T49.1 | Quitter le client, le relancer : « Depuis votre dernier passage · aujourd'hui, 21 h 40 » donne l'heure de la fermeture. Premier lancement : pas de phrase. | |
| T49.2 | Accueil ordinaire comparé à `Main` et `MainSombre` : bonjour, cinq chiffres, cartes, « On parle de vous », avec des noms longs. | |
| T49.3 | Accueil calme comparé à `Calme` et `CalmeSombre` : cartes « En direct », avatars, pastilles. | |
| T49.4 | « Rejoindre » sur une carte et « Rejoindre l'appel » sur l'accueil calme : on entre dans le salon ; aucun salon textuel ne perd ses non-lus. | |
| T49.5 | Une mention reçue en direct : entrée avec auteur, heure et texte sur deux lignes ; le clic ouvre le salon et l'entrée disparaît ; les non-lus des autres salons restent. | |
| T49.6 | Plus de trois salons avec mention : « Voir les n autres mentions ». | |
| T49.7 | Passage du calme à l'ordinaire : 11e non-lu ou première mention. | |
| T49.8 | Un serveur hors ligne : absent des chiffres. | |
| T49.9 | Accueil en anglais : phrases, pluriels, heure « 9:40 PM ». | |
| T49.10 | Écran sans serveur : « Bienvenue. » et « Ajouter un serveur ». | |

### T50 — Vos serveurs

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T50.1 | Onglet comparé à `Serveurs` et `ServeursSombre` : sections, cartes, phrase de résumé, fenêtre étroite. | |
| T50.2 | Étoile : le serveur apparaît dans « Favoris » et reste dans son dossier ; gardé après relance. | |
| T50.3 | « Nouveau dossier » : champ en saisie avec le focus ; Entrée valide, Échap abandonne, nom vide ou trop long refusé avec son message. | |
| T50.4 | Menu « … » d'un dossier vide puis plein : il passe au-dessus des cartes et des dossiers suivants ; un clic dans le menu n'ouvre pas la carte dessous ; couleur. Renommer et supprimer : T253.1 et T253.3 de la V1.15. | |
| T50.5 | Glisser une carte vers un dossier, vers « Sans dossier », vers la zone qui crée un dossier ; la carte glissée ne s'éclaire pas sur elle-même. | |
| T50.6 | Ordre manuel : déposer une carte sur une autre la place avant ; l'ordre est gardé après relance. | |
| T50.7 | Tris « Activité », « Nom », « Ordre manuel » ; serveur hors ligne en dernier. | |
| T50.8 | Replier un dossier, relancer : il reste replié. | |
| T50.9 | Renommage en cours, changer d'onglet puis revenir : le champ est fermé. | |
| T50.10 | Abîmer `library.json` à la main, relancer : rangement vide, `library.json.bak` présent. | |
| T50.11 | Depuis l'accueil, « Voir tous vos serveurs » ouvre l'onglet ; menu du serveur (« Retirer ») toujours au-dessus des salons. | |

### T51 — dans un serveur

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T51.1 | Serveur en appel comparé à `Appel` et `AppelSombre` : panneau des salons, vue d'appel, colonne des membres, barre d'appel. | |
| T51.2 | Vue d'appel à deux machines : anneau corail sur celui qui parle ; pictogramme et état pour un micro coupé, un casque coupé, « Coupé par un admin », « Partage son écran ». | |
| T51.3 | Cliquer un salon textuel pendant l'appel : son chat s'ouvre, l'appel continue, la barre d'appel nomme le salon ; cliquer le salon vocal ramène la vue d'appel. | |
| T51.4 | Bouton du chat du salon vocal depuis la vue d'appel, puis retour par le salon vocal et par la barre d'appel. | |
| T51.5 | Quitter le vocal depuis la vue d'appel après des messages reçus dans son chat : le chat s'affiche et n'a plus de non-lus. | |
| T51.6 | Être déplacé par un admin pendant la vue d'appel : la vue d'appel montre le nouveau salon. | |
| T51.7 | Colonne des membres : « En ligne · n », « En vocal · {salon} », clic sur un membre pour sa fiche ; elle reste affichée pendant un partage regardé. | |
| T51.8 | Menu du serveur (F65) et fiche utilisateur (modération comprise) depuis la vue d'appel. | |
| T51.9 | Serveur avec catégories, salons hors catégorie et catégorie vide : rien ne manque. | |
| T51.10 | Fenêtre étroite : le centre reste utilisable. | |
| T51.11 | Hors appel, dans un serveur : micro et casque sont en bas du panneau des salons et y basculent ; en appel, ils n'y sont plus (barre d'appel), sur ce serveur comme sur un autre. | |

### T52 — partage dans la vue d'appel

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T52.1 | Regarder un partage : l'image est au centre de la vue d'appel, avatars en petit au-dessus, colonne des membres présente ; comparer à la maquette, en clair et en sombre. | |
| T52.2 | Redimensionner la fenêtre, faire défiler les petits avatars : l'image suit sa place, sans traîner ni déborder. | |
| T52.3 | Partage animé regardé pendant une minute : fenêtre fluide, processeur du client comparé à la V1.3 (panneau de droite). | |
| T52.4 | Menu du serveur et infobulles par-dessus l'image, sur macOS et Windows. | |
| T52.5 | Ouvrir une fiche depuis un petit avatar, les réglages, une fenêtre bloquante : la place de l'image est vide, l'image revient à la fermeture. | |
| T52.6 | Ouvrir un chat, aller à l'accueil : le son du partage continue, la barre d'appel dit « Vous regardez le partage de … » ; « Revenir à l'appel » remontre l'image tout de suite. | |
| T52.7 | Vue d'appel → « Ouvrir dans une fenêtre » → plein écran → Échap → « Ramener » ; puis « Ramener » depuis l'accueil et depuis un chat : la vue d'appel revient avec l'image. | |
| T52.8 | Fermer la fenêtre à part par le système : le partage revient dans la vue d'appel. | |
| T52.9 | Celui qui partage arrête ou quitte ; être déplacé par un admin ; quitter le vocal : les avatars reviennent en grand. | |
| T52.10 | Windows : pas de clignotement gênant quand l'image revient. | |
| T52.11 | Fenêtre très basse ou très étroite pendant un partage. | |

### Retours de la séance (09/12/2026)

Écarts relevés par Bastien en lançant le client `0.4.0-beta.1`, comparés aux maquettes de `docs/design/v1.4/`. Corrigés par T54, et R7 par T55 ([v1.4/history.md](history.md)) ; chacun est à revoir à l'écran.

- **R1 — Barre d'appel** : son bas descend sous celui des deux colonnes (salons, membres). Dans la maquette, il est aligné sur elles. Revu après T54 :
- **R2 — Accueil, en haut à droite** : l'engrenage est un petit « ⚙ » en pastille ; la maquette (`Main`) montre un bouton carré de 44 px (coins arrondis, bordure légère, icône dessinée de 18 px), suivi de l'avatar de l'utilisateur avec sa pastille verte. Ajouter l'avatar, sans action pour l'instant (édition du profil plus tard). La cloche des notifications reste absente. Revu après T54 :
- **R3 — Vue d'appel, en haut à droite** : le bouton du chat est trop petit (même défaut que R2) ; ajouter à côté le bouton « Plus d'options » (trois points), sans action pour l'instant. « Inviter dans le serveur » reste absent. Revu après T54 :
- **R4 — « Retirer »** : le lien souligné à côté du nom du serveur n'est pas dans la maquette. Il passe dans le menu ouvert par un clic sur le nom du serveur ; « Retirer ce serveur » de l'écran hors ligne ne change pas. Revu après T54 :
- **R5 — Micro coupé** : l'icône d'un micro coupé par l'utilisateur est grise ; la maquette la veut corail (`#F08A68` en sombre, `#B23A17` en clair), dans la colonne des salons comme sur le gros avatar de la vue d'appel. Même couleur pour le casque coupé. Le rouge d'un micro coupé par un admin ne change pas. Revu après T54 :
- **R6 — Curseurs** : le volume des voix est une rangée de 10 pastilles avec − et + ; la maquette montre une barre continue avec une poignée qu'on fait glisser. Tous les curseurs du client passent à ce modèle. Revu après T54 :
- **R7 — Chat d'un salon vocal** : depuis l'appel, « chat » ouvre le chat du salon et on ne peut plus revenir à l'appel : l'en-tête n'a aucun bouton. Le seul chemin est le texte « Salon vocal / Mon serveur » de la barre d'appel, tronqué et sans rien qui montre qu'on peut cliquer. Ajouter dans l'en-tête de ce chat un bouton « Revenir à l'appel », visible seulement quand on est dans ce salon (même action que le texte de la barre, `Intent::OpenCall`). Corrigé par T55 ([v1.4/history.md](history.md)) : le bouton porte l'icône et le texte, sur fond teinté. Revu après T55 :

À regarder en plus après T54 (non vérifié à l'écran par l'agent) : la barre d'appel à la plus petite taille de fenêtre (860 × 600), dans un serveur, sur l'accueil et sur « Vos serveurs », avec et sans partage en cours ; un glisser de curseur en thème sombre ; les infobulles de l'avatar et de « Plus d'options » ; le curseur de volume dans la fenêtre du partage.

À regarder en plus après T55 (non vérifié à l'écran par l'agent) : le bouton « Revenir à l'appel » en thème sombre ; l'en-tête du chat à 860 points de large (la note « Chat du canal vocal » doit céder avant le nom du salon, le bouton garde sa taille) ; le survol du bouton.

Mis de côté : le nombre total de membres sous le nom du serveur (« 12 en ligne · 41 membres ») demande un changement de protocole ; noté dans [IDEAS.md](../IDEAS.md).

### Choix à valider (V1.4)

Décisions marquées « à valider par Bastien » dans [v1.4/decisions.md](decisions.md), section « V1.4 — choix du cadrage ». Répondre « gardé » ou « à changer » pour chacune. Rien n'est validé.

- **Cadrage** — Retirés de la maquette : recherche, notifications, « Créer un serveur », « Inviter », « Plus d'options », aperçu du dernier message, nombre total de membres, durée d'un vocal, capacité d'un salon, description d'un salon, latence. Réponse :
- **Cadrage** — Les membres hors ligne ne sont pas affichés (F183) : le protocole ne les donne pas. Réponse :
- **Cadrage** — Panneaux translucides sans flou d'arrière-plan (GPUI n'en a pas). Réponse :
- **Cadrage** — Accueil calme : aucune mention et 10 non-lus au plus. Réponse :
- **Cadrage** — Pseudo du bonjour : celui du premier serveur de la liste. Réponse :
- **Cadrage** — Dernière visite écrite au lancement et à la fermeture. Réponse :
- **Cadrage** — « On parle de vous » : une entrée par salon, texte montré seulement pour une mention reçue depuis le lancement. Réponse :
- **Cadrage** — Cinq chiffres sur l'accueil (mentions personnelles et `@tous` à part). Réponse :
- **Cadrage** — Le panneau des salons garde les catégories du serveur. Réponse :
- **Cadrage** — Barre d'appel visible sur tous les écrans en vocal. Réponse :
- **Cadrage** — Volume de la barre : « volume des voix », 0 à 100 %, multiplié par le volume de chacun. Réponse :
- **Cadrage** — « Thème » et « Langue » dans un onglet « Apparence ». Réponse :
- **Cadrage** — Tri « Activité » : mentions puis non-lus, pas la date du dernier message. Réponse :
- **Cadrage** — Un favori reste aussi dans son dossier ; supprimer un dossier ne demande pas de confirmation. Réponse :
- **Cadrage** — Catalogues en types Rust : une clé manquante empêche de compiler. Réponse :
- **Cadrage** — Journaux et `resume.txt` restent en français. Réponse :
- **T44** — Un message gardé (bandeau, erreurs des panneaux) suit la langue affichée ; les erreurs du formulaire d'ajout d'un serveur et de la lecture des journaux restent dans la langue du moment. Réponse :
- **T44** — La langue du système est lue une fois au lancement : en changer demande de relancer le client. Réponse :
- **T44** — Heures : « 27/11/2026 21:40 » en français, « 11/27/2026 9:40 PM » en anglais, quelle que soit la région. Réponse :
- **T44** — Le détail brut d'une erreur du système, d'un fichier ou d'un codec est repris tel quel dans la phrase traduite. Réponse :
- **T44** — Un `interface.json` illisible donne les valeurs par défaut, sans bandeau. Réponse :
- **T44** — « Français » et « English » s'écrivent dans leur langue. Réponse :
- **T46** — Icône Windows sur la grille macOS (tuile avec marge), liseré léger autour de la tuile. Réponse :
- **T45** — Anglais : « Valider » → « Save », « fiche » → « User profile », « Ramener » → « Dock back », « Mentions @tous » → « @tous mentions », durées en `m`, `h`, `d`. Réponse :
- **T47** — Couleurs ajoutées hors maquette : danger, attente, voile, survol, sélection, texte sur la vidéo. Réponse :
- **T47** — La bascule devient un interrupteur ; onglets d'administration en barre, ceux des réglages en colonne. Réponse :
- **T47** — Page des réglages et fenêtres du partage sur fond uni : le fond à taches n'existe que dans la fenêtre principale. Réponse :
- **T47** — Colonne des canaux à 248 pixels. Réponse :
- **T47** — Initiales sans emoji (tuile vide pour un nom tout en emoji), « ß » devient « S ». Réponse :
- **T47** — Blanc sur l'accent corail gardé malgré un contraste de 3,77. Réponse :
- **T47** — Si le moteur ne démarre pas, le client sort avec le code 1 après avoir écrit l'erreur. Réponse :
- **T47** — Graisse 700 de Geist non embarquée (400, 500 et 600 seulement). Réponse :
- **T47** — Titre en deux tons sur l'écran sans serveur et l'écran hors ligne. Réponse :
- **T48** — Barre d'appel sous la partie principale et non par-dessus ; absente des réglages. Réponse :
- **T48** — Hors vocal, micro et casque ne sont plus sur l'accueil ni sur « Vos serveurs ». Réponse :
- **T48** — « Volume des voix » plutôt que « Volume du salon », par pas de 10 %. Réponse :
- **T48** — « Ajoutez un serveur pour commencer. » remplace la phrase qui parlait de la barre de gauche ; « Quitter » remplace « Raccrocher ». Réponse :
- **T48** — « Réglages » en engrenage avec bulle ; « disvoice » en minuscules dans la barre du haut. Réponse :
- **T49** — Textes de l'accueil repris de la maquette (« Bienvenue. », « messages non lus », « mentions de votre nom », « Tout est lu. »…), à la place de ceux de la V1.3. Réponse :
- **T49** — Nom du jour de 2 à 6 jours, date à partir de 7 jours ; jour compté par rapport au lancement. Réponse :
- **T49** — « Voir les n autres mentions » compte des salons ; texte d'une mention perdu après une reconnexion. Réponse :
- **T49** — « Salons qui parlent » = salons vocaux occupés. Réponse :
- **T49** — Jusqu'à 4 personnes tous les noms, au-delà 3 noms et « et n autres ». Réponse :
- **T49** — Pas de bandeau si la date du dernier passage ne s'écrit pas. Réponse :
- **T50** — Tri en onglets ; « Sans dossier » toujours affiché ; « Favoris » n'est pas une cible de dépôt. Réponse :
- **T50** — Hors ordre manuel, déposer sur une carte range dans sa section sans changer l'ordre. Réponse :
- **T50** — Renommage clos quand on quitte le champ : validé si le nom convient, abandonné sinon. Réponse :
- **T50** — `library.json` illisible : rangement vide, copie `.bak`, pas de bandeau. Réponse :
- **T50** — Deux dossiers peuvent porter le même nom ; couleur d'un nouveau dossier prise à tour de rôle. Réponse :
- **T51** — État sous un avatar, un seul : admin, casque, micro, partage, parle, vous, écoute. Réponse :
- **T51** — Le chat du salon vocal n'est pas marqué lu tant que la vue d'appel le cache. Réponse :
- **T51** — Participants listés sous chaque salon vocal ; pas de nombre sur un salon vocal vide. Réponse :
- **T52** — La place de l'image reste vide sous une fenêtre, les réglages ou une fiche. Réponse :
- **T52** — « Regarder » et « Ramener » ramènent la vue d'appel à l'écran, même depuis l'accueil ou un chat. Réponse :
- **T52** — Hors de la vue d'appel, le partage continue sans image et reste décodé. Réponse :
- **T52** — La colonne des membres reste pendant un partage. Réponse :
