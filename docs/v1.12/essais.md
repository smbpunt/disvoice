# Disvoice V1.12 — Essais à la main

Partie V1.12 de [ESSAIS.md](../ESSAIS.md). Les essais sont ajoutés tâche par tâche, puis mis en ordre de séance par la recette T183 ; aucun n'est fait.

## Prototype système et affichage (T165)

Programmes de la branche `proto/v1.12-t165`. **Mac** : `git worktree add ../disvoice-t165 proto/v1.12-t165`, puis `crates/proto-t165/bundle.sh picker` (ou `fullscreen`, `camera`) affiche la commande à lancer ; les relevés vont dans `/tmp/<nom>.txt`. **Windows** : artefact `proto-t165-windows` du workflow « Prototypes », gardé 30 jours.

- **T165.1** — Sélecteur de macOS (`picker`), boutons 1 puis 2 : aperçu après le choix, aucune demande « Enregistrement de l'écran », ligne « absente (normal) ». Si la demande apparaît, s'arrêter : la décision de garder ce sélecteur repose dessus.
- **T165.2** — Partager (3), rouvrir le sélecteur, annuler : « rien ne change », le compteur d'images du partage continue.
- **T165.3** — Pendant un partage, choisir une autre source puis Partager : l'ancienne continue jusqu'au clic, trou de moins de 500 ms.
- **T165.4** — Windows, `display.exe --seconds 600`, puis `--light` : processeur sous 50 %, aucune image perdue en léger. Sinon, relancer avec moins de `--webcams` pour trouver le seuil.
- **T165.5** — Windows, `encoders.exe --seconds 300` : les quatre cadences tenues (60, 15, 30, 15).
- **T165.6** — Plein écran (`fullscreen`, Mac et PC à deux écrans), « Plein écran (nouvelle fenêtre) » depuis Vidéo A : fenêtres de cet écran « CACHÉE » en moins de 500 ms, celles de l'autre écran « visible ».
- **T165.7** — Revenir à Disvoice sans quitter le plein écran : « visible » en moins de 500 ms.
- **T165.8** — Recouvrir Disvoice avec une autre application : pas « CACHÉE ». Noter laquelle des deux règles a raison.
- **T165.9** — Bouton plein écran du système, puis changement d'écran : états justes. Refaire T87.6 à T87.8 avec le client.
- **T165.10** — Caméra (`camera`, Mac et PC), Ouvrir puis Fermer : première image en moins de 2 s, voyant éteint à la fermeture. Sur Mac, le premier clic pose la question d'accès : répondre, puis rouvrir.
- **T165.11** — Accès refusé, caméra déjà prise, caméra débranchée : message clair, « Réglages » ouvre la bonne page.
- **T165.12** — Mac, `target/release/display --seconds 60 --way ring` : aucune image déchirée ni mélangée.

## Prototype relais (T164), avec la version livrée

- **T164.1** — Vrai serveur Linux, vraie carte réseau, pleine charge (`disvoice-cli loadtest`) depuis une autre machine : voix sans perte.
- **T164.2** — Spectateur en Wi-Fi faible, 20 passages entre grille et grand : image en moins de 500 ms environ, jamais celle d'une autre personne.
- **T164.3** — Partage depuis une connexion à 3 à 6 Mbit/s montants : image pleine tout de suite, nette en moins de 6 s environ.

## Protocole et menus déroulants (T166, T167)

- **T166.1** — Deux clients et un serveur à jour : partager avec le son, regarder, passer à un second partage, arrêter de regarder, regarder de nouveau : image et son comme en V1.10.
- **T167.1** — Menu déroulant ouvert près du bas de la fenêtre : la liste reste entière dans la fenêtre.
- **T167.2** — Longue liste dans une petite fenêtre, à la molette puis aux flèches : elle défile, la valeur surlignée reste visible aux flèches.
- **T167.3** — Cliquer dans un champ, ouvrir un menu, Échap, puis taper : le texte va dans ce champ, le panneau reste ouvert.
- **T167.4** — Menu ouvert, cliquer sur son bouton, puis sur un autre bouton : le premier clic ferme seulement.

## Sources et vignettes (T169)

