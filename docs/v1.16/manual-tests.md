# Disvoice V1.16 — Essais à la main

Partie V1.16 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Triée le 01/01/2027 par la recette T281 ([acceptance.md](acceptance.md)) : 64 essais. Bastien en a fait onze le 01/01/2027, et un en partie, sous Windows seulement : aucun défaut bloquant, [un détail d'affichage](#retours-de-la-séance-du-01012027).

## Préparation

- Client et serveur en `0.16.0-beta.1`. Protocole 17 : une version plus ancienne est refusée.
- Trois comptes : un admin, un membre et un visiteur (sans rôle). Un rôle « Modo » créé pour l'occasion.
- Une copie d'un vrai serveur `0.15`, avec un canal réservé aux admins et d'anciens membres absents.
- Au moins une fois sous Windows et une fois sous macOS, avec une fenêtre qu'on peut réduire à 860 pixels.

## À faire en premier

S'il faut choisir, s'arrêter là.

- **T267.1** — Mettre à jour une copie d'un serveur `0.15` avec un admin et deux membres, dont un absent, en suivant les [notes de version](release-notes.md) : l'admin le reste, les deux autres deviennent visiteurs (X193), tous les messages sont là ; une fois le canal réservé refermé, Membre ne le montre à personne.
- **T269.2** — Serveur neuf, arriver avec une nouvelle identité : seul « accueil » est visible, on peut y écrire. **Fait le 01/01/2027 sous Windows : bon.**
- **T272.1** — Onglet « Membres » : donner deux rôles par « + », en retirer un par sa croix : effet immédiat, ligne lisible à la largeur minimale et avec un nom de rôle long. **Fait le 01/01/2027 sous Windows : bon.**
- **T276.1** — Engrenage de « Tous les canaux », d'une catégorie et d'un canal, fenêtre étroite puis large : panneau lisible, rien de coupé, point visible. **Fait le 01/01/2027 sous Windows : bon.**
- **T274.1** — Glisser un canal vers une catégorie plus ouverte : la fenêtre s'ouvre, « Annuler » laisse la ligne, « Déplacer » la déplace.
- **T277.1** — Se connecter avec une identité sans rôle, des membres en ligne : la liste ne montre que soi et l'équipe, et « N en ligne » sans nombre de membres. **Fait le 01/01/2027 sous Windows : bon.**
- **T275.1** — À deux en vocal, retirer « Parler » à celui qui parle, puis le rendre : il se tait aussitôt pour l'autre, puis est réentendu sans se reconnecter. **Fait le 01/01/2027 sous Windows : bon.**
- **T280.1** — Retirer « Écrire » à quelqu'un qui tape : une phrase remplace la saisie, « Réagir » ouvre les emojis au bon endroit. Rendre le droit : le texte est là. **Fait le 01/01/2027 sous Windows : bon.**
- **T274.4** — Presser l'œil d'un rôle, d'un membre absent et d'un canal, changer les deux choix : raisons lisibles, Échap revient à la liste.
- **T278.1** — Les cinq thèmes : pseudos lisibles, au survol et dans une mention aussi. **En partie le 01/01/2027 sous Windows : bon sur deux thèmes sombres ; restent les trois autres, dont les clairs.**

## Mise à jour et versions

Sur une copie des données, jamais sur le vrai serveur.

- **T269.1** — Démarrer sur une copie des données et du fichier d'un serveur `0.15` : `disvoice.toml.v2` créé, nouveau fichier en version 3, aucun message perdu, canaux vus des seuls admins.
- **T267.3** — Retirer Admin au dernier admin : refus clair.
- **T267.4** — Un client `0.15.0-beta.1` devant un serveur `0.16.0-beta.1`, puis l'inverse : le refus dit de mettre à jour.

## Seul, un poste

Un admin suffit ; un second client (`--data-dir`) sert de membre quand il en faut un.

- **T268.1** — Onglet « Canaux » : glisser un canal puis une catégorie, flèches sur la poignée, Échap pendant un glisser : comme avant.
- **T268.2** — Glisser un titre dans la file, au-delà des bouts d'une longue file : comme avant.
- **T268.3** — Réglages d'un canal à 860 pixels, puis en grande fenêtre : même aspect, la croix ferme.
- **T270.1** — Créer le rôle « Raid » : il arrive dans la liste avec sa couleur.
- **T270.2** — Glisser un rôle, puis le déplacer aux flèches : Admin reste en haut, Visiteur en bas.
- **T270.3** — Ouvrir un rôle qui descend de Membre : le droit du parent est coché, grisé, avec « vient de Membre ».
- **T270.4** — Ouvrir chaque rôle d'office : seul ce qui peut changer est proposé.
- **T270.5** — Créer un rôle « membre » : refus clair, le nom reste dans le champ.
- **T270.7** — À 860 pixels, puis Échap : rien ne déborde, le panneau se ferme.
- **T270.8** — Ouvrir un rôle porté par des absents, sans passer par « Membres », puis après y être passé : tous sont listés.
- **T271.1** — En admin, raccourcir la garde d'un canal dans « Stockage », puis confirmer : la durée s'applique et les anciens messages partent.
- **T272.2** — « Visiteurs », chercher, « Voir plus », puis donner un rôle à un absent : il quitte la liste, le nombre baisse, les bannis sont masqués.
- **T272.5** — Fiche d'un membre : rôles en pastilles sans croix, ni « Promouvoir » ni « Rétrograder ».
- **T274.2** — Supprimer un rôle qui ouvre un canal : la fenêtre donne le nombre de membres et les canaux perdus.
- **T274.3** — Raccourcir « Messages gardés » : la liste garde l'ancienne valeur jusqu'à « Confirmer ».
- **T274.5** — « Voir comme » en anglais et en fenêtre étroite : rien n'est coupé.
- **T276.2** — Régler l'historique sur la catégorie, puis le rendre propre à un canal : le canal passe du gris avec origine au blanc avec flèche, la catégorie affiche « Sauf » et son nom.
- **T276.4** — Raccourcir la garde des messages du serveur : la fenêtre nomme les canaux touchés, « Annuler » ne change rien.
- **T276.5** — Parcourir les deux volets avec Tab, Entrée et Échap : la sélection se voit partout, Échap ferme la liste puis le panneau.
- **T278.2** — Un thème importé avec une image de fond : pseudos toujours lisibles.
- **T278.4** — Le point du rôle, le choix de couleur et le pseudo ont la même teinte.
- **T278.5** — Renommer mon rôle le plus haut : le nom change sous mon pseudo ; un nom long est coupé proprement.
- **T278.6** — Défilement rapide d'une longue discussion : aussi fluide qu'avant.
- **T280.5** — En visiteur, cliquer le nom d'un auteur ordinaire : la fiche se referme seule ; juger si l'éclair gêne.

## À deux

Deux postes, ou deux comptes sur deux machines pour la voix.

- **T265.1** — Un admin et un membre ; le membre est en vocal et partage son écran. Réserver le canal aux admins : le membre sort avec la raison, son partage s'arrête, le canal disparaît chez lui.
- **T265.2** — Par le fichier de configuration, retirer un admin et réserver un canal en même temps : il perd les deux d'un coup, sans revoir le canal.
- **T266.1** — Avec un admin puis un membre, ouvrir le menu d'un message, la fiche d'un membre, la file et le menu du serveur : les mêmes entrées qu'avant.
- **T269.3** — Donner Membre à quelqu'un, puis mettre `control = ["Membre"]` sur un vocal dans le fichier : il contrôle la musique d'un autre, sans se reconnecter.
- **T269.4** — Mettre `view = []` sur un vocal occupé par un membre : il en sort et le canal disparaît chez lui.
- **T270.6** — Un autre admin supprime le rôle pendant ses réglages, puis pendant qu'on le renomme : l'écran le dit et se referme.
- **T272.3** — Avec un second compte qui n'a que « Donner des rôles » : un seul onglet, pas de crayon, d'expulsion ni de bannissement, aucune icône sur la ligne d'un admin.
- **T272.4** — Ce compte a aussi « Gérer les canaux » et « Gérer les membres » ; lui retirer ceux de « Membres » pendant qu'il y tape un pseudo : « Canaux » s'ouvre, le bandeau le dit, rien n'est enregistré.
- **T273.1** — Donner Membre à quelqu'un d'absent, écrire un message, puis le faire se connecter : il ne voit que ce message, avec un non-lu.
- **T273.2** — Lui retirer puis lui rendre le rôle pendant qu'il est connecté : le canal disparaît, puis revient vide, sans non-lu. **Fait le 01/01/2027 sous Windows : bon.**
- **T273.3** — Passer un canal d'historique complet à « Depuis l'arrivée », puis revenir : ses anciens messages disparaissent pour lui, puis reviennent.
- **T275.2** — Couper son micro en modérateur, retirer puis rendre « Parler » : il reste muet jusqu'à la levée de la coupure.
- **T275.3** — Retirer « Écrire » pendant l'envoi d'un gros fichier : l'envoi s'arrête, rien n'apparaît dans le canal.
- **T276.3** — À deux admins, l'un déplie une liste, l'autre change la valeur : elle se met à jour en une seconde environ.
- **T277.2** — Un membre « Absent » entre puis sort d'un vocal que voit le visiteur : il apparaît « en ligne », puis disparaît.
- **T277.3** — Donner puis retirer « Membre » au visiteur connecté : la liste arrive puis repart, sans reconnexion. **Fait le 01/01/2027 sous Windows : bon.**
- **T277.4** — Un admin écrit en privé au visiteur : il lit, mais ne peut pas répondre.
- **T278.3** — À deux, discussion remontée : recolorer, déplacer, donner, retirer, supprimer un rôle. Les couleurs changent aussitôt, la lecture ne bouge pas.
- **T280.2** — Retirer « Parler » à quelqu'un en vocal : son micro est grisé, pas rouge, la raison en infobulle ; les autres voient « Écoute seulement ». **Fait le 01/01/2027 sous Windows : bon.**
- **T280.3** — Sans « Voir les membres et leur écrire », ouvrir un message privé : lecture seule avec sa raison, pas de « + » ni d'« Amis en ligne ». **Fait le 01/01/2027 sous Windows : bon.**
- **T280.4** — Fermer le canal affiché, puis tous : d'abord le premier canal visible et un bandeau, puis « Aucun canal ne vous est ouvert pour l'instant. ».
- **T281.1** — À deux, en modérateur sans être admin : couper le micro de l'autre, le déplacer, l'expulser. Chez lui, le bandeau dit « un modérateur », et le son est le même qu'avant. **Fait le 01/01/2027 sous Windows : bon.**

## Fichier, bot, MCP et commandes

- **T269.6** — Ouvrir à Membre le canal du bot, puis le refermer : il explique qu'il ne répond plus, puis répond de nouveau.
- **T279.2** — Ajouter au fichier un bloc `[[roles]]` « Modo » et le citer dans `view` d'un canal : le rôle apparaît dans le client sans redémarrage, le serveur écrit son `id`.
- **T279.3** — Renommer un rôle dans le client : le fichier change partout (bloc, listes, `parent`), commentaires gardés.
- **T279.4** — Demander au bot, ou à Claude par le MCP, d'ouvrir un canal à tout le monde : il montre la ligne `[ouverture]` et demande avant d'appliquer.
- **T279.5** — `disvoice-cli channels … move-channel` vers une catégorie plus ouverte : rien ne change, un code s'affiche ; avec `--confirm <code>`, le canal est déplacé.

## Windows

Rien de propre à Windows dans cette version. Refaire sous Windows ce qui dépend du rendu, de la souris ou du son : T270.2, T268.1, T276.1, T276.5, T278.1, T278.2, T278.6, T275.1, T280.2.

## Retours de la séance du 01/01/2027

Client Windows du `.zip` de la `0.16.0-beta.1`, trois comptes sur un même PC, serveur neuf sur le NAS.

- **Défaut, non corrigé** : en haut de la liste des canaux, « Mon serveur Disvoice » est coupé net en « Mon serveur Disvo », sans « … ». Dans la page d'administration, le titre s'arrête de même à « Administration — Mon serveur ».
- **Demande** : déplacer quelqu'un d'un vocal à l'autre en le glissant, ajouté à la [feuille de route](../ROADMAP.md#117--invitations-et-suivi-du-serveur).
- **Remarque** : dans un message, une mention garde la couleur du thème, pas celle du rôle. Laissé ainsi, sans avis arrêté de Bastien.

## Retirés par T281

- T267.2 est remplacé par T272.1, T269.5 par T276.1.
- T274.6 est fondu dans T270.8, T279.1 dans T269.2.
- La V1.16 remplace aussi des essais plus anciens, [listés ici](../MANUAL-TESTS.md#annexe--essais-retirés).
