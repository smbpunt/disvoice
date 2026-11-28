# Disvoice — Cahier des spécifications (POC V1)

Copie de travail du cahier de référence (26/11/2026). En cas de doute, ce fichier fait foi pour les agents.

## Objectif

Serveur vocal self-hosted pour gamers : le modèle TeamSpeak (un serveur que l'on héberge soi-même) avec l'ergonomie Discord (canaux, chat persistant, plusieurs serveurs ouverts à la fois).

Le POC V1 prouve trois choses : un client se connecte à un serveur, les utilisateurs se parlent en vocal avec une faible latence, et ils échangent des messages texte persistants.

Critères de validation :

- [ ] Deux clients ou plus rejoignent le même canal vocal et s'entendent.
- [ ] Latence bouche-oreille < 80 ms en réseau local, < 150 ms sur Internet en France.
- [ ] Un message envoyé s'affiche chez les autres en moins de 500 ms.
- [ ] L'historique du chat survit à un redémarrage du serveur.
- [ ] Un client reste connecté à deux serveurs en même temps.
- [ ] Un serveur tient 50 utilisateurs connectés en vocal, répartis sur plusieurs canaux.

## Principes

Une installation = un serveur. Le client ouvre plusieurs serveurs comme des communautés Discord.

- **Hébergement** : une seule image Docker, aucune dépendance externe.
- **Pas de compte central** : chaque serveur gère ses utilisateurs, aucun service tiers contacté.
- **Accès** : serveur public ou protégé par mot de passe.
- **Modération** : les admins de chaque serveur gèrent leurs membres (expulsion, bannissement).
- **Légèreté** : pas de navigateur embarqué (ni Electron, ni Tauri). Client et serveur compilés en natif.
- **Open source** : licence AGPL-3.0-or-later.

## Choix techniques

Tout est en Rust, serveur et client.

| Brique | Choix V1 |
| --- | --- |
| Serveur | Rust + Tokio |
| Codec audio | Opus, 48 kHz, trames de 20 ms |
| Transport audio | WebRTC côté serveur avec str0m, en mode relais (SFU) |
| Signalisation et chat | WebSocket sur TLS (un seul canal : connexion, état des canaux, messages) |
| Stockage | SQLite, fichier dans un volume Docker |
| Client V1 | Client lourd Rust + GPUI (repli : Iced ou Slint si GPUI bloque) |
| Entrée/sortie audio | cpal |
| Réduction de bruit | nnnoiseless |
| Annulation d'écho | Module de traitement audio de WebRTC |
| Configuration | Fichier TOML |

Le client web viendra en V2 sur le même serveur : ne rien faire côté serveur qui l'empêche.

## Spécifications fonctionnelles V1

Ce qui n'est pas listé ici n'est pas dans la V1.

### Connexion et identité

- **F01** — Pour ajouter un serveur, l'utilisateur saisit : adresse (hôte et port), pseudo, mot de passe serveur si besoin.
- **F02** — Au premier lancement, le client génère une identité locale (paire de clés). Elle identifie l'utilisateur sur chaque serveur, sans e-mail ni compte.
- **F03** — L'utilisateur peut exporter et réimporter son identité (fichier). Sans elle, il perd ses rôles.
- **F04** — Un pseudo est unique sur un serveur. Le serveur refuse un pseudo déjà lié à une autre identité.
- **F05** — Le client garde la liste des serveurs ajoutés, affichée dans une barre latérale à la Discord.
- **F06** — Le client reste connecté à plusieurs serveurs à la fois. Le chat de chaque serveur est lisible sans rejoindre de canal vocal.
- **F07** — Un seul canal vocal actif à la fois, tous serveurs confondus. En rejoindre un autre quitte le précédent.
- **F08** — En cas de coupure, le client se reconnecte seul et rejoint le dernier canal vocal.

### Canaux

- **F10** — Canaux listés à plat, regroupés par catégories. Pas de sous-canaux.
- **F11** — Deux types de canal : vocal (avec son propre chat) et texte seul.
- **F12** — Les participants d'un canal vocal sont visibles sous son nom, sans le rejoindre.
- **F13** — Seuls les admins créent, renomment, déplacent et suppriment canaux et catégories.

### Vocal

- **F20** — Activation vocale uniquement. Seuil réglable, avec un indicateur de niveau du micro.
- **F21** — Boutons micro coupé et casque coupé (le casque coupé coupe aussi le micro).
- **F22** — Choix du périphérique d'entrée et de sortie.
- **F23** — Réglages personnels : gain du micro, réduction de bruit (on/off), annulation d'écho (on/off).
- **F24** — Volume réglable par utilisateur, local au client.
- **F25** — Indicateur visuel de qui parle.
- **F26** — L'admin règle le débit audio par canal : 32 à 128 kbit/s, 64 par défaut.

### Chat

- **F30** — Messages en texte brut, 2 000 caractères maximum.
- **F31** — Chaque message affiche auteur, date et heure.
- **F32** — Historique persistant et illimité, chargé par pages de 50 en remontant.
- **F33** — L'auteur modifie ou supprime ses messages. Un message modifié affiche « modifié ».
- **F34** — Un admin supprime n'importe quel message.
- **F35** — Les messages arrivent en temps réel. Compteur de non-lus par canal et par serveur.

### Rôles

| Action | Membre | Admin |
| --- | --- | --- |
| Rejoindre un canal, parler, écrire | Oui | Oui |
| Modifier ou supprimer ses messages | Oui | Oui |
| Supprimer le message d'un autre | Non | Oui |
| Gérer canaux et catégories | Non | Oui |
| Expulser ou bannir un utilisateur | Non | Oui |
| Promouvoir ou rétrograder un admin | Non | Oui |
| Changer le nom ou le mot de passe du serveur | Non | Oui |

### Administration

- **F40** — Toute l'administration se fait dans le client, via un menu réservé aux admins.
- **F41** — Le bannissement vise l'identité de l'utilisateur (pas l'IP). Définitif ou d'une durée choisie.
- **F42** — Au premier démarrage, le serveur affiche dans ses logs un jeton à usage unique. Le premier qui le saisit devient admin.

### Fichier de configuration

- **F50** — Le serveur lit un fichier TOML au démarrage : nom, ports, mot de passe, nombre maximum d'utilisateurs, débit audio par défaut, admins (clés publiques), canaux initiaux. *Modifiée en V1.1.*
- **F51** — Le fichier fourni par défaut est entièrement commenté, pour qu'une IA puisse le remplir sans autre doc. *Étendue en V1.1.*
- **F52** — Les canaux du fichier ne sont créés que si la base est vide. Ensuite, la base fait foi. *Remplacée en V1.1.*

## Spécifications fonctionnelles V1.1

La V1.1 s'ajoute à la V1. Les choix fonctionnels viennent de `SPEC-V1.1.md` ; le découpage en tâches est dans [PLAN.md](PLAN.md).

### Exigences V1 modifiées

- **F50 (modifiée)** — Le serveur lit un fichier TOML au démarrage : nom, réseau (adresse, ports), nombre maximum d'utilisateurs, débit audio par défaut, admins (clés publiques), bannissements, catégories et canaux. Le mot de passe n'y figure plus.
- **F51 (étendue)** — Le fichier fourni par défaut et le fichier réécrit par le serveur sont entièrement commentés, pour qu'un LLM les comprenne sans autre doc.
- **F52 (remplacée)** — Le fichier est le miroir vivant de l'état du serveur. Base vide : elle est créée depuis le fichier. Ensuite, un changement du fichier est appliqué à la base, et un changement fait depuis un client est réécrit dans le fichier (F76 à F84).

### Historique des canaux et non-lus

- **F53** — Chaque canal a un réglage d'historique : « complet » ou « depuis l'arrivée ». Valeur par défaut : « depuis l'arrivée », pour les nouveaux canaux comme pour les canaux existants (migration).
- **F54** — En « depuis l'arrivée », un utilisateur ne reçoit que les messages postés après sa première connexion au serveur. Le serveur applique la règle sur toutes les pages de l'historique.
- **F55** — En « depuis l'arrivée », un message antérieur à l'arrivée n'atteint jamais l'utilisateur : ni sa modification, ni sa suppression ne lui sont envoyées, et il ne peut pas le marquer comme lu.
- **F56** — Quel que soit le réglage, les messages antérieurs à l'arrivée d'un utilisateur ne comptent jamais comme non-lus.
- **F57** — Un admin change le réglage d'historique d'un canal depuis le client. Un membre est refusé.

### Sons du canal vocal

- **F58** — Un son court est joué quand quelqu'un rejoint ou quitte mon canal vocal, et quand je rejoins ou quitte un canal. Entrée et sortie ont deux sons distincts.
- **F59** — Les sons sont générés dans le code (aucun fichier audio), mixés localement et jamais envoyés aux autres. Aucune allocation ni verrou dans les callbacks audio.
- **F60** — Les réglages proposent une case « Sons d'interface » et un volume, conservés d'un lancement à l'autre. Case décochée ou casque coupé : aucun son.

### Page de réglages

- **F61** — Une icône engrenage remplace les boutons du bas à gauche (Réglages audio, Identité, Jeton admin / Administration, Logs). Elle ouvre une page plein écran avec des onglets à gauche : Audio et micro, Identité, Journaux.
- **F62** — L'onglet « Audio et micro » regroupe tous les réglages audio : périphériques, gain, seuil et niveau, bruit, écho, sons d'interface.
- **F63** — L'onglet « Identité » propose l'export et l'import, avec une explication en langage simple : à quoi sert le fichier, ce qu'on perd sans lui, où le garder.
- **F64** — L'onglet « Journaux » affiche les dernières lignes des logs, mises à jour tant qu'il est ouvert, avec un filtre par niveau et les boutons « Copier » et « Ouvrir le fichier ».
- **F65** — Administration et jeton admin passent dans un menu sur le nom du serveur, en haut de la liste des canaux.

### Serveur protégé par mot de passe

- **F66** — Si le serveur demande un mot de passe et que l'utilisateur n'en a pas saisi, le client affiche « Serveur protégé par mot de passe. Veuillez le saisir. ». « Mot de passe du serveur incorrect » reste réservé à un mot de passe faux.
- **F67** — Une tentative sans mot de passe ne compte pas comme un échec dans la limite de tentatives par IP.

### Popups, retrait d'un serveur, formulaires

- **F68** — Un clic hors d'une popup la ferme si l'utilisateur n'a rien modifié. S'il a modifié quelque chose, le clic ne fait rien. Échap garde son comportement.
- **F69** — L'alerte d'empreinte de certificat ne se ferme jamais par un clic extérieur.
- **F70** — « Retirer un serveur » demande une confirmation.
- **F71** — Tab et Maj+Tab passent au champ suivant et précédent dans tous les formulaires (ajout de serveur, mot de passe, jeton, administration…).
- **F72** — Entrée valide le formulaire.

### Canal réservé aux admins

- **F73** — Un canal, texte ou vocal, peut être « réservé aux admins ». Le réglage se fait dans le client et dans le fichier de configuration. Un membre est refusé.
- **F74** — Un canal réservé est invisible et inaccessible aux membres : liste des canaux, historique, non-lus, présence vocale, « qui parle », envoi de messages et entrée en vocal. Pour un membre, ce canal n'existe pas.
- **F75** — Les changements à chaud sont suivis : un membre promu voit aussitôt les canaux réservés, un admin rétrogradé les perd et quitte leur vocal, un canal qui devient réservé fait sortir les membres de son vocal.

### Fichier de configuration miroir

- **F76** — Le fichier décrit : catégories et canaux (identifiant stable, nom, ordre, type, débit, historique, réservé aux admins), réglages du serveur (nom, nombre maximum d'utilisateurs, débit par défaut), admins (clés publiques) et bannissements (clé publique, définitif ou date de fin).
- **F77** — Un élément qui garde son identifiant et change de nom est renommé, sans perte d'historique. Un élément sans identifiant est créé, et le serveur écrit son identifiant dans le fichier. Un identifiant inconnu ou en double rend le fichier invalide.
- **F78** — Le mot de passe du serveur n'est jamais dans le fichier : il se change dans le client. Pour un serveur neuf, il vient de la variable d'environnement `DISVOICE_INITIAL_PASSWORD`, lue seulement quand la base est vide.
- **F79** — Les réglages réseau (ports, adresses) restent dans le fichier mais ne s'appliquent qu'au redémarrage. Le fichier le dit, et un changement à chaud est signalé dans les logs.
- **F80** — Une modification faite depuis un client réécrit le fichier, sans perdre les commentaires.
- **F81** — Une modification du fichier est appliquée à chaud, sans redémarrage. Les clients connectés voient le changement.
- **F82** — Un fichier invalide est ignoré, avec une erreur claire dans les logs (ligne et raison), et n'est pas écrasé.
- **F83** — Un élément absent du fichier est supprimé. Un canal supprimé perd son historique.
- **F84** — Avant chaque application qui supprime quelque chose, le serveur sauvegarde la base (copie horodatée, les 10 dernières gardées) et l'indique dans les logs.

### MCP d'administration

- **F85** — Nouveau binaire `disvoice-mcp` (stdio), lancé chez l'admin. Il se connecte au serveur par le WebSocket, comme un client. Les droits sont vérifiés par le serveur : avec une identité non admin, chaque outil d'administration est refusé.
- **F86** — `disvoice-mcp init` crée une identité dédiée et affiche sa clé publique, à ajouter aux admins.
- **F87** — Outil « lire la configuration » : rend le même TOML que le fichier.
- **F88** — Outil « plan » : dit en clair ce qui va changer, par exemple « supprime #général et ses 340 messages », sans rien modifier.
- **F89** — Outil « appliquer » : refuse toute suppression sans l'option explicite `allow_deletions`, et refuse si l'état du serveur a changé depuis la lecture.
- **F90** — Outils : lister les connectés, expulser, bannir et débannir.

### Bot LLM administrateur

- **F91** — Nouveau binaire `disvoice-bot`, processus séparé (conteneur optionnel du `docker-compose`, ou lancé chez l'admin), avec sa propre identité, distincte de celle du MCP et déclarée admin. Le serveur lui-même ne contacte toujours aucun service externe.
- **F92** — Le bot ne lit qu'un canal, désigné dans sa configuration, et refuse de travailler si ce canal n'est pas réservé aux admins. Il n'obéit qu'aux utilisateurs que le serveur dit admins.
- **F93** — Le bot a les mêmes outils que le MCP, sur le même moteur.
- **F94** — Avant une suppression, une expulsion ou un bannissement, le bot poste le plan en clair. Il n'agit qu'après la réponse explicite d'un admin dans le canal.
- **F95** — Deux fournisseurs : l'API Anthropic et toute API compatible OpenAI (OpenAI, Mistral, Ollama et autres modèles locaux). Fournisseur, URL et modèle se choisissent dans la configuration du bot. La clé API vient d'une variable d'environnement et n'apparaît jamais dans un fichier ni dans les logs.
- **F96** — Le contexte de conversation est formé des derniers messages du canal, dans la limite d'une taille maximale réglable.
- **F97** — La réponse s'affiche au fil de l'eau en éditant le message du bot. Au-delà de 2 000 caractères, elle continue dans un nouveau message.
- **F98** — Un nombre maximum de requêtes par minute, réglable, est appliqué. Une erreur de l'API (clé invalide, quota, réseau) est expliquée dans le canal.

### Rôles (ajouts V1.1)

| Action | Membre | Admin |
| --- | --- | --- |
| Voir et utiliser un canal réservé aux admins | Non | Oui |
| Régler l'historique et l'accès d'un canal | Non | Oui |
| Lire et appliquer la configuration | Non | Oui |
| Débannir un utilisateur | Non | Oui |

## Exigences non fonctionnelles

| Exigence | Cible V1 |
| --- | --- |
| Latence bouche-oreille, réseau local | < 80 ms |
| Latence bouche-oreille, Internet France | < 150 ms |
| Tampon de gigue adaptatif | 20 à 60 ms |
| Utilisateurs connectés par serveur | 50 |
| Locuteurs simultanés par canal | 5 sans dégradation |
| Mémoire serveur à 50 utilisateurs | < 256 Mo |
| Taille de l'image Docker | < 50 Mo |
| Mémoire client | < 150 Mo |
| Démarrage du client | < 2 s |
| OS client | Windows et macOS ; Linux si le coût reste faible |
| Ports ouverts | 1 TCP (WebSocket) + 1 UDP (audio) |

Sécurité :

- Signalisation et chat en TLS. Certificat auto-signé accepté : le client mémorise son empreinte à la première connexion et alerte si elle change, comme SSH.
- Audio chiffré entre client et serveur (DTLS-SRTP, inclus dans WebRTC).
- Mot de passe serveur stocké haché (Argon2).
- Le serveur limite les tentatives de connexion par IP.

Pas de chiffrement de bout en bout en V1.

## Hors périmètre

Client web, push-to-talk, messages privés, Markdown, emojis, mentions, permissions fines par canal (au-delà de « réservé aux admins »), partage d'écran, vidéo, partage de fichiers, chiffrement de bout en bout, sous-canaux, recherche dans l'historique, bots non admins qui discutent dans les canaux publics, API publique, notifications système, compte central.

La V1.1 fait entrer dans le périmètre le MCP d'administration et un bot administrateur unique. Le bot ne lit qu'un canal réservé aux admins.
