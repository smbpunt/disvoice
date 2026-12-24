# V1.13 — Thèmes

Choix fonctionnels arrêtés avec Bastien le 24/12/2026.

La V1.13 ajoute trois thèmes à « Système », « Clair » et « Sombre » (F161) : Néon, Noir et rouge, Lignes de lumière. Elle permet aussi de créer un thème, de l'importer dans son client, et à un serveur d'imposer le sien. Elle ne touche qu'à l'apparence.

## Consigne pour les agents

- La [maquette](https://claude.ai/artifact/RbtZPqKYHWgujaxbRdQ2Ag) donne une **direction artistique**, pas un modèle à recopier à 100 %.
- **Aucune fonctionnalité n'est ajoutée.** Ce que la maquette montre et que Disvoice n'a pas est ignoré : membres hors ligne, latence sous le pseudo, places « 5 / 12 », message de connexion perdue, etc.
- Les noms « Cyberpunk » (nom du premier thème dans la maquette) et « Tron » n'apparaissent nulle part dans le produit : ce sont des marques.
- **Livraison en deux étapes** : d'abord les trois thèmes et l'import dans le client, puis les thèmes de serveur.
- **Cas fonctionnel non prévu** : prendre la décision la plus logique, la noter dans `docs/v1.13/decisions.md`, et la signaler à Bastien à la fin du développement.
- **Problème technique critique** : s'arrêter et demander.

## 1. Ce qu'un thème change

- Couleurs, fond, traits, ombres, halos et police des titres.
- La disposition, les textes, la taille et la forme des éléments, les sons et l'icône de l'application ne changent pas.
- Le thème s'applique à tout le client, aux écrans que la maquette ne montre pas compris.

## 2. Direction de chaque thème

| Thème | Ambiance |
| --- | --- |
| Néon (« Neon » en anglais) | Fond sombre bleuté, jaune discret, traits fins, titres de section en police à chasse fixe |
| Noir et rouge (« Black and Red ») | Noir chaud, rouge rare (salon actif, parole, « Quitter »), grands titres en serif |
| Lignes de lumière (« Light Lines ») | Fond nuit, grille discrète, contours fins cyan, halo autour de qui parle |

## 3. Règles communes

- Les trois thèmes sont **sombres**, sans version claire.
- **« Système » ne change pas** : il passe de « Clair » à « Sombre » et ne concerne jamais les autres thèmes.
- **Choix dans « Apparence »** : un menu déroulant, avec **un seul aperçu**, celui du thème choisi. Il s'applique tout de suite.
- **Autour d'une vidéo regardée**, le fond reste noir.
- **Avatars sans photo** : gris dans les trois nouveaux thèmes, cinq couleurs dans « Clair » et « Sombre ».
- **Noir et rouge** : les alertes sont orange ; « Supprimer » et « Bannir » restent rouges.
- **Fond animé** : le fond des trois thèmes bouge légèrement, par défaut. Un réglage le désactive, et le fond devient fixe.

## 4. Thèmes personnalisés

- Tous les thèmes, ceux de Disvoice compris, sont décrits **de la même façon**. Le code actuel est repris pour cela.
- Un thème est un **fichier de valeurs**, pas du CSS : le client n'a pas de navigateur. Il ne contient jamais de code.
- Il peut avoir une **image de fond**, d'une taille maximale. Les **polices** se choisissent parmi celles de Disvoice.
- Une **documentation** explique comment créer un thème, avec un exemple complet à copier.
- **Import dans le client** : on choisit un fichier, Disvoice le vérifie, et le thème s'ajoute au menu. On peut le retirer.
- **Vérification** : un fichier incomplet ou avec une valeur fausse est refusé, avec la liste de ce qui ne va pas.
- **Après une mise à jour de Disvoice**, un thème déjà fait continue de marcher : une couleur ajoutée depuis reprend une couleur proche du même thème, un texte celle du texte, un fond celle du fond.

### Thème de serveur

- Un admin l'importe depuis l'**écran d'administration**. Le serveur le vérifie comme le client.
- Il s'applique **d'office** aux membres quand ce serveur est affiché, par exemple celui d'un jeu vidéo. L'accueil et les réglages du client gardent le thème du membre.
- Chaque membre peut le **refuser** et garder son propre thème : réglage « Ignorer les thèmes des serveurs » dans « Apparence ».

## 5. Précisions

- La **barre du haut** de la fenêtre principale, dessinée par Disvoice, suit le thème. Celle des fenêtres à part est au système : elle devient sombre avec un thème sombre si c'est simple à faire.
- La police à chasse fixe est celle que le client a déjà (Geist Mono).
- Le bouton « Quitter » suit l'esprit de chaque thème.
- L'anneau de la parole prioritaire a, dans chaque thème, une couleur distincte de celle de l'anneau de parole.
- Un texte trop peu contrasté dans la maquette est ajusté (4,5:1 au moins). Dans un thème importé, c'est un avertissement, pas un refus.
- Le fond animé s'arrête quand la fenêtre est cachée ou n'est pas au premier plan, donc pendant un jeu, et quand le système demande moins d'animations.
- Le réglage « fond fixe » d'un membre vaut aussi pour le thème d'un serveur.

## Hors de la V1.13

Bibliothèque de thèmes en ligne (« Plus tard »), éditeur de thème dans le client, polices importées, dossier de dépôt de thèmes sur le serveur, choix d'une couleur d'accent, version claire des trois thèmes.
