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

- **F01** — Pour ajouter un serveur, l'utilisateur saisit : adresse (hôte et port), pseudo, mot de passe serveur si besoin. *Étendue en V1.2.*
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

- **F20** — Activation vocale uniquement. Seuil réglable, avec un indicateur de niveau du micro. *Modifiée en V1.2.*
- **F21** — Boutons micro coupé et casque coupé (le casque coupé coupe aussi le micro).
- **F22** — Choix du périphérique d'entrée et de sortie.
- **F23** — Réglages personnels : gain du micro, réduction de bruit (on/off), annulation d'écho (on/off). *Modifiée en V1.2.*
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

La V1.1 s'ajoute à la V1. Les choix fonctionnels viennent de `SPEC-V1.1.md` ; le découpage en tâches est dans [HISTORIQUE.md](HISTORIQUE.md).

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

## Spécifications fonctionnelles V1.2

La V1.2 s'ajoute à la V1.1. Les choix fonctionnels viennent de `SPEC-V1.2.md` ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](PLAN.md).

### Exigences modifiées

- **F01 (étendue)** — Un serveur s'ajoute aussi par un lien d'invitation, cliqué ou collé (F104 à F107).
- **F20 (modifiée)** — Deux modes d'activation du micro au choix : activation vocale, avec son seuil et son indicateur de niveau, ou push-to-talk (F99 à F103).
- **F23 (modifiée)** — La réduction de bruit a trois niveaux au lieu de deux (F126). Gain et annulation d'écho ne changent pas.

### Push-to-talk

- **F99** — Les réglages proposent le mode d'activation du micro : « Activation vocale » (par défaut) ou « Push-to-talk ». Le choix est conservé d'un lancement à l'autre.
- **F100** — La touche de push-to-talk est choisie par l'utilisateur par « appuyez sur une touche » : n'importe quelle touche du clavier ou bouton de souris, sauf le clic gauche. Pas de combinaison de touches.
- **F101** — La touche est globale : elle est vue quand une autre application a le focus, jeu en plein écran compris. Elle n'est pas avalée : l'application au premier plan la reçoit aussi.
- **F102** — En push-to-talk, le micro s'ouvre à l'appui et se ferme 200 ms après le relâchement. Micro coupé, casque coupé et coupure par un admin (F108) passent avant la touche.
- **F103** — Si le système demande une autorisation pour lire la touche, le client l'explique et propose d'ouvrir les réglages du système. Sans elle, le push-to-talk est signalé indisponible et l'activation vocale reste utilisable.

### Lien d'invitation

- **F104** — Le menu du serveur propose « Copier le lien d'invitation » à tout membre. Le lien a la forme `disvoice://hôte:port?fp=<empreinte>` et ne contient jamais de mot de passe ni de pseudo.
- **F105** — Un clic sur un lien ouvre le client, lancé ou non, sur l'ajout de serveur prérempli. L'hôte et l'empreinte sont affichés, et rien n'est ajouté ni contacté sans validation. Un lien invalide est refusé avec un message clair.
- **F106** — L'ajout de serveur accepte un lien collé à la place de l'adresse.
- **F107** — L'empreinte du lien est épinglée : pas d'alerte à la première connexion, et un certificat différent déclenche l'alerte d'empreinte. Pour un serveur déjà dans la liste, le lien l'ouvre ; s'il porte une autre empreinte, l'alerte d'empreinte s'affiche et l'empreinte connue n'est jamais remplacée en silence.

### Modération vocale

- **F108** — Un admin coupe ou rétablit le micro d'un utilisateur, admin compris. Le serveur cesse de relayer sa voix. La cible ne peut pas lever la coupure. Un membre est refusé.
- **F109** — La coupure est visible de tous par une icône, et la cible en est prévenue. Elle survit à une reconnexion et à un redémarrage du serveur, jusqu'à ce qu'un admin la lève.
- **F110** — Un admin déplace un utilisateur en vocal vers n'importe quel autre canal vocal, canal réservé aux admins compris. Un membre déplacé dans un canal réservé le voit et y parle tant qu'il y est, sans accès à son chat ; il le perd en le quittant.
- **F111** — Un admin sort un utilisateur du vocal. L'utilisateur reste connecté au serveur.

### Mentions

