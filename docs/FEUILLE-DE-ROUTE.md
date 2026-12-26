# Disvoice — Feuille de route

Toutes les fonctionnalités envisagées, pour n'en oublier aucune, rangées par famille : une version = une famille. Les versions livrées (1.4 à 1.8) n'y figurent plus : voir [HISTORIQUE.md](HISTORIQUE.md) et `docs/v1.x/spec.md`.

Le 24/12/2026, Bastien a repoussé « Rôles et salons » (prévue en 1.11) après la musique et les vidéos YouTube (1.14) : elle devient la 1.15, et « Diffusion » la 1.16. Le numéro 1.11 n'est pas utilisé.

## 1.9 — Aperçus de liens

| Fonctionnalité        | En bref                                                                                      | Version |
| --------------------- | -------------------------------------------------------------------------------------------- | ------- |
| Aperçu de lien        | Sous un message, titre, description et miniature du lien (YouTube, articles…), comme sur les réseaux sociaux ; réglage admin pour les couper | 1.9     |

## 1.10 — Vocal

| Fonctionnalité     | En bref                                                                                          | Version |
| ------------------ | ------------------------------------------------------------------------------------------------ | ------- |
| Parole prioritaire | La voix d'un admin baisse celle des autres                                                       | 1.10    |
| Alerte micro coupé | Micro coupé et voix détectée un moment (pas une toux) : un son prévient qu'on parle dans le vide | 1.10    |

## 1.12 — Partage d'écran et vidéo

| Fonctionnalité          | En bref                                                                                                | Version |
| ----------------------- | ------------------------------------------------------------------------------------------------------ | ------- |
| Lanceur de partage revu | Écrans et applications rangés à part, aperçu en direct de la source choisie avant de lancer le partage | 1.12    |
| Voir son propre partage | Pendant le partage, voir ce que les autres reçoivent                                                   | 1.12    |
| Mosaïque de partages    | Regarder plusieurs partages d'écran à la fois                                                          | 1.12    |
| Webcam                  | Dans l'appel, à la place de l'avatar ; en bulle sur le partage de la même personne                     | 1.12    |
| Menus déroulants        | Partout où un bouton fait défiler des valeurs, un vrai menu                                            | 1.12    |

## 1.13 — Thèmes

Trois ambiances jeu vidéo, maquettées sur l'écran d'appel (maquette : https://claude.ai/artifact/RbtZPqKYHWgujaxbRdQ2Ag). Elles s'ajoutent à « Système », « Clair » et « Sombre » (F161) et reposent sur le thème unique du client (F156).

| Fonctionnalité          | En bref                                                                                   | Version |
| ----------------------- | ----------------------------------------------------------------------------------------- | ------- |
| Thème Néon              | Fond sombre bleuté, jaune discret, traits fins, titres de section en police à chasse fixe | 1.13    |
| Thème Noir et rouge     | Noir chaud élégant, rouge rare (salon actif, parole, « Quitter »), titres en serif        | 1.13    |
| Thème Lignes de lumière | Fond nuit, grille discrète, contours fins cyan lumineux, halo autour de qui parle         | 1.13    |
| Choix du thème          | Menu déroulant dans « Apparence », avec l'aperçu du thème choisi                          | 1.13    |
| Fond animé              | Fond légèrement animé dans les trois thèmes, désactivable                                 | 1.13    |
| Thèmes personnalisés    | Créer un thème avec la documentation et l'importer dans son client                        | 1.13    |
| Thème de serveur        | Un admin choisit un thème pour son serveur ; chaque membre peut le refuser                | 1.13    |

## 1.14 — Musique et vidéos YouTube

| Fonctionnalité          | En bref                                                                                     | Version |
| ----------------------- | ------------------------------------------------------------------------------------------- | ------- |
| Musique                 | Une commande joue un morceau YouTube dans le canal ; tous les canaux peuvent en même temps  | 1.14    |
| Vidéo YouTube en commun | Une commande lance une vidéo dans le canal, regardée par tous en même temps                 | 1.14    |

## 1.15 — Rôles et salons

| Fonctionnalité             | En bref                                                  | Version |
| -------------------------- | -------------------------------------------------------- | ------- |
| Rôles personnalisés        | Rôles en plus de membre et admin, avec couleur et droits | 1.15    |
| Droits par rôle et par canal | Lancer une musique ou une vidéo, partager, allumer sa webcam… ; un nouveau venu n'a que le minimum | 1.15    |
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