- **T169.1** — Mac signé, « Partager » : le sélecteur s'ouvre, sans les fenêtres de Disvoice ni demande « Enregistrement de l'écran ». Annuler ne change rien.
- **T169.2** — Mac 15.2 ou plus, fenêtre partagée : la fermer arrête le partage avec un message ; la réduire dans le Dock ne doit pas l'arrêter.
- **T169.3** — Mac, écran partagé, toutes les fenêtres fermées : le partage continue.
- **T169.4** — Windows, après T176 : vignettes justes (Chrome, jeu, ancienne application), sans bordure jaune. Noter si la bordure apparaît sur la source choisie.
- **T169.5** — Windows à 150 %, ancienne application : vignette entière, sans bande noire.
- **T169.6** — Windows, application figée plus de 5 s : les autres vignettes continuent, pas de doublon « (Ne répond pas) ». Noter si la fenêtre figée reste dans la liste.
- **T169.7** — Windows, deux captures ouvertes ensemble : les deux images avancent.

## Relais et envoi du partage (T168, T171)

- **T168.1** — Partager un écran avec son, le regarder depuis un autre poste, passer à un autre partage, revenir : image en moins d'une seconde, son compris.
- **T168.2** — Regarder un partage depuis un Wi-Fi faible pendant qu'un autre poste le regarde en filaire : le filaire reste fluide, l'autre peut se figer jusqu'à environ 2 s puis reprend (à refaire après T184).
- **T168.3** — Partager depuis Windows puis macOS vers un autre poste, en version pleine : l'image tient plusieurs minutes, sans « frame of … not relayed » répété dans le journal du serveur (niveau debug).
- **T171.1** — Partager sans spectateur : envoi réseau proche de zéro (environ 85 kbit/s). Un ami clique « Regarder » : image et son aussitôt. Il arrête : l'envoi retombe en 2 à 3 s.
- **T171.2** — Partager en Fluide sur une ligne montante de 2 à 3 Mbit/s, en parlant, avec un spectateur : voix sans coupure, image moins nette ou plus lente.
- **T171.3** — Regarder un partage pendant qu'un autre démarre puis s'arrête dans le canal : aucune coupure.
- **T171.4** — Changer de source puis de qualité pendant un partage (après T178), macOS et Windows : pas d'ancienne image, son continu.
- **T171.5** — Partager une fenêtre immobile, puis faire arriver un spectateur : l'image s'affiche vite.
- **T171.6** — Couper brièvement la liaison vidéo du partageur en gardant le vocal : le partage reprend seul.

- **T173.1** (macOS) — Regarder un partage qui bouge vite, à 60 images par seconde : image fluide, sans déchirure ni retour d'une ancienne image (avec T165.12).
- **T173.2** (macOS) — Le même avec `DISVOICE_VIDEO_IMAGE=1` : même image.
- **T173.3** — Passer dix fois de suite d'un partage à un autre : jamais l'image ni le son du précédent sous le nouveau nom, aucun clic sonore.
- **T173.4** (Windows) — Regarder un partage, changer, arrêter : comme avant.

- **T172.1** — Webcam allumée, mettre `webcam = "nobody"` sur le canal dans le fichier : elle s'éteint aussitôt, un partage en cours continue.
- **T172.2** — `webcams_per_channel = 17` : le journal donne la ligne et « de 1 à 16 », rien ne change.
- **T172.3** — Premier démarrage sur un dossier vide avec un fichier déjà rempli : tous les réglages sont ceux du fichier, y compris après un redémarrage.

- **T186.1** (après T176) — Choisir une caméra, la partager, l'arrêter, fermer l'application : le voyant ne s'allume qu'au choix et s'éteint à chaque fin.
- **T186.2** (après T176) — Passer de 720p à 1080p pendant l'envoi : l'image se fige un instant puis reprend ; si la caméra refuse, l'ancien réglage revient avec un message.
- **T186.3** (après T176) — Couper le réseau pendant la webcam, puis le rétablir : si le serveur a été perdu, elle reste éteinte.

- **T184.1** (après T175) — Regarder un partage sur un vrai Wi-Fi faible (avec T168.2) : l'image passe en version légère sans se figer longtemps, les autres ne voient aucun changement.
- **T184.2** (après T175) — Un partage et deux webcams, connexion bridée : les webcams baissent, puis le partage, puis les webcams se coupent ; le son du partage continue.
- **T184.3** — Parler pendant T184.2 : voix nettes dans les deux sens.
- **T184.4** — Enlever la limite : tout revient seul en qualité pleine, sans va-et-vient.

