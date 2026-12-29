# Disvoice V1.14 — Essais à la main

Partie V1.14 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Rangée le 29/12/2026 par T227 : vidéos, musique, corrections et interface ensemble, les plus importants d'abord ; complétée le même jour par T251 pour la `0.14.0-beta.3`. 184 lignes d'essais : 10 faites et 30 en partie le 29/12/2026, 174 encore ouvertes. Quand deux tâches demandaient la même chose, une seule ligne porte les numéros.

**Première séance dans le vrai client** le 29/12/2026, par Bastien, avec la `0.14.0-beta.2`, sous Windows 11 surtout. Rien de la `0.14.0-beta.3` n'a encore été essayé. Ses remarques sont dans [Retours à corriger dans la `0.14.0-beta.3`](#retours-à-corriger-dans-la-0140-beta3).

Déjà fait : **T202.1** (Windows), le 26/12/2026, bon ; [mesures](decisions.md).

## Préparation

- Client, serveur et programme de musique en `0.14.0-beta.3`. Protocole 15, comme la `0.14.0-beta.2` : une version plus ancienne est refusée.
- Le programme de musique s'installe avec [MUSIC.md](../MUSIC.md). T217.1 se fait avant. Tant que l'image n'est pas publiée, le dépôt la construit : `docker compose --profile music up -d --build`.
- Une vidéo publique de plusieurs minutes, une privée, une interdite hors de YouTube, et si possible une bloquée dans un seul pays. Une playlist de plus de 200 titres, et une qui contient des vidéos privées.
- Un casque, puis des haut-parleurs. Sans casque, le micro peut renvoyer le son de la vidéo.

## À faire en premier

Dans cet ordre. S'il faut choisir, s'arrêter là.