- **F112** — `@pseudo` dans un message mentionne cet utilisateur. Le serveur résout les mentions, et le client les met en évidence dans le message.
- **F113** — Taper `@` dans la saisie propose les pseudos, filtrés à la frappe. Les flèches choisissent, Entrée ou Tab valide, Échap ferme la liste.
- **F114** — `@tous` mentionne tous ceux qui peuvent lire le canal. Il est réservé aux admins : écrit par un membre, c'est du texte ordinaire.
- **F115** — Un message qui me mentionne est surligné, ajoute une pastille de mention distincte du compteur de non-lus (sur le canal et sur le serveur) et joue un son court, soumis au réglage « Sons d'interface ».
- **F116** — Une mention compte pour un utilisateur hors ligne, qui la retrouve à son retour. Seul un utilisateur qui peut lire le message est mentionné (canal réservé, historique « depuis l'arrivée »). On ne se mentionne pas soi-même.

### Partage d'écran

- **F117** — Dans un canal vocal, un participant partage un écran entier ou une fenêtre, choisi dans un sélecteur. Le partage est relayé par le serveur.
- **F118** — Un canal porte au plus 3 partages en même temps, un seul par utilisateur. Le suivant est refusé avec un message clair.
- **F119** — Chaque canal vocal a un droit de partager : « tout le monde » (par défaut), « admins seulement » ou « personne ». Un admin le règle dans le client et dans le fichier de configuration. Un changement à chaud arrête les partages qui ne sont plus autorisés.
- **F120** — Les partages en cours sont signalés dans le canal, à ceux qui le voient. Un participant du canal clique sur « Regarder » : le serveur n'envoie un partage qu'à ceux qui le regardent. On regarde un seul partage à la fois.
- **F121** — Qualité : 1080p à 30 images par seconde par défaut, réglage « Source » jusqu'à 1440p, mode « Fluide » à 60 images par seconde (sous réserve du prototype, avec un encodeur matériel). Si le réseau faiblit, les images par seconde baissent ; la résolution ne descend pas sous 1080p, sauf source plus petite. Le curseur est visible.
- **F122** — Le partage porte le son : celui du système sans la voix de Disvoice pour un écran, celui de la seule application pour une fenêtre. Si le système ne sait pas le capturer, le partage part sans son, et le partageur comme les spectateurs le voient.
- **F123** — Le spectateur règle le volume du partage à part de celui des voix. « Casque coupé » le coupe aussi. Le partage s'affiche en plein écran sur demande.
- **F124** — Le partageur voit en permanence qu'il partage, et arrête quand il veut. Quitter le vocal, être déplacé, sorti ou déconnecté arrête le partage. Un admin arrête le partage d'un autre.
- **F125** — Le partage est chiffré comme la voix. Le serveur ne décode rien, et plafonne le débit de chaque partage (réglage du serveur, dans le fichier de configuration).

### Réduction de bruit

- **F126** — La réduction de bruit a trois niveaux : « Désactivée », « Standard » (RNNoise, par défaut), « Avancée » (DeepFilterNet). L'interface dit que « Avancée » peut ajouter de la latence. Un ancien réglage activé devient « Standard », désactivé devient « Désactivée ».
- **F127** — « Tester mon micro » enregistre jusqu'à 20 secondes, s'arrête quand l'utilisateur le veut, puis rejoue l'enregistrement avec le traitement choisi. Rien n'est envoyé au serveur.
- **F128** — « Avancée » est retirable : dans un client construit sans elle, l'option n'apparaît pas et un réglage « Avancée » retombe sur « Standard ».

### Systèmes

- **F129** — Tout le code propre à un système (capture d'écran, son d'une application, touche globale, lien d'invitation, encodeur et décodeur vidéo) passe par un trait. Sur un système sans implémentation, la fonction est signalée indisponible et le reste du client marche. Le client Linux n'est pas développé en V1.2.

### Rôles (ajouts V1.2)

| Action | Membre | Admin |
| --- | --- | --- |
| Copier le lien d'invitation | Oui | Oui |
| Mentionner un utilisateur | Oui | Oui |
| Mentionner `@tous` | Non | Oui |
| Partager son écran, regarder un partage | Selon le canal | Oui |
| Régler le droit de partager d'un canal | Non | Oui |
| Arrêter le partage d'un autre | Non | Oui |
| Couper le micro d'un utilisateur, le déplacer, le sortir du vocal | Non | Oui |

### Choix techniques V1.2

| Brique | Choix V1.2 |
| --- | --- |
| Codec vidéo | H.264, sans images B |
| Encodeur et décodeur vidéo | Ceux du système : VideoToolbox (macOS), Media Foundation (Windows) |
| Transport du partage | Seconde session WebRTC str0m par participant, même port UDP |
| Son du partage | Seconde piste Opus, stéréo, 128 kbit/s |
| Capture | ScreenCaptureKit (macOS), Windows.Graphics.Capture (Windows) |
| Réduction de bruit « Avancée » | DeepFilterNet 3, derrière une feature Cargo |
| Code propre au système | Nouveau crate `crates/platform` |

### Exigences non fonctionnelles V1.2

Les cibles marquées « prototype » sont vérifiées par les tâches T18 à T22 de [PLAN.md](PLAN.md), qui donnent aussi le repli.

| Exigence | Cible V1.2 |
| --- | --- |
| Partage, qualité de base | 1080p à 30 images par seconde (prototype) |
| Délai capture → affichage, réseau local | < 150 ms (prototype) |
| Première image après « Regarder » | < 1 s (prototype) |
| Débit d'un partage | 4 Mbit/s visés, 6 au plus à 30 images par seconde ; 6 visés, 8 au plus à 60 |
| Voix pendant 3 partages regardés par 10 spectateurs chacun | 0 perte, p95 du relais < 5 ms (prototype) |
| Mémoire serveur, même charge | < 256 Mo |
| Mémoire client | < 150 Mo hors partage, < 300 Mo en partageant ou en regardant |
| Latence ajoutée par la réduction de bruit « Avancée » | ≤ 40 ms (prototype) ; les cibles de latence vocale de la V1 valent pour « Standard » |
| Délai de la touche de push-to-talk | < 20 ms (prototype) |
| Ports ouverts | Inchangés : 1 TCP + 1 UDP |
| Image Docker du serveur | Inchangée : < 50 Mo |
| Partager son écran | macOS 14 ou plus, Windows 10 (1903) ou plus |
| Son d'une application partagée | macOS 14 ou plus, Windows 11 ; sinon partage sans son |
| Regarder un partage | Tous les systèmes du client V1 |

## Spécifications fonctionnelles V1.3

La V1.3 s'ajoute à la V1.2 et porte sur l'expérience utilisateur. Les choix fonctionnels, avec les textes exacts de l'interface et le tableau des sons, viennent de `SPEC-V1.3.md` (le § cité entre parenthèses) ; le découpage en tâches est dans [PLAN.md](PLAN.md), les changements de protocole (version 4) dans [PROTOCOL.md](PROTOCOL.md). Les textes entre guillemets sont à reprendre mot pour mot.

### Exigences modifiées

- **F01 (étendue)** — Le mot de passe d'un serveur protégé n'est saisi qu'une fois (F130 à F133).
- **F21 (étendue)** — Micro et casque ont des icônes (F139), des sons de bascule (F137) et des raccourcis globaux (F142 à F145).
- **F24 (modifiée)** — Le volume local d'un utilisateur ne s'affiche plus à côté de son nom (F141).
- **F61, F64 (modifiées)** — L'onglet « Journaux » devient « À propos » (F147 à F149) ; un onglet « Raccourcis » s'ajoute (F142).
- **F62 (modifiée)** — L'onglet « Audio et micro » sépare réglages simples et avancés (F146).
- **F109 (modifiée)** — La coupure par un admin s'affiche par une icône, plus par un texte (F140).

### Mot de passe gardé (§ 1)

- **F130** — Un mot de passe accepté par le serveur est gardé par le client, sans case à cocher, dans un fichier de son dossier lisible par le seul propriétaire. Au lancement et à chaque reconnexion, il est envoyé sans rien demander.
- **F131** — Un mot de passe gardé que le serveur refuse est effacé, et le client le redemande avec les messages de F66. Le nouveau est gardé dès qu'il est accepté. Un mot de passe refusé n'est jamais gardé.
- **F132** — Retirer un serveur efface son mot de passe ; un serveur devenu public aussi. Le mot de passe n'apparaît jamais dans `servers.json`, dans les journaux ni dans l'export de débogage.
- **F133** — Un admin qui change le mot de passe depuis son client garde le nouveau dès que le serveur l'accepte ; s'il le retire, le mot de passe gardé est effacé.

### Actions d'admin et alertes sonores (§ 2 et § 3)

- **F134** — Chaque action d'un admin qui me vise s'affiche dans le bandeau rouge, avec le texte du tableau du § 2, quel que soit le serveur affiché : micro coupé ou rétabli, déplacé, sorti du vocal, partage arrêté, expulsé, banni, nommé admin, rôle admin retiré, canal vocal devenu réservé. Devenir admin par son propre jeton n'affiche pas « nommé admin ». Un admin rétrogradé qui quitte un canal réservé ne voit que « retiré le rôle admin ».
- **F135** — Chaque action de F134 joue aussi le son de son événement (tableau du § 3).
- **F136** — Quand je suis dans un canal vocal, ce qui arrive à un autre participant de ce canal joue le son de son événement (tableau du § 3), sans rien afficher : arrivée, départ, déplacé par un admin (arrivée ou départ), micro coupé ou rétabli par un admin, sorti du vocal, expulsé, banni, partage démarré, partage arrêté par un admin. Un son précis remplace le son d'arrivée ou de départ.
- **F137** — Mes bascules de micro et de casque, au clic comme au raccourci, jouent « Micro coupé », « Micro rétabli », « Casque coupé » ou « Casque rétabli ». « Casque coupé » passe en entier avant que le son se coupe.
- **F138** — Chaque événement a son propre son, généré dans le code (F59), distinct de tous les autres. Tous suivent « Sons d'interface » et son volume ; casque coupé, aucun son n'est joué, sauf « Casque coupé » lui-même.

### Micro, casque et volume (§ 4 à § 6)

- **F139** — Les boutons micro et casque du panneau du bas sont des icônes sans texte (jeu Lucide), avec l'infobulle actuelle. Coupé : icône barrée sur fond rouge ; casque coupé : le micro s'affiche aussi barré ; micro coupé par un admin : icône barrée, bouton inactif.
- **F140** — Chaque participant d'un canal vocal montre à droite de son nom : micro barré gris s'il a coupé son micro, casque barré gris s'il a coupé son casque (sans micro barré gris en plus), micro barré rouge s'il est coupé par un admin. Visible de tous ceux qui voient le canal, en direct, et dès l'arrivée dans le canal.
- **F141** — Le volume local d'un utilisateur ne s'affiche plus à côté de son nom. Il reste réglable dans sa fiche.

### Raccourcis (§ 7)

- **F142** — Les réglages ont un onglet « Raccourcis », entre « Audio et micro » et « Identité », avec trois lignes : « Push-to-talk », « Couper ou rétablir le micro », « Couper ou rétablir le son ». Chacune montre son raccourci, « Modifier » (appuyez sur une touche) et « Effacer ». En push-to-talk, l'onglet audio montre la touche et un lien « Changer la touche » vers cet onglet.
- **F143** — Les raccourcis micro et casque sont une touche ou un bouton de souris (pas le clic gauche) avec 0 à 3 modificateurs parmi Ctrl, Maj, Alt (Option) et Cmd (Windows). Un modificateur seul n'est pas un raccourci. Le push-to-talk garde F100.
- **F144** — Par défaut : « Ctrl+Maj+M » et « Ctrl+Maj+D » sous Windows, « ⌘⇧M » et « ⌘⇧D » sous macOS. Les choix sont gardés d'un lancement à l'autre.
- **F145** — Les raccourcis sont globaux et non avalés, comme le push-to-talk (F101, F103). Un raccourci déjà pris par une autre ligne est refusé : « Déjà utilisé par « {ligne} » ». Un raccourci fait ce que fait le bouton ; micro coupé par un admin, le raccourci micro ne fait rien et ne joue aucun son.

### Réglages audio (§ 8)

- **F146** — L'onglet « Audio et micro » montre toujours les périphériques, le mode d'activation, et le seuil avec l'indicateur de niveau ou la touche. Le reste (gain, réduction de bruit et son avertissement, annulation d'écho, « Tester mon micro », « Sons d'interface » et leur volume) est replié sous « Afficher les réglages avancés » / « Masquer les réglages avancés ». Replié par défaut ; l'état est gardé d'un lancement à l'autre.

### À propos (§ 9)

- **F147** — L'onglet « À propos », dernier onglet, montre : « Disvoice » et la version ; le commit (7 caractères) et la date de construction ; « AGPL-3.0-or-later » et le lien https://github.com/smbpunt/disvoice, ouvert dans le navigateur ; le système, sa version et l'architecture ; le dossier des données, avec « Ouvrir le dossier ».
- **F148** — « Exporter les journaux » fait choisir un dossier et y écrit `disvoice-debug-AAAAMMJJ-HHMMSS.zip` : les fichiers de journaux du client et un `resume.txt` (version, commit, date de construction, système, architecture, périphériques audio, réglages audio, serveurs avec adresse, pseudo et état de connexion). Jamais la clé d'identité ni un mot de passe. Le chemin écrit, ou l'erreur, s'affiche sous le bouton.
- **F149** — Un triple clic sur le numéro de version ouvre sous la page la vue des journaux de F64 (lignes en direct, filtre, « Copier », « Ouvrir le fichier »), jusqu'à ce qu'on quitte les réglages. Rien n'indique cet accès.

### Accueil (§ 10)

- **F150** — Une icône « Accueil » en haut de la barre des serveurs, séparée d'eux par un trait, ouvre l'accueil. Le client s'ouvre sur l'accueil. Sans serveur, l'accueil montre l'invitation à en ajouter un.
- **F151** — L'accueil montre « À lire », sur les serveurs connectés et en direct : « Serveurs actifs » (au moins un non-lu), « Messages non lus », « Mentions @tous », « Mentions personnelles ». Tout à zéro : « Tout est lu ». Serveurs hors ligne ou en connexion : « {n} serveur(s) injoignable(s) », hors des chiffres.
- **F152** — Le serveur compte à part, pour chaque canal, les non-lus qui mentionnent `@tous` et ceux qui me mentionnent par `@pseudo`. Les pastilles de mention existantes gardent leur total.
- **F153** — « Serveurs les plus actifs » : 5 cartes au plus, serveurs avec au moins un non-lu, triés par mentions personnelles, puis `@tous`, puis non-lus, puis ordre de la barre. Une carte montre le nom, les non-lus, les mentions personnelles et `@tous`, et « {n} en vocal » s'il y a quelqu'un. Un clic ouvre le serveur sur son canal qui a le plus de mentions personnelles, puis `@tous`, puis de non-lus, puis le premier de la liste.

### Partage regardé et curseurs (§ 11 et § 12)

- **F154** — « Ouvrir dans une fenêtre » met le partage regardé dans une fenêtre normale (« {pseudo} — partage d'écran »), avec la vidéo, le volume du partage, « Plein écran », « Ramener » et « Arrêter de regarder ». La fenêtre principale perd son panneau de partage et montre « Partage de {pseudo} ouvert dans une fenêtre » avec « Ramener ». Fermer la fenêtre ou « Ramener » remet le partage dans le panneau. Un autre partage regardé remplace la vidéo ; ne plus regarder ferme la fenêtre. Taille et position sont gardées d'un lancement à l'autre, et un écran disparu la ramène au centre de l'écran principal.
- **F155** — Correctif : sur chaque curseur à cases, la case cliquée devient la dernière case allumée et la valeur affichée est la sienne (aujourd'hui, un clic sur 100 % du volume du partage donne 90 %).

### Rôles (V1.3)

Aucun droit nouveau. Les droits de la V1.2 s'appliquent ; l'état micro/casque choisi par chacun est visible de tous ceux qui voient le canal, comme sa présence.

### Exigences non fonctionnelles V1.3

Celles de la V1.2 ne changent pas : ports, image Docker, mémoire, latences. Le serveur n'ajoute aucune dépendance.

## Spécifications fonctionnelles V1.4

La V1.4 s'ajoute à la V1.3 et porte sur l'identité visuelle, la navigation et la traduction. Les choix fonctionnels viennent de `SPEC-V1.4.md` (le § cité entre parenthèses) et de la maquette de `docs/design/v1.4/` ; le découpage en tâches est dans [PLAN.md](PLAN.md). Le serveur, le protocole, l'audio et la vidéo ne changent pas. Les textes entre guillemets sont les textes français, à reprendre mot pour mot ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `SPEC-V1.4.md` ne dit rien sont notés « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md), section « V1.4 — choix du cadrage ».

### Exigences modifiées

- **F05 (modifiée)** — La barre latérale des serveurs disparaît : les serveurs ajoutés sont dans l'onglet « Vos serveurs » (F173).
- **F61 (étendue)** — Un onglet « Apparence » s'ajoute aux réglages, entre « Raccourcis » et « Identité » (F161, F186).
- **F120, F123, F154 (modifiées)** — Le partage regardé s'affiche dans la vue d'appel et plus dans un panneau à droite (F185). « Ramener » le remet dans la vue d'appel.
- **F150 (modifiée)** — L'accueil s'ouvre par l'onglet « Accueil » (F164) et plus par une icône de la barre des serveurs.
- **F151 (modifiée)** — « À lire » devient la bande de chiffres de F168 ; « Tout est lu » devient l'accueil calme (F171). La ligne des serveurs injoignables reste.
- **F153 (modifiée)** — Les cartes prennent la forme de F169. Là où le tri s'appuyait sur l'ordre de la barre, il s'appuie sur l'ordre de `servers.json`.

### Identité visuelle (§ 1)

- **F156** — Toutes les couleurs, tailles de texte, graisses, rayons, espacements et ombres viennent d'un seul thème, en deux variantes (claire et sombre) relevées sur la maquette. Aucune de ces valeurs n'est écrite dans une vue. Le style s'applique à tout le client : accueil, serveurs, appel, chat, réglages, administration, fenêtres bloquantes, sélecteur et fenêtres du partage.
- **F157** — Le fond est un blanc cassé chaud (`#F6F5F2`) en clair, un noir bleuté (`#101115`) en sombre. Il porte deux taches de dégradé, corail en haut à droite et pervenche en bas à gauche, sous un grain léger (0,22). Il ne coûte rien quand la fenêtre est au repos. Le rendu retenu et ses replis sortent du prototype T43.
- **F158** — Les panneaux sont translucides, arrondis, bordés d'un trait fin, et flottent au-dessus du fond. Les grands titres sont en deux tons : la première phrase dans la couleur du texte, la seconde dans la couleur atténuée.
- **F159** — La police est Geist (graisses 400, 500, 600 et 700), embarquée dans le client : rien n'est lu sur le disque ni téléchargé au lancement. Sa licence (OFL) est dans le dépôt, à côté des fichiers, avec une ligne dans le README.
- **F160** — L'accent est corail (`#E2552F`), fixe. Un serveur ou une personne sans image est montré par ses initiales (deux lettres) sur une teinte prise parmi cinq (corail, pervenche, vert, sable, violet), toujours la même pour un même nom.

### Thème (§ 2)

- **F161** — L'onglet « Apparence » propose « Thème » : « Système » (par défaut), « Clair » ou « Sombre ». Le choix s'applique tout de suite, à toutes les fenêtres du client, et il est gardé d'un lancement à l'autre.
- **F162** — Avec « Système », le client suit le thème du système, y compris quand il change pendant que le client est ouvert.

### Icône (§ 3)

- **F163** — Le logo de la maquette (trois barres de son et un point corail) est l'icône de l'application sous macOS (bundle) et sous Windows (exécutable et fenêtre), et le logo affiché dans le client, à côté de « disvoice ».

### Navigation (§ 4)

- **F164** — La barre des serveurs disparaît. Hors d'un serveur, une barre en haut montre le logo, deux onglets, « Accueil » et « Vos serveurs », et le bouton « Réglages ». Le client s'ouvre sur l'accueil. La recherche et les notifications de la maquette n'existent pas.
- **F165** — Ouvrir un serveur (carte, pastille, mention) ne montre que ce serveur, sans la barre du haut. « ← Accueil », en haut du panneau des salons, ramène à l'accueil. Un serveur hors ligne s'ouvre sur son état de connexion, comme aujourd'hui.
- **F166** — Tant qu'on est dans un vocal, la barre d'appel (F182) reste visible en bas de tous les écrans, réglages exclus. Hors de la vue d'appel, elle nomme le salon et le serveur, et un clic sur ce nom ramène à la vue d'appel.

### Accueil (§ 5)

- **F167** — L'accueil s'ouvre sur « Bon retour, {pseudo}. » suivi, en second ton, de « Voici ce qui vous attend. », et au-dessus « Depuis votre dernier passage · {jour}, {heure} ». Le jour est « aujourd'hui », « hier », le nom du jour dans les sept derniers jours, sinon la date. Le client garde la date de la dernière visite pour lui, dans son dossier, uniquement pour cette phrase ; au tout premier lancement la ligne n'apparaît pas. Le pseudo est celui du premier serveur de la liste ; sans serveur, le titre est « Bienvenue. ».
- **F168** — Une bande de chiffres, sur les serveurs connectés et en direct : « messages non lus », « mentions de votre nom », « mentions @tous », « serveurs actifs », « personnes en vocal ». Les mentions de votre nom sont en corail quand il y en a.
- **F169** — « Vos serveurs » : les cartes de F153 (5 au plus, même tri, même canal ouvert au clic). Une carte montre les initiales, le nom, « {n} en ligne », « {n} non lus », la pastille « @ {n} » des mentions (personnelles et `@tous` ensemble) et, si un vocal est en cours, le salon le plus peuplé avec « {salon} · {n} en vocal » et « Rejoindre », qui ouvre le serveur et rejoint ce salon. « Tout voir et ranger » ouvre l'onglet « Vos serveurs » ; « Ajouter un serveur » ouvre l'ajout. L'aperçu du dernier message et le nombre total de membres de la maquette n'existent pas.
- **F170** — « On parle de vous » : une entrée par salon qui a des mentions non lues, avec « {serveur} · #{salon} » et le nombre de mentions. Si le dernier message qui me mentionne a été reçu depuis le lancement, l'entrée montre aussi son auteur, son heure et son texte (deux lignes au plus). Tri : mentions personnelles, puis `@tous`, puis ordre de `servers.json`. Trois entrées, puis « Voir les {n} autres mentions », qui déplie le reste. Un clic ouvre le salon. Sans mention, la colonne n'apparaît pas.
- **F171** — Accueil calme : sans aucune mention non lue et avec 10 non-lus au plus sur l'ensemble des serveurs connectés, l'accueil devient « Tout est calme, {pseudo}. », suivi en second ton de « {n} salons parlent en ce moment. » (ou « Un salon parle en ce moment. », « Personne ne parle en ce moment. »), puis « {n} messages non lus, aucune mention. » ou « Tout est lu. ». « En direct » montre une grande carte par salon vocal occupé (les plus peuplés d'abord) : salon, serveur, quatre avatars au plus avec l'anneau corail sur qui parle, les noms (« Rom, Shadow, Kita et 2 autres »), « Rejoindre l'appel » (« Revenir à l'appel » si j'y suis) et « Ouvrir le serveur ». Les autres serveurs sont réduits à une pastille (initiales, nom, non-lus), sous « Ailleurs, tout est à jour », avec « Voir tous vos serveurs ». La durée du vocal de la maquette n'existe pas.
- **F172** — Sans serveur, l'accueil montre l'invitation à en ajouter un (F150), dans le nouveau style.

### Vos serveurs (§ 6)

- **F173** — L'onglet « Vos serveurs » montre tous les serveurs ajoutés, connectés ou non : en haut « Favoris » (s'il y en a), puis les dossiers, puis « Sans dossier ». Sous le titre : « {n} serveurs rangés dans {m} dossiers. Glissez une carte pour la déplacer. ». « Ajouter un serveur » ouvre l'ajout.
- **F174** — Une carte montre les initiales, le nom, « {n} non lus · @ {m} » (ou « À jour », ou l'état d'un serveur qui n'est pas connecté), la pastille « {n} en vocal » quand un vocal est en cours, et l'étoile. Un clic ouvre le serveur.
- **F175** — L'étoile ajoute un serveur aux favoris ou l'en retire (« Ajouter aux favoris », « Retirer des favoris »). Un favori apparaît dans « Favoris » et reste dans son dossier.
- **F176** — « Nouveau dossier » crée un dossier nommé « Nouveau dossier », ouvert en renommage. Un dossier a un nom (1 à 32 caractères, sur une ligne), une couleur parmi les cinq de F160, et se replie. Son menu propose « Renommer », « Couleur » et « Supprimer le dossier » ; supprimer remet ses serveurs dans « Sans dossier », sans confirmation. Un serveur est dans un dossier au plus.
- **F177** — « Trier » : « Activité » (par défaut : mentions personnelles, puis `@tous`, puis non-lus, puis nom ; serveurs non connectés en dernier), « Nom » ou « Ordre manuel ». Le tri s'applique dans chaque section.
- **F178** — Glisser une carte sur un dossier ou sur « Sans dossier » l'y range ; la glisser sur « Déposez un serveur ici pour créer un dossier » crée un dossier qui la contient. En « Ordre manuel », la déposer sur une autre carte la place juste avant.
- **F179** — Favoris, dossiers (nom, couleur, replié, contenu), tri et ordre manuel sont gardés par le client dans un fichier à côté de `servers.json`, lu avec tolérance. Rien n'est envoyé à un serveur. Un serveur retiré disparaît du rangement ; un serveur ajouté arrive dans « Sans dossier ».

### Dans un serveur, pendant un appel (§ 7)

- **F180** — À gauche, le panneau des salons : « ← Accueil », le serveur (initiales, nom, « {n} en ligne », menu de F65), les salons dans les catégories du serveur avec leurs non-lus et mentions, le nombre de participants de chaque salon vocal, et en bas mon pseudo, mon état et « Réglages ». Le salon vocal où je suis est mis en avant, avec ses participants en dessous (anneau corail sur qui parle, pictogrammes de F139 et F140). Hors appel, micro et casque restent réglables depuis ce panneau.
- **F181** — Au centre, quand le salon affiché est le vocal où je suis : son nom, le nombre de participants, et les avatars en grand. Un anneau corail entoure celui qui parle ; un pictogramme marque un micro ou un casque coupé. Sous le nom de chacun, un seul état : « Parle », « Micro coupé », « Casque coupé », « Coupé par un admin », « Partage son écran », « Vous », sinon « Écoute ». Un clic sur un avatar ouvre la fiche de l'utilisateur, comme aujourd'hui.
- **F182** — En bas, une barre flottante : le volume des voix (0 à 100 %, appliqué par-dessus le volume de chaque utilisateur, gardé d'un lancement à l'autre), le micro, le casque, le partage d'écran et « Quitter ». Micro et casque montrent leur état comme aujourd'hui (F139).
- **F183** — À droite, les membres en ligne : « En ligne · {n} », chacun avec ses initiales, son pseudo et « En vocal · {salon} » s'il y est. Le protocole ne donnant pas les membres hors ligne, ils ne sont pas affichés.
- **F184** — Chat pendant un appel : cliquer sur un salon textuel ouvre son chat sans quitter l'appel, qui se réduit à la barre du bas (F166). Un clic sur le salon vocal ramène la vue d'appel. Le chat du salon vocal lui-même s'ouvre par un bouton de la vue d'appel.
- **F185** — Un partage regardé prend la place des avatars, qui passent en petit au-dessus, avec les commandes de F123 et F154 (volume du partage, plein écran, fenêtre à part, arrêter de regarder). La fenêtre à part et le plein écran ne changent pas.

### Langue (§ 8)

- **F186** — L'onglet « Apparence » propose « Langue » : « Système » (par défaut), « Français » ou « English ». Avec « Système », le client prend le français si la langue du système est le français, l'anglais dans tous les autres cas. Le choix s'applique tout de suite, sans relancer, et il est gardé.
- **F187** — Tout texte de l'interface vient des catalogues de traduction, un par langue. Une clé absente d'une langue empêche la construction, et un test échoue si un texte d'interface est écrit hors des catalogues.
- **F188** — Les erreurs et raisons envoyées par le serveur (codes) et les erreurs du client affichées à l'utilisateur sont traduites par le client. Nombres, pluriels, dates et heures suivent la langue. Les heures déjà affichées gardent leur forme en français (« 27/11/2026 21:40 ») et prennent la forme américaine en anglais (« 11/27/2026 9:40 PM ») ; « 21 h 40 » ne vaut que pour la phrase de la dernière visite (F167).
- **F189** — Le bot, le MCP, `disvoice-cli`, les journaux et l'export de débogage ne sont pas traduits ; les messages du bot dans le chat restent en français.

### Rôles (V1.4)

Aucun droit nouveau.

### Exigences non fonctionnelles V1.4

Celles de la V1.3 ne changent pas. Le serveur et `crates/protocol` ne changent pas. La mémoire du client reste sous 150 Mo et son démarrage sous 2 s, fond et police compris.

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

La V1.2 fait entrer dans le périmètre le push-to-talk, les mentions et le partage d'écran. Restent dehors : webcam, nom de domaine pour l'audio, notifications système, invitations à jeton, mosaïque de partages, casque coupé par le serveur, client Linux.

La V1.3 n'ouvre aucun nouveau domaine. Restent dehors : identité visuelle (V1.4), voix enregistrées à la place des sons, récap basé sur une date de dernière visite, et tout ce qui précède.

La V1.4 fait entrer dans le périmètre l'identité visuelle et la traduction (français, anglais). Restent dehors : un accent ou un grain réglable, d'autres langues, le rangement des serveurs synchronisé, la recherche, les notifications, la liste des membres hors ligne, et tout ce que la feuille de route place après la 1.4.
