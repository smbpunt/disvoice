# Disvoice — Recettes

Ce qui ne se vérifie pas automatiquement, puis une recette par version. Les essais à la main en attente sont dans [MANUAL-TESTS.md](MANUAL-TESTS.md).

- [V1](v1/acceptance.md)
- [V1.1](v1.1/acceptance.md)
- [V1.2](v1.2/acceptance.md)
- [V1.3](v1.3/acceptance.md)
- [V1.4](v1.4/acceptance.md)
- [V1.5](v1.5/acceptance.md)
- [V1.6](v1.6/acceptance.md)
- [V1.7](v1.7/acceptance.md)
- [V1.8](v1.8/acceptance.md)
- [V1.9](v1.9/acceptance.md)
- [V1.10](v1.10/acceptance.md)
- [V1.12](v1.12/acceptance.md)
- [V1.13](v1.13/acceptance.md)
- [V1.14](v1.14/acceptance.md)
- [V1.15](v1.15/acceptance.md)
- [V1.16](v1.16/acceptance.md)
- [V1.17](v1.17/acceptance.md)

## Ce qui ne pourra pas être vérifié automatiquement

- La qualité audio à l'oreille et la latence bouche-oreille réelle (seul le délai logiciel est mesuré).
- Le client sous Windows (développement et tests sur macOS uniquement).
- La latence « Internet France ».

V1.1 :

- Le rendu de l'interface : engrenage, page de réglages et onglets, menu sur le nom du serveur, voile des popups. Les tests couvrent le modèle, pas l'affichage.
- Tab, Maj+Tab et le clic extérieur dans la vraie fenêtre (liaisons clavier et propagation des clics de GPUI).
- « Copier » (presse-papiers) et « Ouvrir le fichier » (application du système).
- Les sons à l'oreille : agrément, niveau par rapport aux voix, absence de clic, et le fait qu'ils ne repartent pas dans un vrai micro.
- Les réponses d'un vrai LLM : qualité, choix des outils, compréhension du fichier commenté, résistance à l'injection de prompt.
- La compatibilité réelle avec chaque fournisseur (Anthropic, OpenAI, Mistral, Ollama) : les tests jouent des flux scénarisés.
- L'installation et l'usage du MCP dans un vrai client LLM (Claude Code) : essai à la main, non fait en T17.
- La surveillance du fichier sur un vrai volume Docker (Docker Desktop, montage réseau) et avec chaque éditeur.
- Le bot en conteneur : image musl, certificats, accès réseau sortant.
- La durée de la sauvegarde sur une base réelle : mesurée une fois en T17 sur une base synthétique (100 000 et 1 000 000 de messages), pas en continu.
- L'écho d'un son d'interface dans un vrai micro sur haut-parleurs.
- Le code d'erreur `internal` (panne de la base) : aucun test ne la provoque.

V1.2, à tester à la main (essais de [v1.2/manual-tests.md](v1.2/manual-tests.md) entre parenthèses) :

- Tout le client sous Windows, sur la machine de Bastien : capture d'un écran et d'une fenêtre, son de la seule application, affichage, touche globale, lien cliqué. La CI ne prouve que la compilation et les tests sans matériel (T21, T26.7 à T26.14, T30, T31).
- Le partage sous Windows 10 (sans son) et sur une seconde marque de carte graphique : non couverts par une seule machine (T21.I, T30.8, R6).
- La qualité du partage à l'œil : texte lisible, fluidité à 30 et 60 images par seconde, décalage entre l'image et le son, plein écran (T29.2, T30.2, T31.3, M3, M4).
- Ce que le partage coûte au jeu partagé, en images par seconde (T21.F, T30.5).
- Le son du partage : bonne application capturée, voix de Disvoice absente, pas d'écho chez un spectateur sur haut-parleurs (T20.2, T21.C à E, T29.4, T29.5, T30.6, R4).
- La touche de push-to-talk dans de vrais jeux en plein écran, avec un jeu lancé en administrateur et sous anti-triche (Vanguard, EAC, BattlEye) ; les boutons latéraux de plusieurs souris (T20.3, T21.G, T26.2, T26.11, R1, R2).
- Les autorisations macOS (partage, surveillance des saisies) : première demande, refus, et tenue après une mise à jour avec la signature ad hoc (T20.5, T26.1, T29.1).
- Le lien d'invitation cliqué depuis un navigateur et une messagerie, application ouverte ou fermée, sur les deux systèmes (T20.4, T21.H, T26.4, T26.8, R3).
- DeepFilterNet à l'oreille, et le ressenti de sa latence ; « Tester mon micro » avec un vrai micro (T33.1 à T33.6).
- Le débit sortant d'un vrai serveur sur une connexion domestique, avec plusieurs spectateurs par Internet (M7, R5).
- La lecture du flux H.264 par un vrai navigateur (client web V2) : non vérifiée en V1.2, sans essai prévu.
- Le rendu GPUI des nouveaux écrans : sélecteur, vidéo, autocomplétion, menu de modération, pastilles (T28, T29, T30, T31).

