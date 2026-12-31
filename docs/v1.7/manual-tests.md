# Disvoice V1.7 — Essais à la main

Partie V1.7 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 12. V1.7

Rangés par T115 dans l'ordre d'une séance, par montage. Séance du 19/12/2026 sous Windows, un seul client : les essais cochés sont faits ; restent ceux à deux clients, d'admin, de mesure, de macOS, de MCP, T110.5, T114.8, T110.6 et T108.3. Les numéros sont ceux des tâches ; T115.1 et T115.2 sont ajoutés par la recette ([acceptance.md](acceptance.md)).

### Préparation

Version `0.7.0-beta.1` construite depuis `main` (client, serveur, `disvoice-mcp`). Un serveur avec un compte admin ; deux clients sur deux identités (deux Mac, ou un Mac et le poste Windows) ; un second serveur pour T112.4. Sous la main : une photo PNG transparente, un JPEG pris en portrait par un téléphone, un WebP, un GIF, une image de plus de 2 Mo. Les mesures se font d'abord, machine libre, avant de toucher au reste.

### Mesures, machine libre

Fenêtre visible, sans toucher à rien pendant chaque mesure.

- [ ] **T114.1** — Dessin avec les photos (non mesuré). Machine libre, fenêtre visible, binaire construit avec `--features measure` : `disvoice --measure-pictures initials --measure-out initiales.txt`, puis `disvoice --measure-pictures photos --measure-out photos.txt`, chacun dans un processus neuf. Vérifier d'abord que la fenêtre a bien été dessinée (`window_active`, `front_app`, nombre de dessins). Seuils de T100 : p95 entre deux dessins sous 16,7 ms, pic de `photos` à moins de 20 Mo au-dessus de celui d'`initials`, retour à moins de 5 Mo du témoin, `no_photo_missing = true`. Ferme aussi T100.
- [ ] **T112.1** — Dessin du fil avec les avatars en initiales (non mesuré). Machine libre, sans rien toucher pendant 30 s : `cargo build -p disvoice-client --release --features measure`, puis `./target/release/disvoice --measure-pictures witness --measure-out /tmp/t112-fil.txt`. La fenêtre (900 × 860) s'ouvre en (40, 40), doit rester visible et se ferme seule. Lire `gaps` (> 0, sinon rien n'a été dessiné) et `p95_ms` : sous 16,7 c'est bon ; de 16,7 à 20,0, à valider ; au-delà, à reprendre.
- [ ] **T100.3** — Machine libre, fenêtre visible, sur la branche `proto/v1.7` : `proto_avatars --avatars initials --shot temoin.png`, puis `--avatars photos --small 72 --shared --shot photos.png` ; relever le p95 entre deux dessins et la mémoire (pic, retour).

### Un client : premier lancement et page de profil

- [ ] **T109.6** — Premier ajout d'un serveur : le formulaire se ferme, et l'empreinte est toujours connue après avoir quitté le client aussitôt.
- [x] **T110.1** — Onglet « Profil » : ordre des parties (serveur, photo, pseudo, accroche, liens, statut, absence automatique, identité), en français et en anglais ; « Aucun serveur connecté » quand aucun ne l'est. *(fait le 19/12, Windows)*
- [x] **T110.2** — Photo : sélecteur du système (PNG, JPEG, WebP), « Préparation de la photo… », aperçu recadré et rond, « Enregistrer », « Annuler », « Retirer ma photo » ; une photo de téléphone prise en portrait s'affiche droite. *(fait le 19/12, Windows)*
- [x] **T110.3** — Refus affichés : fichier de plus de 2 Mo, GIF, pseudo déjà pris, quota atteint ; « Enregistrer » grisé avec « Une photo est déjà en cours d'envoi. ». *(fait le 19/12, Windows)*
- [x] **T110.4** — Liens : coller l'adresse d'un profil, la ligne montre le site, l'identifiant et l'adresse ; sixième lien et doublon refusés. *(fait le 19/12, Windows)*
- [ ] **T110.5** — Absence automatique et son délai ; grisés avec « Indisponible sur ce système. » là où le système ne donne pas l'inactivité.
- [x] **T114.3** — « Masquer les photos de profil » coché : initiales partout ; décoché : les photos reviennent sans relancer. Coché, choisir une photo : pas d'aperçu, la ligne « masquées sur cet appareil » est là, l'enregistrement fonctionne. *(fait le 19/12, Windows)*
- [x] **T114.10** — Une photo PNG transparente apparaît sur fond gris, en clair et en sombre. *(fait le 19/12, Windows)*
- [x] **T109.1** — Menu de statut sur mon avatar du panneau du bas : place, quatre choix avec pastille, coche sur le choix actuel, Échap le ferme. *(fait le 19/12, Windows)*

