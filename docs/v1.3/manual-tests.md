# Disvoice V1.3 — Essais à la main

Partie V1.3 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 7. V1.3

Une séance, à faire après la V1.3 complète. Rien ici n'est vérifié.

### Déroulé de la séance (T42)

Les essais T35 à T41 ci-dessous, enchaînés dans un ordre pratique. Chaque étape renvoie aux essais par leur numéro ; T35 et T37 n'ont pas de numéros, leurs points sont cités « point n » dans l'ordre de leur liste. Rien n'est fait.

**Matériel** : le Mac (macOS 14 ou plus, deux écrans pour T41) et un PC sous Windows 11 ; un jeu en plein écran sur chacun, dont un lancé en administrateur sous Windows ; un clavier QWERTY et un AZERTY (ou les deux dispositions du système) ; une souris à boutons latéraux ; un casque.

**Comptes et serveurs** : un serveur sur le Mac, protégé par mot de passe, préparé comme au début de ce fichier (« Préparation », binaires du produit en version `0.3.0-beta.1`) ; deux comptes, Alice (admin) sur le Mac et Bob (membre) sur le PC ; un troisième client sur le Mac (`--data-dir`, membre) pour T37 et le troisième partage de T41.6, qui reste hors du vocal quand on essaie les raccourcis (deux clients du même Mac en vocal basculeraient ensemble) ; deux serveurs de plus pour T40 (un second lancé sur le Mac avec un autre `--data-dir` et d'autres ports, un troisième arrêté).

1. **Mac, premier lancement, sans serveur** : T40.2 (accueil sans serveur), T40.1, puis les réglages : T39.1, T39.2, T39.5, T39.6, T39.8. T39 demande par ailleurs un client relié à deux serveurs : refaire T39.5 à T39.8 à l'étape 6, serveurs ajoutés.
2. **Mac, mot de passe** : T35 points 1 et 2 (serveur protégé ajouté, relance sans demande, droits de `passwords.json`).
3. **Mac, autorisation et raccourcis** (Alice seule en vocal) : T36.12 avant toute autorisation, puis T36.1 (accorder) ; T36.13 ensuite, en retirant l'autorisation dans Réglages système › Confidentialité et sécurité › Surveillance des saisies (après un refus, macOS ne redemande pas), puis la rendre ; T39.3, T39.4 ; T36.3, T36.4, T36.5, T36.14, T36.15, T36.16.
4. **Deux postes** (Bob rejoint sur le PC, avec son mot de passe) : T36.2 et T36.7 (Bob écoute) ; T38.1 à T38.6 ; T36.6 (Alice nomme Bob admin, Bob coupe le micro d'Alice et le rétablit, Alice lui retire le rôle) ; T41.10 sur les curseurs hors partage (volume d'un utilisateur, volume des sons, gain, seuil).
5. **Trois clients** (le troisième sur le Mac) : T37 points 1 à 5 (Alice agit sur Bob, puis sur le troisième client vu de Bob).
6. **Accueil** : T40.3, T40.4, T40.5 (Alice écrit, Bob regarde l'accueil ; les serveurs de plus servent aux cartes et à « injoignable »), T40.7. Pour les six serveurs de T40.5, lancer trois serveurs de plus sur le Mac, chacun avec son `--config`, son `--data-dir` et d'autres ports dans `[network]` ; sinon la limite de cinq cartes reste couverte par les seuls tests `home_shows_five_cards_at_most` et `cards_need_an_unread_message_and_stop_at_five`.
7. **Partage** (Alice partage, Bob regarde, puis l'inverse ; le troisième client partage pour T41.6) : T41.1 à T41.4, T41.6, T41.6b, T41.7, T41.9, T41.10 pour le volume du partage (panneau et fenêtre), T40.6, T40.8 ; puis T41.5 et T41.5b (relances).
8. **Export** : T39.7 (après la séance, les journaux sont pleins).
9. **Windows** (Bob) : T35 point 5 ; T36.8 à T36.11, T36.17, T36.18, T36.19 ; refaire sous Windows les étapes 1, 4, 6 et 7 pour T38, T39, T40 et T41 (chacun se fait « sous macOS, puis sous Windows »).
10. **Fin** : T41.8 (écran débranché, relance) ; puis T35 point 3 (Alice change le mot de passe, Bob relance son client) et T35 point 4 (Bob retire le serveur, en dernier).

Les résultats vont dans la case « Résultat » de chaque essai (T35 et T37 n'en ont pas : noter à la suite du point). Les choix « à valider par Bastien » de la V1.3 sont listés à la fin de ce §, avec leur détail dans [v1.3/decisions.md](decisions.md), section « V1.3 — en cours de route ».

### T35 — mot de passe gardé

- Ajouter un serveur protégé, quitter le client, le relancer : aucune demande de mot de passe.
- Dans le dossier du client : `ls -l passwords.json` montre `-rw-------` (macOS) ; `servers.json` ne contient pas le mot de passe.
- Un admin change le mot de passe ; relancer le client : « Mot de passe du serveur incorrect », saisie, connexion ; à la relance suivante, aucune demande.
- Retirer le serveur : `passwords.json` n'a plus d'entrée pour lui.
- Sous Windows : même parcours (les droits du fichier n'y sont pas restreints, comme pour la clé d'identité).

### T36 — raccourcis globaux

Avec les valeurs par défaut (« ⌘⇧M » et « ⌘⇧D » sous macOS, « Ctrl+Maj+M » et « Ctrl+Maj+D » sous Windows), dans un canal vocal, un second client qui écoute. Changer un raccourci demande l'onglet « Raccourcis » (T39).

macOS, app de `scripts/bundle-macos.sh` :

- **T36.1** — Sans « Surveillance des saisies » : rejoindre le vocal ouvre la demande du système ; l'accorder, puis quitter et rejoindre le vocal : les raccourcis marchent. Résultat :
- **T36.2** — Dans un jeu en plein écran : « ⌘⇧M » coupe puis rétablit le micro (le second client n'entend plus, puis entend), « ⌘⇧D » coupe puis rétablit le son ; le jeu reçoit aussi la touche. Résultat :
- **T36.3** — « ⌘⇧M » tenu deux secondes : une seule bascule. Résultat :
- **T36.4** — « M » seul, « ⌘M » et « ⌃⇧M » : aucune bascule. Résultat :
- **T36.5** — Un raccourci avec Ctrl ou Option sur une lettre (par exemple « ⌃⌥K », après T39) : il marche dès le premier appui après l'entrée dans le vocal, sans avoir tapé la lettre seule. Résultat :
- **T36.6** — Micro coupé par un admin : « ⌘⇧M » ne fait rien ; « ⌘⇧D » coupe toujours le son. Résultat :
- **T36.7** — Push-to-talk (F13, puis bouton latéral) dans le même jeu, raccourcis actifs : comme T26.2. Résultat :
- **T36.12** — Première entrée dans le vocal, « Surveillance des saisies » jamais demandée, en activation vocale (pas de push-to-talk) : la demande du système apparaît-elle pour les raccourcis ? Noter ce qui s'affiche dans Disvoice. Résultat :
- **T36.13** — « Surveillance des saisies » refusée, en activation vocale : les raccourcis ne marchent pas, la voix part toujours ; noter ce que Disvoice affiche (aucun texte prévu avant T39). Résultat :
- **T36.14** — Raccourci « Ctrl+Maj+1 » (après T39), clavier QWERTY puis AZERTY (sur AZERTY : Ctrl+Maj+&, qui s'affiche « ⌃1 ») : Ctrl+Maj sur la touche 1 bascule ; Ctrl seul sur la même touche ne fait rien. Résultat :
- **T36.15** — Raccourci sur un bouton de souris avec un modificateur (après T39, par exemple Maj tenue avant de cliquer sur « Modifier », puis bouton latéral) : enregistré avec Maj ; Maj + bouton bascule, le bouton seul ne fait rien. Résultat :
- **T36.16** — Hors du vocal, « ⌘⇧M » : rien ne bascule (les raccourcis ne sont écoutés que dans le vocal, à valider par Bastien). Résultat :

Windows :

- **T36.8** — Dans un jeu en plein écran : « Ctrl+Maj+M » et « Ctrl+Maj+D », comme T36.2, puis tenu (T36.3) et sans l'un des modificateurs (T36.4). Résultat :
- **T36.9** — Même essai dans un jeu lancé en administrateur (comme T26.11) : noter ce qui marche. Résultat :
- **T36.10** — Ctrl droite et Maj droite au lieu de gauche : la bascule a lieu. Résultat :
- **T36.11** — Push-to-talk, raccourcis actifs : comme T26.11 à T26.13. Résultat :
- **T36.17** — Raccourci « Ctrl+Maj+1 » (après T39), clavier QWERTY puis AZERTY (sur AZERTY : Ctrl+Maj+&, qui s'affiche « Ctrl+1 ») : Ctrl+Maj sur la touche 1 bascule ; Ctrl seul sur la même touche ne fait rien. Résultat :
- **T36.18** — Raccourci sur un bouton de souris avec Ctrl (après T39, Ctrl tenu avant le clic sur « Modifier ») : comme T36.15. Résultat :
- **T36.19** — Hors du vocal, « Ctrl+Maj+M » : rien ne bascule. Résultat :

### T37 — bandeau et sons

Trois clients (un admin, deux membres), « Sons d'interface » coché, volume par défaut. Non fait.

- À l'oreille : chaque son se distingue de tous les autres. Témoin dans le salon : arrivée, départ, déplacé (arrivée), déplacé (départ), micro coupé et rétabli par un admin, sorti du vocal, expulsé, banni, partage démarré, partage arrêté par un admin ; hors du vocal : nommé admin, rôle admin retiré ; mes bascules : micro coupé, micro rétabli, casque coupé, casque rétabli (au clic, et au raccourci une fois T36 livré). Noter les paires qui se confondent.
- Cible : chaque action d'un admin sur moi affiche son bandeau rouge (texte du § 2 de `docs/v1.3/spec.md`) même si un autre serveur est affiché ; expulsé ou banni, la page « hors ligne » reste et le bandeau s'y ajoute.
- « Casque coupé » s'entend en entier, puis plus rien ; casque coupé, aucun autre son.
- « Sons d'interface » décoché : aucun son, les bandeaux restent.
- Hors du vocal, le son d'une action qui me vise sort sur la sortie choisie, sans ouvrir le micro.

### T38 — icônes et état micro/casque

Deux clients sur le même serveur (Alice, admin, et Bob), sous macOS puis sous Windows. Non fait.

- **T38.1** — Panneau du bas : micro et casque sont des icônes sans texte, nettes (Retina et écran 100 %), de la taille des autres boutons du panneau ; le survol montre l'infobulle d'avant (« Couper le micro », « Couper le casque »…). Résultat :
- **T38.2** — Micro coupé : icône barrée sur fond rouge. Casque coupé : les deux icônes barrées, les deux fonds rouges. Rouvert : icônes normales, fond d'origine. Résultat :
- **T38.3** — Alice coupe le micro de Bob : chez Bob, icône barrée, bouton grisé et sans effet, infobulle « Micro coupé par un admin ». Résultat :
- **T38.4** — Chez Alice, à droite du nom de Bob : micro barré gris quand Bob coupe son micro ; casque barré gris (sans micro gris) quand il coupe son casque ; micro barré rouge quand Alice le coupe, à côté du casque gris si son casque est coupé. Plus de texte « micro coupé ». Résultat :
- **T38.5** — Bob coupe son micro avant de rejoindre le salon : Alice voit le micro gris dès son arrivée. Bob bascule au raccourci : même mise à jour qu'au clic. Résultat :
- **T38.6** — Volume de Bob réglé à 60 % dans sa fiche : le pourcentage ne s'affiche plus à côté de son nom ; la fiche le montre toujours. Résultat :

### T41 — partage dans une fenêtre, curseurs

Deux postes dans le même canal vocal, l'un partage, l'autre regarde ; un troisième partage pour l'essai 6. Le poste qui regarde a deux écrans. Sous macOS, puis sous Windows. Non fait.

- **T41.1** — Plein écran depuis le panneau : « Ouvrir dans une fenêtre » est inactif. « Ouvrir dans une fenêtre » : une fenêtre normale « {pseudo} — partage d'écran » s'ouvre avec la vidéo, le volume, « Plein écran », « Ramener » et « Arrêter de regarder » ; elle se redimensionne, se déplace sur le second écran et passe derrière la fenêtre principale quand on clique dans celle-ci. La fenêtre principale n'a plus de panneau de partage, le chat prend la place, et « Partage de {pseudo} ouvert dans une fenêtre » avec « Ramener » est au-dessus du chat. Résultat :
- **T41.2** — « Plein écran » depuis la fenêtre (le bouton de la fenêtre devient « Quitter le plein écran »), puis Échap : retour dans la fenêtre, à sa place sur le second écran, l'image continue. Même chose en fermant le plein écran par le système. Résultat :
- **T41.3** — « Ramener » (dans la fenêtre, puis dans le rappel) : la fenêtre se ferme, le partage revient dans le panneau sans coupure de regard. Résultat :
- **T41.4** — Fermer la fenêtre par sa croix (et par Alt+F4 sous Windows), aussi avec une popup ouverte dans la fenêtre principale : le partage revient dans le panneau, toujours regardé. Résultat :
- **T41.5** — Redimensionner la fenêtre à une taille repérable (noter largeur et hauteur du contenu, sous la barre de titre), « Ramener », rouvrir ; refaire trois fois : même taille au point près, même place, la hauteur ne grandit pas d'une barre de titre à chaque fois (macOS surtout). Puis « Ramener », quitter le client, le relancer, regarder, rouvrir : même taille, même place. Résultat :
- **T41.5b** — Déplacer la fenêtre puis quitter le client fenêtre ouverte (⌘Q, ou fin forcée) : à la relance, la fenêtre reprend la place de sa dernière fermeture, pas celle d'avant l'arrêt (perte attendue). Pendant un long glisser de la fenêtre, basculer le micro au raccourci : aucune latence perceptible. Résultat :
- **T41.6** — Fenêtre ouverte, regarder l'autre partage : la vidéo change dans la même fenêtre, le titre et le rappel suivent. Résultat :
- **T41.6b** — Fenêtre ouverte, afficher un serveur hors ligne puis aucun serveur : le rappel reste avec « Ramener ». Résultat :
- **T41.7** — Fenêtre ouverte (puis en plein écran depuis la fenêtre) : arrêt du partage regardé, sortie du vocal, coupure du réseau, « Arrêter de regarder » : la fenêtre se ferme chaque fois. Résultat :
- **T41.8** — Fenêtre laissée sur le second écran, client quitté, écran débranché, client relancé : la fenêtre s'ouvre au centre de l'écran principal. Résultat :
- **T41.9** — Mémoire et processeur, fenêtre ouverte, comparés au panneau (comme T31.10 et T31.11) : pas de hausse notable (une seule image décodée). Résultat :
- **T41.10** — Un clic sur chaque case de chaque curseur : volume du partage (panneau et fenêtre), volume d'un utilisateur (sa fiche), volume des sons, gain, seuil. Chaque fois, la case cliquée est la dernière allumée et la valeur affichée est la sienne (10e case du volume du partage : 100 %). Résultat :

### T40 — accueil

Trois serveurs dans la barre (dont un arrêté), deux postes : Bob regarde l'accueil, Alice (admin) écrit. Sous macOS, puis sous Windows. Non fait.

- **T40.1** — Lancer le client : il s'ouvre sur l'accueil, l'icône « Accueil » (maison) en haut de la barre, mise en avant, séparée des serveurs par un trait, nette (Retina et écran 100 %). Le survol dit « Accueil ». Résultat :
- **T40.2** — Retirer tous les serveurs : l'accueil montre « Aucun serveur » et « Ajoutez un serveur… », comme avant. Résultat :
- **T40.3** — Alice écrit « @tous », puis « @bob », puis un message sans mention : chez Bob, sans rien toucher, « Serveurs actifs » 1, « Messages non lus » 3, « Mentions @tous » 1, « Mentions personnelles » 1, et une carte avec les mêmes chiffres. Un serveur arrêté ou en reconnexion : « 1 serveur(s) injoignable(s) » sous le récap, ses non-lus ne comptent pas. Résultat :
- **T40.4** — Clic sur la carte : le serveur s'ouvre sur le canal de la mention personnelle (pas le premier canal) ; retour à l'accueil par l'icône : les chiffres ont baissé. Tout lu : « Tout est lu », sans carte. Résultat :
- **T40.5** — Alice rejoint un canal vocal : la carte de Bob affiche « 1 en vocal ». Six serveurs avec des non-lus : 5 cartes au plus, la plus mentionnée en premier. Résultat :
- **T40.6** — Partage regardé dans sa fenêtre à part, puis clic sur l'icône « Accueil » : le rappel « Partage de {pseudo} ouvert dans une fenêtre » reste au-dessus de l'accueil, avec « Ramener ». Résultat :
- **T40.8** — En vocal sur un serveur, en partageant son écran et en regardant un autre partage dans le panneau : clic sur « Accueil ». À gauche de l'accueil, le panneau du bas reste (canal vocal et « Raccrocher », partage émis et « Arrêter », micro, casque, engrenage), sans pseudo ni rôle ; le partage regardé reste dans son panneau à droite. Micro, casque, « Raccrocher » et « Arrêter » marchent depuis l'accueil. Relancer le client avec des serveurs enregistrés : l'engrenage de l'accueil ouvre les réglages. Résultat :
- **T40.7** — Les libellés des chiffres d'une carte (ceux du récap) et la mise en page de l'accueil conviennent (à valider par Bastien). Résultat :

### T39 — réglages et À propos

Un client relié à deux serveurs, sous macOS puis sous Windows. Non fait.

- **T39.1** — Réglages : onglets « Audio et micro », « Raccourcis », « Identité », « À propos », dans cet ordre. Résultat :
- **T39.2** — « Audio et micro » au premier lancement : périphériques, mode d'activation, seuil et niveau, puis « Afficher les réglages avancés » ; rien d'autre. Un clic déplie gain, réduction de bruit (et son avertissement), annulation d'écho, « Tester mon micro », « Sons d'interface » et son volume, et le lien devient « Masquer les réglages avancés ». Quitter et relancer : l'état est gardé. Noter l'aspect, replié et déplié. Résultat :
- **T39.3** — Push-to-talk : la touche s'affiche avec « Changer la touche », qui ouvre « Raccourcis ». Résultat :
- **T39.4** — « Raccourcis » : pour chaque ligne, « Modifier », appuyer sur une touche, puis sur un bouton de souris : le raccourci s'affiche. Donner à une ligne le raccourci d'une autre : « Déjà utilisé par « {ligne} » ». « Effacer » vide la ligne. Le raccourci marche hors de la fenêtre. Résultat :
- **T39.5** — « À propos » : version, commit et date (comparer avec `git log -1` et l'heure de la construction), licence, système, version et architecture justes. Un client construit hors d'un dépôt git (depuis une archive des sources) affiche « inconnu » pour le commit. Résultat :
- **T39.6** — Le lien du dépôt s'ouvre dans le navigateur ; « Ouvrir le dossier » ouvre le dossier des données dans le Finder (l'Explorateur sous Windows). Résultat :
- **T39.7** — « Exporter les journaux » : le sélecteur de dossier du système s'ouvre ; après choix, le chemin du zip s'affiche sous le bouton. Ouvrir le zip : `disvoice.log` (et `disvoice.log.1` s'il existe) et `resume.txt` (version, commit, date, système, architecture, périphériques, réglages audio, serveurs avec adresse, pseudo et état) ; ni clé d'identité ni mot de passe. Exporter vers un dossier en lecture seule : l'erreur s'affiche sous le bouton. Annuler le sélecteur : rien ne change. Résultat :
- **T39.8** — Triple clic sur la version : la vue des journaux s'ouvre sous la page, rien ne l'annonçait ; le filtre et le suivi du fichier marchent comme avant. Fermer les réglages et les rouvrir : la vue est cachée. Résultat :

### Choix à valider (V1.3)

Décisions marquées « à valider par Bastien » dans [v1.3/decisions.md](decisions.md), section « V1.3 — en cours de route ». Répondre « gardé » ou « à changer » pour chacune. Rien n'est validé.

- **T34** — Celui qui sort d'un canal devenu réservé reçoit son propre `voice_left` (`restricted`), admin rétrogradé compris. Réponse :
- **T34** — `set_self_voice` vers l'état déjà connu est accepté sans rien diffuser ; un déplacement par un admin garde l'état micro/casque. Réponse :
- **T34** — Tous les rôles peuvent envoyer `set_self_voice`, depuis la seule session qui a rejoint le vocal, sans passer par les droits. Réponse :
- **T34** — Un message d'admin qui porte `@pseudo` et `@tous` ne compte qu'en `@tous`. Réponse :
- **T34** — Les raisons d'entrée et de sortie ne sont pas gardées dans l'état du client, seulement lues sur le message. Réponse :
- **T34** — Un `join_voice` perdu dans une course (canal supprimé ou réservé entre-temps) ressort avec `deleted` ou `restricted`. Réponse :
- **T35** — Seul le client graphique garde les mots de passe ; `disvoice-cli`, le MCP et le bot ne lisent ni n'écrivent `passwords.json`. Réponse :
- **T35** — Un `passwords.json` illisible est remplacé à la prochaine écriture : ses autres entrées sont perdues. Réponse :
- **T35** — Une entrée dont le serveur n'est plus dans `servers.json` n'est pas nettoyée, et resert si l'adresse est rajoutée. Réponse :
- **T35** — `server_access_changed` vers « public », reçu en direct, efface le mot de passe gardé. Réponse :
- **T35** — Un mot de passe gardé puis refusé est redemandé avec « Mot de passe du serveur incorrect ». Réponse :
- **T35** — Mot de passe changé par un autre admin : rien ne bouge tant que la session vit ; l'ancien est refusé puis effacé à la reconnexion. Réponse :
- **T36** — Les raccourcis ne sont écoutés qu'en vocal (ou onglet audio ouvert) : hors vocal, le raccourci ne fait rien alors que le bouton bascule. Réponse :
- **T36** — Un raccourci bascule même sous une fenêtre modale du client, et ne fait rien pendant une saisie de touche. Réponse :
- **T36** — Sous macOS, avec les raccourcis par défaut, « Surveillance des saisies » est demandée à la première entrée en vocal, même en activation vocale. Réponse :
- **T36** — La touche de push-to-talk est prise pour tout raccourci sur la même touche ; un push-to-talk sur Ctrl ou Maj reste permis. Réponse :
- **T36** — Libellés : « ⌃⌥⌘⇧ » sans séparateur sous macOS ; « Ctrl », « Alt », « Maj », « Win » séparés par « + » ailleurs. Réponse :
- **T36** — Saisie invalide : la saisie attend toujours, sans texte ; Échap annule et ne peut pas être choisi. Réponse :
- **T36** — Un raccourci invalide dans `audio.json` fait rejeter tout le fichier (réglages audio par défaut). Réponse :
- **T37** — « Casque coupé » coupe les voix dès la bascule, et le son joue seul, en entier. Réponse :
- **T37** — Hors du vocal, deux sons presque simultanés : le premier gagne, le second est perdu. Réponse :
- **T37** — Textes retirés : « Un admin a arrêté le partage de {pseudo} », « Vous n'êtes plus admin de ce serveur », et le repli « un autre canal vocal ». Réponse :
- **T37** — Déplacé dans un canal au nom encore inconnu : le son tout de suite, le bandeau à la vue rafraîchie. Réponse :
- **T37** — Canal supprimé : « Départ » pour les témoins, rien pour celui qui y était. Réponse :
- **T37** — Bannissement lu à la connexion : ni bandeau ni son, la page hors ligne le dit. Réponse :
- **T37** — Clic sur le micro casque coupé : tout se rouvre avec « Micro rétabli ». Réponse :
- **T37** — Un admin qui se retire lui-même le rôle lit « Un admin … vous a retiré le rôle admin ». Réponse :
- **T37** — Admin rétrogradé qui partageait là où seuls les admins partagent : message « non autorisé » du partage, puis bandeau du rôle. Réponse :
- **T38** — Micro coupé à la fois par l'utilisateur et par un admin : seul le micro barré rouge s'affiche. Réponse :
- **T38** — Ma propre ligne de participant montre l'état renvoyé par le serveur, pas mes réglages locaux. Réponse :
- **T38** — Icônes de 16 px dans les boutons du bas, 14 px à côté des noms. Réponse :
- **T38** — `mute_button` recopie le style de `chip`, à factoriser plus tard. Réponse :
- **T39** — Raccourci effacé : « Aucune » ; erreur d'export : « Export impossible : … », détail du système en anglais. Réponse :
- **T39** — Intitulés de `resume.txt` ; raccourcis et touche de push-to-talk rangés dans les réglages audio. Réponse :
- **T39** — « À propos » : commit et date sur une ligne, « inconnu » sans git, Windows sous la forme « 11 (26100) ». Réponse :
- **T39** — Le nom du fichier exporté porte l'heure locale. Réponse :
- **T39** — Journaux ouverts par le triple clic : ouverts d'un onglet à l'autre jusqu'à la sortie des réglages, repartis de la fin à chaque retour. Réponse :
- **T39** — Refus d'écoute : l'onglet « Raccourcis » reprend le texte F103 même quand seuls les raccourcis micro et casque sont refusés. Réponse :
- **T39** — Replier les réglages avancés arrête « Tester mon micro ». Réponse :
- **T40** — Chiffres d'une carte avec les libellés du récap (« 3 Messages non lus »…) ; infobulle « Accueil ». Réponse :
- **T40** — « {n} en vocal » me compte si je suis en vocal sur ce serveur. Réponse :
- **T40** — Connecté = connexion établie et état reçu ; le reste est « injoignable ». Réponse :
- **T40** — Retirer le serveur affiché ou importer une identité ramène à l'accueil ; un serveur ajouté s'ouvre directement. Réponse :
- **T40** — Une carte dont tout a été lu entre-temps ouvre le serveur comme depuis la barre. Réponse :
- **T40** — Une carte peut ouvrir le chat d'un canal vocal, sans rejoindre le vocal. Réponse :
- **T40** — Sur l'accueil, une colonne de gauche garde la barre vocale, le partage émis, micro, casque et « Réglages », sans pseudo ni rôle. Réponse :
- **T40** — Serveur arrêté au lancement : son motif se lit en cliquant dessus ; la fenêtre du mot de passe s'ouvre par-dessus l'accueil. Réponse :
- **T41** — Curseurs : le minimum n'est plus sur aucune case ; « Volume des sons » passe à 10 cases ; cases du seuil de 4 dB. Réponse :
- **T41** — Fenêtre du partage : 960 × 540 au centre à la première ouverture ; place reprise si 64 points restent sur son écran. Réponse :
- **T41** — Place écrite à la fermeture de la fenêtre, pas pendant le glisser. Réponse :
- **T41** — Fenêtre fermée par le système pendant le plein écran : le plein écran reste, Échap mène au panneau. Réponse :
- **T41** — Les actions des fenêtres du partage passent même sous une fenêtre modale de la fenêtre principale. Réponse :
- **T41** — Le panneau garde « Ne plus regarder » ; « Arrêter de regarder » seulement dans la fenêtre ; « Ouvrir dans une fenêtre » grisé en plein écran. Réponse :