- **T213.1, T216.1** — Premier « Regarder » : la fenêtre d'accord et ses trois liens. « Annuler » n'ouvre rien, « Accepter et regarder » lance la vidéo. Comparer à [PRIVACY.md](../PRIVACY.md) : chaque phrase est vraie. *(en partie le 29/12, Windows : accord et lecture bons ; restent les trois liens, « Annuler » et la page de confidentialité)*
- **T226.1** — Une fois la `0.14.0-beta.3` publiée, suivre [MUSIC.md](../MUSIC.md) à la lettre à côté d'un serveur : « Connecté » et la version de `yt-dlp` dans Administration › Serveur.
- **T224.1** — Un vrai morceau stéréo, au casque : gauche et droite justes, aucun craquement. *(en partie le 29/12, Windows : son propre, sans craquement ; grésille presque au volume maximal (voir les retours) ; reste gauche et droite)*
- **T224.3** — Parler pendant la musique, au casque puis sur haut-parleurs avec l'annulation d'écho : la voix n'est pas coupée au début, et les autres n'entendent pas la musique revenir par le micro.
- **T222.1** — Avec le vrai programme : lancer une musique à deux dans un canal, parler dessus, mettre en pause, avancer, passer. Même effet chez les deux, voix intacte. *(en partie le 29/12, Windows : lancer, pause, avancer, passer : bon ; reste la voix par-dessus)*
- **T244.1** — À deux, une musique et une vidéo regardée : on entend les deux ; pause, « Suivant » et fin de l'une ne changent rien à l'autre. *(en partie le 29/12, Windows : on entend les deux, « Suivant » bon ; restent la pause et la fin de l'une)*
- **T230.1** — **Windows 10, testeur** : partager un écran. Aperçu visible, « Suivant » actif, image reçue par les autres, sans le son.
- **T229.1** — Windows : réduire, agrandir et fermer, clic lent puis rapide, et déplacer la fenêtre par la barre du haut ; avec un thème animé, un partage regardé, une vidéo YouTube, puis chacun des cinq menus ouvert. Un seul clic suffit, le menu se ferme. *(en partie le 29/12, Windows : réduire, agrandir, fermer et déplacer : bon au premier clic ; reste à préciser avec thème animé, partage, vidéo et chaque menu)*
- **T215.5** — Passer la fenêtre principale devant la fenêtre à part : pause. La dégager : reprise. Une autre application devant : elle continue. *(en partie le 29/12, Windows : pause et reprise bonnes ; reste une autre application devant)*
- **T228.1** — Windows : partager VLC, puis le Bloc-notes, et fermer la fenêtre. Arrêt en 2 s au plus pour tous, message chez le partageur, son pour lui et le canal. *(en partie le 29/12, Windows : fermer la fenêtre arrête le partage ; restent le délai, le message et le son)*
- **T228.2** — Windows : réduire, déplacer, agrandir, changer de bureau virtuel. Le partage continue, sans son.
- **T228.3** — Windows : fermer une application qui reste près de l'horloge. Arrêt en 2 s au plus.

## Nouveautés de la `0.14.0-beta.3`

### Niveau de la musique

- **T247.1** — À deux, voix normale, musique à 50 % : on comprend la personne ; sinon, noter le niveau qui convient. À 100 %, la musique peut couvrir la voix (X154). Refaire avec une voix faible et noter.
- **T247.2** — Un morceau fort et un enregistré doucement, sous Windows et macOS, avec deux casques.
- **T247.3** — À 100 %, plus de grésillement. Sinon, noter la ligne `speaker output opened at … Hz` du journal du client, écrite à l'entrée en vocal.

### Icône près de l'horloge

- **T249.1** — Windows, les cinq images (hors vocal, je parle, je ne parle pas, micro coupé, son coupé) à 100, 125, 150 et 200 %, barres claire et sombre : nettes et distinctes. À 125 %, regarder surtout l'icône hors vocal : `disvoice.ico` n'a pas d'image de 20 pixels. Floue : ajouter 20 et 40 pixels dans `scripts/make-icons.sh`.
- **T249.2** — La même chose sous macOS : hors vocal, le logo prend la couleur de la barre des menus.
- **T249.3** — Couper micro et son hors vocal : l'icône ne change pas. Entrer en vocal : petit disque rouge en moins d'une seconde.
- **T249.4** — Windows, relancer l'Explorateur : l'icône revient, avec la bonne image.
- **T249.5** — Recevoir un message non lu : seule la pastille du Dock ou de la barre des tâches change.

### Lignes des files

- **T248.1** — Titres court et très long, panneau étroit, français et anglais, les deux files : croix visible, elle retire. Au clavier : cadre visible, Entrée retire.
- **T248.2** — Titre long au survol, molette sous la souris immobile, titre arabe, émojis : le titre défile jusqu'au bout, sans déborder.
- **T248.3** — Glisser une ligne au titre long : rien ne défile, le dépôt marche. Avec « moins d'animations » : une bulle, pas de défilement.
- **T248.4** — Dessin pendant un défilement, avec une vidéo regardée : client fluide, 16 ms au plus au p95. Sinon, repli : dessiner le titre dans une couche à part.

### Guide d'installation, sur le NAS

- **T250.1** — Suivre « Quand YouTube refuse » de [MUSIC.md](../MUSIC.md) avec Docker Compose : `accepted by the server`, puis plusieurs morceaux différents sans nouveau refus.
- **T250.2** — La même chose avec Portainer ; noter tout libellé différent du guide.
- **T250.3** — Effacer une attente en cours : la musique repart sans attendre.
- **T250.4** — Revenir au réseau Docker en suivant le guide : le programme se connecte de nouveau.

### Journal des refus de YouTube

- **T246.1** — Redémarrer le programme de musique pendant une attente : le journal dit `before the restart` et le temps restant, sans ligne `YouTube refuses`.
- **T246.2** — Au premier vrai refus, noter la phrase écrite. Le conseil sur le réseau ne vient que si le refus continue.

## macOS, seul

À refaire sous Windows, sauf ce qui est marqué macOS.

### Lancer une vidéo

- **T212.1** — Taper `!`, flèches, Entrée : liste lisible, commande complétée, rien de publié.
- **T211.1, T212.2, T214.1** — `!watch <lien>` en vocal, vidéo publique : vrai titre, ligne « Vidéo » dans la liste des canaux, barre en bas de l'appel avec « Regarder », nombre de participants inchangé. Le message paraît aussitôt, sans attendre un spectateur ; un titre long reste lisible sur plusieurs lignes, et un clic sur le titre ouvre l'avertissement avec l'adresse YouTube. *(en partie le 29/12, Windows : lancement et message bons ; reste le détail)*
- **T211.2, T214.2** — Une vidéo privée, puis une interdite hors de YouTube : « introuvable », puis « illisible hors de YouTube ». Si YouTube ne refuse qu'à la lecture, le message déjà là devient « Non lue : … ».
- **T238.1** — Lancer une vidéo bloquée puis « Regarder » : le message paraît dès son tour, puis le même dit « Non lue : … », sans « modifié », ni son, ni non-lu.
- **T238.3** — Supprimer le message d'une vidéo en cours : elle continue, le message ne revient pas.
- **T214.3** — Poster un lien YouTube et cliquer sur « Regarder ensemble » : la vidéo se lance, sans avertissement.
- **T214.4** — Quitter le vocal et survoler le bouton : il est grisé, l'infobulle dit pourquoi, un clic ne fait rien.
- **T214.7** — Écouter « Vidéo lancée » dans les réglages des sons : il se distingue de ceux du partage et de la webcam.
- **T217.1** — Sans programme de musique : `!play <lien>` répond « Fonctionnalité non disponible sur ce serveur » et garde le texte ; l'onglet « Serveur » de l'administration dit « Non installé ».

### Le lecteur

- **T213.3** — Pendant la lecture, ouvrir chaque menu, carte et fenêtre depuis l'appel : la vidéo disparaît et se tait, puis reprend où en sont les autres. Seule la carte de la musique passe à droite sans l'arrêter (T242.1).
- **T213.4** — Chat, accueil, réglages, autre serveur, fenêtre réduite : pareil. Une autre application par-dessus : elle continue. *(en partie le 29/12, Windows : arrêt chez soi seulement, puis rattrapage : bon ; reste une autre application par-dessus)*
- **T213.2** — Réglages, Apparence, « Retirer mon accord » pendant une vidéo : elle se ferme, et l'accord est redemandé.
- **T236.1** — Fenêtre à 860 × 600, en vocal, regarder une vidéo : lecteur visible en entier, barre dessous sur trois lignes, aucun bouton coupé. Refaire en anglais.
- **T236.2** — Avant « Regarder » puis après : la barre ne bouge pas. Survoler « Regarder » : « Casque conseillé… ».
- [x] **T236.3** — Mettre en pause dans le lecteur : « En pause chez vous seulement. » et « Rejoindre », qui relance avec les autres. *(fait le 29/12, Windows)*
- **T213.6** — Réduire la fenêtre jusqu'à 860 × 600 pendant une vidéo : la rangée des webcams s'efface s'il le faut, le lecteur reste, sans clignotement. S'il manque de place, « Ouvrir à part » est proposé.
- **T241.3** — macOS et Windows : régler le volume avec le curseur de YouTube, relancer Disvoice. Même volume.
- **T241.4** — Couper le son dans YouTube (touche M) : la vidéo suivante est muette ; après un relancement, le son est là.
- **T241.5** — Couper puis rendre le casque pendant une vidéo : silence, puis même volume. Un prioritaire parle : la vidéo ne baisse pas.
- **T202.3, T208.1, T210.3** — Cliquer dans la vidéo, puis dans la saisie du chat, et écrire : le texte va dans le chat. Mêmes gestes après avoir réduit puis rouvert la fenêtre, et sur un second écran.
- **T202.5, T208.2, T210.2, T210.4** — Cliquer dans la vidéo, puis touche pour parler et Échap : la touche pour parler marche, le client réagit une seule fois à Échap ; noter ce qu'il fait.
- **T208.3, T210.5** — Cliquer sur le titre ou le logo YouTube : un seul onglet s'ouvre dans le navigateur, le lecteur reste en place.
- **T208.4, T210.9** — Déposer un fichier sur la vidéo : rien ne s'ouvre dans le lecteur.
- **T208.5** — Redimensionner et changer d'écran pendant la lecture : la vidéo reste à sa place.
- **T208.6** — Couper le réseau, puis « Regarder » : panne chez soi seulement, en 30 s au plus.
- **T202.6, T208.7, T210.10** — Première publicité : elle s'affiche normalement, aucun onglet ne s'ouvre seul. Noter l'heure et garder le journal (niveau debug), y chercher `refused`.
- **T241.6** — Pendant une publicité, couper puis rendre le casque : silence, puis le volume choisi revient pour la vidéo.
- **T213.8** — Couper le micro au niveau du système pendant une vidéo : « On ne vous entend pas » reste lisible.
- **T236.6** — Vidéo regardée dans l'appel : survoler les boutons de l'en-tête et un bandeau long. La bulle s'ouvre au-dessus, entière.

### Fenêtre à part et plein écran

- **T241.1** — macOS et Windows : vidéo en plein écran, attendre 3 s, bouger la souris, dix fois de suite. La barre part et revient sans image noire, pause ni saut. Sinon, barre laissée visible, au choix de Bastien (D18). *(en partie le 29/12, Windows : 5 ou 6 fois de suite, bon ; reste macOS)*
- **T241.2** — Même essai avec deux écrans, puis à 150 % sous Windows : retour en moins de 200 ms ; bouger sur l'autre écran ne ramène pas la barre ; souris posée dessus, elle reste.
- **T215.1** — Ouvrir à part, puis « Ramener » : la vidéo reprend en quelques secondes où en sont les autres.
- **T215.2** — Plein écran depuis l'appel, puis depuis la fenêtre à part : la barre est sous l'image, disparaît après 3 secondes sans mouvement de la souris et revient au premier mouvement ; rien ne passe sur l'image, et le retour se fait au point de départ. *(en partie le 29/12, Windows : barre et retour bons ; reste à préciser depuis la fenêtre à part)*
- **T215.3** — En plein écran, cliquer dans la vidéo puis Échap : un seul appui sort, rien d'autre ne se ferme. Refaire en gardant Échap enfoncé. *(en partie le 29/12, Windows : un appui sur Échap : bon ; reste Échap gardé enfoncé)*
- **T215.4** — Deux écrans : vidéo à part sur le second, chat sur le premier, elle joue. Son plein écran s'ouvre sur le second.
- **T215.6** — Réduire la fenêtre à part : pause, puis reprise au retour. Réduire la principale : la vidéo continue. *(en partie le 29/12, Windows : réduire la fenêtre à part : bon ; reste la principale)*
- **T215.7** — Fermer la fenêtre à part : tout s'arrête chez moi. Fermer la principale : tout se ferme, et la vidéo revient dans l'appel à la réouverture.
- **T215.8** — macOS : quitter le plein écran par le bouton vert ramène au point de départ.
- **T215.9** — Fenêtre à part à sa taille minimale : la vidéo joue et tout se lit.
- **T236.4** — Fenêtre à part, réduite au minimum puis élargie : la barre passe de trois lignes à deux, le lecteur ne s'arrête pas.
- **T236.5** — Fenêtre à part et plein écran : survoler un bouton, son nom s'écrit dans la barre. Aller vite sur la vidéo ou hors de la fenêtre : le titre revient. Repasser sur le même bouton : le nom revient.
- **T215.10** — Fenêtre principale à 860 points de large : rappel et boutons lisibles.
- **T215.11** — Fermer puis rouvrir la fenêtre à part, et relancer Disvoice : elle garde sa place.

### Barre, files et réglages

- **T212.3** — Barre de la vidéo en fenêtre minimale puis large, thèmes clair et sombre : rien ne déborde, titre long coupé et lisible au survol.
- **T212.5** — Double clic sur « Suivant » : un seul élément passé.
- **T243.1** — Admin, file de 5 éléments : glisser une ligne vers le haut, vers le bas, puis sous la dernière. Un trait montre la place, et l'ordre change pour tous. *(en partie le 29/12, Windows : ordre et trait bons ; reste sous la dernière ligne et chez les autres)*
- **T243.2** — Admin, longue file : tenir la dernière ligne près du haut. La liste défile seule, le dépôt met la ligne en premier, sans saccade.
- **T243.3** — Lâcher une ligne au-dessus du lecteur YouTube : la vidéo continue, rien ne bouge dans la file.
- **T243.4** — « Vider la file » pendant qu'on regarde une vidéo : la question est dans la colonne, la vidéo continue ; « Annuler », Échap et « Vider » font ce qu'ils disent. *(en partie le 29/12, Windows : question posée, file vidée : bon ; reste pendant une vidéo, « Annuler » et Échap)*
- **T243.5** — Fenêtre à sa taille minimale, file de la musique ouverte avec sa carte : boutons lisibles, quelques lignes visibles, la colonne défile.
- **T243.6** — Vidéo ouverte à part, cachée puis réduite, cliquer « Aller voir la vidéo » : sa fenêtre revient devant et la lecture continue.
- **T243.7** — Hors du vocal, « Rejoindre et voir la vidéo » depuis le fil, la recherche et les épinglés : on entre dans le vocal, l'appel montre « Regarder », rien ne se lance.
- **T243.8** — Messages d'une vidéo et d'une playlist, en français et en anglais : comme la maquette 5, sans débordement.
- **T212.6** — Admin, clic droit sur un vocal où il n'est pas, « File de la musique » ou « File des vidéos » : les commandes sont en haut de cette file, « Retirer » est actif.
- **T212.7** — Tout faire au clavier depuis la saisie (Tab, Entrée, flèches, Échap) : cadre de focus visible, retour à la saisie.
- **T214.6** — En admin, régler « Musique et vidéos » d'un canal sur « Personne », puis couper la fonction dans l'onglet « Serveur » : la musique et la vidéo s'arrêtent chaque fois ; après la coupure, le bouton et les commandes disparaissent.
- **T205.1** — `[playback] enabled = false` dans le fichier d'un serveur lancé, puis `plan_config` : « désactive la musique et les vidéos sur tout le serveur (aucun réglage n'est effacé) ».

