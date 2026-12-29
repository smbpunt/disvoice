# Disvoice V1.12 — Essais à la main

Partie V1.12 de [MANUAL-TESTS.md](../MANUAL-TESTS.md), mise en ordre de séance par la recette T183 ([acceptance.md](acceptance.md)). Première séance sous Windows le 26/12/2026, sur les gestes de base ([résultats](#séance-du-26122026-windows-à-deux)). Les numéros sont ceux de la tâche qui a demandé l'essai ; ceux de la V1.2 et de la V1.6 qui dépendent du nouveau lanceur ou du plein écran sont repris ici.

## Séance du 26/12/2026 (Windows, à deux)

Client `0.13.0-beta.2`, en suivant une liste de questions simples et non les essais un par un : un essai cité ici n'est fait que pour ce qui est écrit.

### Corrigé par T228 (relevé le 26/12/2026)

Codé et testé, pas encore réessayé par Bastien : essais T228.1 à T228.9 dans [v1.14/manual-tests.md](../v1.14/manual-tests.md).

- [x] **Le partage continue quand la fenêtre partagée est fermée** (T30.3) — Windows : vu avec VLC, absent ensuite du Gestionnaire des tâches, et avec le Bloc-notes. Attendu par Bastien : une application ou un jeu qui se ferme arrête le partage pour tout le monde, partageur compris, avec un son qui le dit. Relevé dans le code : l'arrêt dépend du seul signal `Closed` de Windows (`crates/platform/src/share/windows/capture/session.rs`), qui n'a pas d'effet ici ; cause non prouvée. Piste : vérifier aussi, chaque seconde environ, que la fenêtre existe et n'est pas cachée ; une fenêtre réduite ne doit rien arrêter. **Le son est un ajout** : aujourd'hui, seul un arrêt par un admin en joue un (F136).
- [x] **« Changer de source ou de qualité » ne montre pas la liste des applications** — il faut passer sur « Écrans », puis revenir sur « Applications ». Relevé dans le code : le lanceur s'ouvre à l'étape des réglages, comme le veut F458, où seul « Retour » mène à la liste, et un clic sur l'onglet déjà ouvert ne fait rien (`show_tab`, `crates/client-core/src/app/model/launcher_actions.rs`). F458 est à revoir : la liste doit se voir sans ce détour.
- [x] **Message d'erreur au changement de canal pendant un partage** — chez le partageur : « Arrêt du partage impossible : Introuvable (supprimé entre-temps ?) ». Le partage s'arrête bien. Relevé dans le code, non reproduit : le client demande l'arrêt d'un partage que le serveur a déjà arrêté. Piste : ignorer cette réponse, comme `webcam_stop_failed` le fait pour la webcam (`share_failed`, `crates/client-core/src/app/model/share_events.rs`).

### Bon

- **Lanceur** : bouton et fenêtre faciles à comprendre, écrans et applications en vignettes, grand aperçu.
- **Partage** : image nette et fluide, son bon ; avec une application partagée, seul son son passe (T30.6, partie fenêtre) ; changer de source sans que l'autre ait à recliquer ; arrêt partout avec le bouton.
- **Mon partage** : visible dans l'appel, masquable ; je vois qui regarde.
- **Regarder** : image et son bons ; plein écran, fenêtre à part, plein écran de la fenêtre à part, et retour (T175.1, T87.6). Mon partage et celui de l'autre s'affichent ensemble.
- **Webcam** : éteinte tant qu'on n'a pas cliqué dessus, miroir pour moi seul (T179.2), visible sans clic chez l'autre (T179.1), son à l'allumage ; bulle sur le partage, déplacée, masquée, remise (T179.12, T179.14) ; éteinte au changement de canal, chez le spectateur aussi ; en grand puis retour en un clic (T179.9) ; éteinte par un admin, la personne est prévenue et peut la rallumer (T179.17).
- **Écran et webcam ensemble** : arrêter l'un laisse l'autre (T176.7).
- **Partage d'un jeu** : aucune perte ressentie dans le jeu (T30.5, sans mesure).

### À améliorer plus tard

- **Fluidité d'un jeu chez le spectateur** : petits sauts d'image quand ça bouge. Acceptable aujourd'hui pour Bastien, pas à corriger maintenant ; ajouté à la [feuille de route](../ROADMAP.md). Essayé en 30 et 60 images par seconde, en 720p et en définition plus haute : aucun changement, donc sans doute pas une question de réglage. Cause inconnue, rien de mesuré.

Aucun plantage pendant la séance, vocal et chat comme avant. Consommation non regardée.

### Pas encore essayé

- **Écho** pendant un partage avec le son.
- **« Tout regarder »** (T175.11) : demande deux autres partageurs, donc un troisième client.

## Préparation

- **Client et serveur en `0.12.0-beta.1`** (protocole 12). macOS : `scripts/bundle-macos.sh`. Windows : artefact `client-windows` du workflow « Release ».
- **Mac** sous macOS 14.4 ou plus, si possible 15.2, avec un second écran ; **PC** sous Windows 11 avec un second écran.
- **Caméras** : celle du Mac, une webcam USB, OBS Virtual Camera, un iPhone.
- **À trois** : un troisième poste, dont un en Wi-Fi faible ou bridé (Network Link Conditioner sur Mac, clumsy sous Windows).
- Un compte admin et un compte membre sur le même serveur.

À faire en premier, s'il faut choisir : T169.1, T174.1, T174.12, T176.4, T175.4, T177.3, T184.1.

## 1. macOS, seul

Depuis le `.app`. Un second client sur le même Mac (`--data-dir`) sert à regarder.

### Lanceur

- **T174.2** (macOS) — Ouvrir l'application et la liste sans rien choisir : aucune question, voyant éteint.
- **T169.1** — Mac signé, « Partager » : le sélecteur s'ouvre, sans les fenêtres de Disvoice ni demande « Enregistrement de l'écran ». Annuler ne change rien.
- **T29.1** — « Partager » > « Écrans » > « Choisir » : le sélecteur du système s'ouvre ; recommencer avec une fenêtre, puis annuler à chaque étape : rien ne part, aucune erreur. (V1.2, à faire dans le lanceur.)
- **T176.1** (macOS) — « Partager » > « Écrans » > « Choisir », prendre un écran : il apparaît dans l'aperçu, rien chez les autres avant « Partager ». Refaire avec « Applications ».
- **T176.2** (macOS) — Annuler le sélecteur ; le rouvrir, fermer le lanceur, puis choisir : l'aperçu ne change pas, aucune capture après la fermeture.
- **T176.8** (macOS et Windows) — Changer définition et rythme : l'aperçu suit, le choix est retrouvé au lancement suivant.
- **T182.3** (macOS, Windows 10 et 11) — Suivre les chemins du README vers l'accès à la caméra.

### Caméra

- **T174.4** (macOS) — Lire la question de macOS : elle dit à quoi sert la caméra.
- **T174.5** (macOS) — Fermer le lanceur pendant la question, puis accepter : le voyant ne s'allume pas.
- **T174.3** (macOS) — Refuser l'accès au premier choix : message, réglages ouverts sur « Caméra » ; accès rendu, la caméra s'ouvre.
- **T176.3** (macOS) — Premier clic sur une caméra : l'autorisation n'est demandée qu'à ce moment, « Enregistrement de l'écran » jamais ; après un refus, le bouton ouvre la bonne page (avec T174.3).
- **T174.1** (macOS) — Choisir la caméra puis annuler ; recommencer, partager, arrêter ; recommencer, quitter le salon : voyant allumé au choix, éteint à chaque fin.
- **T186.1** — Choisir une caméra, la partager, l'arrêter, fermer l'application : le voyant ne s'allume qu'au choix et s'éteint à chaque fin.
- **T186.2** — Passer de 720p à 1080p pendant l'envoi : l'image se fige un instant puis reprend ; si la caméra refuse, l'ancien réglage revient avec un message.
- **T174.6** (macOS) — Caméra déjà utilisée ailleurs : elle s'ouvre, ou le message « utilisée ailleurs » s'affiche.
- **T174.7** (macOS) — Débrancher une caméra USB en aperçu, puis en partage : arrêt net avec message, liste à jour, de retour une fois rebranchée.
- **T174.8** (macOS 14.4 ou plus) — Pouce levé, deux mains en cœur : aucun effet.
- **T174.10** (macOS) — OBS Virtual Camera, puis iPhone : image à l'endroit, non inversée, fluide.

### Partage

- **T169.2** — Mac 15.2 ou plus, fenêtre partagée : la fermer arrête le partage avec un message ; la réduire dans le Dock ne doit pas l'arrêter.
- **T29.6** — Redimensionner la fenêtre partagée, puis la fermer : rien ne plante, le partage s'arrête avec un avis. (V1.2)
- **T169.3** — Mac, écran partagé, toutes les fenêtres fermées : le partage continue.
- **T176.7** (macOS et Windows) — Écran et webcam partagés : « Gérer » arrête chacun sans toucher l'autre.
- **T178.4** (macOS et Windows) — Masquer puis remettre mon partage depuis la liste des canaux : il revient, sans son ; rien ne change chez les autres.
- **T171.1** — Partager sans spectateur : envoi réseau proche de zéro (environ 85 kbit/s). Un ami clique « Regarder » : image et son aussitôt. Il arrête : l'envoi retombe en 2 à 3 s.
- **T171.5** — Partager une fenêtre immobile, puis faire arriver un spectateur : l'image s'affiche vite.
- **T173.1** (macOS) — Regarder un partage qui bouge vite, à 60 images par seconde : image fluide, sans déchirure ni retour d'une ancienne image (avec T165.12).
- **T173.2** (macOS) — Le même avec `DISVOICE_VIDEO_IMAGE=1` : même image.

### Appel, fenêtres et plein écran

- **T175.1** — Un partage : regarder, fenêtre à part, plein écran, Échap, « Ramener » : l'image suit, à un seul endroit à la fois.
- **T87.8** — Plein écran d'un partage regardé, Échap en sort. (V1.6)
- **T175.5** — Cliquer une vignette, puis une autre, puis la grande : en grand, échange, retour à la grille.
- **T175.6** — Survoler une petite vignette, lire les infobulles, régler le volume en sortant de la vignette : la barre reste jusqu'au relâchement, seul ce partage change.
- **T175.7** — Tab, Entrée, Échap dans l'appel : cadre visible, chaque bouton atteignable.
- **T175.9** — Fenêtre à sa taille minimale avec trois partages : rien ne se chevauche.
- **T177.1** (macOS et Windows, deux écrans) — Le plein écran s'ouvre sur l'écran de sa vidéo ; Disvoice, visible à côté, ne coupe rien.
- **T177.3** (macOS et Windows) — Plein écran sur l'écran de Disvoice : les autres vidéos se coupent, les voix restent ; à la fermeture, le son d'avant revient.
- **T183.3** — Fermer un plein écran qui cachait un partage : l'image revient en moins d'une seconde, avec son son.
- **T177.4** (macOS et Windows) — Revenir à Disvoice sans quitter le plein écran (Dock, Alt+Tab) : tout reprend.
- **T177.5** (macOS) — Sortir par le bouton vert : la vidéo retourne à sa place, l'animation est propre.
- **T177.6** (macOS, deux écrans) — « Les écrans disposent de Spaces distincts » désactivé : le plein écran coupe ce qu'il cache sur les deux écrans.
- **T177.7** (macOS et Windows) — Fenêtre réduite, Cmd+H, zone de notification : partages en version légère, avec le son.
- **T177.9** (macOS et Windows) — Verrouillage et veille pendant un plein écran : rien de caché ne se remet à parler.
- **T177.10** (macOS et Windows) — Plusieurs fenêtres à part : décalées ; place retrouvée par genre après redémarrage.
- **T177.11** (macOS et Windows) — Une autre application par-dessus Disvoice ne coupe rien.

### Écran allumé (délai de veille réglé au plus court)

- **T187.1** (macOS et Windows) — Regarder un partage dans l'appel, dans une fenêtre à part, en plein écran, sans toucher à rien : l'écran reste allumé. `pmset -g assertions` ou `powercfg /requests` montre une seule ligne « Disvoice: watching a screen share ».
- **T187.2** (macOS et Windows) — Ouvrir un chat, réduire ou cacher la fenêtre, arrêter de regarder, quitter le canal, quitter Disvoice : la ligne disparaît, l'écran se met en veille.
- **T187.3** (macOS et Windows) — Seulement des webcams, ou mon propre partage : l'écran se met en veille.
- **T187.4** (macOS et Windows) — Verrouiller la session avec un partage affiché : noter si l'écran s'éteint.
- **T187.5** (macOS et Windows) — Petite webcam mise en plein écran : texte d'attente jusqu'à la première image.

### Menus et réglages d'admin

- **T167.1** — Menu déroulant ouvert près du bas de la fenêtre : la liste reste entière dans la fenêtre.
- **T167.2** — Longue liste dans une petite fenêtre, à la molette puis aux flèches : elle défile, la valeur surlignée reste visible aux flèches.
- **T167.3** — Cliquer dans un champ, ouvrir un menu, Échap, puis taper : le texte va dans ce champ, le panneau reste ouvert.
- **T167.4** — Menu ouvert, cliquer sur son bouton, puis sur un autre bouton : le premier clic ferme seulement.
- **T180.1** (macOS et Windows) — Administration, « Serveur », fenêtre petite puis grande, en français et en anglais : les six menus passent à la ligne sans déborder, une liste ouverte en bas reste entière.
- **T180.2** — « Canaux » : le menu « Webcams » s'aligne avec les autres réglages ; rien sur un canal texte.
- **T180.3** — Menu ouvert, écrire `share_max_bitrate_kbps = 7300` dans le fichier : « 7300 kbit/s » s'affiche seul ; changer le nombre de webcams : le fichier garde 7300.
- **T181.1** (macOS et Windows) — Admin, « Canaux », fenêtre à la taille minimale, catégorie au nom très long : les menus passent à la ligne, le nom est coupé par « … », rien ne sort de la carte.
- **T181.2** — Ouvrir un menu sur le dernier canal d'une longue liste, faire défiler : la liste reste dans la fenêtre, se ferme au clic dehors ou avec Échap.
- **T181.3** — Changer la catégorie d'un canal : il passe en dernier dans la catégorie choisie.
- **T172.2** — `webcams_per_channel = 17` : le journal donne la ligne et « de 1 à 16 », rien ne change.
- **T172.3** — Premier démarrage sur un dossier vide avec un fichier déjà rempli : tous les réglages sont ceux du fichier, y compris après un redémarrage.

## 2. Windows, seul

Puis refaire, de la partie 1, les essais marqués « macOS et Windows ».

### Lanceur et vignettes

- **T30.1** — « Partager » : les écrans, le principal en premier, puis les applications ; ni Disvoice, ni fenêtre cachée, ni fenêtre réduite, ni le bureau. (V1.2 ; les fenêtres réduites ne sont plus dans la liste depuis la V1.12.)
- **T176.5** (Windows) — Vignettes rafraîchies toutes les 3 secondes, sans fenêtre réduite ni de Disvoice ; fermer la fenêtre choisie : l'aperçu le dit, « Partager » est inactif.
- **T169.4** — Windows : vignettes justes (Chrome, jeu, ancienne application), sans bordure jaune. Noter si la bordure apparaît sur la source choisie.
- **T169.5** — Windows à 150 %, ancienne application : vignette entière, sans bande noire.
- **T169.6** — Windows, application figée plus de 5 s : les autres vignettes continuent, pas de doublon « (Ne répond pas) ». Noter si la fenêtre figée reste dans la liste.
- **T169.7** — Windows, deux captures ouvertes ensemble : les deux images avancent.

### Partage

- **T30.2** — Partager un écran : curseur visible, 1080p à 30 images par seconde, pas de bordure jaune ; un écran 4K est réduit sans déformation. (V1.2)
- **T30.3** — Partager une fenêtre, la redimensionner, la réduire, la fermer : l'image suit, le partage s'arrête proprement. (V1.2)
- **T30.4** — `disvoice.log`, ligne « encodeur H.264 ouvert » : relever `hardware=true` ou `false`, le processeur et la carte graphique. (V1.2)
- **T30.5** — Partage 1080p pendant 1 min : processeur de `disvoice.exe` sous 10 % ; un jeu perd au plus 10 % d'images par seconde. (V1.2)
- **T30.6** — Son d'une fenêtre : seul celui de cette application passe. Son d'un écran : tout sauf la voix des participants. (V1.2)

### Caméra

- **T174.12** (Windows) — Le même tour que T174.1 : voyant éteint tant qu'on n'a pas choisi, puis à chaque fin.
- **T174.13** (Windows) — Couper l'accès dans Paramètres > Confidentialité > Caméra : message, bouton qui ouvre cette page ; accès rendu, la caméra s'ouvre.
- **T174.14** (Windows) — Caméra prise par l'application Caméra ou Teams, et l'inverse : message ou image normale, aucun plantage.
- **T176.6** (Windows) — Caméra prise ailleurs, puis accès coupé : deux messages différents, bouton des réglages pour le second seulement.
- **T174.15** (Windows) — Débrancher en aperçu, puis en partage, rebrancher sur le même port : arrêt en quelques secondes, caméra de nouveau proposée.
- **T174.16** (Windows) — Fermer le lanceur juste après le choix, plusieurs fois vite : voyant éteint, aucun plantage.
- **T174.17** (Windows) — Webcam USB en 480p, 720p et 1080p : fluide, non déformée, non inversée, teintes proches de l'application Caméra.
- **T174.20** (Windows) — Caméra virtuelle d'OBS : noter si elle apparaît.
- **T174.19** (Windows N, si disponible) — Disvoice démarre, sans caméra proposée.

### Plein écran

- **T87.6** — « Plein écran » depuis l'appel : le partage occupe tout l'écran, devant Disvoice ; Échap en sort. Si rien ne se passe, joindre les lignes « full-screen window » du journal. (V1.6)
- **T87.7** — « Plein écran » depuis la fenêtre à part posée sur un second écran : il se fait sur cet écran ; Échap et Alt+F4 ramènent au même endroit. (V1.6)
- **T177.8** (Windows) — Win+Maj+Flèche et bureaux virtuels : rien ne reste coupé à tort.

## 3. À deux

Un Mac et un PC, en réseau local puis par Internet.

### Partage

- **T166.1** — Deux clients et un serveur à jour : partager avec le son, regarder, passer à un second partage, arrêter de regarder, regarder de nouveau : image et son comme en V1.10.
- **T168.1** — Partager un écran avec son, le regarder depuis un autre poste, passer à un autre partage, revenir : image en moins d'une seconde, son compris.
- **T183.2** — Deux machines en réseau local. Partager une fenêtre où rien ne bouge ; l'autre clique « Regarder », cinq fois : image en moins d'une seconde.
- **T168.3** — Partager depuis Windows puis macOS vers un autre poste, en version pleine : l'image tient plusieurs minutes, sans « frame of … not relayed » répété dans le journal du serveur (niveau debug).
- **T173.4** (Windows) — Regarder un partage, changer, arrêter : comme avant.
- **T175.2** — Ouvrir un chat 10 secondes puis revenir : le son continue, l'image revient nette.
- **T175.8** — Ouvrir une carte de membre pendant l'appel : images retirées, son continu, retour à la fermeture.
- **T178.1** (macOS) — Partager une fenêtre que quelqu'un regarde, « Changer », prendre une autre qualité, « Partager » : pas de sélecteur, l'image change chez l'autre sans qu'il rouvre.
- **T178.2** (macOS et Windows) — « Changer », choisir une autre fenêtre, attendre : l'autre voit l'ancienne jusqu'à « Partager ».
- **T178.3** (macOS et Windows) — « Changer », choisir une fenêtre et la fermer juste avant « Partager » : l'ancien partage continue, un message le dit.
- **T178.6** (macOS et Windows) — Couper puis remettre le son du partage par « Changer » : l'image ne s'arrête pas, le son revient.
- **T171.4** — Changer de source puis de qualité pendant un partage, macOS et Windows : pas d'ancienne image, son continu.
- **T171.6** — Couper brièvement la liaison vidéo du partageur en gardant le vocal : le partage reprend seul.

### Webcam

- **T179.1** (macOS et Windows) — Entrer dans un canal où quelqu'un filme : sa webcam apparaît sans clic, la photo reste jusqu'à la première image.
- **T176.4** (macOS et Windows) — Se voir en miroir, un texte tenu en main lisible chez l'autre ; voyant éteint au changement d'onglet, à la fermeture et quand la fenêtre est cachée dans la zone de notification.
- **T179.2** (macOS et Windows) — Allumer sa webcam et lever la main droite : à droite chez moi, à l'endroit chez l'autre.
- **T174.9** (macOS) — Teintes d'une caméra USB vues par un autre membre, comparées à Photo Booth.
- **T174.11** (macOS et Windows) — Partager après quelques secondes d'aperçu : première image rapide, rien d'antérieur au clic.
- **T179.3** — Masquer une webcam, puis toutes, réafficher ; quitter le canal et revenir : tout est de nouveau visible.
- **T179.4** — Parler, couper le micro, prendre la voix prioritaire, webcam allumée : anneau à coins droits, simple puis double, pictogramme à côté du nom.
- **T179.8** — Seul avec sa webcam, réduire la fenêtre puis la rouvrir : l'image reprend.
- **T179.9** — Cliquer sur la webcam d'un autre, sans partage : en grand ; cliquer encore : retour à sa place.
- **T179.10** — Cliquer sur le nom sous une webcam : la carte s'ouvre.
- **T179.7** — Survoler une webcam : « Masquer » apparaît, son clic ne met pas en grand.
- **T179.11** — Webcam en fenêtre à part puis en plein écran ; Échap et « Ramener » : retour au bon endroit, aucun réglage de son.
- **T179.5** — Regarder un partage : webcams dans la rangée du haut, lisibles, sans décalage au défilement.
- **T179.12** — Regarder le partage de quelqu'un qui se filme : bulle en bas à droite ; la glisser au-delà des bords : elle reste dans l'image, la lâcher ne la met pas en grand.
- **T179.13** — Même partage en fenêtre à part puis en plein écran : bulle à la même place relative ; Échap marche encore après l'avoir déplacée.
- **T179.14** — Masquer la bulle puis « Afficher la webcam » : elle revient où elle était ; partage relancé : en bas à droite.
- **T179.15** — Bulle sur une petite tuile : boutons lisibles, « Masquer » présent.
- **T179.16** — Quelqu'un allume sa webcam : son joué une fois chez les autres, pas chez lui, différent de celui du partage ; rien à l'extinction.
- **T178.7** (macOS et Windows) — Changer de webcam pendant un partage d'écran : l'écran continue, la nouvelle webcam ne part qu'à « Partager ».
- **T186.3** — Couper le réseau pendant la webcam, puis le rétablir : si le serveur a été perdu, elle reste éteinte.

### Droits

- **T179.17** — Un admin éteint une webcam : la personne est prévenue et peut la rallumer.
- **T172.1** — Webcam allumée, mettre `webcam = "nobody"` sur le canal dans le fichier : elle s'éteint aussitôt, un partage en cours continue.
- **T180.4** — Webcam allumée, choisir « Personne » pour le canal : elle s'éteint, un partage en cours continue.

### Connexion lente

- **T171.2** — Partager en Fluide sur une ligne montante de 2 à 3 Mbit/s, en parlant, avec un spectateur : voix sans coupure, image moins nette ou plus lente.
- **T164.3** — Partage depuis une connexion à 3 à 6 Mbit/s montants : image pleine tout de suite, nette en moins de 6 s environ.
- **T184.3** — Parler pendant T184.2 : voix nettes dans les deux sens.

### Montée de version

- **T183.4** — Client `0.10` vers un serveur `0.12`, puis l'inverse : la connexion est refusée avec un message clair.

## 4. À trois ou plus

Au moins trois postes, dont deux qui partagent.

### Mosaïque

- **T175.4** (macOS et Windows) — Deux puis trois vrais partages : même taille, proportions gardées, image fluide.
- **T175.11** — « Tout regarder », puis « Ne plus regarder » un par un : un seul son au départ, aucun autre ne s'active seul.
- **T171.3** — Regarder un partage pendant qu'un autre démarre puis s'arrête dans le canal : aucune coupure.
- **T173.3** — Passer dix fois de suite d'un partage à un autre : jamais l'image ni le son du précédent sous le nouveau nom, aucun clic sonore.
- **T175.3** — Redimensionner une webcam autour de 640 pixels : pas d'aller-retour de qualité.
- **T177.2** (macOS et Windows, deux écrans) — Deux plein écran, un par écran : image et son des deux.
- **T179.6** — Fenêtre basse et étroite, beaucoup de participants : on défile jusqu'au premier et au dernier.
- **T182.1** (macOS et Windows) — Trois vrais partages regardés ensemble dans l'application : fluidité et processeur.
- **T183.1** — Trois partages et des webcams affichés 10 minutes, puis « Ne plus regarder » partout : noter la mémoire de Disvoice (Moniteur d'activité, Gestionnaire des tâches) au bout de 1, 5 et 10 minutes, puis à la fin. Elle peut monter les cinq premières minutes, plus ensuite.

### Qui regarde

- **T178.5** (à trois) — Partageur, admin et membre : le membre ne voit pas la liste des spectateurs ; l'admin rétrogradé ne la voit plus.
- **T179.18** — Admin, partage en fenêtre à part puis en plein écran : nombre et noms des spectateurs.

### Un spectateur lent parmi d'autres

- **T168.2** — Regarder un partage depuis un Wi-Fi faible pendant qu'un autre poste le regarde en filaire : le filaire reste fluide, l'autre peut se figer jusqu'à environ 2 s puis reprend.
- **T175.10** — Brider la connexion d'un spectateur : « Connexion lente » apparaît, puis disparaît.
- **T184.1** — Regarder un partage sur un vrai Wi-Fi faible (avec T168.2) : l'image passe en version légère sans se figer longtemps, les autres ne voient aucun changement.
- **T164.2** — Spectateur en Wi-Fi faible, 20 passages entre grille et grand : image en moins de 500 ms environ, jamais celle d'une autre personne.
- **T184.2** — Un partage et deux webcams, connexion bridée : les webcams baissent, puis le partage, puis les webcams se coupent ; le son du partage continue.
- **T184.4** — Enlever la limite : tout revient seul en qualité pleine, sans va-et-vient.

## 5. Mesures, si l'envie est là

Une commande à lancer, rien à regarder.

- **T182.2** (Windows) — `cargo test --release -p disvoice-platform --features share --test decode_load -- --ignored --nocapture`.
- **T165.4** — Windows, `display.exe --seconds 600`, puis `--light` : processeur sous 50 %, aucune image perdue en léger. Sinon, relancer avec moins de `--webcams` pour trouver le seuil.
- **T165.5** — Windows, `encoders.exe --seconds 300` : les quatre cadences tenues (60, 15, 30, 15).
- **T164.1** — Vrai serveur Linux, vraie carte réseau, pleine charge (`disvoice-cli loadtest`) depuis une autre machine : voix sans perte.

Les programmes de T165.4 et T165.5 sont sur la branche `proto/v1.12-t165` (artefact `proto-t165-windows` du workflow « Prototypes », gardé 30 jours).

## Essais du prototype remplacés

Ils se font maintenant dans le client.

| Prototype | Essai du client |
| --- | --- |
| T165.1 | T169.1 et T176.1 |
| T165.2 | T176.2 |
| T165.3 | T178.1 et T178.2 |
| T165.6 | T177.1 à T177.3 |
| T165.7 | T177.4 |
| T165.8 | T177.11 |
| T165.9 | T177.5, T177.8, T87.6 à T87.8 |
| T165.10 | T174.1 et T174.12 |
| T165.11 | T174.3, T174.6, T174.7, T174.13 à T174.15 |
| T165.12 | T173.1 |

## Choix à valider (V1.12)

Répondre « gardé » ou « à changer ». Les choix pris en route sont résumés, les plus visibles d'abord, dans [acceptance.md](acceptance.md#choix-pris-en-route-à-valider) ; le cadrage (C1 à C33) et le détail sont dans [decisions.md](decisions.md#v112--choix-de-cadrage).
