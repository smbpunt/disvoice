# Disvoice

Serveur vocal auto-hébergé, écrit en Rust : chacun héberge son serveur, comme TeamSpeak, avec des canaux vocaux et texte rangés par catégories, comme Discord.

> [!WARNING]
> Bêta : le son n'a pas été validé en conditions réelles et le code n'a pas eu d'audit de sécurité.

## Fonctionnalités

- Canaux vocaux (Opus, WebRTC chiffré DTLS-SRTP) et canaux texte avec historique persistant.
- Activation vocale ou push-to-talk, touche globale (clavier ou bouton de souris) ; raccourcis globaux pour couper ou rétablir le micro et le son.
- Parole prioritaire : qui a le droit « Modérer le vocal » et maintient sa touche dédiée (onglet « Raccourcis », vide par défaut) fait baisser les autres voix et le son des partages chez les auditeurs de son canal vocal.
- Alerte micro coupé : si vous parlez alors que personne ne vous reçoit (micro coupé par vous ou par un modérateur, touche push-to-talk non enfoncée), un son et « On ne vous entend pas » sur le bouton micro ; désactivable.
- Interface en français ou en anglais, et cinq thèmes au choix dans Réglages › Apparence : Clair, Sombre (ou celui du système), Néon, Noir et rouge, Lignes de lumière. Le fond des trois derniers bouge lentement ; « Fond fixe » l'arrête.
- Thèmes personnalisés : un fichier texte à écrire soi-même, avec une image de fond si on veut, puis « Importer un thème » ; voir [Créer un thème](docs/THEMES.md).
- Thème de serveur : un admin donne un thème à son serveur (Administration › Thème) ; il s'applique chez tous tant que ce serveur est affiché. L'accueil et les réglages gardent votre thème, et « Ignorer les thèmes des serveurs » (Réglages › Apparence) le garde partout.
- Deux onglets : « Accueil », qui résume les non-lus, les mentions et les vocaux en cours de tous vos serveurs, et « Vos serveurs », où on les range en favoris et en dossiers.
- Dans un serveur, une vue d'appel : les participants en grand, qui parle, qui est coupé ; un partage regardé prend leur place. Une barre d'appel reste en bas de chaque écran tant qu'on est en vocal.
- Un son et un bandeau quand un modérateur agit sur vous (micro coupé, déplacé, expulsé…), un son quand cela arrive à quelqu'un de votre canal vocal ; micro et casque coupés visibles à côté de chaque participant.
- Partage d'écran ou de fenêtre avec le son, relayé et plafonné par le serveur (H.264). Un seul lanceur, avec un aperçu, pour l'écran, une application ou la webcam ; rien ne part avant « Partager ».
- Jusqu'à trois partages regardés à la fois, en grille ou un en grand, chacun avec son volume, sa fenêtre à part et son plein écran ; le partageur et les modérateurs du vocal voient qui regarde.
- Webcam dans les canaux vocaux (8 par canal par défaut, 16 au plus), à la place de la photo, en grand, dans une fenêtre à part ou en plein écran.
- Réduction de bruit à trois niveaux, dont « Avancée » (DeepFilterNet), et « Tester mon micro ».
- Pas de compte central : une identité locale par utilisateur (clés Ed25519), des membres et des admins par serveur.
- Signalisation en WebSocket TLS, certificat auto-signé épinglé à la première connexion, comme SSH ; lien d'invitation `disvoice://` qui porte l'empreinte.
- Rôles à créer soi-même : nom, couleur, parent et droits. Pour chaque action (voir, écrire, réagir, parler, partager, lancer une musique…), une liste de rôles, réglée pour tout le serveur, une catégorie ou un canal. « Voir comme » dit qui peut quoi, et pourquoi.
- Un nouveau venu est visiteur : il ne voit que ce qui est ouvert à « Tout le monde », et ni la liste des membres, ni leurs fiches.
- Mentions (`@pseudo`, et `@tous` pour les rôles choisis), modération vocale (couper, déplacer, sortir du vocal).
- Historique complet, ou lisible à partir du jour où l'on a accès au canal ; messages non lus.
- Messages mis en forme (gras, italique, barré, code, citation, liste, spoiler), avec une barre d'outils et une saisie sur plusieurs lignes ; liens cliquables ; mise en forme activable par canal.
- Emojis (sélecteur, complétion `:nom`) et réactions sous les messages, 5 emojis différents au plus par message.
- Réponses à un message, avec le message cité ; son auteur est prévenu.
- Messages épinglés (50 par canal), recherche dans un canal ou dans tout le serveur, saut à un message ancien.
- Fichiers et images dans le chat : 5 par message, 10 Mo chacun par défaut ; images en miniature, visionneuse, métadonnées (EXIF, GPS) retirées avant l'envoi ; fichiers transmis sur le port du serveur, lisibles seulement par ceux qui lisent le message.
- Banque de GIF propre au serveur, remplie par les GIF envoyés dans les canaux ouverts à tous ou déposés dans le dossier `data/gifs/` ; onglet « GIF » du sélecteur d'emojis. La banque ne contacte aucun site extérieur.
- Stockage vu et nettoyé par les admins (par canal, plus gros fichiers), rétention automatique par canal, quotas (taille d'un fichier, total, par membre) et alerte à un seuil réglable (80 % par défaut).
- Messages privés à deux et en groupe (10 membres au plus), « écrit… » et « Vu », blocage d'un membre ou refus de tous les messages privés ; désactivables par le serveur, avec une rétention à part. Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque.
- Profil par serveur : pseudo changeable à tout moment (les anciens messages et mentions suivent), photo, accroche courte, 5 liens vers des sites connus (GitHub, Twitch, YouTube…), statut (En ligne, Absent, Ne pas déranger, Invisible), absence automatique quand l'ordinateur ne sert plus ; fiche d'un membre ouverte d'un clic sur son nom ou son avatar, avec les actions que vos droits permettent.
- Notifications du système (messages privés, mentions, réponses), muettes, réglables par serveur, canal et conversation ; sons rangés par catégorie, chacun coupable.
- Le client reste joignable fenêtre fermée : icône près de l'horloge avec un menu, pastille des non-lus, lancement au démarrage de la session.
- Photo du serveur choisie par un admin ; « Amis en ligne » sur l'accueil.
- Aperçus de liens : sous un message, la carte (titre, description, miniature) ou l'image du premier lien, YouTube compris, chargée par le serveur, jamais par un client ; désactivables, avec des listes de domaines autorisés et interdits. Quand les aperçus sont activés, le serveur contacte les sites cités dans les messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais celle des membres. Le serveur, ou le programme de musique qui lui est relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée ou lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux.
- Vidéos YouTube regardées ensemble dans un canal vocal : pause et position communes, lecteur officiel de YouTube chez chacun, dans l'appel, dans une fenêtre à part ou en plein écran. On lance une vidéo par son lien, avec `!watch` ou « Regarder ensemble » sous un aperçu. Voir [ce que YouTube voit](docs/PRIVACY.md).
- Musique YouTube dans un canal vocal, avec `!play` : tout le canal l'entend, sans rien ouvrir, chacun à son volume. Elle demande un [programme à part, facultatif](#installer-la-musique), qui apporte aussi la recherche par titre et les playlists.
- Une musique et une vidéo peuvent jouer en même temps, chacune avec sa file ; droit de lancer par canal, et interrupteur pour tout le serveur.
- Texte des messages à sélectionner et à copier, comme sur une page web.
- Configuration dans un fichier TOML, appliquée à chaud et tenue à jour par le serveur.
- Administration par un LLM : serveur MCP ou bot dans un canal admin.

| Programme | Rôle |
| --- | --- |
| `disvoice-server` | Serveur : image Docker de 26 Mo, SQLite, aucune dépendance externe |
| `disvoice` | Client natif (GPUI) pour macOS et Windows, plusieurs serveurs à la fois |
| `disvoice-music` | Programme de musique, facultatif, avec sa propre image Docker |
| `disvoice-cli` | Client en ligne de commande : chat, administration, test de charge |
| `disvoice-mcp` | Serveur MCP d'administration |
| `disvoice-bot` | Bot LLM administrateur |

## Installer le serveur

Dans un dossier `disvoice/`, créez `compose.yaml` :

```yaml
services:
  disvoice:
    image: smbpunt/disvoice-server:0.16.0-beta.1
    restart: unless-stopped
    # Votre utilisateur et votre groupe (commande `id`) : ils possèdent data/
    user: "1000:1000"
    environment:
      # IP ou nom d'hôte par lequel les clients joignent la machine.
      DISVOICE_PUBLIC_AUDIO_ADDRESS: 203.0.113.7
    volumes:
      - ./data:/data
    ports:
      - 7443:7443/tcp # connexion, canaux, chat
      - 7444:7444/udp # audio
    stop_grace_period: 10s
```

```bash
mkdir data
docker compose up -d
docker compose logs
```

Le numéro de l'image fixe la version : voir [Versions et canaux](#versions-et-canaux). L'application de chacun doit aller avec.

Les aperçus de liens sont activés par défaut : le serveur doit pouvoir résoudre des noms et sortir sur les ports 80 et 443 ; la section `[link_previews]` du fichier les désactive ou limite les domaines. Lancer une vidéo demande aussi au serveur d'atteindre YouTube, sur le port 443. Les fichiers envoyés, l'image de fond du thème comprise, sont gardés dans `data/files/` : ils comptent dans la place du volume, et la sauvegarde automatique de la base (`data/backups/`) ne les copie pas.

Les logs donnent :

- l'**empreinte du certificat**, à comparer avec celle que le client affiche à la première connexion ;
- le **jeton admin** à usage unique : le premier qui le saisit dans son client devient admin.

Ouvrez les deux ports dans le pare-feu. Pour construire l'image depuis les sources, le dépôt fournit un [`docker-compose.yml`](docker-compose.yml) :

```bash
echo DISVOICE_PUBLIC_AUDIO_ADDRESS=203.0.113.7 > .env
docker compose up -d --build
```

### Versions et canaux

| | Stable | Bêta |
| --- | --- | --- |
| Numéros | `0.17.0`, `0.17.1`… | `0.17.0-beta.1`… |
| Images Docker qui suivent le canal | `stable`, ou `latest`, identique | `beta` |
| Application | la « dernière version » (« Latest ») des [releases](https://github.com/smbpunt/disvoice/releases) | la préversion `beta`, sur la même page |
| Disponible | pas encore : à partir de la `0.17.0` | à partir de la `0.17.0-beta.1` |

- **Image fixe** : chaque version a aussi la sienne, à son numéro, comme dans l'exemple plus haut.
- **Image qui suit un canal** : `docker compose pull` prend la dernière version. Le serveur (`smbpunt/disvoice-server`) et la musique (`smbpunt/disvoice-music`) avancent ensemble, une fois l'application prête pour Windows et macOS.
- `beta` suit la version la plus haute, stable comprise.
- **Entre stables**, à partir de la `0.17.0` : une version stable d'écart marche, entre le serveur et l'application, le programme de musique, le bot ou le MCP.
- **Bêtas** : mettez tout à jour ensemble, rien n'est promis de l'une à l'autre. Celles d'avant la `0.17.0` ne se connectent pas à la `0.17.0`.

### Mettre à jour et revenir en arrière

> [!IMPORTANT]
> **En venant de la 0.15 ou d'avant** : tous les membres, sauf les admins, deviennent visiteurs et ne voient plus aucun canal. Le rôle « Membre » voit tous les canaux, même ceux qui étaient réservés aux admins : refermez-les **avant** de le donner. Étapes : [notes de la 0.16](docs/v1.16/release-notes.md).

Changez le numéro de l'image dans `compose.yaml`, sauf si elle suit un canal, puis :

```bash
docker compose pull
docker compose down
cp -a data "data-$(date +%F-%H%M)"
docker compose up -d
```

À partir de la `0.17.0-beta.1`, si la mise à jour change le format de la base, le serveur la copie d'abord dans `data/backups/`, sous le nom `before-migration-<date>-…-v<format>.sqlite`. Il garde les trois dernières copies. Il faut autant de place libre que la taille de la base : sinon, il ne démarre pas et ne change rien.

**Revenir en arrière** : le plus simple est de remettre votre copie de `data/` et l'ancien numéro d'image. Sans elle :

1. Notez les options ajoutées au fichier par la mise à jour : `docker compose logs disvoice | grep "options added"`.
2. Arrêtez le serveur, puis copiez tout le dossier : `docker compose down`, `cp -a data data-recent`.
3. Retirez de `data/disvoice.toml` les options notées : un serveur plus ancien refuse celles qu'il ne connaît pas, et dit à quelle ligne.
4. Remettez l'ancien numéro d'image, puis `docker compose up -d`. S'il démarre, c'est fini et rien n'est perdu.

S'il refuse la base parce qu'elle est plus récente que lui (`a more recent server wrote it`), il n'y a pas touché, et son journal nomme la copie à remettre :

```bash
docker compose down
rm -f data/disvoice.sqlite data/disvoice.sqlite-wal data/disvoice.sqlite-shm
cp -p data/backups/before-migration-….sqlite data/disvoice.sqlite
docker compose up -d
```

Tout ce qui suit cette copie est alors perdu, fichiers envoyés compris : le serveur les efface du disque au premier démarrage.

### Derrière un proxy

À partir de la `0.17.0-beta.1`, un proxy qui déchiffre le TLS avec un autre certificat que celui du serveur empêche toute connexion. Il doit laisser passer le TCP tel quel, ou utiliser `data/cert.pem` et `data/key.pem`.

### Installer la musique

> [!WARNING]
> La musique récupère le son de YouTube avec `yt-dlp`, ce qui est contraire aux conditions d'utilisation de YouTube. YouTube peut bloquer l'adresse IP de la machine. L'installer est votre décision.

Facultatif : sans elle, les vidéos se lancent avec leur lien. Il faut :

- une machine Linux avec Docker, de préférence chez vous, qui peut être celle du serveur ;
- 2,5 Go de disque et 768 Mo de mémoire ;
- l'image `smbpunt/disvoice-music`, de préférence dans la même version que le serveur ;
- la clé que le programme affiche au premier démarrage, à recopier dans `[playback] companion_key`.

Aucun port de plus à ouvrir. Toutes les étapes : [installer la musique](docs/MUSIC.md).

### Variables d'environnement

| Variable | Rôle |
| --- | --- |
| `DISVOICE_PUBLIC_AUDIO_ADDRESS` | Obligatoire. Adresse annoncée aux clients pour l'audio : une IP ou un nom d'hôte (DNS dynamique compris, résolu chaque minute), suivi de `:port` si le port UDP publié n'est pas 7444. Le nom doit pointer directement vers l'IP publique, sans proxy |
| `DISVOICE_INITIAL_PASSWORD` | Mot de passe du serveur, lu au premier démarrage seulement |
| `DISVOICE_TOTAL_QUOTA_MB` | Facultatif. Quota total des fichiers, en Mio : il l'emporte sur le fichier de configuration et ne se change plus depuis un client ni par le fichier tant qu'elle est définie |
| `RUST_LOG` | Niveau des logs : `error`, `warn`, `info` (défaut), `debug` |

### Configuration

`data/disvoice.toml` décrit tout le serveur : nom, nombre maximum d'utilisateurs, admins, rôles, bannissements, réglages des canaux, catégories, canaux, réseau. Il est créé au premier démarrage, entièrement commenté ([modèle](crates/server/config/disvoice.toml)).

- Une modification du fichier est appliquée à chaud. Seule la section `[network]` attend un redémarrage.
- Un changement fait depuis un client est réécrit dans le fichier.
- Un fichier invalide est ignoré, jamais écrasé : la ligne et la raison sont dans les logs.
- Sous Docker, montez le dossier entier, pas le fichier seul, et pas en lecture seule. Sinon le serveur démarre et le dit dans ses logs, mais il ne peut plus tenir le fichier à jour.
- Retirer un canal du fichier le supprime avec son historique. La base est sauvegardée avant dans `data/backups/`.
- Chaque canal et chaque catégorie porte un `id` écrit par le serveur : ne pas le changer.
- La section `[defaults]` règle tous les canaux : qui peut voir, écrire, réagir, envoyer des fichiers, mentionner `@tous`, parler, partager, allumer sa webcam, lancer et contrôler la musique (`view`, `write`, `react`, `send_files`, `mention_everyone`, `speak`, `share`, `webcam`, `launch`, `control`), l'historique (`history`), la mise en forme (`formatting`), les durées de garde (`keep_files`, `keep_messages`) et le débit (`bitrate_kbps`). Ses lignes sont toutes obligatoires.
- Une catégorie ou un canal porte les mêmes lignes quand il a son propre réglage ; une ligne absente suit la catégorie, puis `[defaults]`.
- Une liste cite les rôles par leur nom : `["Membre"]`, `["Tout le monde"]` (visiteurs compris). `[]` : admins seulement.
- À sa mise à jour, le serveur ajoute lui-même au fichier ses nouvelles options, avec leur commentaire et la valeur déjà en place, sans toucher au reste. Une option retirée à la main n'est pas remise.
- Un fichier écrit par un serveur plus récent empêche le démarrage, sans rien modifier : mettre le serveur à jour, ou remettre l'ancien fichier et l'ancien dossier de données.
- Un fichier d'un format plus ancien est copié à côté (`disvoice.toml.v2`), puis réécrit depuis la base.
- À la racine, `share_max_definition` (`"720p"`, `"1080p"` ou `"1440p"`, le défaut), `share_max_frame_rate` (30 ou 60, le défaut) et `share_max_bitrate_kbps` (8 000 par défaut) limitent les partages d'écran ; `webcams_per_channel` (8 par défaut, 16 au plus), `webcam_max_definition` (`"480p"`, `"720p"` ou `"1080p"`, le défaut) et `webcam_max_bitrate_kbps` (3 000 par défaut, de 500 à 6 000) limitent les webcams. Baisser `webcams_per_channel` n'éteint aucune webcam : les suivantes sont refusées.
- `keep_files` et `keep_messages` valent `"forever"`, 7, 30, 90 ou 365 jours. Raccourcir une rétention dans le fichier est une suppression : elle n'est appliquée que si le plan l'autorise.
- La section `[storage]` porte la taille maximale d'un fichier (`max_file_mb`, 10 par défaut), les quotas (`total_quota_mb`, `member_quota_mb`, aucun par défaut), le seuil de l'alerte (`alert_percent`, 80 par défaut) et `gif_library = "enabled" | "disabled"` pour la banque de GIF. Un canal dont `keep_files` et `keep_messages` valent `"forever"` n'est jamais nettoyé automatiquement.
- La section `[profile]` active ou désactive les parties du profil : `photos`, `links`, `taglines` (`true` par défaut). Une partie désactivée n'est plus affichée ni modifiable ; ce qui était enregistré est gardé et revient à la réactivation.
- La section `[direct_messages]` active ou désactive les messages privés (`enabled`) et les groupes (`groups`), et règle leur rétention (`keep`, `"forever"` par défaut, ou 7, 30, 90, 365 jours) ; `server_photo` (à la racine, `true` par défaut) active ou désactive la photo du serveur. Désactiver n'efface rien.
- La section `[link_previews]` règle les aperçus de liens : `enabled` (`true` par défaut), `allowed_domains` (vide : tous les sites ; sinon seuls ces domaines ont un aperçu) et `blocked_domains` (jamais contactés), 100 domaines au plus par liste. Un domaine couvre ses sous-domaines ; il s'écrit en minuscules, sans schéma, chemin, port ni point final (`exemple.fr`, un nom accentué en `xn--`) ; une adresse IP, `localhost`, un joker (`*.exemple.fr`) ou une URL sont refusés. Désactiver cache les aperçus sans rien effacer. Quand les aperçus sont activés, le serveur contacte les sites cités dans les messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais celle des membres. Le serveur, ou le programme de musique qui lui est relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée ou lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux. Les images d'aperçu comptent dans le quota total, jamais dans celui d'un membre.
- La section `[playback]` porte `enabled` (`true` par défaut ; `false` coupe la musique et les vidéos pour tout le serveur, admins compris, sans effacer les listes des canaux) et `companion_key`, la clé publique du programme de musique, facultative ([installer la musique](docs/MUSIC.md)). Retirer un droit ou couper la fonction arrête aussitôt ce qui n'est plus permis.
- `priority_attenuation_percent` (à la racine, 70 par défaut, de 0 à 100 par pas de 10) règle de combien les autres voix et le son des partages sont baissés pendant une parole prioritaire : à 70, les autres sont entendus à 30 % de leur niveau ; à 0, aucun effet ; à 100, ils sont coupés.
- Les GIF déposés dans `data/gifs/` (sous-dossiers compris) entrent seuls dans la banque, environ 30 s plus tard, sous le nom du fichier (`memes/chat-qui-danse`). Le fichier reste dans le dossier ; un GIF retiré de la banque par un admin ne revient pas.

### Consommation des webcams et des partages

Le serveur relaie chaque vidéo à chacun de ceux qui la regardent, sans la décoder : son débit sortant est celui d'une vidéo multiplié par le nombre de personnes qui la regardent.

Webcams, quand tout le monde filme et regarde tout le monde :

| Webcams | Reçu par chaque personne | Envoyé par le serveur |
| --- | --- | --- |
| 8 en 720p | 11 Mbit/s | 91 Mbit/s |
| 16 en 720p | 24 Mbit/s | 390 Mbit/s |
| 8 en 1080p | 21 Mbit/s | 170 Mbit/s |
| 16 en 1080p | 45 Mbit/s | 725 Mbit/s |
| 8 en version légère | 2,4 Mbit/s | 19 Mbit/s |
| 16 en version légère | 5 Mbit/s | 83 Mbit/s |

Chaque webcam est comptée à 1,5 Mbit/s en 720p, 2,8 en 1080p et 0,3 en version légère. Les chiffres viennent du débit mesuré par webcam regardée, en-têtes réseau compris (8 % de plus), avec des vidéos synthétiques.

Partages d'écran : le client vise 4 Mbit/s à 30 images par seconde (6 au plus), 6 Mbit/s en mode « Fluide » à 60 (8 au plus, ramenés à 6,7 environ sous le plafond par défaut, qui compte aussi le son et garde une marge).

| Exemple | Envoyé par le serveur |
| --- | --- |
| 1 partage à 4 Mbit/s, 5 spectateurs | environ 22 Mbit/s |
| 1 partage à 6 Mbit/s, 48 spectateurs | 318 Mbit/s (mesuré) |
| 16 webcams en 720p et 3 partages à 6 Mbit/s, regardés par tous | 730 Mbit/s (mesuré) |

- **Version légère** : une vidéo affichée en petit est demandée en version légère (0,3 Mbit/s pour une webcam, 0,8 pour un partage). Une vidéo masquée ou que personne ne regarde n'est pas envoyée.
- **Connexion lente** : le serveur baisse la qualité pour cette personne seule, puis lui coupe des webcams, et Disvoice le lui montre.
- **Serveur** : dans le cas le plus lourd du tableau, avec 50 personnes connectées, 1,2 cœur et 220 Mio de mémoire (conteneur Linux sur un Mac M3 Pro). Aucune voix perdue.

La voix reste négligeable à côté (64 kbit/s par locuteur et par auditeur, par défaut). Sur une connexion montante modeste, baissez `webcams_per_channel`, `webcam_max_definition`, `webcam_max_bitrate_kbps` et `share_max_bitrate_kbps`, ou réservez les webcams et les partages aux admins.

### Sans Docker

```bash
cargo build --release -p disvoice-server
./target/release/disvoice-server --config disvoice.toml --data-dir data
```

## Client

Téléchargement sur la [page des releases](https://github.com/smbpunt/disvoice/releases) : `.dmg` pour macOS (Apple Silicon et Intel), `.zip` pour Windows. À partir de la `0.17.0-beta.1`, les fichiers s'appellent toujours `Disvoice-macos-universal.dmg` et `Disvoice-windows-x86_64.zip`. Les binaires ne sont pas signés : macOS et Windows demandent une confirmation au premier lancement.

Depuis les sources, avec Rust 1.100 ou plus récent, `cmake`, `meson` et `ninja` :

```bash
cargo run --release -p disvoice-client
```

- **Ajouter un serveur** : « Ajouter un serveur » sur l'accueil ou dans « Vos serveurs », puis hôte, port (7443), pseudo et mot de passe éventuel ; ou un lien d'invitation, cliqué ou collé à la place de l'adresse. Un mot de passe accepté est gardé en clair dans un fichier du client, et n'est plus demandé. Ce fichier est lisible par vous seul sous macOS ; sous Windows, ses droits ne sont pas restreints.
- **Inviter** : menu sur le nom du serveur › « Copier le lien d'invitation ». Le lien contient l'adresse et l'empreinte du certificat, jamais de mot de passe.
- **Devenir admin** : menu sur le nom du serveur › « Jeton admin ».
- **Réglages** : engrenage de la barre du haut, ou en bas de la liste des canaux dans un serveur (audio, raccourcis, apparence, profil, à propos). Exportez votre identité (onglet « Profil ») pour la retrouver sur un autre poste. « À propos » › « Exporter les journaux » écrit un `.zip` à joindre à un signalement de bug, sans clé ni mot de passe.
- **Vos serveurs** : l'étoile met un serveur en favori ; « Nouveau dossier » et le glisser-déposer rangent les cartes. Ce rangement reste sur votre poste (`library.json`), aucun serveur ne le reçoit.
- **Raccourcis** par défaut : « ⌘⇧M » (micro) et « ⌘⇧D » (son) sous macOS, « Ctrl+Maj+M » et « Ctrl+Maj+D » sous Windows. Ils ne marchent que pendant qu'on est en vocal.
- **Écrire** : `**gras**`, `*italique*`, `~~barré~~`, `` `code` ``, ` ``` ` pour un bloc de code, `> ` pour une citation, `- ` ou `1. ` pour une liste, `||spoiler||` ; ou la barre au-dessus de la zone d'écriture. « ⌘B » et « ⌘I » (« Ctrl+B » et « Ctrl+I » sous Windows) mettent la sélection en gras ou en italique. Entrée envoie, Maj+Entrée passe à la ligne. Un admin peut couper la mise en forme, partout ou dans un canal (Administration › Canaux).
- **Emojis** : bouton de la zone d'écriture, ou `:` suivi d'au moins deux lettres du nom anglais (`:smi`), puis Entrée ou Tab.
- **Au survol d'un message** : « Réagir » (5 emojis différents au plus par message ; un clic sur une pastille ajoute ou retire la sienne), « Répondre » (Échap annule), et « Épingler » avec le droit « Modérer les messages ».
- **Épinglés** : bouton de l'en-tête du chat ; la liste remplace les membres, un clic saute au message.
- **Recherche** : barre de l'en-tête du chat, « Ce canal » ou « Tout le serveur », Entrée lance ; un clic sur un résultat saute au message, « Revenir aux derniers messages » ramène en bas.
- **Fichiers** : bouton « + » à côté des emojis, glisser-déposer sur le chat, ou coller une capture d'écran ; 5 fichiers au plus par message. Un clic sur une miniature ouvre la visionneuse (flèches, « Enregistrer sous », Échap). « Télécharger » écrit dans le dossier Téléchargements, ou celui choisi dans Réglages › Apparence ; une fois téléchargé, la flèche de la carte montre le fichier dans le Finder ou l'Explorateur. Le client n'ouvre jamais un fichier lui-même. Les GIF s'animent dans le fil ; décocher « Animer les GIF automatiquement » (Réglages › Apparence) pour ne les animer qu'au survol.
- **GIF** : onglet « GIF » du sélecteur d'emojis, les plus envoyés puis la recherche par nom ; un clic envoie le GIF. Avec le droit « Gérer les GIF », on importe, cherche, renomme ou supprime des GIF dans Administration › GIF.
- **Rôles et droits** (admins) : Administration › Rôles pour créer un rôle, sa couleur, son parent et ses droits ; Administration › Membres pour le donner ; l'engrenage de « Tous les canaux », d'une catégorie ou d'un canal pour dire qui peut voir, écrire, parler… ; l'œil (« Voir comme ») pour savoir qui peut quoi, et pourquoi. Un nouveau venu est visiteur : sur un serveur neuf, il ne voit que le canal « accueil » tant qu'on ne lui donne pas un rôle.
- **Stockage** (admins) : Administration › Stockage pour les chiffres, les nettoyages (chaque suppression est montrée puis confirmée), les quotas et le seuil de l'alerte ; durées de garde de tous les canaux, d'une catégorie ou d'un canal dans Administration › Canaux. Le bandeau d'alerte se ferme pour 7 jours, ou jusqu'à un changement de seuil.
- **Profil** : Réglages › Profil, pour le serveur choisi : photo (PNG, JPEG ou WebP, recadrée et réduite par le client, sans ses métadonnées), pseudo, accroche, liens ; puis, pour tous les serveurs, le statut et l'absence automatique (15 minutes par défaut). Le statut se change aussi d'un clic sur son avatar, en bas à gauche. « Masquer les photos de profil » (Réglages › Apparence) affiche les initiales partout.
- **Fiche d'un membre** : clic sur son nom ou son avatar (liste des membres, fil, mention, vocal, accueil) : profil, rôles, volume local, et les actions que vos droits permettent (couper, déplacer, expulser, bannir, pseudo, retirer l'accroche, un lien ou la photo). Un lien demande confirmation avant d'ouvrir le navigateur.
- **Réponses** : on est prévenu quand quelqu'un répond à un de ses messages ; décocher « Me prévenir quand on répond à mes messages » dans Réglages › Apparence pour ne plus l'être.

### Systèmes

| | macOS | Windows |
| --- | --- | --- |
| Client, vocal, chat, regarder un partage | macOS 14 ou plus (essayé) ; macOS 11 à 13 : lancement non vérifié | Windows 10 et 11 (x86_64) |
| Partager son écran | macOS 14 ou plus | Windows 10 (1903) ou plus ; pas sur une édition N sans le pack multimédia |
| Allumer sa webcam | oui (jamais essayé avec une vraie caméra) | oui, sauf édition N sans le pack multimédia (gestes de base essayés) |
| Regarder une vidéo YouTube | oui (aucun essai noté dans l'application) | avec WebView2 115 ou plus, présent sur la plupart des postes (aucun essai noté dans l'application) |
| Écouter la musique | oui (jamais écoutée) | oui (jamais écoutée) |
| Son d'une application partagée | macOS 14 ou plus | Windows 11 seulement : sous Windows 10, le partage part sans son, et c'est affiché |
| Touche de push-to-talk et raccourcis globaux | oui, avec l'autorisation ci-dessous (raccourcis micro et son : non essayés dans l'application) | oui (non essayé sur un vrai poste) |

Sur un système qui ne sait pas partager, le bouton « Partager » est grisé avec la raison ; le reste du client marche. Ce comportement n'a été essayé ni sous macOS 13 ou plus ancien, ni sur une édition N de Windows. Le client Linux n'est pas développé.

### Autorisations macOS

- **Micro** : demandé à la première utilisation (vocal, ou réglages audio pour l'indicateur de niveau).
- **Surveillance des saisies** (Réglages système › Confidentialité et sécurité) : pour une touche du clavier en push-to-talk, et pour les raccourcis du micro et du son ; un bouton de souris n'en a pas besoin. Avec les raccourcis par défaut, elle est demandée à la première entrée en vocal, même en activation vocale (non vérifié). Sans elle, le client l'explique, propose d'ouvrir les réglages, et l'activation vocale reste utilisable. L'accessibilité n'est pas demandée : la touche est écoutée sans être interceptée, le jeu la reçoit aussi.
- **Caméra** : demandée au premier clic sur une caméra dans le lanceur, jamais au démarrage ni à l'entrée en vocal. En cas de refus, Disvoice le dit et propose d'ouvrir les réglages : l'accès se rend dans Réglages système › Confidentialité et sécurité › Caméra.
- **Partage d'écran** : il passe par le sélecteur du système (macOS 14), qui ne devrait pas demander l'autorisation « Enregistrement de l'écran » pour la source choisie (non vérifié).

Les binaires sont signés ad hoc : après une mise à jour du client, macOS peut redemander ces autorisations (non vérifié).

### Accès à la caméra sous Windows

Rien n'est demandé au premier usage : Windows autorise ou refuse selon Paramètres › Confidentialité et sécurité › Caméra (Paramètres › Confidentialité › Caméra sous Windows 10). « Accès à la caméra » et « Autoriser les applications de bureau à accéder à votre caméra » doivent être activés. En cas de refus, Disvoice le dit et propose d'ouvrir cette page. Non essayé sur un vrai poste.

### Réduction de bruit « Avancée »

Trois niveaux dans Réglages › Audio : « Désactivée », « Standard » (RNNoise, par défaut) et « Avancée » (DeepFilterNet 3), qui filtre mieux mais ajoute 30 ms de latence. Le modèle est embarqué : il alourdit le client d'environ 25 Mo. Pour construire un client sans elle :

```bash
cargo build --release -p disvoice-client --no-default-features
```

L'option n'apparaît alors pas, et un réglage « Avancée » retombe sur « Standard ».

## Ligne de commande

```bash
cargo build --release -p disvoice-client-cli
CLI=./target/release/disvoice-cli
SERVER=127.0.0.1:7443

$CLI identity show
$CLI connect $SERVER --nickname alice
$CLI profile $SERVER --nickname alice set-nickname alicia
$CLI redeem-admin-token $SERVER --nickname alice --token <jeton>
$CLI channels $SERVER --nickname alice list
$CLI roles $SERVER --nickname alice create Modo --color green --parent Membre
$CLI roles $SERVER --nickname alice grant Modo 3
$CLI chat $SERVER --nickname alice send 1 "Salut"
$CLI playback $SERVER --nickname alice play --channel "Salon vocal" https://youtu.be/<id> --seconds 600
$CLI admin $SERVER --nickname alice ban 3 --seconds 3600
```

Mot de passe du serveur : `--password` ou `DISVOICE_PASSWORD`. Chaque commande accepte `--help`. La ligne de commande n'affiche aucun aperçu de lien.

Un changement qui montre un canal à plus de rôles, le garde moins longtemps ou le ferme à certains (`channels move-channel`, `delete-category`, `roles set-parent`, `delete`) n'est pas fait tout de suite : la commande dit ce qu'il ferait et donne un code. La relancer avec `--confirm <code>` l'accepte.

`playback` lance une vidéo par son lien (`play`) et contrôle la musique et la vidéo d'un canal vocal : `queue`, `pause`, `resume`, `seek <secondes>`, `skip`, `remove <numéro>`, `speed <1, 1.25, 1.5 ou 2>` (vidéo seulement), `stop` (droit « Modérer le vocal ») et `clear`, chacune avec `--channel`. Si une musique et une vidéo sont en cours, `--media music` ou `--media video` dit laquelle ; `queue` montre les deux. Elle n'affiche aucune vidéo : la vidéo attend que quelqu'un la regarde dans le client. La lecture s'arrête 30 s après le départ de la dernière personne du canal ; `--seconds` garde la ligne de commande dans le canal après un lancement. Un membre entre dans le canal le temps de chaque commande ; un admin n'y entre que pour `play`. La ligne de commande prend par défaut l'identité du client de bureau et le déconnecte du serveur, donc du vocal ; `--data-dir` en utilise une autre.

Test de charge (50 clients, 5 canaux, 30 s) :

```bash
cargo build --release -p disvoice-server -p disvoice-client-cli
./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest \
  --server-bin ./target/release/disvoice-server --seconds 30
```

- `--screen` ajoute 3 partages d'écran synthétiques à 6 Mbit/s, regardés par 10 clients chacun (`--shares`, `--viewers-per-share`, `--share-kbps`).
- `--webcams 8` met 8 webcams à 1,5 Mbit/s dans un même canal : chacun regarde toutes les autres, plus un spectateur sans webcam. `--shares 3` y ajoute des partages, `--watchers` des spectateurs, `--webcam-kbps` change le débit.
- `--light` demande partout la version légère ; `--change-every 5` fait changer les vues toutes les 5 secondes ; `--keyframes-every 5` redemande des images clés ; `--slow-watchers 1` met un spectateur sur une connexion lente (`--slow-kbps`, 5 000 par défaut).

Le rapport donne la voix perdue et son délai, les images perdues, l'attente de la première image, le débit envoyé et reçu, le processeur et la mémoire du serveur. Sous macOS, la mémoire affichée monte bien au-delà de ce que le serveur utilise, car le système garde les pages libérées : la mesurer sous Linux.

## Administration par un LLM

Les deux programmes se connectent comme un client, avec leur propre identité, à déclarer dans `admins`. Le serveur vérifie leurs droits. Ils se compilent depuis les sources, sans la chaîne audio.

### MCP

`disvoice-mcp` donne à un client MCP (Claude Code, par exemple) les outils d'administration : lire, planifier et appliquer la configuration (dont `[profile]`), lister les connectés avec leur profil, expulser, bannir, débannir, lire le stockage (poids des aperçus de liens et du thème du serveur compris), préparer et appliquer un nettoyage, purge des anciens messages privés comprise (refusé sans `allow_deletions`), régler `[link_previews]`. Aucun outil, ni la ligne de commande, n'ouvre, ne liste ni ne lit une conversation privée, ni ne donne le contenu d'un aperçu de lien.

```bash
cargo build --release -p disvoice-mcp
./target/release/disvoice-mcp init vocal.example.org:7443
claude mcp add disvoice -- "$PWD/target/release/disvoice-mcp" serve vocal.example.org:7443
```

Détails : [docs/MCP.md](docs/MCP.md).

### Bot

`disvoice-bot` répond aux admins dans un canal réservé, avec l'API Anthropic ou une API compatible OpenAI (OpenAI, Mistral, Ollama…). Il a les mêmes outils que le MCP et n'expulse, ne bannit ni ne supprime rien sans confirmation d'un admin. Il ne donne jamais le texte d'un aperçu de lien à son modèle.

```bash
cargo build --release -p disvoice-bot
cp crates/bot/disvoice-bot.example.toml disvoice-bot.toml
./target/release/disvoice-bot init
DISVOICE_BOT_API_KEY=… ./target/release/disvoice-bot run
```

Sous Docker : service `bot` du `docker-compose.yml` (profil `bot`). Détails : [docs/BOT.md](docs/BOT.md).

## Développement

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Une fois par clone, `git config core.hooksPath .githooks` active le contrôle de la longueur des documents avant chaque commit.

Les tests d'intégration démarrent de vrais serveurs sur des ports libres. Documentation : [cahier des charges](docs/SPEC.md), [plan](docs/PLAN.md), [méthode de travail](docs/WORKFLOW.md), [décisions et mesures](docs/DECISIONS.md), [recettes](docs/ACCEPTANCE.md), [protocole](docs/PROTOCOL.md), [règles de code](CLAUDE.md).

## Limites connues

- Développé et testé sous macOS seulement. Le client Windows est compilé et testé sans matériel par la CI ; il n'a été lancé qu'à la main, pour quelques essais : les gestes de base du partage et de la webcam, à deux, et un premier regard sur les thèmes.
- Les thèmes de la 0.13 sont à reprendre : vus une fois sous Windows, leur fond n'y bougeait pas à l'œil. Les thèmes importés et ceux des serveurs n'ont été regardés par personne. Le coût du fond animé est mesuré sur un prototype, sur un seul Mac : 1,3 point de processeur en plus en moyenne ; jamais sous Windows. Une grande image de fond ajoute environ 45 Mo de mémoire au client.
- Partage d'écran et webcam essayés sur de vrais écrans et une vraie caméra sous Windows seulement, à deux et pour les gestes de base ; jamais sous macOS, ni à trois. Le reste est testé avec des sources et des codecs simulés, le relais avec des partages synthétiques (jusqu'à 16 webcams et 3 partages, 0 perte de voix sur la même machine).
- Qualité du son, annulation d'écho et latence réelle non mesurées. Le délai logiciel de bout en bout est de 66 à 68 ms, hors cartes son ; « Avancée » y ajoute 30 ms.
- Rendu de l'interface peu contrôlé. Les écrans de la 0.5 (mise en forme, saisie sur plusieurs lignes, barre d'outils, emojis et réactions, réponses, épinglés, recherche, saut à un message) et de la 0.6 (fichiers joints, miniatures, visionneuse, onglet GIF, stockage, alerte, et les retours de la 0.6.0-beta.3 : bouton « + », flèche des cartes, GIF animés, curseur qui clignote), comme tout le profil de la 0.7 (page de profil, fiche, statuts, photos) tout ce que la 0.8 ajoute (messages privés, notifications, icône, pastille, photo du serveur, « Amis en ligne ») et les aperçus de liens de la 0.9 (carte, image, croix, onglet d'admin), n'ont jamais été vus par un humain : seul leur comportement est testé, sans fenêtre. La mémoire des images a été mesurée sur un banc (fil de 200 images, visionneuse, GIF au survol), pas celle de l'onglet GIF ni celle des GIF animés par défaut de la 0.6.0-beta.3 ; le dessin et la mémoire du fil avec les photos de profil ne sont mesurés que hors fenêtre.
- L'absence automatique n'a jamais attendu 15 vraies minutes, ni vu un vrai écran verrouillé : seule sa règle est testée. Sous Windows, l'écran mis en veille sans verrouillage ne fait pas passer « Absent » tout de suite. Le sélecteur d'emojis garde environ 45 Mo de mémoire après l'ouverture de sa plus grosse catégorie (mesuré sur un prototype) ; la mémoire du client 0.5 n'est pas mesurée. Sous macOS, les couleurs d'un partage regardé peuvent être légèrement décalées (conversion BT.601 au lieu de BT.709).
- Le mode « Fluide » (60 images par seconde) n'est pas prouvé : la capture et le débit au-delà de 6 Mbit/s restent à mesurer.
- La cible est de 50 personnes par canal vocal. Au-delà, avec 71 personnes et un partage ou 99 en voix seule, tout le monde n'entendait pas tout le monde dans nos tests.
- Après un gros à-coup de la machine, le son reçu peut garder jusqu'à 200 ms de retard jusqu'à la réouverture de la sortie audio.
- Un client qui se connecte ne voit qu'un utilisateur est coupé par un modérateur que lorsque celui-ci rejoint un canal vocal.
- Aucune notification du système n'a encore été affichée par le client, sous macOS comme sous Windows ; leur délai d'affichage n'est pas mesuré. Le client n'étant pas signé, macOS peut ne pas les autoriser.
- Les aperçus de liens n'ont jamais chargé un vrai site depuis le serveur livré : seulement des faux sites dans les tests (le prototype a lu 23 vraies adresses).
- La parole prioritaire et l'alerte micro coupé n'ont été ni entendues ni vues à l'écran, et la coupure du micro n'a pas été essayée avec un vrai micro Bluetooth : seulement des périphériques simulés dans les tests.
- MCP et bot testés avec des flux scénarisés seulement, pas avec un vrai LLM.
- Sur haut-parleurs, un son d'interface peut repartir par le micro.
- La recherche, les épinglés, les réactions et les réponses ne passent ni par la ligne de commande, ni par le MCP, ni par le bot, qui lisent et envoient les messages comme avant. Ils n'envoient ni ne téléchargent de fichier ; le bot lit seulement leur nom.
- `disvoice-cli chat edit` et `chat delete` prennent un identifiant de message seul, comme le protocole : son auteur peut ainsi modifier ou supprimer un de ses messages privés depuis la ligne de commande, qui n'en lit ni n'en affiche rien.
- Version 0.17.0-beta.1 : mise à jour et compatibilité testées automatiquement, et sur un Mac pour le serveur ; pas sur un NAS ni dans un vrai conteneur.
- Version 0.16.0-beta.1 : onze essais sous Windows (rôles, visiteurs, « Qui peut ? », droits en vocal), sans défaut bloquant ; rien sous macOS.
- Version 0.15.0-beta.1 : seulement quelques essais sous Windows (page d'administration, crayon, corbeille, en-tête du serveur), sans défaut ; rien sous macOS. La correction des voix perdues après de nombreuses arrivées est prouvée sur un serveur local, pas sur un NAS ni à l'oreille.
- Version 0.14.0-beta.3 : rien de ce qu'elle change (niveau de la musique, lignes des files, icône près de l'horloge, guide quand YouTube refuse) n'a encore été écouté, vu à l'écran ni essayé sur un NAS. La 0.14.0-beta.2 n'a eu qu'une première séance d'essais, surtout sous Windows 11. Le partage d'écran sous Windows 10, en panne dans la 0.14.0-beta.1, est corrigé d'après le code, sans preuve sur une vraie machine.
- Musique : la charge n'est mesurée que sur un Mac (50 personnes, 5 canaux, aucune perte de voix), pas sur un NAS. Sur un NAS, le premier son arrive souvent en 4 secondes, parfois en 12, et une recherche peut en prendre 8. YouTube peut refuser l'adresse de la machine : la musique attend alors 10 minutes, puis 30. Si presque tout est refusé, le guide dit [quoi changer](docs/MUSIC.md#quand-youtube-refuse), sans garantie.
- Avec l'annulation d'écho et de la musique sur haut-parleurs, votre voix peut partir un peu plus tard au début d'une phrase.
- Vidéos YouTube : aucune publicité n'est encore passée dans les essais. Un direct ou une vidéo réservée aux adultes n'est reconnu qu'à l'ouverture du lecteur. Sans casque, votre micro peut renvoyer le son de la vidéo aux autres ; ce son sort par la sortie audio du système, pas par celle choisie dans Disvoice. Pendant que vous regardez, le partage d'un écran part sans son. Dans la plus petite fenêtre, le lecteur tient tout juste : un bandeau de reconnexion peut l'arrêter.
- Hors périmètre : client web, client Linux, flou ou image de fond pour la webcam, webcam en message privé, spoiler sur une image, zoom dans la visionneuse, lien public vers un fichier, banque de GIF publique, sauvegarde des fichiers, bannière et texte libre de statut, couleurs dans les blocs de code, lecture d'une vidéo dans le chat, plusieurs aperçus par message, réglage de proxy, emojis personnalisés, recherche sur plusieurs serveurs à la fois, chiffrement de bout en bout.

## Licence

[AGPL-3.0-or-later](LICENSE).

Dépendances tierces notables, embarquées dans le client :

- **DeepFilterNet 3** (libDF et les poids du modèle, embarqués pour « Avancée ») : MIT ou Apache-2.0, au choix. Commit `7b14b895` du dépôt [Rikorose/DeepFilterNet](https://github.com/Rikorose/DeepFilterNet).
- **tract** (`tract-onnx`, `tract-pulse` et leurs dépendances, 0.21.4), moteur d'inférence du modèle : MIT ou Apache-2.0.
- **RNNoise** (`nnnoiseless`) : BSD-3-Clause ; **WebRTC Audio Processing** (annulation d'écho) : licence BSD de Google ; **GPUI** : Apache-2.0 ; **str0m** et **screencapturekit** : MIT ou Apache-2.0.
- **Lucide** (icônes du micro, du casque, de l'appel, des favoris, des dossiers, des menus, de l'emoji et de la barre de mise en forme, fichiers SVG dans `crates/client/assets/icons/` ; celles de la barre et l'épingle sont écrites de mémoire d'après Lucide, non comparées au dépôt officiel) : ISC, et MIT pour les icônes issues de Feather (dont `headphones`) ; textes dans [`crates/client/assets/icons/LICENSE`](crates/client/assets/icons/LICENSE).
- **Geist** et **Geist Mono** (police de l'interface, graisses 400, 500 et 600 et italique 400 ; police du code des messages, graisse 400, et des titres de section de certains thèmes, graisse 500 ; dépôt [vercel/geist-font](https://github.com/vercel/geist-font), fichiers TTF copiés dans `crates/client/assets/fonts/` : « Version 1.900 » de la publication 1.9.2, sauf l'italique en « Version 1.800 » et Geist Mono 400 en « Version 1.700 ») : SIL Open Font License 1.1 ; texte dans [`crates/client/assets/fonts/OFL.txt`](crates/client/assets/fonts/OFL.txt).
- **Instrument Serif** (police des titres de certains thèmes, graisse 400, « Version 1.000 » ; fichier TTF de Google Fonts, dépôt [googlefonts/instrument-serif](https://github.com/googlefonts/instrument-serif), copié dans `crates/client/assets/fonts/`) : SIL Open Font License 1.1 ; texte dans [`crates/client/assets/fonts/OFL-InstrumentSerif.txt`](crates/client/assets/fonts/OFL-InstrumentSerif.txt).
- **emojis** (0.9.1, table Unicode des emojis et noms courts de GitHub, aussi dans le serveur) : MIT ou Apache-2.0, et licence Unicode-3.0 pour les données.
- **OpenH264** (BSD-2-Clause) ne sert qu'aux tests : il n'est dans aucun binaire distribué. Le partage utilise les encodeurs du système (VideoToolbox, Media Foundation).

Les autres dépendances sont sous licences permissives (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0) ou MPL-2.0. Liste complète : `cargo tree -p disvoice-client -e normal --format '{p} {l}'`. Les textes de ces licences ne sont pas encore joints aux archives du client.