### Appel, bandeaux et partage

- **T229.3** — Chaque curseur au début, au milieu et à la fin, en français et en anglais, en grand et à 860 × 600, pendant un partage : il suit sur toute sa longueur. *(en partie le 29/12, Windows : volume des voix, en grand et en petit : bon ; restent les autres curseurs, l'anglais et pendant un partage)*
- **T229.4** — Appel seul, à plusieurs, puis assez nombreux pour défiler, avec et sans webcam, avec la barre d'une vidéo : avatars centrés, ou défilement avec le premier et le dernier entiers. *(en partie le 29/12, Windows : avatars centrés : bon ; restent le défilement, les webcams et la barre d'une vidéo)*
- **T229.5** — Partage puis vidéo, sans webcam, avec une webcam, puis webcam masquée : ni rangée ni vide sans webcam, sinon seulement ceux qui filment. *(en partie le 29/12, Windows : partage sans webcam, plus de rangée d'avatars : bon, #23 ; restent la vidéo et les webcams)*
- **T229.2** — macOS : un menu ouvert, déplacer la fenêtre par la barre du haut. Le menu se ferme et la fenêtre bouge.
- [x] **T231.1** — Copier un lien d'invitation : bandeau vert avec une coche, parti après 2 s. *(fait le 29/12, Windows)*
- **T231.2** — Partager sans être en vocal, puis provoquer un échec : neutre 4 s, puis rouge 5 s, chacun son icône.
- **T231.3** — Se faire couper le micro par un admin, puis copier un lien : le vert passe devant, le rouge revient jusqu'à « Fermer ». Micro rétabli : le rouge ne revient pas. *(en partie le 29/12, Windows : le rouge reste jusqu'à « Fermer », le vert passe devant puis le rouge revient : bon ; reste le micro rétabli)*
- **T231.4** — Souris sur un bandeau long : il reste, texte entier lisible sans sortir de la fenêtre ; souris retirée, il part.
- **T231.5** — Un bandeau arrivé pendant un jeu ou sous les réglages est encore là au retour, puis part.
- **T231.6** — À 860 × 600, vidéo dans l'appel, copier un lien : la vidéo ne bouge pas, le bandeau prend la place du titre de l'appel, puis le titre revient.
- **T231.7** — Les quatre types en « Clair », « Sombre » et avec un autre thème : tout se lit.
- **T230.5** — Webcam allumée, redémarrer le serveur, puis se faire expulser : aucun message de webcam, seul celui de l'expulsion.
- **T228.6** — macOS 15.2 ou plus : fermer la fenêtre partagée, puis recommencer en quittant l'application, comme T228.1. Si le message est « La capture s'est arrêtée », noter la ligne « capture stopped by the system » du journal.
- **T228.7** — macOS : réduire la fenêtre, rien ne s'arrête ; puis « Arrêter le partage » du menu système, arrêt sans son.