V1.6, à tester à la main (essais de [v1.6/manual-tests.md](v1.6/manual-tests.md) entre parenthèses) :

- Le rendu de tout le client de la V1.6 : fichiers joints, miniatures, cartes, visionneuse, onglet GIF, onglets « GIF » et « Stockage » de l'administration, bandeau d'alerte (T81, T83, T84, T85).
- Un vrai glisser-déposer, un vrai collage d'une capture, la boîte « Enregistrer sous » du système, un vrai survol de GIF (T81.2, T81.3, T83.2, T83.5).
- La mémoire du client dans un vrai usage : fil d'images sur un vrai serveur, visionneuse, onglet GIF (T83.11, T84.5, T79.2).
- Les fichiers sur un vrai réseau et derrière un proxy (T78.1, T78.2) ; l'alerte sur un vrai disque presque plein (T80.1).
- Le bot avec un vrai LLM devant des noms de fichiers (T86.1).
- Le code Windows de RS5 à RS7, compilé par la CI seulement (T87).

V1.6, retours du 15/12/2026 (`0.6.0-beta.3`, recette T94 dans [v1.6/acceptance.md](v1.6/acceptance.md#recette-des-retours-du-15122026-r1-à-r11)) :

- Le rendu des retours R1 à R11 : bouton « + », visionneuse (image centrée, barre sous la bande du haut), flèche « afficher dans le dossier », bandeau fermé, seuil et quota verrouillé de l'onglet « Stockage », lignes sans débordement, GIF animés, curseur qui clignote, Tab qui sélectionne (T91.1 à T91.10, T92.1 à T92.9, T94.1 à T94.3, T95.1 à T95.9). Les tests de F266, F268 (clic) et F272 ne lisent que le texte source.
- La mémoire des GIF animés par défaut (T93, non faite) et la consommation du curseur (T95.10), non mesurées.
- Un vrai dossier `gifs/` et `DISVOICE_TOTAL_QUOTA_MB` sur le serveur livré, sous Docker (T89.1, T90.1 à T90.4).

V1.7, à tester à la main (essais de [v1.7/manual-tests.md](v1.7/manual-tests.md) entre parenthèses ; recette T115 dans [v1.7/acceptance.md](v1.7/acceptance.md)) :

- Le rendu de tout le profil : page « Profil », sélecteur de photo du système et aperçu, fiche d'un membre ouverte de partout, menu et pastilles de statut, avatars ronds partout, ligne « Photos de profil » de l'onglet « Stockage » (T109.1, T109.2, T110.1 à T110.6, T111.1 à T111.5, T112.2 à T112.4, T114.2 à T114.11).
- Le dessin et la mémoire du fil avec avatars, en initiales puis avec photos, dans une vraie fenêtre : non mesurés (T112.1, T114.1, T100.3).
- L'absence automatique sur un vrai système : durée réelle, écran verrouillé, écran en veille, lecture sans permission, Windows (T99.1 à T99.8, T109.4, T109.5).
- Les sons : « Profil modifié par un admin » à l'oreille, « Ne pas déranger » sans aucun son d'interface mais avec les voix et les partages (T105.2, T109.3, T115.1).
- Un lien de profil ouvert dans le vrai navigateur (T111.4) ; `list_users` lu par un vrai modèle (T113.1).
- Le code Windows de la lecture de l'inactivité, compilé et testé sans matériel par la CI seulement.

V1.8, à tester à la main (essais de [v1.8/manual-tests.md](v1.8/manual-tests.md) entre parenthèses ; recette T134 dans [v1.8/acceptance.md](v1.8/acceptance.md)) :

- Le rendu des messages privés : section « Messages privés », choix des membres, groupes, « écrit… », « Vu », bandeaux du blocage et de la lecture seule, fiche (T125.1 à T125.6, T127.1 à T127.8, T129.1 à T129.4).
- Les notifications du système : autorisation, notification muette, clic qui ouvre le lieu, « Concentration » ; aucune n'a jamais été émise par le client (T118.1 à T118.4, T130.1 à T130.3) ; temps d'affichage non mesuré (T118.5, T118.7).
- L'icône, son menu, la pastille, la fenêtre cachée puis ramenée, le lancement au démarrage, dans le client livré (T116.1 à T116.5, T116.8, T116.9, T123.1 à T123.12).
- Les deux nouveaux sons à l'oreille et les interrupteurs par catégorie (T121.1, T121.2) ; niveaux de notification et cloche barrée (T130.4).
- La photo du serveur sur les tuiles, la purge des messages privés, « Amis en ligne », le profil enregistré à la sortie du champ (T132.1 à T132.4, T133.1 à T133.7).
- Le code Windows de l'icône, de la pastille, du toast, de la bulle et du lancement au démarrage, compilé et testé sans matériel par la CI seulement (T116.3, T116.6, T118.7, T118.8, T123.6 à T123.9, T130.2, T130.3).

V1.9, à tester à la main (essais de [v1.9/manual-tests.md](v1.9/manual-tests.md) entre parenthèses ; recette T152 dans [v1.9/acceptance.md](v1.9/acceptance.md)) :

- La carte d'aperçu à l'écran : arrivée sans saut de lecture, nom du site, titre, description, hôte, miniature, YouTube, image directe et visionneuse, thèmes clair et sombre (T145.1 à T145.3, T147.1 à T147.5, T147.8, T147.9).
- La boîte « Ouvrir ce lien dans votre navigateur ? », le spoiler, « Masquer les aperçus de liens », un titre piégé affiché tel quel (T145.4 à T145.10, T147.6, T147.7).
- « Retirer l'aperçu », le bandeau et son son, l'onglet « Aperçus de liens » des admins, la ligne du stockage (T149.4 à T149.6, T150.2 à T150.4, T150.6 à T150.8).
- Un aperçu d'un vrai site par le serveur livré, depuis l'image Docker, et le MCP avec un vrai LLM (T146.1, T151.1, T152.1).
- La mémoire résidente du serveur pendant un décodage au plafond, au-dessus de la cible pour un JPEG progressif CMYK (à trancher, [v1.9/acceptance.md](v1.9/acceptance.md#mesures)).

V1.10, à tester à la main (essais de [v1.10/manual-tests.md](v1.10/manual-tests.md) entre parenthèses ; recette T163 dans [v1.10/acceptance.md](v1.10/acceptance.md)) :

- Le micro fermé avec un vrai périphérique lent (Bluetooth), et la première syllabe à l'ouverture (T156.1 à T156.3).
- La baisse et la remontée à l'oreille, voix et partage, et leur délai réel (T160.1 à T160.6, T163.1).
- La touche de parole prioritaire dans un vrai jeu, sous macOS et sous Windows (T159.1 à T159.4).
- L'alerte micro coupé à la voix réelle, son, clignotement et texte (T158.1 à T158.5, T163.2).
- L'anneau, le mégaphone et la ligne de l'onglet « Serveur » (T161.1 à T161.5).
- La fin de la parole prioritaire quand le réseau tombe, et le réglage par le MCP avec un vrai LLM (T163.3, T163.5).

V1.12, à tester à la main (essais de [v1.12/manual-tests.md](v1.12/manual-tests.md) entre parenthèses ; recette T183 dans [v1.12/acceptance.md](v1.12/acceptance.md)) :

- Une vraie caméra, sous macOS et sous Windows : question du système, voyant allumé puis éteint, caméra prise ou débranchée, couleurs (T174.1 à T174.20, T176.3, T176.6, T186.1, T186.2).
- Le vrai sélecteur de macOS depuis le lanceur, les vignettes de Windows, l'absence de demande « Enregistrement de l'écran » (T169.1 à T169.7, T176.1, T176.2, T176.5).
- La mosaïque, les fenêtres à part, le plein écran sur un et deux écrans, avec de vrais partages (T175.1 à T175.11, T177.1 à T177.11, T182.1).
- Les webcams dans l'appel : miroir, bulle, masquage, son « Webcam allumée » à l'oreille (T179.1 à T179.18).
- La baisse de qualité sur un vrai Wi-Fi faible, sans effet pour les autres (T168.2, T184.1 à T184.4).
- L'écran qui reste allumé pendant un partage, puis se met en veille (T187.1 à T187.5).
- La mémoire du vrai client sur 10 minutes de mosaïque, et la première image sur un vrai réseau (T183.1, T183.2).
- Tout le code Windows de la version, compilé et testé sans matériel par la CI seulement.

V1.13, à tester à la main (essais de [v1.13/manual-tests.md](v1.13/manual-tests.md) entre parenthèses ; recette T201 dans [v1.13/acceptance.md](v1.13/acceptance.md)) :

- Le coût du fond animé sous Windows, qui décide s'il est fixe par défaut (T188.1, T188.2, T188.4).
- L'aspect des cinq thèmes, sur tous les écrans : jamais regardé par personne (T190.1 à T190.4, T191.1 à T191.6, T195.7).
- Le mouvement du fond, son arrêt et sa reprise, sous les deux systèmes (T192.1 à T192.6, T193.1 à T193.3).
- L'import avec le vrai sélecteur de fichier, une grande photo, un fichier plein de fautes, et la documentation suivie par quelqu'un qui ne développe pas (T194.1 à T194.4, T195.1 à T195.6, T196.1, T196.2).
- Le thème d'un serveur entre deux vrais clients, et la sortie d'un thème illisible (T199.1 à T199.6, T200.1 à T200.5, T201.4).
- Le temps d'un changement de thème et la mémoire après cinquante changements, non mesurés sur le client (T201.3).
- Le retour de l'image après une mauvaise passe d'un vrai réseau (T201.1).
- Tout le code Windows de la version, compilé et testé sans matériel par la CI seulement.

V1.14, première livraison (vidéos), à tester à la main (essais de [v1.14/manual-tests.md](v1.14/manual-tests.md) entre parenthèses ; recette T217 dans [v1.14/acceptance.md](v1.14/acceptance.md)) :

- Le lecteur dans le vrai client, sous macOS et sous Windows : jamais vu par personne (T213.1 à T213.10, T208.1 à T208.7, T210.1 à T210.10).
- La fenêtre à part et le plein écran, sur un et deux écrans (T215.1 à T215.11).
- La première publicité (T202.6, T208.7, T210.10).
- L'écart réel entre deux personnes, et les gestes dans la barre de YouTube (T213.10, T212.4).
- Les commandes, le bandeau, la file et les notes à l'écran (T211.1 à T211.3, T212.1 à T212.8, T214.1 à T214.7).
- Un partage dont la fenêtre se ferme, avec de vraies applications (T228.1 à T228.9).
- Le partage d'un écran avec le son pendant qu'on regarde (T202.4, T213.7).

V1.14, seconde livraison (musique, corrections, interface), à tester à la main (recette T227 dans [v1.14/acceptance.md](v1.14/acceptance.md#recette-de-la-musique-0140-beta2)) :

- Installer le programme de musique en suivant la page, à côté du serveur puis sur une autre machine (T226.1 à T226.3, T240.2, T240.4).
- La musique à l'oreille : son juste, voix par-dessus, haut-parleurs avec l'annulation d'écho (T224.1 à T224.7, T222.1, T221.1).
- Une musique et une vidéo en même temps (T244.1 à T244.5, T242.1 à T242.6).
- Le partage sous Windows 10, chez le testeur (T230.1 à T230.3).
- Les boutons de la fenêtre et les curseurs sous Windows (T229.1 à T229.5).
- La barre de la vidéo, la file et ses boutons, les messages du chat (T236.1 à T236.6, T241.1 à T241.6, T243.1 à T243.9, T238.1 à T238.3).
- Les bandeaux, l'anneau de parole, les épinglés, la sélection du texte (T231.1 à T231.7, T232.1 à T232.3, T233.1 à T233.9).
- La réduction de bruit « Avancée » sous charge (T239.1 à T239.4).
- Le programme coupé ou refusé par YouTube (T235.1 à T235.4, T240.3).
- La charge et une longue playlist sur le NAS (T222.2, T240.1, T245.1).
- Tout le code Windows de la version, compilé et testé sans matériel par la CI seulement.

V1.14, troisième livraison (refus de YouTube et retours d'essais), à tester à la main (recette T251 dans [v1.14/acceptance.md](v1.14/acceptance.md#recette-des-retours-dessais-0140-beta3)) :

- Le niveau de la musique à l'oreille : on comprend quelqu'un qui parle à 50 %, aucun grésillement à 100 % (T247.1 à T247.3).
- L'icône près de l'horloge, à toutes les tailles, sur une barre claire et une sombre (T249.1 à T249.5).
- Les lignes des files : croix, titre qui défile, glisser, moins d'animations (T248.1 à T248.4).
- Le guide suivi sur un NAS, avec Compose puis Portainer (T250.1 à T250.4).
- Le journal devant un vrai refus de YouTube (T246.1, T246.2).

V1.15, à tester à la main (essais de [v1.15/manual-tests.md](v1.15/manual-tests.md) entre parenthèses ; recette T264 dans [v1.15/acceptance.md](v1.15/acceptance.md)) :

- La voix de qui sort et revient, à l'oreille, puis une soirée sur le NAS (T252.1 à T252.3).
- Le crayon et la corbeille dans la vraie fenêtre : clic ailleurs, clavier, cadre visible, cinq thèmes (T253.1 à T253.7, T258.1 à T258.8).
- La maison et les bandeaux alignés, sous macOS et sous Windows (T254.1 à T254.5).
- La page d'administration, de 860 pixels au plein écran : jamais regardée par personne (T256.1 à T256.6, T263.1, T263.2).
- Ranger les canaux à la souris et au clavier, régler un canal (T259.1 à T259.5, T260.1 à T260.6).
- La grille de GIF animés, fluide ou non sous Windows (T261.1 à T261.4).
- Les membres d'une vraie base, et ce qu'un admin voit d'un Invisible (T262.1 à T262.7, T264.1).
- Tout le code Windows de la version, compilé et testé sans matériel par la CI seulement.

V1.16, à tester à la main (essais de [v1.16/manual-tests.md](v1.16/manual-tests.md) entre parenthèses ; recette T281 dans [v1.16/acceptance.md](v1.16/acceptance.md)) :

- La mise à jour d'une copie d'un vrai serveur `0.15`, en suivant les notes de version (T267.1, T269.1, T267.4).
- Tous les nouveaux écrans, jamais regardés par personne : « Rôles », « Qui peut ? », la fenêtre d'accord, « Voir comme » (T270.1 à T270.8, T276.1 à T276.5, T274.1 à T274.5).
- Un droit retiré pendant qu'on parle, qu'on écrit ou qu'on envoie un fichier (T275.1 à T275.3, T280.1 à T280.4).
- Ce que voit un visiteur, et l'éclair de la fiche qui se referme (T277.1 à T277.4, T280.5).
- La couleur des pseudos dans les cinq thèmes et sur une image de fond (T278.1 à T278.6).
- Un vrai LLM qui change des droits, par le bot ou le MCP (T279.4).
- Tout le code Windows de la version, compilé et testé sans matériel par la CI seulement.
