# Disvoice V1.16 — Essais à la main

Partie V1.16 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Rien ici ne bloque une tâche ; triés par T281.

## Étape 151

- **T265.1** — Un admin et un membre ; le membre est en vocal et partage son écran. Réserver le canal aux admins : le membre sort avec la raison, son partage s'arrête, le canal disparaît chez lui.
- **T265.2** — Par le fichier de configuration, retirer un admin et réserver un canal en même temps : il perd les deux d'un coup, sans revoir le canal.
- **T266.1** — Avec un admin puis un membre, ouvrir le menu d'un message, la fiche d'un membre, la file et le menu du serveur : les mêmes entrées qu'avant.

## Étape 152

- **T267.1** — Mettre à jour une copie d'un serveur `0.15` avec un admin et deux membres : l'admin le reste, les autres deviennent visiteurs (X193), tous les messages sont là.
- **T267.2** — Onglet « Membres », passer un membre connecté en Admin puis en Membre, puis un absent : le menu suit, le membre connecté voit la bannière. *(Remplacé par T272.)*
- **T267.3** — Retirer Admin au dernier admin : refus clair.
- **T267.4** — Se connecter avec un client `0.15` : refus, avec l'invitation à mettre à jour.
- **T268.1** — Onglet « Canaux » : glisser un canal puis une catégorie, flèches sur la poignée, Échap pendant un glisser : comme avant.
- **T268.2** — Glisser un titre dans la file, au-delà des bouts d'une longue file : comme avant.
- **T268.3** — Réglages d'un canal à 860 pixels, puis en grande fenêtre : même aspect, la croix ferme.

## Étape 153

- **T269.1** — Démarrer sur une copie des données et du fichier d'un serveur `0.15` : `disvoice.toml.v2` créé, nouveau fichier en version 3, aucun message perdu, canaux vus des seuls admins.
- **T269.2** — Serveur neuf, arriver avec une nouvelle identité : seul « accueil » est visible, on peut y écrire.
- **T269.3** — Donner Membre à quelqu'un, puis mettre `control = ["Membre"]` sur un vocal dans le fichier : il contrôle la musique d'un autre, sans se reconnecter.
- **T269.4** — Mettre `view = []` sur un vocal occupé par un membre : il en sort et le canal disparaît chez lui.
- **T269.5** — Ouvrir le panneau d'un canal : plus de menus d'accès, les autres réglages marchent. *(Remplacé par T276.)*
- **T269.6** — Ouvrir à Membre le canal du bot, puis le refermer : il explique qu'il ne répond plus, puis répond de nouveau.
- **T270.1** — Créer le rôle « Raid » : il arrive dans la liste avec sa couleur.
- **T270.2** — Glisser un rôle, puis le déplacer aux flèches : Admin reste en haut, Visiteur en bas.
- **T270.3** — Ouvrir un rôle qui descend de Membre : le droit du parent est coché, grisé, avec « vient de Membre ».
- **T270.4** — Ouvrir chaque rôle d'office : seul ce qui peut changer est proposé.
- **T270.5** — Créer un rôle « membre » : refus clair, le nom reste dans le champ.
- **T270.6** — Un autre admin supprime le rôle pendant ses réglages, puis pendant qu'on le renomme : l'écran le dit et se referme.
- **T270.7** — À 860 pixels, puis Échap : rien ne déborde, le panneau se ferme.
- **T270.8** — Ouvrir « Membres », puis les porteurs d'un rôle : les absents y sont. *(Complété par T274.)*

## Étape 154

- **T271.1** — En admin, raccourcir la garde d'un canal dans « Stockage », puis confirmer : la durée s'applique et les anciens messages partent.
- **T272.1** — Onglet « Membres » : donner deux rôles par « + », en retirer un par sa croix : effet immédiat, ligne lisible à la largeur minimale et avec un nom de rôle long.
- **T272.2** — « Visiteurs », chercher, « Voir plus », puis donner un rôle à un absent : il quitte la liste, le nombre baisse, les bannis sont masqués.
- **T272.3** — Avec un second compte qui n'a que « Donner des rôles » : un seul onglet, pas de crayon, d'expulsion ni de bannissement, aucune icône sur la ligne d'un admin.
- **T272.4** — Ce compte a aussi « Gérer les canaux » et « Gérer les membres » ; lui retirer ceux de « Membres » pendant qu'il y tape un pseudo : « Canaux » s'ouvre, le bandeau le dit, rien n'est enregistré.
- **T272.5** — Fiche d'un membre : rôles en pastilles sans croix, ni « Promouvoir » ni « Rétrograder ».

## Étape 155

