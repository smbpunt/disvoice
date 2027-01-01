# Disvoice — Cahier des spécifications (POC V1)

Copie de travail du cahier de référence (26/11/2026). En cas de doute, ce fichier fait foi pour les agents. Il ne garde que le socle commun ; les exigences F sont rangées par version (voir « Exigences fonctionnelles »).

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

- **Hébergement** : une seule image Docker, aucune dépendance externe. À partir de la V1.14, la musique demande un programme à part, facultatif, avec sa propre image (F545).
- **Pas de compte central** : chaque serveur gère ses utilisateurs, aucun service tiers contacté. Seule exception, depuis la V1.9 : quand les aperçus de liens sont activés, le serveur contacte les sites cités dans les messages (F381, F400). À partir de la V1.14, le serveur, ou le programme de musique qui lui est relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée ou lancée ; un admin peut couper la fonction (F542).
- **Accès** : serveur public ou protégé par mot de passe.
- **Modération** : les admins de chaque serveur gèrent leurs membres (expulsion, bannissement). Depuis la V1.16, ils peuvent confier ces droits à des rôles (F598).
- **Légèreté** : pas de navigateur embarqué (ni Electron, ni Tauri). Seule exception, à partir de la V1.14 : le composant web du système, chargé pendant une vidéo YouTube regardée, puis libéré (F530). Client et serveur compilés en natif.
- **Open source** : licence AGPL-3.0-or-later.

## Choix techniques

Tout est en Rust, serveur et client.

| Brique | Choix V1 |
| --- | --- |
| Serveur | Rust + Tokio |
| Codec audio | Opus, 48 kHz, trames de 20 ms |
| Transport audio et vidéo | WebRTC côté serveur avec str0m, en mode relais (SFU) : le serveur ne décode ni son ni image |
| Signalisation et chat | WebSocket sur TLS (un seul canal : connexion, état des canaux, messages) |
| Stockage | SQLite, fichier dans un volume Docker |
| Client V1 | Client lourd Rust + GPUI (repli : Iced ou Slint si GPUI bloque) |
| Entrée/sortie audio | cpal |
| Réduction de bruit | nnnoiseless |
| Annulation d'écho | Module de traitement audio de WebRTC |
| Configuration | Fichier TOML |

Le client web viendra en V2 sur le même serveur : ne rien faire côté serveur qui l'empêche.

## Exigences fonctionnelles

Les exigences numérotées (F) de chaque version livrée sont dans `docs/v1.x/requirements.md` ; une exigence se retrouve par une recherche dans `docs/`. Celles de la version en cours s'écrivent dans `docs/v1.x/requirements.md` de son dossier.

- [V1](v1/requirements.md)
- [V1.1](v1.1/requirements.md)
- [V1.2](v1.2/requirements.md)
- [V1.3](v1.3/requirements.md)
- [V1.4](v1.4/requirements.md)
- [V1.5](v1.5/requirements.md)
- [V1.6](v1.6/requirements.md)
- [V1.7](v1.7/requirements.md)
- [V1.8](v1.8/requirements.md)
- [V1.9](v1.9/requirements.md)
- [V1.10](v1.10/requirements.md)
- [V1.12](v1.12/requirements.md)
- [V1.13](v1.13/requirements.md)
- [V1.14](v1.14/requirements.md)
- [V1.15](v1.15/requirements.md)
- [V1.16](v1.16/requirements.md)

## Musique et vidéos YouTube (V1.14)

Pour regarder une vidéo ensemble, dans un canal vocal. Chaque canal a une musique et une vidéo, séparées, chacune avec sa file (200 éléments, 100 par personne). Chaque client affiche le lecteur officiel de YouTube ; le serveur ne transporte pas la vidéo, il tient la file et l'horloge commune. Détail des choix : [v1.14/spec.md](v1.14/spec.md) ; ce que YouTube voit : [PRIVACY.md](PRIVACY.md).

- **Droit par canal vocal** : deux listes de rôles depuis la V1.16, « Lancer une musique ou une vidéo » et « Contrôler celle des autres » (F604, F606).
- **Interrupteur** : un admin coupe la fonction pour tout le serveur.
- **Configuration** : section `[playback]` avec `enabled` (`true` par défaut) et `companion_key`, la clé publique du programme de musique (facultative).

