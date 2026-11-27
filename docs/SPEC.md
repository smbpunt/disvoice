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
- **Open source** : licence à choisir plus tard.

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

- **F50** — Le serveur lit un fichier TOML au démarrage : nom, ports, mot de passe, nombre maximum d'utilisateurs, débit audio par défaut, admins (clés publiques), canaux initiaux.
- **F51** — Le fichier fourni par défaut est entièrement commenté, pour qu'une IA puisse le remplir sans autre doc.
- **F52** — Les canaux du fichier ne sont créés que si la base est vide. Ensuite, la base fait foi.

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

## Hors périmètre V1

Client web, push-to-talk, messages privés, Markdown, emojis, mentions, permissions fines par canal, partage d'écran, vidéo, partage de fichiers, chiffrement de bout en bout, sous-canaux, recherche dans l'historique, bots et API publique, notifications système, compte central.