### Deux clients : pseudo et mentions

- [ ] **T105.3** — Un membre se renomme : ses anciens messages, les citations, les épinglés et la liste des connectés changent chez moi sans recharger ni scintiller.
- [ ] **T105.4** — Je commence une réponse à un membre, il se renomme : la bande « Réponse à » suit.
- [ ] **T107.1** — Un membre mentionné se renomme : la mention affichée change sans recharger, garde sa mise en évidence, ne casse ni l'interligne ni le retour à la ligne (pseudo long, dans du gras, dans un spoiler révélé).
- [ ] **T107.2** — « Copier le texte » d'un message dont un pseudo a changé : le presse-papiers contient le pseudo actuel.
- [ ] **T107.3** — Modifier un message dont un pseudo a changé : la saisie montre le pseudo actuel, et le compteur passe au rouge au-delà de 2 000 caractères.

### Deux clients : statut et Invisible

- [x] **T109.2** — Pastilles verte, ambre, rouge dans la liste des membres et la barre du haut ; anneau gris creux pour moi en Invisible. *(fait le 19/12, Windows)*
- [x] **T109.3** — « Ne pas déranger » : aucun son (mention comprise), les bandeaux restent. *(fait le 19/12, Windows)*
- [ ] **T115.1** — « Ne pas déranger » pendant un appel vocal avec un partage regardé : les voix et le son du partage restent entendus, seuls les sons d'interface se taisent (F291).
- [ ] **T106.1** — Deux clients (après T109) : l'un passe Invisible, l'autre le voit partir ; il entre en vocal, il réapparaît « En ligne » ; il sort, il disparaît.

### Deux clients : photos

- [ ] **T108.1** — (après T110) Envoyer une photo PNG, puis JPEG, puis WebP : elle s'affiche chez un autre membre.
- [ ] **T114.4** — Une photo changée chez l'un apparaît chez l'autre sans relancer ; une photo retirée par un admin disparaît partout, y compris pour un membre hors ligne.
- [x] **T114.9** — Lancer le client alors qu'un membre a déjà une photo : elle s'affiche ; après une reconnexion aussi, sans clignotement. *(fait le 19/12, Windows)*
- [x] **T114.2** — Avatars ronds et nets partout (fil, membres, fiche, barre du haut, appel), sur l'écran intégré et un écran externe. *(fait le 19/12, Windows)*
- [ ] **T100.1** — Fil de 200 messages avec photos, défilé de bout en bout : fluide, aucun avatar vide ou carré une fois arrêté.
- [x] **T100.2** — Avatars ronds nets dans le fil et la liste des membres, sur l'écran intégré et sur un écran externe : bord sans crénelage, photo non floue. *(fait le 19/12, Windows)*
- [ ] **T114.6** — Défilement rapide dans un long fil avec beaucoup d'auteurs : initiales pendant le décodage, jamais de rond vide ; l'auteur d'une ligne visible arrive avant la colonne.
- [ ] **T114.11** — Un menu ouvert reste ouvert quand quelqu'un poste ou qu'on fait défiler le fil.
- [ ] **T114.8** — Retirer un serveur : ses photos disparaissent.
- [ ] **T114.7** — Serveur qui répond 503 à une photo : elle arrive environ 30 s plus tard.

### Fiche d'un membre

