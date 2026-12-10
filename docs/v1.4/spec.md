# Disvoice V1.4 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.4, arrêtés avec Bastien le 08/12/2026. Les exigences numérotées (F156…) restent à écrire dans `docs/SPEC.md`, les tâches (T43…) dans `docs/PLAN.md`.

La V1.4 porte sur l'identité visuelle, la navigation et la traduction. Elle ne touche ni au serveur, ni au protocole, ni à l'audio, ni à la vidéo.

## Consigne pour les agents

Lis d'abord `CLAUDE.md`, ce fichier et la maquette de `docs/design/v1.4/` (huit écrans HTML, en clair et en sombre : `Main` pour l'accueil, `Calme` pour l'accueil calme, `Serveurs` pour « Vos serveurs », `Appel` pour un serveur pendant un appel). La maquette donne le style et la disposition. Ses noms, ses chiffres et ses textes sont des exemples, et ses « Tweaks » (accent, grain) ne sont pas des réglages. Ce qui n'est écrit ni ici ni dans la maquette n'est pas dans la V1.4 : en cas de doute, ne pas l'ajouter.

## 1. Identité visuelle

- Le style de la maquette s'applique à tout le client, y compris aux écrans qu'elle ne montre pas (réglages, fenêtres bloquantes, administration, chat, partage d'écran).
- En thème clair, le fond est un blanc cassé chaud (`#F6F5F2`). Il porte deux taches de dégradé, corail en haut à droite et pervenche en bas à gauche, sous un grain léger (0,22 dans la maquette).
- Les panneaux sont translucides et arrondis, et flottent au-dessus du fond.
- Les titres sont en deux tons.
- La police est Geist, embarquée dans le client. Sa licence est dans le dépôt, avec une ligne dans le README.
- L'accent est corail (`#E2552F`), fixe.
- Toutes les couleurs, tailles, rayons et espacements viennent d'un seul thème. Aucune valeur n'est écrite en dur dans une vue.

## 2. Thème clair, sombre ou système

- Dans les réglages, un choix « Thème » : « Système » (par défaut), « Clair » ou « Sombre ».
- « Système » suit le thème du système, y compris quand il change pendant que le client est ouvert.
- Le thème sombre est celui des écrans `*Sombre` de la maquette.

## 3. Icône

- Le logo de la maquette (barres de son et point corail) devient l'icône de l'application sous macOS et Windows, et le logo affiché dans le client.

## 4. Navigation

- La barre des serveurs à gauche disparaît.
- En haut, deux onglets : « Accueil » et « Vos serveurs ». Le client s'ouvre sur l'accueil.
- Dans un serveur, on ne voit que ce serveur, avec « ← Accueil » en haut pour en sortir.

## 5. Accueil

- L'accueil s'ouvre sur un bonjour avec le pseudo et l'heure de la dernière visite. Le client garde cette date pour lui, uniquement pour cette phrase.
- Les chiffres restent ceux de la V1.3 (non-lus, mentions, serveurs actifs), avec en plus le nombre de personnes en vocal.
- Une carte par serveur actif, comme en V1.3 (F153). Une colonne « On parle de vous » regroupe les mentions.
- **Accueil calme** : quand il n'y a aucune mention et peu de non-lus, l'accueil montre en premier les vocaux en cours, avec une grande carte par salon (participants, bouton « Rejoindre l'appel »). Les autres serveurs sont réduits à une pastille. Fable tranche le seuil et le note « à valider par Bastien ».
- Sans serveur, l'accueil invite à en ajouter un, comme aujourd'hui.

## 6. Vos serveurs

- Tous les serveurs ajoutés, avec en haut les favoris (étoile), puis des dossiers repliables, chacun avec un nom et une couleur, puis « Sans dossier ».
- On peut trier (activité, nom, ordre manuel), créer, renommer et supprimer un dossier, et glisser un serveur d'un dossier à l'autre ou dans la zone qui crée un dossier.
- Chaque carte montre les non-lus, les mentions et une pastille quand un vocal est en cours.
- Le rangement est gardé par le client, à côté de `servers.json`, et ne suit pas l'utilisateur d'un ordinateur à l'autre.

## 7. Dans un serveur, pendant un appel

- À gauche, les salons textuels et vocaux. Le salon vocal où l'on est est mis en avant, avec ses participants en dessous.
- Au centre, la vue d'appel : les avatars en grand, un anneau corail sur celui qui parle, et un pictogramme pour un micro ou un casque coupé.
- En bas, une barre flottante : volume, micro, casque, partage d'écran et « Quitter ».
- À droite, les membres en ligne et hors ligne.
- **Chat pendant un appel** : cliquer sur un salon textuel ouvre son chat sans quitter l'appel. L'appel se réduit alors à la barre du bas, et un clic sur le salon vocal ramène la vue d'appel.
- **Partage d'écran** : un partage regardé prend la place des avatars, qui passent en petit au-dessus. La fenêtre à part et le plein écran de la V1.3 ne changent pas.

## 8. Langue

- Le client est traduit en français et en anglais.
- Dans les réglages, un choix « Langue » : « Système » (par défaut), « Français » ou « English ». Avec « Système », le client prend le français ou l'anglais selon le système, et l'anglais pour toute autre langue.
- Aucun texte de l'interface n'est écrit en dur hors des catalogues de traduction. Un test échoue si une clé manque dans une langue.
- Les erreurs et les raisons envoyées par le serveur sont déjà des codes : le client les traduit.
- Le bot, le MCP et `disvoice-cli` ne sont pas traduits, et les messages du bot dans le chat restent en français.

## Périmètre

Ce que la maquette montre et que le protocole ne donne pas (par exemple la durée d'un vocal) est retiré et noté dans `docs/DECISIONS.md`. Restent hors de la V1.4 : un accent ou un grain réglable, d'autres langues, le rangement des serveurs synchronisé, et tout ce que la feuille de route place après la 1.4.