### Sélection du texte

- [x] **T233.1** — Glisser sur plusieurs messages, à la souris et au pavé tactile : la surbrillance suit sans saccade, aucune lettre ne bouge. *(fait le 29/12, Windows ; macOS aussi)*
- [x] **T233.2** — Glisser au-dessus puis au-dessous du chat : il défile, plus vite quand on s'éloigne. *(fait le 29/12, Windows ; macOS aussi)*
- **T233.3** — Partir d'un lien et glisser, puis cliquer dessus aussitôt : le geste n'ouvre rien, le clic ouvre une fois.
- **T233.4** — Double puis triple clic sur un mot, un lien, du chinois : le mot, puis le paragraphe. *(en partie le 29/12, Windows : mot et paragraphe : bon, macOS aussi ; restent le lien et le chinois)*
- **T233.5** — `Cmd+C`, puis « Copier » du clic droit, et coller ailleurs : seul le texte surligné arrive.
- **T233.6** — Molette et changement de taille de la fenêtre pendant le geste : aucun plantage.
- **T233.7** — Mention, spoiler, image, réaction, « Revenir aux derniers messages », barre du haut : comme avant.
- [x] **T233.9** — Changer de canal avec une sélection : elle disparaît, et ne revient pas au retour. *(fait le 29/12, Windows ; macOS aussi)*

## Musique

Il faut le programme de musique ([MUSIC.md](../MUSIC.md)). À écouter au casque.

### Lancer et écouter

- [x] **T225.1** — Avec le programme de musique, `!play daft punk` : « Recherche… », cinq résultats, choix aux flèches et à Entrée, puis « Lancement en cours… » et la place obtenue. *(fait le 29/12, Windows)*
- **T225.2** — La même chose à la souris, puis avec Échap : un clic lance une seule fois ; Échap ferme sans rendre le texte. *(en partie le 29/12, Windows : souris : bon ; reste Échap)*
- **T225.3** — Résultats ouverts pendant qu'une vidéo joue, fenêtre petite : la liste ne couvre jamais le lecteur, un titre long est coupé proprement.
- **T227.1** — `!play <lien>`, puis une playlist, puis un lien privé : le message du morceau paraît quand on l'entend, celui de la playlist dès son ajout, une seule fois, et le refus dit pourquoi. *(en partie le 29/12, Windows : message d'un morceau : bon ; restent celui de la playlist et le lien privé)*
- [x] **T224.2** — Pause, reprise, saut, « Suivant » : pas de claquement, le son repart vite. *(fait le 29/12, Windows)*
- **T224.6** — Couper puis rétablir le casque : silence aussitôt, puis la musique au point où elle en est. *(en partie le 29/12, Windows : silence : bon ; reste le retour du son)*
- **T224.5** — Changer vite de canal, puis de serveur : la musique du canal quitté s'arrête, celle du nouveau démarre, les voix passent. *(en partie le 29/12, Windows : quitter puis revenir dans le canal : bon ; restent le changement rapide et l'autre serveur)*
- **T221.1** — Avec le vrai `yt-dlp`, jouer un morceau court, puis un de plus de 10 minutes, et sauter en avant et en arrière : son complet, sauts justes, aucun « format non pris en charge ». Trames bonnes sous macOS le 26/12/2026 (T223) ; reste l'écoute.
- **T224.7** — Plus d'une heure d'écoute, dont un jeu au premier plan : ni coupure ni retard qui grandit.
- **T219.2, T220.1** — Avec le vrai `yt-dlp` : une recherche, un lien de musique, une vidéo privée et une playlist qui en contient. Résultats ou raison juste, et ni titre cherché ni lien dans le journal.

### Le bot, sa carte, et une vidéo en même temps