- **T175.1** — Un partage : regarder, fenêtre à part, plein écran, Échap, « Ramener » : l'image suit, à un seul endroit à la fois.
- **T175.2** — Ouvrir un chat 10 secondes puis revenir : le son continue, l'image revient nette.
- **T175.3** (après T179) — Redimensionner une webcam autour de 640 pixels : pas d'aller-retour de qualité.
- **T175.4** (macOS et Windows) — Deux puis trois vrais partages : même taille, proportions gardées, image fluide.
- **T175.5** — Cliquer une vignette, puis une autre, puis la grande : en grand, échange, retour à la grille.
- **T175.6** — Survoler une petite vignette, lire les infobulles, régler le volume en sortant de la vignette : la barre reste jusqu'au relâchement, seul ce partage change.
- **T175.7** — Tab, Entrée, Échap dans l'appel : cadre visible, chaque bouton atteignable.
- **T175.8** — Ouvrir une carte de membre pendant l'appel : images retirées, son continu, retour à la fermeture.
- **T175.9** — Fenêtre à sa taille minimale avec trois partages : rien ne se chevauche.
- **T175.10** — Brider la connexion d'un spectateur : « Connexion lente » apparaît, puis disparaît.
- **T175.11** — « Tout regarder », puis « Ne plus regarder » un par un : un seul son au départ, aucun autre ne s'active seul.

Tous après T176, sauf T174.2 et T174.4. macOS : depuis le `.app`.

- **T174.1** (macOS) — Choisir la caméra puis annuler ; recommencer, partager, arrêter ; recommencer, quitter le salon : voyant allumé au choix, éteint à chaque fin.
- **T174.2** (macOS) — Ouvrir l'application et la liste sans rien choisir : aucune question, voyant éteint.
- **T174.3** (macOS) — Refuser l'accès au premier choix : message, réglages ouverts sur « Caméra » ; accès rendu, la caméra s'ouvre.
- **T174.4** (macOS) — Lire la question de macOS : elle dit à quoi sert la caméra.
- **T174.5** (macOS) — Fermer le lanceur pendant la question, puis accepter : le voyant ne s'allume pas.
- **T174.6** (macOS) — Caméra déjà utilisée ailleurs : elle s'ouvre, ou le message « utilisée ailleurs » s'affiche.
- **T174.7** (macOS) — Débrancher une caméra USB en aperçu, puis en partage : arrêt net avec message, liste à jour, de retour une fois rebranchée.
- **T174.8** (macOS 14.4 ou plus) — Pouce levé, deux mains en cœur : aucun effet.
- **T174.9** (macOS) — Teintes d'une caméra USB vues par un autre membre, comparées à Photo Booth.
- **T174.10** (macOS) — OBS Virtual Camera, puis iPhone : image à l'endroit, non inversée, fluide.
- **T174.11** (macOS et Windows) — Partager après quelques secondes d'aperçu : première image rapide, rien d'antérieur au clic.
- **T174.12** (Windows) — Le même tour que T174.1 : voyant éteint tant qu'on n'a pas choisi, puis à chaque fin.
- **T174.13** (Windows) — Couper l'accès dans Paramètres > Confidentialité > Caméra : message, bouton qui ouvre cette page ; accès rendu, la caméra s'ouvre.
- **T174.14** (Windows) — Caméra prise par l'application Caméra ou Teams, et l'inverse : message ou image normale, aucun plantage.
- **T174.15** (Windows) — Débrancher en aperçu, puis en partage, rebrancher sur le même port : arrêt en quelques secondes, caméra de nouveau proposée.
- **T174.16** (Windows) — Fermer le lanceur juste après le choix, plusieurs fois vite : voyant éteint, aucun plantage.
- **T174.17** (Windows) — Webcam USB en 480p, 720p et 1080p : fluide, non déformée, non inversée, teintes proches de l'application Caméra.
- **T174.19** (Windows N, si disponible) — Disvoice démarre, sans caméra proposée.
- **T174.20** (Windows) — Caméra virtuelle d'OBS : noter si elle apparaît.