- **T273.1** — Donner Membre à quelqu'un d'absent, écrire un message, puis le faire se connecter : il ne voit que ce message, avec un non-lu.
- **T273.2** — Lui retirer puis lui rendre le rôle pendant qu'il est connecté : le canal disparaît, puis revient vide, sans non-lu.
- **T273.3** — Passer un canal d'historique complet à « Depuis l'arrivée », puis revenir : ses anciens messages disparaissent pour lui, puis reviennent.
- **T274.1** — Glisser un canal vers une catégorie plus ouverte : la fenêtre s'ouvre, « Annuler » laisse la ligne, « Déplacer » la déplace.
- **T274.2** — Supprimer un rôle qui ouvre un canal : la fenêtre donne le nombre de membres et les canaux perdus.
- **T274.3** — Raccourcir « Messages gardés » : la liste garde l'ancienne valeur jusqu'à « Confirmer ».
- **T274.4** — Presser l'œil d'un rôle, d'un membre absent et d'un canal, changer les deux choix : raisons lisibles, Échap revient à la liste.
- **T274.5** — La même page en anglais et en fenêtre étroite : rien n'est coupé.
- **T274.6** — Ouvrir un rôle porté par des absents, sans passer par « Membres » : tous sont listés.

## Étape 156

- **T275.1** — À deux en vocal, retirer « Parler » à celui qui parle, puis le rendre : il se tait aussitôt pour l'autre, puis est réentendu sans se reconnecter.
- **T275.2** — Couper son micro en modérateur, retirer puis rendre « Parler » : il reste muet jusqu'à la levée de la coupure.
- **T275.3** — Retirer « Écrire » pendant l'envoi d'un gros fichier : l'envoi s'arrête, rien n'apparaît dans le canal.
- **T276.1** — Engrenage de « Tous les canaux », d'une catégorie et d'un canal, fenêtre étroite puis large : panneau lisible, rien de coupé, point visible.
- **T276.2** — Régler l'historique sur la catégorie, puis le rendre propre à un canal : le canal passe du gris avec origine au blanc avec flèche, la catégorie affiche « Sauf » et son nom.
- **T276.3** — À deux admins, l'un déplie une liste, l'autre change la valeur : elle se met à jour en une seconde environ.
- **T276.4** — Raccourcir la garde des messages du serveur : la fenêtre nomme les canaux touchés, « Annuler » ne change rien.
- **T276.5** — Parcourir les deux volets avec Tab, Entrée et Échap : la sélection se voit partout, Échap ferme la liste puis le panneau.

## Étape 157

- **T277.1** — Se connecter avec une identité sans rôle, des membres en ligne : la liste ne montre que soi et l'équipe, et « N en ligne » sans nombre de membres.
- **T277.2** — Un membre « Absent » entre puis sort d'un vocal que voit le visiteur : il apparaît « en ligne », puis disparaît.
- **T277.3** — Donner puis retirer « Membre » au visiteur connecté : la liste arrive puis repart, sans reconnexion.
- **T277.4** — Un admin écrit en privé au visiteur : il lit, mais ne peut pas répondre.
- **T278.1** — Les cinq thèmes : pseudos lisibles, au survol et dans une mention aussi.
- **T278.2** — Un thème importé avec une image de fond : pseudos toujours lisibles.
- **T278.3** — À deux, discussion remontée : recolorer, déplacer, donner, retirer, supprimer un rôle. Les couleurs changent aussitôt, la lecture ne bouge pas.
- **T278.4** — Le point du rôle, le choix de couleur et le pseudo ont la même teinte.
- **T278.5** — Renommer mon rôle le plus haut : le nom change sous mon pseudo ; un nom long est coupé proprement.
- **T278.6** — Défilement rapide d'une longue discussion : aussi fluide qu'avant.

## Étape 158

- **T279.1** — Démarrer un serveur neuf avec le fichier fourni et y entrer avec une nouvelle identité : seul « accueil » est visible, on peut y lire et y écrire.
- **T279.2** — Ajouter au fichier un bloc `[[roles]]` « Modo » et le citer dans `view` d'un canal : le rôle apparaît dans le client sans redémarrage, le serveur écrit son `id`.
- **T279.3** — Renommer un rôle dans le client : le fichier change partout (bloc, listes, `parent`), commentaires gardés.
- **T279.4** — Demander au bot, ou à Claude par le MCP, d'ouvrir un canal à tout le monde : il montre la ligne `[ouverture]` et demande avant d'appliquer.
- **T279.5** — `disvoice-cli channels … move-channel` vers une catégorie plus ouverte : rien ne change, un code s'affiche ; avec `--confirm <code>`, le canal est déplacé.
- **T280.1** — Retirer « Écrire » à quelqu'un qui tape : une phrase remplace la saisie, « Réagir » ouvre les emojis au bon endroit. Rendre le droit : le texte est là.
- **T280.2** — Retirer « Parler » à quelqu'un en vocal : son micro est grisé, pas rouge, la raison en infobulle ; les autres voient « Écoute seulement ».
- **T280.3** — Sans « Voir les membres et leur écrire », ouvrir un message privé : lecture seule avec sa raison, pas de « + » ni d'« Amis en ligne ».
- **T280.4** — Fermer le canal affiché, puis tous : d'abord le premier canal visible et un bandeau, puis « Aucun canal ne vous est ouvert pour l'instant. ».
- **T280.5** — En visiteur, cliquer le nom d'un auteur ordinaire : la fiche se referme seule ; juger si l'éclair gêne.