- **T242.1** — Vidéo regardée, clic sur la musique dans la liste des canaux : la carte s'ouvre à droite, la vidéo continue.
- **T242.2** — Tuile, ligne et carte en thèmes clair et sombre, fenêtre étroite, avec et sans webcams, sous macOS et Windows : rien ne déborde.
- **T242.3** — Ouvrir la carte près du clic, puis « Regarder » une vidéo : la carte passe à droite et la vidéo démarre.
- **T242.4** — Volume, barre, « Pause », « Suivant » et « File », à la souris puis avec Tab : tout répond. *(en partie le 29/12, Windows : à la souris : bon, sauf le niveau du volume (voir les retours) ; reste Tab)*
- [x] **T242.5** — Deux comptes, dont un sans le contrôle : il lit la carte sans bouton, et sa barre ne se tire pas. *(fait le 29/12, Windows)*
- **T244.3** — Vidéo regardée à 860 × 600, puis `!play <lien>` : la vidéo continue, la musique paraît dans la liste des canaux.
- **T244.4** — Les deux en cours, `!skip` puis `!skip musique` : un message demande laquelle, puis seule la musique passe. *(en partie le 29/12, Windows : `!skip musique` : bon ; reste `!skip` seul)*
- **T244.5** — Vidéo à part, fenêtre principale sur un canal texte, tirer la barre d'avancement : la vidéo se déplace pour tous.

### Coupures et refus de YouTube