Limites :

- Sans le programme de musique : ni musique, ni recherche par titre, ni playlist, seulement une vidéo par son lien. L'installer : [MUSIC.md](MUSIC.md).
- YouTube peut refuser l'adresse de ce programme : plus aucune demande pendant 10 minutes, puis 30 (F564). Les vidéos par lien marchent toujours.
- Pas de directs, de vidéos réservées aux adultes, ni de vidéos trop longues.
- Une musique ne se joue que dans un canal vocal, jamais dans une conversation privée.
- Sous Windows, le lecteur demande WebView2 115 ou plus ; sans lui, « Regarder » est grisé avec la raison.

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
| Ports ouverts | 1 TCP (WebSocket) + 1 UDP (audio et vidéo) |

Sécurité :

- Signalisation et chat en TLS. Certificat auto-signé accepté : le client mémorise son empreinte à la première connexion et alerte si elle change, comme SSH.
- Audio chiffré entre client et serveur (DTLS-SRTP, inclus dans WebRTC).
- Mot de passe serveur stocké haché (Argon2).
- Le serveur limite les tentatives de connexion par IP.

Pas de chiffrement de bout en bout en V1.

## Hors périmètre

Client web, push-to-talk, messages privés, Markdown, emojis, mentions, permissions fines par canal (au-delà de « réservé aux admins »), partage d'écran, vidéo, partage de fichiers, chiffrement de bout en bout, sous-canaux, recherche dans l'historique, bots non admins qui discutent dans les canaux publics, API publique, notifications système, compte central.

La V1.1 fait entrer dans le périmètre le MCP d'administration et un bot administrateur unique. Le bot ne lit qu'un canal réservé aux admins.

La V1.2 fait entrer dans le périmètre le push-to-talk, les mentions et le partage d'écran. Restent dehors : webcam, nom de domaine pour l'audio, notifications système, invitations à jeton, mosaïque de partages, casque coupé par le serveur, client Linux.

La V1.3 n'ouvre aucun nouveau domaine. Restent dehors : identité visuelle (V1.4), voix enregistrées à la place des sons, récap basé sur une date de dernière visite, et tout ce qui précède.

La V1.4 fait entrer dans le périmètre l'identité visuelle et la traduction (français, anglais). Restent dehors : un accent ou un grain réglable, d'autres langues, le rangement des serveurs synchronisé, la recherche, les notifications, la liste des membres hors ligne, et tout ce que la feuille de route place après la 1.4.

La V1.5 fait entrer dans le périmètre la mise en forme des messages (le « Markdown » écarté en V1, réduit à F190 et F191), les liens cliquables, les emojis et les réactions, les réponses, les messages épinglés et la recherche dans l'historique d'un serveur. Restent dehors : fichiers, images, avatars, messages privés, notifications système, couleurs dans les blocs de code, aperçu des liens, emojis personnalisés, texte cliquable qui cache une adresse, recherche sur plusieurs serveurs à la fois, liste des membres hors ligne, et tout ce que la feuille de route place après la 1.5.

La V1.6 fait entrer dans le périmètre le partage de fichiers : images et pièces jointes dans le chat, banque de GIF tenue par le serveur, vue du stockage, nettoyage, rétention et quotas. Restent dehors : spoiler sur une image, zoom dans la visionneuse, réduction des GIF, lecture des images par le bot, lien public vers un fichier, banque de GIF publique (Klipy, GIPHY…), favoris de GIF par membre, aperçu ou lecture d'un PDF, d'un son ou d'une vidéo, sauvegarde et restauration des fichiers, avatars, messages privés, et tout ce que la feuille de route place après la 1.6.

La V1.7 fait entrer dans le périmètre le profil des membres : pseudo changé depuis le client, statut (quatre valeurs, absence automatique), accroche, liens vers une liste fixe de sites, photo de profil (les « avatars » écartés jusque-là), fiche d'un membre, nombre total de membres. Restent dehors : bannière, couleur d'accent, pronoms, fuseau horaire, activité en cours, texte libre de statut, statut automatique « en jeu », recadrage de la photo à la main, photo animée, liens vers un site hors de la liste, liste des membres hors ligne, copie d'un profil entre serveurs, modification d'un profil par le MCP ou le bot, et tout ce que la feuille de route place après la 1.7.