- **T176.1** (macOS) — « Partager » > « Écrans » > « Choisir », prendre un écran : il apparaît dans l'aperçu, rien chez les autres avant « Partager ». Refaire avec « Applications ».
- **T176.2** (macOS) — Annuler le sélecteur ; le rouvrir, fermer le lanceur, puis choisir : l'aperçu ne change pas, aucune capture après la fermeture.
- **T176.3** (macOS) — Premier clic sur une caméra : l'autorisation n'est demandée qu'à ce moment, « Enregistrement de l'écran » jamais ; après un refus, le bouton ouvre la bonne page (avec T174.3).
- **T176.4** (macOS et Windows) — Se voir en miroir, un texte tenu en main lisible chez l'autre ; voyant éteint au changement d'onglet, à la fermeture et quand la fenêtre est cachée dans la zone de notification.
- **T176.5** (Windows) — Vignettes rafraîchies toutes les 3 secondes, sans fenêtre réduite ni de Disvoice ; fermer la fenêtre choisie : l'aperçu le dit, « Partager » est inactif.
- **T176.6** (Windows) — Caméra prise ailleurs, puis accès coupé : deux messages différents, bouton des réglages pour le second seulement.
- **T176.7** (macOS et Windows) — Écran et webcam partagés : « Gérer » arrête chacun sans toucher l'autre.
- **T176.8** (macOS et Windows) — Changer définition et rythme : l'aperçu suit, le choix est retrouvé au lancement suivant.

- **T177.1** (macOS et Windows, deux écrans) — Le plein écran s'ouvre sur l'écran de sa vidéo ; Disvoice, visible à côté, ne coupe rien.
- **T177.2** (macOS et Windows, deux écrans) — Deux plein écran, un par écran : image et son des deux.
- **T177.3** (macOS et Windows) — Plein écran sur l'écran de Disvoice : les autres vidéos se coupent, les voix restent ; à la fermeture, le son d'avant revient.
- **T177.4** (macOS et Windows) — Revenir à Disvoice sans quitter le plein écran (Dock, Alt+Tab) : tout reprend.
- **T177.5** (macOS) — Sortir par le bouton vert : la vidéo retourne à sa place, l'animation est propre.
- **T177.6** (macOS, deux écrans) — « Les écrans disposent de Spaces distincts » désactivé : le plein écran coupe ce qu'il cache sur les deux écrans.
- **T177.7** (macOS et Windows) — Fenêtre réduite, Cmd+H, zone de notification : partages en version légère, avec le son.
- **T177.8** (Windows) — Win+Maj+Flèche et bureaux virtuels : rien ne reste coupé à tort.
- **T177.9** (macOS et Windows) — Verrouillage et veille pendant un plein écran : rien de caché ne se remet à parler.
- **T177.10** (macOS et Windows) — Plusieurs fenêtres à part : décalées ; place retrouvée par genre après redémarrage.
- **T177.11** (macOS et Windows) — Une autre application par-dessus Disvoice ne coupe rien.

- **T178.1** (macOS) — Partager une fenêtre que quelqu'un regarde, « Changer », prendre une autre qualité, « Partager » : pas de sélecteur, l'image change chez l'autre sans qu'il rouvre.
- **T178.2** (macOS et Windows) — « Changer », choisir une autre fenêtre, attendre : l'autre voit l'ancienne jusqu'à « Partager ».
- **T178.3** (macOS et Windows) — « Changer », choisir une fenêtre et la fermer juste avant « Partager » : l'ancien partage continue, un message le dit.
- **T178.4** (macOS et Windows) — Masquer puis remettre mon partage depuis la liste des canaux : il revient, sans son ; rien ne change chez les autres.
- **T178.5** (à trois) — Partageur, admin et membre : le membre ne voit pas la liste des spectateurs ; l'admin rétrogradé ne la voit plus.
- **T178.6** (macOS et Windows) — Couper puis remettre le son du partage par « Changer » : l'image ne s'arrête pas, le son revient.
- **T178.7** (macOS et Windows) — Changer de webcam pendant un partage d'écran : l'écran continue, la nouvelle webcam ne part qu'à « Partager ».