- **T225.4** — Admin, onglet « Serveur », programme absent, connecté, puis en panne : l'état et les versions sont justes.
- **T235.1** — Couper le programme de musique 5 s pendant un morceau : rien ne s'entend. *(en partie le 29/12, Windows : redémarrage du programme : la musique s'est coupée, puis a repris seule en 5 s environ, file gardée. L'essai attend qu'on n'entende rien : durée exacte de la coupure à noter)*
- **T235.2** — Le couper 30 s : la musique s'arrête, puis reprend seule au même endroit.
- **T225.5, T235.3, T235.4** — Arrêter le programme en plein morceau, plusieurs morceaux en file. 2 minutes : elle attend, puis « Reprendre » la relance au même endroit. 11 minutes : tout part d'un coup, avec un seul avis dans l'appel, qui se ferme.
- [x] **T242.6** — Refus de YouTube : le décompte avance chaque seconde, puis « Reprendre » redevient cliquable. *(fait le 29/12, Windows)*
- **T240.3** — Au premier vrai refus : l'admin voit « YouTube refuse », redémarrer le programme ne raccourcit pas l'attente. Noter si la première demande après 10 minutes aboutit. *(en partie le 29/12, Windows : refus à 15 h 58 malgré le réseau de la machine ; après 10 minutes, « Reprendre » a relancé la musique ; restent l'affichage chez l'admin et le redémarrage pendant l'attente)*

### Installation, NAS et mises à jour

- **T226.2** — La même chose depuis une autre machine, sans port ouvert.
- **T226.3** — Sur une machine x86_64, premier démarrage avec le vrai `yt-dlp` : le journal dit `in service`.
- **T240.2** — Sur le NAS, sans réseau pour les conteneurs : suivre la section « NAS » de [MUSIC.md](../MUSIC.md). `accepted by the server`, puis `yt-dlp` téléchargé.
- **T240.1** — Sur le NAS, 5 morceaux et 3 recherches en même temps : aucun `yt-dlp` refusé faute de processus. Repli : `DISVOICE_MUSIC_MAX_PROCESSES: 512` et `pids_limit: 512`.
- **T245.1** — Sur le NAS, une vraie playlist de plus de 200 titres : « 100 ajoutés sur N », en moins de 10 secondes, dans l'ordre de YouTube. Trop lent : baisser à 100 vidéos demandées.
- **T222.2** — Sur le NAS : `disvoice-cli loadtest --server-bin <serveur> --music --passers 2 --clients 50 --channels 5 --seconds 600 --max-loss-percent 0 --max-p95-delay-ms 5`. Mêmes seuils que sur le Mac.
- **T221.2** — Sur le NAS, enchaîner des morceaux dans plusieurs canaux, puis redémarrer : `/data/sounds` reste sous 2 Go, la mémoire est stable, le dossier est vidé au redémarrage.
- **T227.3** — Plus de 12 minutes après la fin d'un morceau, puis après un redémarrage du programme : `/data/sounds` est vide.
- **T223.1** — Sous Linux, dossier neuf, sans `DISVOICE_MUSIC_YT_DLP` : l'admin voit que `yt-dlp` n'est pas là, puis sa version. Bon sous Linux arm64 le 26/12/2026 (T226), lu avec un client de test ; reste l'affichage dans le client.
- **T223.2** — Laisser tourner plus d'un jour avec une musique en cours : nouvelle version en place, aucune coupure, deux versions au plus dans `/data/yt-dlp`.
- **T240.4** — Volume créé avec une ancienne image : le journal dit à quel compte il appartient ; un volume neuf marche.
- **T220.2** — Retirer puis remettre `companion_key` dans le fichier pendant que le programme tourne : il est déconnecté, puis revient.
- **T205.2** — Une `companion_key` tronquée : modification refusée avec la ligne et la raison, le serveur garde ses réglages.
- **T219.1** — Sous Linux, avec le vrai `yt-dlp` autonome, lancer le programme : la ligne `yt-dlp <version>` paraît au démarrage. Bon sous macOS (T223) ; sous Linux arm64, `yt-dlp` marche (T226), reste à voir la ligne en redémarrant avec une version déjà installée.
- **T219.3** — La même chose avec Deno, puis QuickJS : pas d'arrêt pour mémoire.
- **T237.3** — Mettre à jour un serveur `0.14.0-beta.1` qui a déjà des messages de lecture : ils sont toujours dans le chat.
- **T227.2** — Un client `0.14.0-beta.1` devant ce serveur, puis l'inverse : refus clair, rien ne reste bloqué.

## Windows, seul

D'abord les lignes de « macOS, seul » qui ne sont pas marquées macOS, puis :

- **T230.4** — Windows 11 : refaire T228.1 à T228.5, comme avant.
- **T210.1** — « Regarder » 10 fois : image et son sans autre clic, « Chargement… » visible à la première ouverture.
- **T202.2, T210.6** — Déplacer et redimensionner la fenêtre, passer d'un écran à 100 % à un autre à 125 ou 150 % : la vidéo reste à sa place. Refaire à 150 et 200 % en changeant l'échelle d'un écran, puis en relançant.
- **T210.7** — Fermer le lecteur, attendre 15 s : `%TEMP%\disvoice-player` est vide. Tuer le client lecteur ouvert, relancer : vide aussi.
- **T210.8** — Clic droit, F5, Ctrl+P, F12 dans la vidéo : ni menu, ni outil, ni boîte du navigateur (le menu de YouTube peut paraître).
- **T213.9** — Windows sans WebView2 : « Regarder » est grisé, avec la raison et « Aide ».
- **T228.4** — Passer un jeu partagé en plein écran. Le partage continue si le jeu garde sa fenêtre, sinon il s'arrête avec le message.
- **T228.5** — Fermer une application du Store (Calculatrice), comme T228.1.
- **T233.8** — T233.1 à T233.6 sous Windows, où rien n'a été essayé.
- **T243.9** — T243.1 à T243.6 sous Windows.
- **T239.1** — Sous Windows, en vocal avec « Avancée », lancer un jeu ou une grosse compilation : la voix n'a pas de trou, et on entend toujours les autres.
- **T239.2** — Saturer le processeur jusqu'à l'arrêt : « Standard » active et message « n'arrivait plus à suivre ». Fermer les applications, cliquer « Avancée » : elle revient et le message part.
- **T239.3** — Après un arrêt, quitter et relancer : « Avancée » est encore choisie et réessayée.

## Le testeur

Windows 10, sauf T239.4. La preuve de F558 ne peut venir que de là.

- **T230.2** — Windows 10 : partager une fenêtre, la réduire, la rouvrir, la fermer. Réduite, le partage continue ; fermée, il s'arrête en 2 s au plus, avec message et son.
- **T230.3** — Windows 10 : changer de source et de qualité pendant un partage, sans erreur.
- **T239.4** — Avec le testeur de l'issue 19 : chercher `"Advanced" noise reduction` dans son journal, la cause y est écrite.

## À deux

- **T213.10** — Cliquer à deux endroits de la barre d'avancement de YouTube : tout le monde suit (étape non jouée pendant T202.1).
- **T212.4** — Tirer la barre d'avancement puis relâcher : l'autre ne bouge qu'au relâchement.
- **T214.5** — L'autre lance trois vidéos de suite : un seul son, à la première, et aucun chez qui lance.
- **T202.4, T213.7** — Partager un écran avec le son, puis regarder : les spectateurs n'entendent pas la vidéo, et le son revient environ 2 s après « Ne plus regarder ».
- **T212.8** — Partage d'écran et vidéo regardés ensemble : la barre reste en bas de l'appel et ne passe jamais sur une image.
- **T211.3** — Une vidéo bloquée chez un seul, ni demandeur ni admin : elle continue pour l'autre, même s'il ouvre ses réglages un moment.
- [x] **T232.1** — À deux dans le même vocal, l'un parle : anneau dans l'appel, la liste des canaux et l'accueil. D'un autre vocal ou hors vocal, même en admin : aucun anneau, participants toujours affichés. *(fait le 29/12, Windows)*
- **T232.2** — Rejoindre pendant que quelqu'un parle : l'anneau est là aussitôt. Partir pendant sa phrase : plus aucun anneau de ce vocal.
- **T232.3** — Canal sans épinglé : pas de bouton. En épingler un : il apparaît chez tous. Liste ouverte, retirer le dernier : elle se ferme et le bouton disparaît. Refaire dans une conversation privée. *(en partie le 29/12, Windows : pas de bouton sans épinglé : bon ; reste la suite)*
- **T244.2** — Pendant les deux, parole prioritaire d'un admin : la musique baisse, la vidéo non. Casque coupé : silence complet, puis chaque volume revient.
- **T224.4** — Une parole prioritaire baisse la musique, puis le volume choisi revient en douceur.
- **T234.1** — Tout le monde sort du canal puis revient avant 30 secondes : les deux reprennent.
- **T238.2** — Playlist de vidéos dont certaines privées : un seul message, le bon nombre d'ajouts, aucun autre pendant la lecture.
- **T245.3** — Changer de pseudo avec des éléments en attente : le nouveau pseudo paraît dans la file des autres sans la rouvrir.
- **T228.8** — Windows et macOS : « Changer de source ou de qualité ». La liste s'ouvre avec la source choisie, sans le sélecteur de macOS ; changer la seule qualité ne coupe pas l'image chez l'autre ; un clic sur l'onglet déjà ouvert ramène la liste. *(en partie le 29/12, Windows : Windows, source et qualité changées sans erreur ni coupure : bon ; reste macOS)*
- **T228.9** — En partageant : changer de canal, se faire déplacer, puis couper le réseau. Aucun « Arrêt du partage impossible ».

T215.1 se refait à deux : ouvrir à part et ramener ne met pas l'autre en pause.

## À trois

- **T213.5** — Vidéo avec un, puis trois partages et une webcam : rien ne passe sous le lecteur.
- **T245.2** — À deux dans le canal, ajouter une playlist, retirer un élément, puis faire entrer une troisième personne : la même file chez les trois.

## Retours à corriger dans la `0.14.0-beta.3`

Séance de Bastien du 29/12/2026, trois clients : deux Windows 11 et un Mac, deux admins et un membre. Ce qui marche est noté sur chaque essai. Retenus par Bastien pour la `0.14.0-beta.3` : [spec, § 11](spec.md), D39 à D45 de [decisions.md](decisions.md). Causes contrôlées le 29/12/2026 ([analyse](decisions.md#v114--ce-que-lanalyse-de-la-0140-beta3-a-trouvé-29122026)), tous corrigés le même jour par T247 ([étape 140](history.md#étape-140)), T248 et T249 ([étape 141](history.md#étape-141)), essais à faire [plus haut](#nouveautés-de-la-0140-beta3). Ce qui suit décrit l'état d'avant la correction.

### Musique trop forte

- **Vu** (Windows seulement) : Windows à 100 et le bot à 5 %, la musique couvre déjà les voix. Seule, elle est agréable à 40 ou 50 %. À 100 %, elle grésille presque, alors que la même en vidéo YouTube au maximum reste propre. À 0 %, silence.
- **Lu dans le code** : le pourcentage multiplie directement le signal (`heard_level`, `client-core/src/audio/music/volume.rs`) : 5 % ne font que -26 dB. Au-dessus de 80 % du niveau maximal, le limiteur commun déforme le son (`limit`, `mixer.rs`). Calculé sur un son pur : environ 2 % de déformation au niveau maximal, plus de 4 % s'il est dépassé de 10 %.
- **Supposé** : le limiteur cause le grésillement (plausible par le calcul, pas prouvé ; une sortie qui n'est pas à 48 kHz abîme aussi les aigus) ; YouTube baisse les morceaux trop forts dans son lecteur, pas nous.
- **Demandé** : le 5 % d'aujourd'hui devient le 100 %, avec 50 % par défaut. Le bot reste en fond.
- **Corrigé** par T247 (F526). À écouter : T247.1 à T247.3.

### File : bouton « Retirer » caché

- **Vu** : le bouton sort souvent du panneau de droite.
- **Lu dans le code** : la ligne (`row`, `client/src/views/queue.rs`) n'a pas de largeur imposée, et GPUI ne lui donne pas celle de la liste.
- **Confirmé par le calcul** : un titre long élargit la ligne et pousse le bouton dehors. Refait hors du client avec le même moteur de mise en page. Un titre court laisse aussi le bouton au milieu de la ligne.
- **Corrigé** par T248 (F567). À regarder : T248.1.

### File : lignes à alléger

- Plus de note de musique devant les titres.
- « Retirer » en icône, toujours visible.
- Un titre long défile quand la souris est dessus.
- **Corrigé** par T248 (F567). À regarder : T248.1 à T248.4.

### Icône près de l'horloge

- **Demandé** : un simple cercle, à quatre états : je parle, je ne parle pas, micro coupé, son coupé (donc micro aussi). Hors vocal, l'icône de Disvoice. Pas de point de notification.
- **Avant** : cinq états (hors vocal et en vocal sont distincts), une onde ou une barre dessinée dessus, et un point rouge pour les non-lus (F351, F354 ; `platform/src/tray/picture.rs`). Conforme à la V1.8 : choix revu, pas un bug.
- **Refait** par T249 (F351, F354). À regarder : T249.1 à T249.5.

## Retours à corriger dans la `0.14.0-beta.2`

**Tous codés ; essais commencés le 29/12/2026, notés plus haut.** Gardés pour les causes trouvées ; ce qui suit décrit l'état d'avant la correction. Les essais sont plus haut : boutons (T229.1), curseurs (T229.3), avatars (T229.4), bandeaux (T231.1 à T231.7), partage sous Windows 10 (T230.1 à T230.3), réduction de bruit (T239.1 à T239.4), anneau et épinglés (T232.1 à T232.3), rangée d'avatars (T229.5), sélection (T233.1 à T233.9), webcam (T230.5), barre de la vidéo (T236.1 à T236.6). Restent à faire dans une autre version ceux marqués « hors de cette version ».

### Boutons de la fenêtre sous Windows

Relevé par Bastien le 28/12/2026 : réduire, agrandir et fermer ne répondent pas toujours. Quatre clics pour réduire après un clic droit sur un message, une dizaine en cliquant lentement. Plus fréquent avec les nouveaux thèmes et pendant un partage d'écran. macOS n'est en principe pas touché : ses boutons sont ceux du système.

Deux causes, trouvées en lisant le code, pas encore prouvées par une correction essayée :

1. **Zones perdues** (la principale). `Root` est dessiné en cache (`crates/client/src/shell.rs`). Quand seul le fond animé ou une image de partage se redessine, GPUI 0.2.2 reprend l'ancien dessin (`Window::reuse_paint`) sans recopier `window_control_hitboxes` : Windows ne sait plus où sont les boutons ni la barre du haut, jusqu'au prochain dessin de `Root`. Possible depuis la `0.5.0-beta.2` avec un partage, bien plus fréquent depuis le fond animé de la `0.13.0-beta.1`. Piste : sortir ces zones de la partie en cache, sans redessiner le chat ni les canaux.
2. **Clic avalé**. Un menu ouvert arrête le premier clic gauche fait en dehors, boutons de la fenêtre compris : `message_actions.rs`, `member_card.rs`, `select.rs`, `call_bar.rs`, `members.rs`. Piste : fermer le menu et laisser passer le clic sur ces boutons.

À essayer sous Windows après correction : un seul clic suffit, lent ou rapide, sur chacun des trois boutons, et la barre du haut déplace la fenêtre ; avec un thème animé, pendant un partage regardé, pendant une vidéo YouTube, et avec un menu ouvert.

### Volume des voix bloqué dans la barre d'appel

Relevé par Bastien le 28/12/2026 : le curseur ne bouge plus. La valeur affiche 100 %, la poignée reste à gauche et la barre ne se voit pas.

**Cause** : la barre est dessinée avec une largeur de 0 point. Chaque clic est alors ignoré (`TrackPoint::new` refuse une longueur nulle), et la poignée reste au bord gauche quelle que soit la valeur. Le moteur de mise en page (`taffy` 0.9.0, celui de GPUI 0.2.2) calcule mal la largeur « 100 % » de la barre (`track` et `bar`, `crates/client/src/views/slider.rs`) quand le bloc du volume prend la largeur de son texte, dans `status` (`call_bar.rs`). Reproduit hors du client avec les mêmes styles : bloc de 149 points et barre à 0, comme sur la capture.

**Confirmé dans le client** par Bastien le 28/12/2026 : en fenêtre étroite, quand les boutons passent sur une seconde ligne, le bloc du volume atteint sa largeur maximale (200 points) et la barre revient. La reproduction donne la même chose.

**Depuis quand** : ces styles datent de T54 (`0.4.0-beta.1`). Le défaut dépend de la largeur exacte des textes et de la fenêtre, donc il peut apparaître ou disparaître sans que ce code change. Ce qui l'a rendu visible récemment n'est pas établi ; la barre d'appel modifiée par T215 n'est pas en cause, l'ancienne disposition donne le même résultat.

**Piste** : mettre `track` en `flex` dans `slider.rs`, ce qui protège tous les curseurs. Dans la reproduction, plus aucune barre à 0 sur 105 600 combinaisons de largeurs, contre environ deux sur trois avant. Pas encore essayé dans le client.

À essayer après correction : cliquer et glisser de 0 à 100 %, dans la vue d'appel et en dehors, en français et en anglais, fenêtre large et à 860 × 600, pendant un partage ; puis les autres curseurs (carte d'un membre, partage, réglages audio).

### Avatars collés en haut de la vue d'appel

Relevé par Bastien le 28/12/2026 : les avatars sont en haut de la vue d'appel. Il les veut centrés en hauteur, comme avant.

**Cause** : régression de T179 (`15ce3fc6`, webcams), présente depuis la `0.12.0-beta.1`. Pour pouvoir défiler jusqu'en haut quand il y a beaucoup de monde, les avatars ont été mis dans une boîte défilante (`centred`, `crates/client/src/views/call.rs`), avec une hauteur minimale de 100 % (`min_h_full`). Le moteur de mise en page ne tient pas compte de ce pourcentage dans cette boîte : le bloc garde la hauteur des avatars et reste en haut. Reproduit hors du client avec les mêmes styles : un avatar seul est à 24 points du haut au lieu de 300, dans une zone de 800.

**Piste** : dans `centred`, mettre la boîte défilante en `flex` et en colonne, et remplacer `min_h_full` par `flex_grow` avec `flex_shrink_0` sur le bloc des avatars. Dans la reproduction, les avatars sont centrés quand ils tiennent, et défilent depuis le haut sinon. Ne pas revenir à l'ancien code : le haut des avatars y était coupé et hors d'atteinte. Pas encore essayé dans le client.

`centred` sert aussi à la galerie des webcams, à revoir en même temps.

À essayer après correction : seul puis à plusieurs, fenêtre large et à 860 × 600 ; assez de monde pour défiler, premier et dernier avatars entiers ; avec une webcam allumée ; avec le bandeau de la musique ou d'une vidéo.

### Bandeaux d'information à revoir

Demandé par Bastien le 28/12/2026 : revoir tous les bandeaux, et en faire disparaître certains tout seuls au bout d'un moment. Départ : « Lien d'invitation copié » s'affiche en rouge, comme une erreur.

**Aujourd'hui** : un seul bandeau commun (`AppModel::notice`, dessiné par `notice_bar` dans `main_area.rs`), rempli à 64 endroits du code. C'est un simple texte, sans niveau de gravité : tout est rouge, reste jusqu'à « Fermer », et le dernier message remplace le précédent, même s'il était plus important.

**Décidé** par Bastien le 28/12/2026 (F559) :

| Type | Exemples | Couleur | Durée |
| --- | --- | --- | --- |
| Réussite | Lien d'invitation copié, micro rétabli par un admin, nommé admin | Verte | 2 s |
| Information | Partage terminé, « rejoignez un vocal pour partager » | Neutre | 4 s |
| Échec d'une action | Réaction, modification ou recherche refusée | Rouge | 5 s |
| Important | Expulsé, banni, micro coupé par un admin, réglages non enregistrés, panne audio | Rouge | Jusqu'à « Fermer » |

- « Fermer » reste sur tous ; le décompte s'arrête quand la souris est sur le bandeau.
- Un message court passe devant un message important, qui revient ensuite.
- Ne changent pas, car ils suivent un état en cours ou ont leur propre règle : reconnexion, stockage presque plein (F260, F267), pseudo changé hors ligne (F283), vidéo dans une fenêtre à part (F154), musique perdue (F549), vidéo en pause (F535). Le bandeau YouTube est un sujet à part (#21). « C'est votre tour : la lecture commence » disparaît (D7).

**À prévoir** : donner un type à chaque message, dans `client-core`, et classer les 64 endroits un par un ; F134 (« bandeau rouge » pour toute action d'un admin) est à modifier.

### Autres retours

Détails sortis de la [feuille de route](../ROADMAP.md) le 28/12/2026.

- **Partage impossible sous Windows 10** ([#18](https://github.com/smbpunt/disvoice/issues/18)) : régression de T228, présente dans la `0.14.0-beta.1`. Cause très probable, non reproduite : la source est créée sur un thread et lue depuis un autre (`item.Size()`, `session.rs`). Regarder aussi la création de la session. À faire réessayer par le testeur : les tests de T228 ne lancent pas la capture.
- **Réduction de bruit** ([#19](https://github.com/smbpunt/disvoice/issues/19)) : quand « Avancée » est indisponible, montrer « Standard » comme actif, avec la cause ; « Avancée » reste cliquable pour réessayer (F126, D12). Chercher la vraie cause chez le testeur.
- **Anneau de parole hors du vocal** ([#20](https://github.com/smbpunt/disvoice/issues/20)) : l'anneau ne se voit que si l'on est dans le même vocal que la personne, nulle part ailleurs (accueil, liste des canaux). Les vocaux en cours restent affichés. Décidé par Bastien le 28/12/2026 ; exigences modifiées : F171, F181 et F440.
- **Bandeau YouTube** affiché en permanence ([#21](https://github.com/smbpunt/disvoice/issues/21)) : décidé le 28/12/2026, la barre passe sous la vidéo, sans les volumes ([maquettes](mockups.html), [choix D1 à D11](decisions.md#v114--écrans-de-la-vidéo-et-de-la-musique-28122026)). Pas encore codé.
- **Contrôle de la vidéo par tous** ([#22](https://github.com/smbpunt/disvoice/issues/22)) : hors de cette version, à voir avec les droits de la 1.15.
- **Rangée d'avatars** au-dessus d'un partage, ([#23](https://github.com/smbpunt/disvoice/issues/23)) : retirée, seules les webcams restent (F481, D16). Même règle que pour une vidéo YouTube (D5, D10).
- **Sélection du texte** du chat, comme sur le web ([#24](https://github.com/smbpunt/disvoice/issues/24)) : F560.
- **Filtres de recherche** : auteur, date, pièce jointe, lien, mention ([#25](https://github.com/smbpunt/disvoice/issues/25)) : hors de cette version.
- **Fausse erreur de webcam** possible à la déconnexion (lu dans le code, pas reproduit) : à corriger (F561).
- **Bouton des épinglés** affiché même quand le canal n'a aucun épinglé : à masquer (F218).
- **Écran d'administration**, onglet « Canaux » surtout, trop chargé ([IDEAS.md](../IDEAS.md), § 3) : hors de cette version.
- **Fond animé** des thèmes : aucun mouvement visible sous Windows ([v1.13/manual-tests.md](../v1.13/manual-tests.md)) : hors de cette version.
- **Halo de parole** dans tous les thèmes, « Clair » et « Sombre » compris : hors de cette version.
