# Disvoice 0.16.0-beta.1 — Notes de version

À coller en haut de la page de la version, avant la liste écrite par GitHub.

## Nouveautés

- **Rôles** : créez les vôtres, avec un nom, une couleur et des droits. Un rôle peut aussi avoir les droits d'un autre.
- **« Qui peut ? »** : voir, écrire, réagir, parler, partager, lancer une musique… se règlent par rôle, pour tout le serveur, une catégorie ou un seul canal.
- **Visiteurs** : un nouveau venu ne voit que ce qui est ouvert à tous, jusqu'à ce qu'on lui donne un rôle.
- **Modérateurs** : expulser, modérer les messages ou le vocal, gérer les canaux ou les GIF, sans être admin.
- **« Voir comme »** : un œil dit ce qu'un rôle ou un membre peut faire, et pourquoi.
- **Pseudos en couleur**, celle du rôle le plus haut.

## Correction

- L'application pouvait se figer, webcam allumée, quand la connexion à un serveur se terminait.

## Avant de mettre à jour

- **Le serveur et tous les clients vont ensemble**, avec le programme de musique si vous l'avez installé. Une 0.15 ne se connecte pas à une 0.16.
- **Les admins restent admins. Tous les autres deviennent visiteurs** et ne voient plus aucun canal, jusqu'à ce que vous leur donniez un rôle.
- **Les réglages de chaque canal repartent de zéro** : accès, historique, mise en forme, durées de garde, débit. Les messages et les fichiers sont gardés.

## Juste après, dans cet ordre

1. **Refermez les canaux réservés aux admins.** Ils sont maintenant ouverts au rôle « Membre » : Administration › Canaux, engrenage du canal, « Voir et rejoindre », décochez tout.
2. **Réglez l'historique** sur « Complet » là où les anciens messages doivent rester lisibles. Sinon, chacun ne lit que ce qui est écrit après avoir reçu son rôle.
3. **Donnez « Membre »** à vos membres, connectés ou non : Administration › Membres, filtre « Visiteurs ».

L'ancien fichier de configuration est gardé à côté du nouveau, sous le nom `disvoice.toml.v2`.