- **T179.1** (macOS et Windows) — Entrer dans un canal où quelqu'un filme : sa webcam apparaît sans clic, la photo reste jusqu'à la première image.
- **T179.2** (macOS et Windows) — Allumer sa webcam et lever la main droite : à droite chez moi, à l'endroit chez l'autre.
- **T179.3** — Masquer une webcam, puis toutes, réafficher ; quitter le canal et revenir : tout est de nouveau visible.
- **T179.4** — Parler, couper le micro, prendre la voix prioritaire, webcam allumée : anneau à coins droits, simple puis double, pictogramme à côté du nom.
- **T179.5** — Regarder un partage : webcams dans la rangée du haut, lisibles, sans décalage au défilement.
- **T179.6** — Fenêtre basse et étroite, beaucoup de participants : on défile jusqu'au premier et au dernier.
- **T179.7** — Survoler une webcam : « Masquer » apparaît, son clic ne met pas en grand.
- **T179.8** — Seul avec sa webcam, réduire la fenêtre puis la rouvrir : l'image reprend.
- **T179.9** — Cliquer sur la webcam d'un autre, sans partage : en grand ; cliquer encore : retour à sa place.
- **T179.10** — Cliquer sur le nom sous une webcam : la carte s'ouvre.
- **T179.11** — Webcam en fenêtre à part puis en plein écran ; Échap et « Ramener » : retour au bon endroit, aucun réglage de son.
- **T179.12** — Regarder le partage de quelqu'un qui se filme : bulle en bas à droite ; la glisser au-delà des bords : elle reste dans l'image, la lâcher ne la met pas en grand.
- **T179.13** — Même partage en fenêtre à part puis en plein écran : bulle à la même place relative ; Échap marche encore après l'avoir déplacée.
- **T179.14** — Masquer la bulle puis « Afficher la webcam » : elle revient où elle était ; partage relancé : en bas à droite.
- **T179.15** — Bulle sur une petite tuile : boutons lisibles, « Masquer » présent.
- **T179.16** — Quelqu'un allume sa webcam : son joué une fois chez les autres, pas chez lui, différent de celui du partage ; rien à l'extinction.
- **T179.17** — Un admin éteint une webcam : la personne est prévenue et peut la rallumer.
- **T179.18** — Admin, partage en fenêtre à part puis en plein écran : nombre et noms des spectateurs.

- **T180.1** (macOS et Windows) — Administration, « Serveur », fenêtre petite puis grande, en français et en anglais : les six menus passent à la ligne sans déborder, une liste ouverte en bas reste entière.
- **T180.2** — « Canaux » : le menu « Webcams » s'aligne avec les autres réglages ; rien sur un canal texte.
- **T180.3** — Menu ouvert, écrire `share_max_bitrate_kbps = 7300` dans le fichier : « 7300 kbit/s » s'affiche seul ; changer le nombre de webcams : le fichier garde 7300.
- **T180.4** — Webcam allumée, choisir « Personne » pour le canal : elle s'éteint, un partage en cours continue.

Délai de veille réglé au plus court :

- **T187.1** (macOS et Windows) — Regarder un partage dans l'appel, dans une fenêtre à part, en plein écran, sans toucher à rien : l'écran reste allumé. `pmset -g assertions` ou `powercfg /requests` montre une seule ligne « Disvoice: watching a screen share ».
- **T187.2** (macOS et Windows) — Ouvrir un chat, réduire ou cacher la fenêtre, arrêter de regarder, quitter le canal, quitter Disvoice : la ligne disparaît, l'écran se met en veille.
- **T187.3** (macOS et Windows) — Seulement des webcams, ou mon propre partage : l'écran se met en veille.
- **T187.4** (macOS et Windows) — Verrouiller la session avec un partage affiché : noter si l'écran s'éteint.
- **T187.5** (macOS et Windows) — Petite webcam mise en plein écran : texte d'attente jusqu'à la première image.

- **T181.1** (macOS et Windows) — Admin, « Canaux », fenêtre à la taille minimale, catégorie au nom très long : les menus passent à la ligne, le nom est coupé par « … », rien ne sort de la carte.
- **T181.2** — Ouvrir un menu sur le dernier canal d'une longue liste, faire défiler : la liste reste dans la fenêtre, se ferme au clic dehors ou avec Échap.
- **T181.3** — Changer la catégorie d'un canal : il passe en dernier dans la catégorie choisie.

- **T182.1** (macOS et Windows) — Trois vrais partages regardés ensemble dans l'application : fluidité et processeur.
- **T182.2** (Windows) — `cargo test --release -p disvoice-platform --features share --test decode_load -- --ignored --nocapture`.
- **T182.3** (macOS, Windows 10 et 11) — Suivre les chemins du README vers l'accès à la caméra.
