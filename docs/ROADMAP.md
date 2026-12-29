# Disvoice — Feuille de route

Ce qui reste à faire, rangé par version. Ce qui est livré est archivé dans [HISTORY.md](HISTORY.md#fonctionnalités-livrées).

## Prochaine étape — Publier la `0.14.0-beta.3`

Refus de YouTube et retours d'essais : tout est codé depuis le 29/12/2026, et rangé dans [HISTORY.md](HISTORY.md#fonctionnalités-livrées). Il reste :

- la publication, qui attend l'accord de Bastien ; elle ferme [#29](https://github.com/smbpunt/disvoice/issues/29) ;
- les essais à la main de cette version, puis la suite de ceux de la `0.14.0-beta.2` ([essais](v1.14/manual-tests.md)) ;
- le partage sous Windows 10 ([#18](https://github.com/smbpunt/disvoice/issues/18)) et la réduction de bruit ([#19](https://github.com/smbpunt/disvoice/issues/19)), à confirmer par le testeur ;
- la charge à mesurer sur le NAS (T222.2).

Défaut ancien, sans version : après environ 90 arrivées dans un canal, ceux qui y sont restés n'entendent plus les nouveaux venus ([limites](v1.14/acceptance.md#limites-connues-de-la-0140-beta3)).

## 1.15 — Rôles et salons

| Fonctionnalité             | En bref                                                  | Version |
| -------------------------- | -------------------------------------------------------- | ------- |
| Rôles personnalisés        | Rôles en plus de membre et admin, avec couleur et droits | 1.15    |
| Droits par rôle et par canal | Lancer une musique ou une vidéo, partager, allumer sa webcam… ; un nouveau venu n'a que le minimum | 1.15    |
| Contrôle de la lecture par tous | Avec les droits par canal ; aujourd'hui, le demandeur et les admins ([#22](https://github.com/smbpunt/disvoice/issues/22)) | 1.15    |
| Journal des admins         | Historique des actions d'admin, consultable dans le client | 1.15    |
| Limite de places par canal |                                                          | 1.15    |
| Mot de passe par canal     |                                                          | 1.15    |
| Invitations à usage limité | Lien d'invitation qui expire ou ne sert qu'une fois      | 1.15    |

## 1.16 — Diffusion

| Fonctionnalité          | En bref                           | Version |
| ----------------------- | --------------------------------- | ------- |
| Mise à jour automatique | Le client se met à jour tout seul | 1.16    |
| Client Linux            |                                   | 1.16    |

## Plus tard (non prioritaire)

| Fonctionnalité             | En bref                                                                       | Version   |
| -------------------------- | ----------------------------------------------------------------------------- | --------- |
| Filtres de recherche       | Auteur, date, pièce jointe, lien, mention ([#25](https://github.com/smbpunt/disvoice/issues/25)) | Plus tard |
| Écran d'administration     | Trop chargé, surtout l'onglet « Canaux » ([Pistes](IDEAS.md)) | Plus tard |
| Musique sans Opus          | Quelques vidéos YouTube n'ont leur son qu'en AAC et ne se jouent pas en musique : le convertir en Opus dans le programme de musique | Plus tard |
| Spoiler sur une image      | Image ou GIF joint masqué jusqu'au clic, marqué par l'auteur à l'envoi (comme Discord) ; le spoiler de texte `\|\|…\|\|` existe déjà (F190) | Plus tard |
| Sélecteur de sons du partage | Choisir les applications dont on partage le son, chacune avec son volume (comme TeamSpeak) | Plus tard |
| Thèmes gaming              | Thèmes plus agressifs et plus proches des maquettes que ceux de la 1.13 ; fond animé qui se remarque ; halo de parole dans tous les thèmes (retour de Bastien du 26/12/2026) | À décider |
| Partage de jeu très fluide | Supprimer les petits sauts d'image chez celui qui regarde un jeu ; pistes : bibliothèque de capture et d'envoi, « mode jeu » détecté | Plus tard |
| Bibliothèque de thèmes     | Un site où trouver et partager les thèmes de la communauté                    | Plus tard |
| Client web                 | Disvoice depuis un navigateur ; un second client complet, à part             | Plus tard |
| Soundboard                 | Petits sons joués dans le canal                                               | Plus tard |
| Overlay en jeu             | Petite fenêtre par-dessus le jeu (qui parle, micro coupé), très peu gourmande | Plus tard |
| Sauvegarde et restauration | Archive complète du serveur, et sa remise en place                            | Plus tard |
| Voix enregistrées          | Remplacer les sons d'interface par des voix                                   | Plus tard |
| Statut « en jeu »          | Détecter qu'on joue (application plein écran ou jeu connu) et l'afficher comme statut automatique | Plus tard |
| Chuchotement               | Parler à quelqu'un sans rejoindre son canal                                   | Plus tard |