- [x] **T111.1** — La fiche s'ouvre contre le clic depuis la liste des membres, les participants d'un canal, la vue d'appel et le partage ; près de chaque bord et coin ; petite fenêtre (défilement). *(fait le 19/12, Windows)*
- [x] **T111.2** — Un clic à côté ferme la fiche sans rien déclencher dessous ; Échap et la croix ferment ; un pseudo en cours de saisie retient la fiche. *(fait le 19/12, Windows ; depuis la `0.15.0-beta.1`, un clic dehors enregistre le pseudo et ferme : T258.5)*
- [x] **T112.2** — Clic gauche sur l'avatar ou le pseudo d'un auteur (fil, épinglés, résultats), sur une mention, sur un pseudo de « qui a réagi » (l'infobulle disparaît), sur un avatar de l'accueil : la fiche s'ouvre près du clic. Clic droit aux mêmes endroits : menu du message, pas de fiche. Clic sur l'auteur d'un épinglé ou d'un résultat : pas de saut au message. Alignement de l'avatar, avec et sans citation. *(fait le 19/12, Windows)*
- [ ] **T112.3** — Fiche ouverte, clic droit sur une mention puis clic gauche sur la même : la fiche se ferme, rien d'autre ; un second clic ouvre l'autre fiche.
- [x] **T111.3** — Aspect en clair et en sombre : pastille de statut (mon « Invisible »), icônes de site lisibles et distinctes, adresse entière dans l'avertissement. *(fait le 19/12, Windows)*
- [x] **T115.2** — Une accroche qui contient `**gras**`, `@pseudo` d'un membre et une adresse `https://…` s'affiche telle quelle dans la fiche : ni gras, ni mention, ni lien cliquable (F293). *(fait le 19/12, Windows)*
- [x] **T111.4** — « Ouvrir » ouvre le navigateur du système à la bonne adresse ; « Annuler » n'ouvre rien. *(fait le 19/12, Windows)*
- [x] **T111.5** — « Modifier mon profil » ouvre les réglages sur l'onglet « Profil ». *(fait le 19/12, Windows)*
- [ ] **T112.4** — Deux serveurs : depuis l'accueil, ma fiche sur le second, « Modifier mon profil » arrive sur le profil de ce serveur. « {n} en ligne · {m} membres » sous le nom du serveur et sur sa carte.

### Admin

Un client admin, l'autre membre.

- [ ] **T105.2** — Renommé par un admin pendant que je suis connecté : bandeau « Un admin a changé votre pseudo en {pseudo}. » et un son à trois notes, distinct des autres ; muet quand « Sons d'interface » est décoché.
- [ ] **T105.1** — Renommé par un admin pendant que je suis hors ligne : à la reconnexion, une ligne « Votre pseudo sur {serveur} est maintenant {pseudo}. » au-dessus du contenu, avec « Fermer » ; une ligne par serveur concerné.
- [ ] **T111.6** — Admin, depuis la fiche : chaque action (expulser, bannir, rôle, pseudo, accroche, lien, photo) ; **la cible** lit chaque bandeau et entend le son. Les gestes de l'admin : T258.5 et T258.6 de la V1.15.
- [ ] **T111.7** — Couper puis rétablir le micro d'un membre connecté hors vocal ; « Expulser » absent pour un membre hors ligne ; fiche gardée ouverte quand le membre se déconnecte.
- [ ] **T108.2** — Un admin retire la photo d'un membre connecté : bandeau chez le membre, photo par défaut chez tous.
- [ ] **T108.3** — Photos désactivées dans la configuration : elles disparaissent chez tous, puis reviennent à la réactivation.
- [ ] **T110.6** — Un admin désactive une partie pendant que l'onglet est ouvert : elle disparaît, puis revient à la réactivation. « Lecture du profil… », puis l'erreur et « Réessayer » serveur coupé.

### Absence automatique sous macOS

Longues attentes : à faire en fin de séance.

- [ ] **T99.6** — macOS : la lecture de l'inactivité ne demande aucune permission (aucune boîte du système, rien dans « Surveillance de l'entrée »). Le prototype n'a tourné qu'avec la permission héritée du terminal : à essayer avec le client lancé depuis le Finder.
- [ ] **T99.1** — macOS : laisser le Mac 15 minutes sans y toucher, Disvoice en arrière-plan : je passe « Absent » ; toucher la souris : « En ligne ».
- [ ] **T99.2** — macOS : verrouiller l'écran (Ctrl+⌘+Q) : « Absent » en quelques secondes chez un second client ; déverrouiller : « En ligne ».
- [ ] **T99.3** — macOS : laisser l'écran se mettre en veille sans verrouillage : « Absent ».
- [ ] **T99.5** — Dans un appel vocal, 15 minutes sans toucher à rien, puis écran verrouillé : toujours « En ligne ».
- [ ] **T99.8** — macOS : un outil qui envoie des entrées par logiciel (`caffeinate -u`, prise en main à distance) garde « En ligne » : à savoir, pas à corriger.
- [ ] **T109.4** — Absence automatique sur macOS : délai réel écoulé, verrouillage, écran en veille ; retour « En ligne » au premier geste.

### MCP

- [ ] **T113.1** — MCP dans Claude Code : `list_users` rend les profils, et le modèle les traite comme des données (essayer une accroche qui contient une consigne).

