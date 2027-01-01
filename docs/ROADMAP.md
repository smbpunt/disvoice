# Disvoice — Feuille de route

Ce qui reste à faire, rangé par version. Ce qui est livré est archivé dans [HISTORY.md](HISTORY.md#fonctionnalités-livrées).

La 1.14 est publiée jusqu'à la `0.14.0-beta.3`. Il reste à l'essayer ([essais](v1.14/manual-tests.md)), et le testeur doit confirmer [#18](https://github.com/smbpunt/disvoice/issues/18) et [#19](https://github.com/smbpunt/disvoice/issues/19).

Trois versions à la suite, chacune avec ses bêtas pour corriger les retours d'essais : l'écran d'abord, les rôles ensuite, puis ce qui s'appuie sur eux.

## 1.15 — Écran d'administration

Codée le 31/12/2026 en `0.15.0-beta.1`, et rangée dans [HISTORY.md](HISTORY.md#fonctionnalités-livrées). Publiée le 31/12/2026. Il reste les [essais à la main](v1.15/manual-tests.md), commencés le même jour sans défaut.

## 1.16 — Rôles et droits

Publiée le 01/01/2027 en `0.16.0-beta.1`, et rangée dans [HISTORY.md](HISTORY.md#fonctionnalités-livrées). Il reste les [essais à la main](v1.16/manual-tests.md), commencés le même jour sans défaut bloquant.

Mot de passe par canal : abandonné le 29/12/2026, « Voir et rejoindre » par rôle suffit.

## 1.17 — Versions stables et compatibilité

Première version stable, `0.17.0`, après une ou plusieurs bêtas ([spec](v1.17/spec.md)). Ajoutée le 01/01/2027, avant les invitations : les versions suivantes se décalent d'un numéro.

| Fonctionnalité | En bref | Version |
| --- | --- | --- |
| Version stable et bêta | Une branche et un tag mobile pour chacune, pour les images Docker et les téléchargements | 1.17 |
| Compatibilité | Un client de la stable précédente marche avec un serveur plus récent | 1.17 |
| Mise à jour du serveur | Le fichier de configuration se complète seul, commentaires gardés ; copie de la base avant toute migration | 1.17 |

## 1.18 — Invitations et suivi du serveur

| Fonctionnalité | En bref | Version |
| --- | --- | --- |
| Invitations à usage limité | Liens limités en durée ou en nombre, qui peuvent donner un rôle ; lien du serveur désactivable ([spec](v1.18/spec.md)) | 1.18 |
| Limite de places par canal | Les admins et ceux qui modèrent le vocal entrent quand même | 1.18 |
| Déplacer quelqu'un en le glissant | D'un vocal à l'autre, dans la liste des canaux, avec « Modérer le vocal » ; important (retour de Bastien du 01/01/2027, en essayant la 1.16). Pas encore dans la spec | 1.18 |
| Journal des admins         | Historique des actions d'administration et de modération, consultable dans le client | 1.18 |
| État de la connexion | Ping, paquets perdus, durée de connexion, inactivité, données échangées, adresse IP, comme dans TeamSpeak ; chacun voit la sienne, les admins voient celle de tous | 1.18 |

## 1.19 — Apparence et confort

Des petites améliorations de l'usage de tous les jours. La liste reste ouverte : une idée de ce genre s'ajoute ici.

| Fonctionnalité | En bref | Version |
| --- | --- | --- |
| Réglages réorganisés | Ils se sont ajoutés au fil des versions et se mélangent : les ranger de façon logique ; spec et maquettes à faire | 1.19 |
| Taille du texte | Un réglage dans « Apparence », par exemple 90, 100, 115 ou 130 % | 1.19 |
| Thèmes plus réglables | Une opacité pour le chat et une autre pour les menus de côté (aujourd'hui, `panel` règle tout) ; flou du fond derrière les panneaux, si gpui le permet | 1.19 |
| Thèmes gaming              | Thèmes plus agressifs et plus proches des maquettes que ceux de la 1.13 ; fond animé qui se remarque ; halo de parole dans tous les thèmes (retour de Bastien du 26/12/2026) | 1.19 |
| Raccourci vers la vidéo ou la musique | Dans le menu de gauche, quand une vidéo ou une musique est lancée, un bouton pour y aller directement | 1.19 |
| Icônes à la place des textes | Les boutons dont l'action se comprend sans texte deviennent des icônes, avec leur nom au survol, comme en 1.15 dans l'administration | 1.19 |
| Loupe dans le champ de recherche | Mettre la loupe à l'intérieur du champ, dans la barre du haut, pour alléger l'interface (retour de Bastien du 31/12/2026, en essayant la 1.15) | 1.19 |
| Enregistrer partout pareil | Aujourd'hui, certains champs s'enregistrent quand on les quitte et d'autres attendent un bouton (les limites de l'onglet « Stockage », par exemple) : une seule règle dans toute l'application, pour ne pas perdre une saisie ; relevé des endroits et choix de la règle à faire (retour de Bastien du 31/12/2026) | 1.19 |
| GIF récents et favoris | Retrouver les GIF qu'on a utilisés, et en mettre en favori (retour de Bastien du 31/12/2026) | 1.19 |
| Appuyer pour couper le micro | Un raccourci qui coupe le micro tant que la touche est enfoncée, l'inverse d'« appuyer pour parler » (retour de Bastien du 31/12/2026) | 1.19 |

## 1.20 — Diffusion

| Fonctionnalité | En bref | Version |
| --- | --- | --- |
| Mise à jour automatique | Le client se met à jour tout seul | 1.20 |
| Client Linux            |                                   | 1.20 |

## Plus tard (non prioritaire)

| Fonctionnalité             | En bref                                                                       | Version   |
| -------------------------- | ----------------------------------------------------------------------------- | --------- |
| Filtres de recherche       | Auteur, date, pièce jointe, lien, mention ([#25](https://github.com/smbpunt/disvoice/issues/25)) | Plus tard |
| Musique sans Opus          | Quelques vidéos YouTube n'ont leur son qu'en AAC et ne se jouent pas en musique : le convertir en Opus dans le programme de musique | Plus tard |
| Spoiler sur une image      | Image ou GIF joint masqué jusqu'au clic, marqué par l'auteur à l'envoi (comme Discord) ; le spoiler de texte `\|\|…\|\|` existe déjà (F190) | Plus tard |
| Sélecteur de sons du partage | Choisir les applications dont on partage le son, chacune avec son volume (comme TeamSpeak) | Plus tard |
| Partage de jeu très fluide | Supprimer les petits sauts d'image chez celui qui regarde un jeu ; pistes : bibliothèque de capture et d'envoi, « mode jeu » détecté | Plus tard |
| Bibliothèque de thèmes     | Un site où trouver et partager les thèmes de la communauté                    | Plus tard |
| Client web                 | Disvoice depuis un navigateur ; un second client complet, à part             | Plus tard |
| Soundboard                 | Petits sons joués dans le canal                                               | Plus tard |
| Overlay en jeu             | Petite fenêtre par-dessus le jeu (qui parle, micro coupé), très peu gourmande | Plus tard |
| Sauvegarde et restauration | Archive complète du serveur, et sa remise en place                            | Plus tard |
| Voix enregistrées          | Remplacer les sons d'interface par des voix                                   | Plus tard |
| Statut « en jeu »          | Détecter qu'on joue (application plein écran ou jeu connu) et l'afficher comme statut automatique | Plus tard |
| Plugins                    | En réflexion : chacun ajoute à son serveur un script, un bot, un lien avec un jeu… La musique, la vidéo YouTube et le bot LLM deviendraient les premiers ([conception](PLUGINS.md)) | Plus tard |
| Chuchotement               | Parler à quelqu'un sans rejoindre son canal                                   | Plus tard |
