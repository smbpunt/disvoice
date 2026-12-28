# Disvoice — Feuille de route

Ce qui reste à faire, rangé par version. Ce qui est livré est archivé dans [HISTORIQUE.md](HISTORIQUE.md#fonctionnalités-livrées).

## Prochaine étape — Musique YouTube, corrections et interface

Version `0.14.0-beta.2`, qui termine la 1.14.

### Musique YouTube

Cadrée, revalidée par Bastien le 28/12/2026 ([v1.14/spec.md](v1.14/spec.md)) et en partie codée. Tâches restantes dans [PLAN.md](PLAN.md) : T222 (avec T218), T224, T227 et T229 à T245.

| Fonctionnalité       | En bref                                                                                    |
| -------------------- | ------------------------------------------------------------------------------------------ |
| Musique dans un canal | `!play` joue un morceau YouTube pour tout le canal ; tous les canaux peuvent en même temps |
| Recherche par titre  | Les 5 premiers résultats, à choisir, pour la musique et pour les vidéos                    |
| Playlists            | Une playlist YouTube ajoute ses morceaux à la file, 100 par personne, avec un seul message dans le chat |
| Musique et vidéo     | Séparées : chacune sa file, les deux en même temps si l'on veut                            |
| File d'attente       | Boutons pour vider et tout arrêter ; un admin change l'ordre                                |
| YouTube qui bloque   | 10 minutes sans aucune demande, puis 30 ; la file est gardée                               |

### Corrections et améliorations d'interface

Cadrées avec Bastien le 28/12/2026 ([choix](v1.14/spec.md), § 10 ; [détail des défauts](v1.14/essais.md#retours-à-corriger-dans-la-0140-beta2)) :

| Sujet | En bref | Suivi |
| --- | --- | --- |
| Boutons de la fenêtre (Windows) | Réduire, agrandir et fermer répondent au premier clic | — |
| Volume des voix (barre d'appel) | Le curseur est bloqué | — |
| Avatars de l'appel | Centrés en hauteur | — |
| Partage d'écran (Windows 10) | Impossible de partager | [#18](https://github.com/smbpunt/disvoice/issues/18) |
| Réduction de bruit | Montrer « Standard » et la cause quand « Avancée » s'arrête | [#19](https://github.com/smbpunt/disvoice/issues/19) |
| Anneau de parole | Visible seulement si l'on est dans le même vocal | [#20](https://github.com/smbpunt/disvoice/issues/20) |
| Écrans vidéo et musique | Barre sous la vidéo, cachée en plein écran ; un seul volume ; musique en bot : [maquettes](v1.14/maquettes.html), [choix](v1.14/decisions.md#v114--écrans-de-la-vidéo-et-de-la-musique-28122026) | [#21](https://github.com/smbpunt/disvoice/issues/21) |
| Bouton « Aller voir la vidéo » | Dans le message du chat, dès que la vidéo est lancée | — |
| Bandeaux d'information | Couleur et durée selon le message | — |
| Rangée d'avatars | Retirée pendant un partage, sauf les webcams | [#23](https://github.com/smbpunt/disvoice/issues/23) |
| Texte du chat | Le sélectionner et le copier comme sur le web | [#24](https://github.com/smbpunt/disvoice/issues/24) |
| Bouton des épinglés | Masqué sans message épinglé | — |
| Erreur de webcam | Plus de fausse erreur à la déconnexion | — |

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
| Écran d'administration     | Trop chargé, surtout l'onglet « Canaux » ([Pistes](PISTES.md)) | Plus tard |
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