La V1.8 fait entrer dans le périmètre les messages privés (écartés depuis la V1), à deux ou en groupe de 10 au plus, le blocage entre membres, les notifications système, l'arrière-plan avec icône de zone de notification, pastille et lancement au démarrage, la liste « Amis en ligne », le réglage son par son, la photo du serveur et la sauvegarde automatique du profil. Restent dehors : appels et vocal dans un message privé, chiffrement de bout en bout, demande d'accord avant un premier message privé, messages d'un membre bloqué repliés dans les canaux, notifications sur mobile, bannière de serveur, conversations entre serveurs, liste des membres hors ligne (hors recherche du « + »), accusés de lecture et « écrit… » dans les canaux, réglage de rétention par conversation, réponse depuis la notification, sons personnalisés, recadrage à la main, lecture ou envoi de messages privés par le MCP, le bot ou la ligne de commande, et tout ce que la feuille de route place après la 1.8.

La V1.9 fait entrer dans le périmètre les aperçus de liens (écartés en V1.5), chargés par le serveur : carte d'une page, carte d'une vidéo YouTube, image d'un lien direct, retrait par l'auteur ou un admin, réglages d'admin. Restent dehors : lecture d'une vidéo dans le chat, plusieurs aperçus par message, GIF animé en aperçu, aperçu avant l'envoi, spoiler sur une image, aperçu des liens du profil, intégrations de services au-delà des balises standard et de YouTube, et tout ce que la feuille de route place après la 1.9.

La V1.10 fait entrer dans le périmètre la parole prioritaire d'un admin (touche maintenue, baisse des autres voix et du son des partages chez les auditeurs de son canal, atténuation réglée par le serveur) et l'alerte micro coupé. Restent dehors : chuchotement, canal AFK, parole prioritaire pour un membre ou par rôle, atténuation par canal ou par auditeur, alerte casque coupé, et tout ce que la feuille de route place après la 1.10.

La V1.12 (la V1.11 n'existe pas) fait entrer dans le périmètre la webcam et la mosaïque de partages, écartées en V1.2, le lanceur de partage (le sélecteur de macOS y reste pour choisir l'écran ou la fenêtre), la vue de son propre partage et les menus déroulants. Restent dehors : lanceur entièrement dessiné par Disvoice sous macOS, flou et image de fond, choix des applications dont on partage le son, débit choisi par un membre, limite de spectateurs, partage privé, connexion directe entre membres, webcam et appels en message privé, historique des sources partagées, et tout ce que la feuille de route place après la 1.12.

La V1.13 fait entrer dans le périmètre trois thèmes de plus, les thèmes importés et le thème de serveur, écartés en V1.4 sous la forme d'un accent réglable. Restent dehors : bibliothèque de thèmes en ligne, éditeur de thème dans le client, polices importées, dossier de dépôt de thèmes sur le serveur, choix d'une couleur d'accent, version claire des trois thèmes, et tout ce que la feuille de route place après la 1.13.

La V1.14 fait entrer dans le périmètre la musique et les vidéos YouTube dans un canal vocal. Restent dehors : regarder sans être en vocal, directs, mélanger et répéter la file, vote, sous-titres, autres sources que YouTube, et tout ce que la feuille de route place après la 1.14.

La V1.15 fait entrer dans le périmètre la page d'administration en plein écran, les membres hors ligne et les bannis pour les admins, et les gestes communs (crayon, corbeille, croix). Restent dehors : rôles et droits (V1.16), invitations, places et journal des admins (V1.18), et les membres hors ligne dans la liste d'un canal.

La V1.16 fait entrer dans le périmètre les rôles créés par les admins, les droits par rôle et par canal (écartés en V1 au-delà de « réservé aux admins »), les réglages par catégorie et pour tout le serveur, et « Voir comme ». Restent dehors : interdire une action à un rôle ou à une personne, donner un droit à une seule personne, rôle pour un temps limité, mention d'un rôle, mot de passe par canal, et tout ce que la feuille de route place après la 1.16.

La V1.17 fait entrer dans le périmètre la branche stable, les tags mobiles, la compatibilité entre versions stables et la mise à jour du fichier de configuration sans perte. Reste dehors : la mise à jour automatique du client.
