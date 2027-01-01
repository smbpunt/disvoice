# V1.18 — Invitations, places, journal et état de la connexion

Choix fonctionnels vus avec Bastien le 29/12/2026, sur les [maquettes](https://claude.ai/artifact/36X3apjRpfVjVFNqJfYhvP) (lien privé) de l'[écran d'administration](../v1.15/spec.md). S'appuie sur les [rôles](../v1.16/spec.md) de la 1.16. Décisions au § 6. Rien n'est codé.

## 1. Limite de places

- Un réglage « Places » pour les canaux vocaux : sans limite (au départ), 2, 4, 5, 8, 10, 15 ou 20. Il s'hérite comme les autres.
- La liste des canaux affiche « 4 / 5 ». Un canal plein le dit et refuse d'entrer.
- **Les admins et ceux qui modèrent le vocal entrent quand même**, et peuvent y déplacer quelqu'un.
- Baisser la limite ne sort personne. Une place n'est pas gardée après une déconnexion.

## 2. Onglet « Invitations »

### Le lien du serveur

- C'est le lien d'aujourd'hui (F104), avec un interrupteur. **Activé** au départ : qui l'utilise arrive visiteur.
- **Désactivé** : une identité inconnue ne peut entrer qu'avec un lien temporaire, même en tapant l'adresse à la main. Ceux qui sont déjà venus se reconnectent normalement. « Copier le lien d'invitation » disparaît du menu du serveur.

### Les liens temporaires

- On choisit une **durée** (heures ou jours), un **nombre d'utilisations**, ou les deux. Il faut au moins une limite ; le lien s'arrête à la première atteinte.
- Il peut **donner un rôle** à l'arrivée, jamais Admin. Sans rôle, on arrive visiteur.
- La liste montre le lien, le rôle, les utilisations, ce qui reste et qui l'a créé. Copier en un clic, supprimer en deux clics. Un lien terminé quitte la liste ; le journal en garde la trace.
- Une utilisation compte quand une identité **nouvelle** entre. Pour quelqu'un de déjà venu, le lien ouvre le serveur, sans donner de rôle ni compter.
- **Serveur avec mot de passe** : un lien temporaire suffit pour entrer, sans le mot de passe. Le lien du serveur, lui, le demande toujours.
- Un banni reste banni, quel que soit le lien. Un lien expiré ou supprimé le dit clairement.
- Supprimer un lien n'enlève rien à ceux qui sont entrés avec.
- Si le rôle qu'il donnait est supprimé, un lien ne donne plus de rôle.

## 3. Onglet « Journal »

- Une ligne par action : l'heure, qui, quoi, et le type (Canaux, Rôles, Membres, Invitations, Messages, Vocal, GIF, Serveur). Les jours les plus récents en premier.
- Un champ de recherche, un filtre par auteur et un par type.
- **Ce qui y entre** : toute action permise par un [droit sur le serveur](../v1.16/spec.md) ou réservée aux admins, y compris par le fichier de configuration, le MCP ou le bot, et les arrivées par un lien temporaire.
- **Ce qui n'y entre pas** : ce que chacun fait de ses propres messages, les entrées et sorties du vocal, et rien des messages privés.
- Un message supprimé y laisse son auteur et son canal, **pas son texte**.
- Personne ne peut modifier ni vider le journal, pas même un admin. Une ligne s'efface seule au bout d'**un an**, sans réglage.

## 4. État de la connexion

À cadrer : demandé par Bastien le 30/12/2026, sans spec ni maquette. Ping, paquets perdus, durée de connexion, inactivité, données échangées et adresse IP, comme dans TeamSpeak. Chacun voit la sienne, les admins voient celle de tous.

## 5. Ce que ça demande techniquement

- Places et invitations : protocole, base, fichier de configuration et MCP. « Places » s'ajoute aux « Autres réglages » d'un vocal.
- Le code d'un lien temporaire est un secret : tiré au hasard, assez long pour ne pas se deviner, avec les essais limités par adresse. Le lien garde l'empreinte du serveur (F107). Les liens des maquettes sont raccourcis.
- Les utilisations sont comptées sans dépassement, même si deux personnes entrent en même temps.
- Les heures du journal et les durées des liens sont celles du serveur, affichées à l'heure de chacun.

## 6. Décisions

Décidé par Bastien le 29/12/2026 :

- un onglet « Invitations » : lien du serveur activable, liens temporaires limités en durée ou en nombre, avec un rôle ;
- un canal plein laisse entrer les admins et ceux qui modèrent le vocal ;
- un lien temporaire remplace le mot de passe du serveur (§ 2) ;
- le journal se garde un an (§ 3).

Décidé en écrivant, à corriger si besoin : un lien sans effet pour qui est déjà venu (§ 2), le texte des messages absent du journal (§ 3).

## 7. Hors de cette livraison

Invitations créées par un non-admin, export du journal.