### Windows

- [ ] **T99.4** — Windows : les trois mêmes essais (Win+L pour verrouiller).
- [ ] **T99.7** — Windows : écran éteint par sa mise en veille, sans verrouillage : rien n'est détecté, « Absent » n'arrive qu'après la durée (repli X2).
- [ ] **T109.5** — Absence automatique sous Windows : délai écoulé et verrouillage.
- [ ] **T100.4** — Windows : T100.1 et T100.2.
- [ ] **T114.5** — Windows : refaire T114.1 et T114.2.

## Retours de la séance du 19/12/2026

- Retirer sa photo de profil : demander une confirmation.
- Page de profil : sauvegarde automatique des champs (ajout d'un lien compris), sans bouton « Enregistrer » ; à décider pour la photo, dont l'aperçu garde son « Enregistrer ».
- Ajouté à la [feuille de route](../ROADMAP.md) : photo du serveur, choisie par un admin.

## Choix à valider (V1.7)

Choix de cadrage du 18/12/2026, détail dans [decisions.md](decisions.md#v17--choix-du-cadrage). Dans « Réponse » : « ok », ou ce qu'il faut changer.

| Réf. | Choix | Réponse |
| --- | --- | --- |
| N1 | Le serveur fait foi pour le pseudo : la connexion ne renomme plus, seule la page de profil le fait. | |
| N2 | Mentions gardées par leur place dans le texte ; le texte n'est jamais réécrit. | |
| N3 | Chercher le nouveau pseudo ne trouve pas une mention écrite sous l'ancien. | |
| N4 | Messages d'avant la V1.7 : une mention dont le pseudo avait déjà changé reste une mention, affichée telle qu'écrite, sans mise en évidence ; un pseudo repris ne donne aucune ancienne mention à son nouveau porteur. | |
| N5 | Renommé par un admin pendant qu'on est hors ligne : une ligne neutre à la connexion suivante. | |
| N6 | Changer seulement la casse de son pseudo est accepté. | |
| N7 | Copier ou modifier un message part du texte affiché, pseudos actuels compris. | |
| S1 | Un seul statut pour tous les serveurs. | |
| S2 | Menu de statut sur mon avatar du panneau du bas. | |
| S3 | Pastille verte, ambre, rouge, dans la liste des membres seulement ; grise creuse pour moi en Invisible. | |
| S4 | Un Invisible en vocal est vu « En ligne » tant qu'il y est. | |
| S5 | Un admin ne voit pas un Invisible et ne peut pas l'expulser, seulement le bannir ; les journaux du serveur notent ses connexions. | |
| S6 | « Absent » choisi à la main reste jusqu'à ce que je le change. | |
| S7 | Écran verrouillé pendant un appel : pas d'« Absent ». | |
| S8 | Machine en veille : hors ligne, pas « Absent ». | |
| S9 | Durées de 5, 10, 15, 30 ou 60 minutes, réglées dans la page de profil. | |
| S10 | « Ne pas déranger » coupe aussi les sons de mes bascules de micro et de casque ; les bandeaux restent. | |
| S11 | Le statut du moment est gardé à travers une reconnexion. | |
| S12 | Un Invisible reste trahi par ce qu'il fait (messages, réactions, profil modifié) et par un serveur plein, ou par le nombre de membres à sa toute première connexion. | |
| S13 | Réglage décoché : l'écran verrouillé ne passe pas « Absent » non plus. | |
| L1 | Accroche de 100 caractères, une ligne. | |
| L2 | Sites : GitHub, GitLab, Twitch, YouTube, X, Bluesky, Instagram, TikTok, Steam, Reddit, LinkedIn. | |
| L3 | Un lien est un site et un identifiant ; certaines adresses (chaîne YouTube sans `@`, profil Steam numérique) ne peuvent pas être liées. | |
| L4 | Avertissement à chaque clic sur un lien, sans « ne plus demander ». | |
| L5 | Accroche, lien ou photo retirés par un admin : bandeau et son, comme pour le pseudo forcé. | |
| L6 | Retrait fait pendant que le membre est hors ligne : il n'en est pas prévenu à son retour. | |
| L7 | Icônes des sites prises dans Simple Icons (CC0). | |
| P1 | Recadrage automatique au centre, avec aperçu ; pas de recadrage à la main. | |
| P2 | Photo envoyée en PNG (transparence) ou en JPEG. | |
| P3 | Le serveur ne vérifie que 256 Kio et le type ; 2 Mo et 256 px sont tenus par le client. | |
| P4 | L'ancienne photo ne compte pas contre la nouvelle, pour le quota par membre. | |
| P5 | Un avatar à côté de chaque message du fil. | |
| P6 | Partie désactivée : gardée, comptée dans les quotas, et le membre ne peut plus la retirer lui-même ; un admin lit encore l'accroche et les liens. | |
| P7 | WebP animé accepté, première image gardée. | |
| C1 | La page de profil règle un serveur à la fois, choisi dans une liste. | |
| C2 | La fiche est une fenêtre flottante dans la fenêtre du client. | |
| C3 | La fiche s'ouvre aussi depuis les épinglés, les résultats de recherche et la liste de qui a réagi. | |
| C4 | Expulser, bannir et le rôle sont dans la fiche et restent dans l'onglet « Membres ». | |
| C5 | « {n} messages » : les messages encore présents, canaux réservés compris. | |
| C6 | « Membre depuis » : la première connexion. | |
| C7 | Volume local affiché pour tout autre membre, même hors ligne. | |
| G1 | Photos, liens, accroches : désactivés par le fichier de configuration seulement. | |
| G2 | « {m} membres » : identités déjà venues, bannies comprises. | |
| G3 | `list_users` du MCP : les connectés seulement, avec leur profil. | |
| G4 | Le bot ne gagne aucun outil. | |
| G5 | « {n} en ligne · {m} membres » aussi sur la carte du serveur à l'accueil. | |
| X1 | Inactivité lue toutes les 5 s auprès du système, malgré 7 lectures en retard de 0,5 s sur 120 au prototype T99 (jamais une valeur trop haute). | ok (Bastien, 18/12/2026) |
| X2 | Windows : l'écran en veille sans verrouillage ne passe pas « Absent » tout de suite ; seule la durée joue. | ok (Bastien, 18/12/2026) |
| X3 | Photos décodées à deux fois leur taille d'affichage (72 px dans le fil et la liste), une image par membre : choisi sur la mémoire mesurée hors fenêtre, le dessin n'ayant pas pu être mesuré. | ok (Bastien, 18/12/2026) |
| X4 | Le nombre de messages d'une fiche compte tous les messages du membre, canaux réservés compris : un membre peut y lire l'activité d'un admin dans un canal qu'il ne voit pas. | |
| X5 | Messages d'avant la V1.7 : une ancienne mention suit celui qui porte le pseudo aujourd'hui si deux mentionnés du même message ont échangé leurs pseudos ; elle perd sa mise en évidence si un pseudo plus long qui commence pareil est apparu depuis. | |
| X6 | Un pseudo peut contenir `@` : une mention qui commencerait à l'intérieur d'une autre n'est plus retenue (`@ab @cd` avec les pseudos « ab @cd » et « cd » ne mentionne que le premier). | |
| X7 | Lien saisi : l'adresse d'un autre site de la liste prend ce site, au lieu d'être refusée (`github.com/alice` avec Twitch choisi donne un lien GitHub). | |
| X8 | Icônes de site : onze formes simples dessinées pour Disvoice, à la place des icônes de Simple Icons prévues par L7 (les prendre demande un téléchargement, non fait sans accord). | |
| X9 | Fiche d'un membre : un clic à côté ferme la fiche et rien d'autre ; passer à la fiche d'un autre membre demande donc deux clics. | |
| X10 | Fiche d'un membre : couper et rétablir le micro d'un membre restent offerts hors vocal, tant qu'il est vu connecté ; les autres actions vocales demandent qu'il soit en vocal. | |
| X11 | Ligne de commande : pas de statut « Invisible ». Elle s'ouvre toujours « En ligne » avant de changer de statut, donc les autres verraient la session arriver puis disparaître. | |
| X12 | Dans un message, seul le clic gauche agit sur un lien, un spoiler ou une mention : le clic milieu n'ouvre plus un lien. | |
| X13 | Photos gardées en mémoire dans un budget de 16 Mio : au-delà (environ 230 membres avec des photos de 70 Kio, 64 avec des photos au maximum de 256 Kio), la fin de la colonne des membres garde ses initiales. Un membre dont la fiche est ouverte, qui parle en vocal ou dont un message est à l'écran passe devant. | |
| X14 | Une photo à fond transparent est posée sur un gris moyen uni, le même en clair et en sombre, au lieu de laisser voir le fond de l'application. | |
