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

- **F01** — Pour ajouter un serveur, l'utilisateur saisit : adresse (hôte et port), pseudo, mot de passe serveur si besoin. *Étendue en V1.2.* *Étendue en V1.7.*
- **F02** — Au premier lancement, le client génère une identité locale (paire de clés). Elle identifie l'utilisateur sur chaque serveur, sans e-mail ni compte.
- **F03** — L'utilisateur peut exporter et réimporter son identité (fichier). Sans elle, il perd ses rôles.
- **F04** — Un pseudo est unique sur un serveur. Le serveur refuse un pseudo déjà lié à une autre identité. *Étendue en V1.7.*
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
- **F24** — Volume réglable par utilisateur, local au client. *Étendue en V1.7.*
- **F25** — Indicateur visuel de qui parle.
- **F26** — L'admin règle le débit audio par canal : 32 à 128 kbit/s, 64 par défaut.

### Chat

- **F30** — Messages en texte brut, 2 000 caractères maximum. *Modifiée en V1.5.* *Étendue en V1.6.*
- **F31** — Chaque message affiche auteur, date et heure.
- **F32** — Historique persistant et illimité, chargé par pages de 50 en remontant. *Étendue en V1.5.*
- **F33** — L'auteur modifie ou supprime ses messages. Un message modifié affiche « modifié ». *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.8.*
- **F34** — Un admin supprime n'importe quel message. *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.8.*
- **F35** — Les messages arrivent en temps réel. Compteur de non-lus par canal et par serveur. *Précisée en V1.5.* *Étendue en V1.8.*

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

La V1.1 s'ajoute à la V1. Les choix fonctionnels viennent de `docs/v1.1/spec.md` ; le découpage en tâches est dans [v1.1/historique.md](v1.1/historique.md).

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
- **F59** — Les sons sont générés dans le code (aucun fichier audio), mixés localement et jamais envoyés aux autres. Aucune allocation ni verrou dans les callbacks audio. *Étendue en V1.8.*
- **F60** — Les réglages proposent une case « Sons d'interface » et un volume, conservés d'un lancement à l'autre. Case décochée ou casque coupé : aucun son. *Étendue en V1.7.* *Étendue en V1.8.*

### Page de réglages

- **F61** — Une icône engrenage remplace les boutons du bas à gauche (Réglages audio, Identité, Jeton admin / Administration, Logs). Elle ouvre une page plein écran avec des onglets à gauche : Audio et micro, Identité, Journaux. *Étendue en V1.6.* *Étendue en V1.7.* *Étendue en V1.8.*
- **F62** — L'onglet « Audio et micro » regroupe tous les réglages audio : périphériques, gain, seuil et niveau, bruit, écho, sons d'interface. *Étendue en V1.8.*
- **F63** — L'onglet « Identité » propose l'export et l'import, avec une explication en langage simple : à quoi sert le fichier, ce qu'on perd sans lui, où le garder. *Étendue en V1.7.*
- **F64** — L'onglet « Journaux » affiche les dernières lignes des logs, mises à jour tant qu'il est ouvert, avec un filtre par niveau et les boutons « Copier » et « Ouvrir le fichier ».
- **F65** — Administration et jeton admin passent dans un menu sur le nom du serveur, en haut de la liste des canaux. *Étendue en V1.8.*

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

- **F76** — Le fichier décrit : catégories et canaux (identifiant stable, nom, ordre, type, débit, historique, réservé aux admins), réglages du serveur (nom, nombre maximum d'utilisateurs, débit par défaut), admins (clés publiques) et bannissements (clé publique, définitif ou date de fin). *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.7.* *Étendue en V1.8.*
- **F77** — Un élément qui garde son identifiant et change de nom est renommé, sans perte d'historique. Un élément sans identifiant est créé, et le serveur écrit son identifiant dans le fichier. Un identifiant inconnu ou en double rend le fichier invalide.
- **F78** — Le mot de passe du serveur n'est jamais dans le fichier : il se change dans le client. Pour un serveur neuf, il vient de la variable d'environnement `DISVOICE_INITIAL_PASSWORD`, lue seulement quand la base est vide.
- **F79** — Les réglages réseau (ports, adresses) restent dans le fichier mais ne s'appliquent qu'au redémarrage. Le fichier le dit, et un changement à chaud est signalé dans les logs.
- **F80** — Une modification faite depuis un client réécrit le fichier, sans perdre les commentaires.
- **F81** — Une modification du fichier est appliquée à chaud, sans redémarrage. Les clients connectés voient le changement.
- **F82** — Un fichier invalide est ignoré, avec une erreur claire dans les logs (ligne et raison), et n'est pas écrasé.
- **F83** — Un élément absent du fichier est supprimé. Un canal supprimé perd son historique. *Étendue en V1.6.*
- **F84** — Avant chaque application qui supprime quelque chose, le serveur sauvegarde la base (copie horodatée, les 10 dernières gardées) et l'indique dans les logs. *Étendue en V1.6.*

### MCP d'administration

- **F85** — Nouveau binaire `disvoice-mcp` (stdio), lancé chez l'admin. Il se connecte au serveur par le WebSocket, comme un client. Les droits sont vérifiés par le serveur : avec une identité non admin, chaque outil d'administration est refusé.
- **F86** — `disvoice-mcp init` crée une identité dédiée et affiche sa clé publique, à ajouter aux admins.
- **F87** — Outil « lire la configuration » : rend le même TOML que le fichier.
- **F88** — Outil « plan » : dit en clair ce qui va changer, par exemple « supprime #général et ses 340 messages », sans rien modifier.
- **F89** — Outil « appliquer » : refuse toute suppression sans l'option explicite `allow_deletions`, et refuse si l'état du serveur a changé depuis la lecture.
- **F90** — Outils : lister les connectés, expulser, bannir et débannir. *Étendue en V1.7.* *Étendue en V1.8.*

### Bot LLM administrateur

- **F91** — Nouveau binaire `disvoice-bot`, processus séparé (conteneur optionnel du `docker-compose`, ou lancé chez l'admin), avec sa propre identité, distincte de celle du MCP et déclarée admin. Le serveur lui-même ne contacte toujours aucun service externe.
- **F92** — Le bot ne lit qu'un canal, désigné dans sa configuration, et refuse de travailler si ce canal n'est pas réservé aux admins. Il n'obéit qu'aux utilisateurs que le serveur dit admins.
- **F93** — Le bot a les mêmes outils que le MCP, sur le même moteur.
- **F94** — Avant une suppression, une expulsion ou un bannissement, le bot poste le plan en clair. Il n'agit qu'après la réponse explicite d'un admin dans le canal.
- **F95** — Deux fournisseurs : l'API Anthropic et toute API compatible OpenAI (OpenAI, Mistral, Ollama et autres modèles locaux). Fournisseur, URL et modèle se choisissent dans la configuration du bot. La clé API vient d'une variable d'environnement et n'apparaît jamais dans un fichier ni dans les logs.
- **F96** — Le contexte de conversation est formé des derniers messages du canal, dans la limite d'une taille maximale réglable. *Étendue en V1.6.*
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

La V1.2 s'ajoute à la V1.1. Les choix fonctionnels viennent de `docs/v1.2/spec.md` ; les choix techniques, les prototypes et le découpage en tâches sont dans [v1.2/plan.md](v1.2/plan.md).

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

- **F112** — `@pseudo` dans un message mentionne cet utilisateur. Le serveur résout les mentions, et le client les met en évidence dans le message. *Étendue en V1.7.*
- **F113** — Taper `@` dans la saisie propose les pseudos, filtrés à la frappe. Les flèches choisissent, Entrée ou Tab valide, Échap ferme la liste.
- **F114** — `@tous` mentionne tous ceux qui peuvent lire le canal. Il est réservé aux admins : écrit par un membre, c'est du texte ordinaire. *Étendue en V1.8.*
- **F115** — Un message qui me mentionne est surligné, ajoute une pastille de mention distincte du compteur de non-lus (sur le canal et sur le serveur) et joue un son court, soumis au réglage « Sons d'interface ». *Étendue en V1.7.* *Étendue en V1.8.*
- **F116** — Une mention compte pour un utilisateur hors ligne, qui la retrouve à son retour. Seul un utilisateur qui peut lire le message est mentionné (canal réservé, historique « depuis l'arrivée »). On ne se mentionne pas soi-même. *Étendue en V1.7.* *Étendue en V1.8.*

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

- **F129** — Tout le code propre à un système (capture d'écran, son d'une application, touche globale, lien d'invitation, encodeur et décodeur vidéo) passe par un trait. Sur un système sans implémentation, la fonction est signalée indisponible et le reste du client marche. Le client Linux n'est pas développé en V1.2. *Étendue en V1.8.*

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

Les cibles marquées « prototype » sont vérifiées par les tâches T18 à T22 de [v1.2/plan.md](v1.2/plan.md), qui donnent aussi le repli.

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

La V1.3 s'ajoute à la V1.2 et porte sur l'expérience utilisateur. Les choix fonctionnels, avec les textes exacts de l'interface et le tableau des sons, viennent de `docs/v1.3/spec.md` (le § cité entre parenthèses) ; le découpage en tâches est dans [v1.3/plan.md](v1.3/plan.md), les changements de protocole (version 4) dans [PROTOCOL.md](PROTOCOL.md). Les textes entre guillemets sont à reprendre mot pour mot.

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

- **F134** — Chaque action d'un admin qui me vise s'affiche dans le bandeau rouge, avec le texte du tableau du § 2, quel que soit le serveur affiché : micro coupé ou rétabli, déplacé, sorti du vocal, partage arrêté, expulsé, banni, nommé admin, rôle admin retiré, canal vocal devenu réservé. Devenir admin par son propre jeton n'affiche pas « nommé admin ». Un admin rétrogradé qui quitte un canal réservé ne voit que « retiré le rôle admin ». *Étendue en V1.7.*
- **F135** — Chaque action de F134 joue aussi le son de son événement (tableau du § 3). *Étendue en V1.7.*
- **F136** — Quand je suis dans un canal vocal, ce qui arrive à un autre participant de ce canal joue le son de son événement (tableau du § 3), sans rien afficher : arrivée, départ, déplacé par un admin (arrivée ou départ), micro coupé ou rétabli par un admin, sorti du vocal, expulsé, banni, partage démarré, partage arrêté par un admin. Un son précis remplace le son d'arrivée ou de départ.
- **F137** — Mes bascules de micro et de casque, au clic comme au raccourci, jouent « Micro coupé », « Micro rétabli », « Casque coupé » ou « Casque rétabli ». « Casque coupé » passe en entier avant que le son se coupe.
- **F138** — Chaque événement a son propre son, généré dans le code (F59), distinct de tous les autres. Tous suivent « Sons d'interface » et son volume ; casque coupé, aucun son n'est joué, sauf « Casque coupé » lui-même. *Étendue en V1.7.* *Étendue en V1.8.*

### Micro, casque et volume (§ 4 à § 6)

- **F139** — Les boutons micro et casque du panneau du bas sont des icônes sans texte (jeu Lucide), avec l'infobulle actuelle. Coupé : icône barrée sur fond rouge ; casque coupé : le micro s'affiche aussi barré ; micro coupé par un admin : icône barrée, bouton inactif.
- **F140** — Chaque participant d'un canal vocal montre à droite de son nom : micro barré gris s'il a coupé son micro, casque barré gris s'il a coupé son casque (sans micro barré gris en plus), micro barré rouge s'il est coupé par un admin. Visible de tous ceux qui voient le canal, en direct, et dès l'arrivée dans le canal.
- **F141** — Le volume local d'un utilisateur ne s'affiche plus à côté de son nom. Il reste réglable dans sa fiche. *Étendue en V1.7.*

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
- **F153** — « Serveurs les plus actifs » : 5 cartes au plus, serveurs avec au moins un non-lu, triés par mentions personnelles, puis `@tous`, puis non-lus, puis ordre de la barre. Une carte montre le nom, les non-lus, les mentions personnelles et `@tous`, et « {n} en vocal » s'il y a quelqu'un. Un clic ouvre le serveur sur son canal qui a le plus de mentions personnelles, puis `@tous`, puis de non-lus, puis le premier de la liste. *Étendue en V1.8.*

### Partage regardé et curseurs (§ 11 et § 12)

- **F154** — « Ouvrir dans une fenêtre » met le partage regardé dans une fenêtre normale (« {pseudo} — partage d'écran »), avec la vidéo, le volume du partage, « Plein écran », « Ramener » et « Arrêter de regarder ». La fenêtre principale perd son panneau de partage et montre « Partage de {pseudo} ouvert dans une fenêtre » avec « Ramener ». Fermer la fenêtre ou « Ramener » remet le partage dans le panneau. Un autre partage regardé remplace la vidéo ; ne plus regarder ferme la fenêtre. Taille et position sont gardées d'un lancement à l'autre, et un écran disparu la ramène au centre de l'écran principal.
- **F155** — Correctif : sur chaque curseur à cases, la case cliquée devient la dernière case allumée et la valeur affichée est la sienne (aujourd'hui, un clic sur 100 % du volume du partage donne 90 %).

### Rôles (V1.3)

Aucun droit nouveau. Les droits de la V1.2 s'appliquent ; l'état micro/casque choisi par chacun est visible de tous ceux qui voient le canal, comme sa présence.

### Exigences non fonctionnelles V1.3

Celles de la V1.2 ne changent pas : ports, image Docker, mémoire, latences. Le serveur n'ajoute aucune dépendance.

## Spécifications fonctionnelles V1.4

La V1.4 s'ajoute à la V1.3 et porte sur l'identité visuelle, la navigation et la traduction. Les choix fonctionnels viennent de `docs/v1.4/spec.md` (le § cité entre parenthèses) et de la maquette de `docs/design/v1.4/` ; le découpage en tâches est dans [v1.4/plan.md](v1.4/plan.md). Le serveur, le protocole, l'audio et la vidéo ne changent pas. Les textes entre guillemets sont les textes français, à reprendre mot pour mot ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.4/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.4/decisions.md](v1.4/decisions.md), section « V1.4 — choix du cadrage ».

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
- **F159** — La police est Geist (graisses 400, 500 et 600), embarquée dans le client : rien n'est lu sur le disque ni téléchargé au lancement. Sa licence (OFL) est dans le dépôt, à côté des fichiers, avec une ligne dans le README.
- **F160** — L'accent est corail (`#E2552F`), fixe. Un serveur ou une personne sans image est montré par ses initiales (deux lettres) sur une teinte prise parmi cinq (corail, pervenche, vert, sable, violet), toujours la même pour un même nom. *Étendue en V1.7.* *Étendue en V1.8.*

### Thème (§ 2)

- **F161** — L'onglet « Apparence » propose « Thème » : « Système » (par défaut), « Clair » ou « Sombre ». Le choix s'applique tout de suite, à toutes les fenêtres du client, et il est gardé d'un lancement à l'autre.
- **F162** — Avec « Système », le client suit le thème du système, y compris quand il change pendant que le client est ouvert.

### Icône (§ 3)

- **F163** — Le logo de la maquette (trois barres de son et un point corail) est l'icône de l'application sous macOS (bundle) et sous Windows (exécutable et fenêtre), et le logo affiché dans le client, à côté de « disvoice ».

### Navigation (§ 4)

- **F164** — La barre des serveurs disparaît. Hors d'un serveur, une barre en haut montre le logo, deux onglets, « Accueil » et « Vos serveurs », et le bouton « Réglages ». Le client s'ouvre sur l'accueil. La recherche et les notifications de la maquette n'existent pas. *Étendue en V1.8.*
- **F165** — Ouvrir un serveur (carte, pastille, mention) ne montre que ce serveur, sans la barre du haut. « ← Accueil », en haut du panneau des salons, ramène à l'accueil. Un serveur hors ligne s'ouvre sur son état de connexion, comme aujourd'hui.
- **F166** — Tant qu'on est dans un vocal, la barre d'appel (F182) reste visible en bas de tous les écrans, réglages exclus. Hors de la vue d'appel, elle nomme le salon et le serveur, et un clic sur ce nom ramène à la vue d'appel.

### Accueil (§ 5)

- **F167** — L'accueil s'ouvre sur « Bon retour, {pseudo}. » suivi, en second ton, de « Voici ce qui vous attend. », et au-dessus « Depuis votre dernier passage · {jour}, {heure} ». Le jour est « aujourd'hui », « hier », le nom du jour dans les sept derniers jours, sinon la date. Le client garde la date de la dernière visite pour lui, dans son dossier, uniquement pour cette phrase ; au tout premier lancement la ligne n'apparaît pas. Le pseudo est celui du premier serveur de la liste ; sans serveur, le titre est « Bienvenue. ».
- **F168** — Une bande de chiffres, sur les serveurs connectés et en direct : « messages non lus », « mentions de votre nom », « mentions @tous », « serveurs actifs », « personnes en vocal ». Les mentions de votre nom sont en corail quand il y en a. *Étendue en V1.8.*
- **F169** — « Vos serveurs » : les cartes de F153 (5 au plus, même tri, même canal ouvert au clic). Une carte montre les initiales, le nom, « {n} en ligne », « {n} non lus », la pastille « @ {n} » des mentions (personnelles et `@tous` ensemble) et, si un vocal est en cours, le salon le plus peuplé avec « {salon} · {n} en vocal » et « Rejoindre », qui ouvre le serveur et rejoint ce salon. « Tout voir et ranger » ouvre l'onglet « Vos serveurs » ; « Ajouter un serveur » ouvre l'ajout. L'aperçu du dernier message et le nombre total de membres de la maquette n'existent pas. *Étendue en V1.7.* *Étendue en V1.8.*
- **F170** — « On parle de vous » : une entrée par salon qui a des mentions non lues, avec « {serveur} · #{salon} » et le nombre de mentions. Si le dernier message qui me mentionne a été reçu depuis le lancement, l'entrée montre aussi son auteur, son heure et son texte (deux lignes au plus). Tri : mentions personnelles, puis `@tous`, puis ordre de `servers.json`. Trois entrées, puis « Voir les {n} autres mentions », qui déplie le reste. Un clic ouvre le salon. Sans mention, la colonne n'apparaît pas. *Étendue en V1.8.*
- **F171** — Accueil calme : sans aucune mention non lue et avec 10 non-lus au plus sur l'ensemble des serveurs connectés, l'accueil devient « Tout est calme, {pseudo}. », suivi en second ton de « {n} salons parlent en ce moment. » (ou « Un salon parle en ce moment. », « Personne ne parle en ce moment. »), puis « {n} messages non lus, aucune mention. » ou « Tout est lu. ». « En direct » montre une grande carte par salon vocal occupé (les plus peuplés d'abord) : salon, serveur, quatre avatars au plus avec l'anneau corail sur qui parle, les noms (« Rom, Shadow, Kita et 2 autres »), « Rejoindre l'appel » (« Revenir à l'appel » si j'y suis) et « Ouvrir le serveur ». Les autres serveurs sont réduits à une pastille (initiales, nom, non-lus), sous « Ailleurs, tout est à jour », avec « Voir tous vos serveurs ». La durée du vocal de la maquette n'existe pas. *Étendue en V1.8.*
- **F172** — Sans serveur, l'accueil montre l'invitation à en ajouter un (F150), dans le nouveau style.

### Vos serveurs (§ 6)

- **F173** — L'onglet « Vos serveurs » montre tous les serveurs ajoutés, connectés ou non : en haut « Favoris » (s'il y en a), puis les dossiers, puis « Sans dossier ». Sous le titre : « {n} serveurs rangés dans {m} dossiers. Glissez une carte pour la déplacer. ». « Ajouter un serveur » ouvre l'ajout.
- **F174** — Une carte montre les initiales, le nom, « {n} non lus · @ {m} » (ou « À jour », ou l'état d'un serveur qui n'est pas connecté), la pastille « {n} en vocal » quand un vocal est en cours, et l'étoile. Un clic ouvre le serveur. *Étendue en V1.8.*
- **F175** — L'étoile ajoute un serveur aux favoris ou l'en retire (« Ajouter aux favoris », « Retirer des favoris »). Un favori apparaît dans « Favoris » et reste dans son dossier.
- **F176** — « Nouveau dossier » crée un dossier nommé « Nouveau dossier », ouvert en renommage. Un dossier a un nom (1 à 32 caractères, sur une ligne), une couleur parmi les cinq de F160, et se replie. Son menu propose « Renommer », « Couleur » et « Supprimer le dossier » ; supprimer remet ses serveurs dans « Sans dossier », sans confirmation. Un serveur est dans un dossier au plus.
- **F177** — « Trier » : « Activité » (par défaut : mentions personnelles, puis `@tous`, puis non-lus, puis nom ; serveurs non connectés en dernier), « Nom » ou « Ordre manuel ». Le tri s'applique dans chaque section. *Étendue en V1.8.*
- **F178** — Glisser une carte sur un dossier ou sur « Sans dossier » l'y range ; la glisser sur « Déposez un serveur ici pour créer un dossier » crée un dossier qui la contient. En « Ordre manuel », la déposer sur une autre carte la place juste avant.
- **F179** — Favoris, dossiers (nom, couleur, replié, contenu), tri et ordre manuel sont gardés par le client dans un fichier à côté de `servers.json`, lu avec tolérance. Rien n'est envoyé à un serveur. Un serveur retiré disparaît du rangement ; un serveur ajouté arrive dans « Sans dossier ».

### Dans un serveur, pendant un appel (§ 7)

- **F180** — À gauche, le panneau des salons : « ← Accueil », le serveur (initiales, nom, « {n} en ligne », menu de F65), les salons dans les catégories du serveur avec leurs non-lus et mentions, le nombre de participants de chaque salon vocal, et en bas mon pseudo, mon état et « Réglages ». Le salon vocal où je suis est mis en avant, avec ses participants en dessous (anneau corail sur qui parle, pictogrammes de F139 et F140). Hors appel, micro et casque restent réglables depuis ce panneau. *Étendue en V1.8.*
- **F181** — Au centre, quand le salon affiché est le vocal où je suis : son nom, le nombre de participants, et les avatars en grand. Un anneau corail entoure celui qui parle ; un pictogramme marque un micro ou un casque coupé. Sous le nom de chacun, un seul état : « Parle », « Micro coupé », « Casque coupé », « Coupé par un admin », « Partage son écran », « Vous », sinon « Écoute ». Un clic sur un avatar ouvre la fiche de l'utilisateur, comme aujourd'hui.
- **F182** — En bas, une barre flottante : le volume des voix (0 à 100 %, appliqué par-dessus le volume de chaque utilisateur, gardé d'un lancement à l'autre), le micro, le casque, le partage d'écran et « Quitter ». Micro et casque montrent leur état comme aujourd'hui (F139).
- **F183** — À droite, les membres en ligne : « En ligne · {n} », chacun avec ses initiales, son pseudo et « En vocal · {salon} » s'il y est. Le protocole ne donnant pas les membres hors ligne, ils ne sont pas affichés. *Étendue en V1.7.*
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

## Spécifications fonctionnelles V1.5

La V1.5 s'ajoute à la V1.4 et porte sur le chat texte : mise en forme, liens, emojis et réactions, réponses, messages épinglés, recherche. Les choix fonctionnels viennent de `docs/v1.5/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](PLAN.md), les changements de protocole (version 5) dans [PROTOCOL.md](PROTOCOL.md). L'audio, la vidéo et le partage d'écran ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.5/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.5/decisions.md](v1.5/decisions.md), section « V1.5 — choix du cadrage ».

### Exigences modifiées

- **F30 (modifiée)** — Un message n'est plus affiché en texte brut : son texte porte une mise en forme (F190 à F194). La limite reste de 2 000 caractères, signes de mise en forme compris. Le serveur garde et envoie le texte tel qu'il a été écrit.
- **F32 (étendue)** — L'historique se charge aussi autour d'un message donné, et en redescendant (F214). Une page porte 50 messages au plus, et moins si elle ne tiendrait pas dans une trame.
- **F33, F34 (étendues)** — Supprimer un message supprime ses réactions (F207) et son épingle (F219), le retire des résultats de recherche (F224), et ses réponses affichent « Message supprimé » (F213).
- **F76 (étendue)** — Le fichier de configuration décrit aussi la mise en forme de chaque canal (F199).
- **F112, F114 (modifiées)** — `@pseudo` et `@tous` écrits dans du code ne mentionnent personne (F198).
- **F35 (précisée)** — Un message qui arrive pendant que le fil est remonté ou placé sur un message ancien (F214) reste non lu jusqu'à ce que le fil revienne en bas.
- **F115, F152 (étendues)** — Une réponse à l'un de mes messages me prévient comme une mention, et le serveur la compte à part (F215, F216).
- **F164 (modifiée)** — La recherche existe, dans un serveur (F220). Les notifications restent absentes.
- **F153, F168, F169, F170, F171, F174, F177, F180 (étendues)** — Partout où le client compte, affiche ou trie par mentions personnelles (accueil, accueil calme ou non, cartes, « On parle de vous », tri « Activité », panneau des salons), les réponses à mes messages comptent avec elles, si la case de F216 est cochée. Le texte montré par « On parle de vous » est un extrait au sens de F193, sur deux lignes au plus.
- **F183 (modifiée)** — La colonne de droite montre les membres, ou la liste des épinglés (F218), ou les résultats de recherche (F222), un seul à la fois.

### Mise en forme (§ 1)

- **F190** — Mise en forme dans une ligne : `**gras**`, `*italique*`, `~~barré~~`, `` `code` `` et `||spoiler||`. Gras, italique, barré et spoiler se combinent et s'emboîtent. Un signe ouvrant est suivi d'un caractère qui n'est pas un blanc, un signe fermant est précédé d'un caractère qui n'est pas un blanc (`2 * 3 * 4` reste tel quel). Une mise en forme ne traverse pas un saut de ligne.
- **F191** — Mise en forme par blocs : un bloc de code entre deux lignes ` ``` ` ; une citation, faite des lignes qui commencent par `> ` ; une liste à puces (`- `) ; une liste numérotée (`1. `, `2. `…, affichée avec les numéros écrits). Des lignes voisines du même genre forment un seul bloc. Citations et listes portent la mise en forme de F190 ; les blocs ne s'emboîtent pas.
- **F192** — Le code, en ligne ou en bloc, est affiché tel quel, dans une police à chasse fixe, sur un fond distinct, sans couleurs : ni mise en forme, ni lien, ni mention n'y sont actifs. Un mot collé aux ` ``` ` d'ouverture (nom de langage) n'est pas affiché.
- **F193** — Un spoiler est masqué jusqu'à ce que je clique dessus. Le clic révèle ce spoiler-là, chez moi seulement ; il le reste jusqu'à ce que je change de canal, que le message soit modifié ou que le réglage du canal change (F199). Un lien dans un spoiler masqué ne s'ouvre pas : le premier clic révèle. Un extrait (message cité, liste des épinglés, résultat de recherche, « On parle de vous ») est le début du texte sans ses signes de mise en forme ni le mot de langage, les sauts de ligne remplacés par des espaces, coupé à la place disponible ; rien n'y est cliquable, les mentions y sont du texte ordinaire, et un spoiler y reste masqué sans pouvoir être révélé. *Étendue en V1.6.*
- **F194** — Aucun texte n'est refusé pour sa mise en forme : un signe sans son pendant (`**gras`, ` ``` ` jamais refermé) s'affiche comme du texte ordinaire. L'analyse est une fonction pure, la même pour tous les clients.
- **F195** — Au-dessus de la saisie, une barre d'outils : « Gras », « Italique », « Barré », « Code », « Citation », « Liste », « Spoiler ». Avec un texte sélectionné, « Gras », « Italique », « Barré » et « Spoiler » entourent la sélection de leurs signes, ligne par ligne si elle en couvre plusieurs, les blancs du début et de la fin laissés hors des signes ; « Code » fait de même sur une ligne, et entoure d'un bloc de code une sélection de plusieurs lignes ; « Citation » et « Liste » posent leur signe au début de chaque ligne touchée. Sans sélection, un bouton insère ses signes et place le curseur dedans. Un second clic enlève : pour une sélection dont les signes sont juste à l'intérieur ou juste autour (au début de chaque ligne touchée pour « Citation » et « Liste »), et, sans sélection, pour un curseur placé entre une paire vide de ces signes. Une sélection mise en forme en partie seulement en reçoit de nouveaux. Un bouton qui ferait dépasser 2 000 caractères ne fait rien. La barre sert aussi pendant la modification d'un message (F33).
- **F196** — Raccourcis dans la saisie : Ctrl+B (⌘B sous macOS) pour le gras, Ctrl+I (⌘I) pour l'italique. Ils font ce que font les boutons.
- **F197** — La saisie accepte plusieurs lignes : Maj+Entrée insère un retour à la ligne, Entrée envoie. Un texte collé garde ses retours à la ligne ; ceux de Windows (`\r\n`, `\r`) deviennent `\n` et les autres caractères de contrôle, tabulation exceptée, sont retirés à l'insertion dans le brouillon. La saisie grandit avec le texte jusqu'à 8 lignes, puis défile.
- **F198** — `@pseudo` et `@tous` écrits dans du code (en ligne ou en bloc) ne mentionnent personne : ni mise en évidence, ni pastille, ni son. La règle ne dépend que du texte du message, pas du réglage du canal (F199).
- **F199** — Chaque canal, texte ou vocal, a un réglage « Mise en forme : activée / désactivée », activée par défaut, pour les nouveaux canaux comme pour les canaux existants. Un admin le change dans le client et dans le fichier de configuration ; un membre est refusé. Le changement s'applique à chaud chez tous ceux qui voient le canal.
- **F200** — Mise en forme désactivée : la barre d'outils disparaît, les raccourcis de F196 ne font rien, et tous les messages du canal, anciens compris, s'affichent en texte brut, signes compris. Leurs extraits (F193) aussi : il n'y a alors ni signe retiré ni spoiler masqué. Les liens (dans tout le texte, puisqu'il n'y a plus de code), les emojis, les réactions, les mentions (toujours selon F198), les réponses, les épingles et la recherche restent actifs. Réactivée, tous les messages retrouvent leur mise en forme, sans rechargement. *Étendue en V1.6.*

### Liens (§ 2)

- **F201** — Une adresse qui commence par `http://` ou `https://` est cliquable et s'ouvre dans le navigateur du système. Elle va jusqu'au premier blanc ; n'en font pas partie, en fin d'adresse, la ponctuation (`.`, `,`, `;`, `:`, `!`, `?`, une parenthèse fermante sans son ouvrante) et les signes de mise en forme (`*`, `~`, `|`, `` ` ``), que la mise en forme du canal soit activée ou non. Toute autre adresse (`disvoice://`, `www.` seul, `mailto:`) reste du texte.
- **F202** — Le texte affiché d'un lien est exactement l'adresse ouverte : `[texte](adresse)` s'affiche tel quel, et seule l'adresse y est cliquable. Aucun aperçu n'est chargé ; le client ne contacte jamais l'adresse.

### Emojis et réactions (§ 3)

- **F203** — Un bouton emoji dans la saisie ouvre un sélecteur : la grille des emojis et un champ de recherche par nom. Un clic insère l'emoji à la place du curseur. Échap ou un clic à côté ferme le sélecteur. *Étendue en V1.6.*
- **F204** — Taper `:`, en début de texte ou après un blanc et hors du code, suivi de deux caractères ou plus, propose les emojis dont le nom correspond, comme la liste des pseudos de F113 : les flèches choisissent, Entrée ou Tab valide, Échap ferme. L'emoji choisi remplace ce qui a été tapé. Un message contient l'emoji lui-même, jamais son nom.
- **F205** — Le jeu d'emojis est le jeu Unicode standard, le même pour tous, avec pour noms les noms courts de GitHub (`:smile:`, `:thumbsup:`), en français comme en anglais. Pas d'emoji personnalisé.
- **F206** — Sur un message, l'action « Réagir » ouvre le même sélecteur ; l'emoji choisi devient ma réaction. Les réactions s'affichent sous le message en pastilles, une par emoji, avec le nombre de personnes. Une pastille nouvelle se place après les autres. Une pastille où j'ai réagi est mise en avant.
- **F207** — Un clic sur une pastille ajoute ma réaction ou la retire. Une personne réagit une fois au plus par emoji. Une pastille sans plus personne disparaît. Réagir demande de pouvoir lire le message ; les réactions sont vues en direct par ceux qui peuvent le lire. Une réaction n'est ni un non-lu ni une mention. Supprimer un message supprime ses réactions.
- **F208** — Survoler une pastille montre qui a réagi : les pseudos, 50 au plus, puis « et {n} autres ».
- **F209** — Un message porte 5 emojis différents au plus, vérifié par le serveur ; deux teintes de peau d'un même emoji sont deux emojis différents. À 5, le sélecteur ouvert par « Réagir » dit « Ce message a déjà 5 réactions différentes. » à la place de la grille, y compris s'il était déjà ouvert quand le cinquième est arrivé, et il retrouve la grille si une pastille disparaît ; cliquer une pastille existante reste possible. Un choix que le serveur refuse pour cette limite affiche le même texte.
- **F210** — Un admin retire n'importe quelle réaction : l'action « Retirer » d'une pastille l'enlève pour tout le monde. Un membre ne retire que la sienne.

### Répondre à un message (§ 4)

- **F211** — L'action « Répondre » d'un message affiche au-dessus de la saisie la bande « Réponse à {pseudo} », avec un bouton pour l'annuler (Échap aussi). Le message envoyé ensuite est une réponse à ce message, dans le même canal ; la bande est propre au canal et disparaît quand on en change. Si le message visé est supprimé avant l'envoi, la bande disparaît et le brouillon reste. Si le serveur refuse l'envoi parce que le message visé n'existe plus, le texte revient dans la saisie, sans la bande. Modifier une réponse ne change pas le message auquel elle répond.
- **F212** — Dans le fil, une réponse montre au-dessus d'elle le message cité, sur une ligne : son auteur et le début de son texte (F193). Si le message cité est modifié, la ligne suit.
- **F213** — Si le message cité est supprimé, la ligne dit « Message supprimé », en direct comme au rechargement, et ne se clique pas. Il en va de même pour un lecteur qui ne peut pas lire le message cité (antérieur à son arrivée, F55) : son texte et son auteur ne lui sont jamais envoyés.
- **F214** — Cliquer sur le message cité saute à ce message, même ancien : le fil se place dessus et le met en évidence. Si le message n'était pas chargé, le fil montre les messages qui l'entourent, et l'historique se charge dans les deux sens. Un bouton « Revenir aux derniers messages » ramène au bas du fil ; il s'affiche tant que le fil n'y est pas, après un saut comme après un défilement à la main. Tant que le fil n'est pas en bas, un message qui arrive ne le déplace pas et reste non lu. Envoyer un message ramène au bas du fil. Un canal qu'on rouvre s'affiche toujours sur ses derniers messages, sans mise en évidence. Les épinglés (F218) et la recherche (F222) sautent de la même façon.
- **F215** — L'auteur du message cité est prévenu comme pour une mention (F115, F116) : réponse surlignée, pastille de mention sur le canal et le serveur, son, y compris s'il était hors ligne. Il n'est prévenu que s'il peut lire la réponse, et tant que le message cité existe : une réponse à un message supprimé ne prévient plus. On ne se prévient pas soi-même. Le serveur compte à part les non-lus qui répondent à un de mes messages sans me mentionner. *Étendue en V1.8.*
- **F216** — L'onglet « Apparence » des réglages a une case « Me prévenir quand on répond à mes messages », cochée par défaut, gardée d'un lancement à l'autre. Décochée, une réponse n'est ni surlignée, ni comptée dans les pastilles et sur l'accueil, ni annoncée par un son ; une réponse qui me mentionne aussi reste une mention. *Étendue en V1.8.*

### Messages épinglés (§ 5)

- **F217** — Un admin épingle et désépingle un message par les actions « Épingler » et « Désépingler ». Un canal porte 50 messages épinglés au plus, vérifié par le serveur : au-delà, l'action est refusée avec « Ce canal a déjà 50 messages épinglés. ». Un membre est refusé. *Étendue en V1.8.*
- **F218** — Un bouton dans l'en-tête du canal ouvre la liste de ses messages épinglés, visible de tous ceux qui lisent le canal : auteur, date et début du texte (F193), le message le plus récent en premier. Cliquer sur l'un saute à son message (F214). Sans épinglé : « Aucun message épinglé. ». Le même bouton, ou un changement de canal, ferme la liste et rend la colonne aux membres. Un lecteur n'y voit pas un message qu'il ne peut pas lire (F55). *Étendue en V1.8.*
- **F219** — Un message épinglé porte une marque dans le fil. Quand un admin épingle, une ligne discrète, « Un message a été épinglé. », s'affiche dans le fil de ceux qui ont le canal ouvert ; elle n'est pas gardée dans l'historique et ne compte pas comme non-lu. Supprimer un message épinglé retire son épingle.

### Recherche (§ 6)

- **F220 (modifiée le 10/12/2026)** — La barre de titre de la fenêtre porte une barre de recherche, centrée, avec l'invite « Rechercher dans {serveur} », tant qu'un serveur est ouvert ; elle est absente de l'accueil. Entrée lance la recherche, et ses résultats s'affichent dans la colonne de droite (F222). En haut des résultats, le choix « Ce canal » (par défaut) ou « Tout le serveur » ; en changer relance tout de suite la recherche affichée avec la nouvelle portée. « Fermer » ou Échap ferment la recherche et vident la barre. « Tout le serveur » cherche dans le serveur ouvert, pas dans les autres. *Étendue en V1.8.*
- **F221** — La recherche ignore la casse et les accents (« ete » trouve « Été »). Les mots sont des suites de lettres et de chiffres : signes de mise en forme, ponctuation et emojis ne se cherchent pas. Les mots cherchés d'un seul caractère sont ignorés ; il en faut au moins un de deux caractères ou plus, sinon « Tapez au moins deux caractères. ». Un message est trouvé s'il contient tous les mots cherchés, dans n'importe quel ordre ; un mot cherché correspond au début d'un mot du message (« épingl » trouve « épinglé », « chat » ne trouve pas « achat »). Une recherche fait 100 caractères au plus. *Étendue en V1.6.*
- **F222** — Les résultats s'affichent dans la colonne de droite, à la place des membres, du plus récent au plus ancien, par pages de 25 (« Voir plus de résultats »). Chacun donne l'auteur, la date, le canal et un extrait du message (F193) où les mots cherchés sont en évidence ; un mot trouvé dans un spoiler masqué n'est pas mis en évidence. Cliquer saute au message (F214), en ouvrant son canal s'il le faut. Dans un résultat, l'extrait commence peu avant le premier mot trouvé visible ; si, dans un canal dont la mise en forme est activée, les mots ne sont trouvés que dans un spoiler ou dans le mot de langage d'un bloc, l'extrait part du début du texte, sans rien en évidence. Sans résultat : « Aucun résultat. ». Les résultats restent affichés quand on change de canal ; « Ce canal » vaut alors, pour la recherche suivante, le canal affiché. Fermer la recherche rend la colonne aux membres.
- **F223** — Le serveur ne rend jamais un message que le demandeur ne peut pas lire : canal réservé aux admins pour un membre, message antérieur à son arrivée dans un canal « depuis l'arrivée », chat d'un canal réservé où il n'est qu'invité au vocal. La règle vaut pour chaque page. *Étendue en V1.8.*
- **F224** — Un message supprimé disparaît des résultats, y compris de ceux déjà affichés. Un message modifié se trouve par son nouveau texte et plus par l'ancien ; un résultat affiché dont le message est modifié montre le nouveau texte, ou disparaît s'il ne correspond plus. Si un résultat affiché n'est plus lisible au moment du clic (supprimé entre-temps, canal devenu réservé), le client ne saute pas, affiche « Ce message n'est plus disponible. » et retire le résultat. Les résultats d'un canal que je ne vois plus sont retirés dès que je le perds, et ceux d'un canal dont le réglage d'historique change (F53) aussi ; la liste des épinglés ouverte sur ce canal est alors redemandée.

### Retours de la séance du 10/12/2026

Corrections demandées par Bastien après les premiers essais de la V1.5 (version `0.5.0-beta.2`). F220 est modifiée, plus haut.

- **F225** — Tous les champs de saisie (zone d'écriture, recherche, formulaires) se comportent comme un champ texte du système :
  - par mot : ⌥← et ⌥→ déplacent le curseur (Ctrl+← et Ctrl+→ sous Windows), avec Maj ils sélectionnent ; ⌥⌫ efface le mot précédent et ⌥Suppr le mot suivant (Ctrl+Retour arrière, Ctrl+Suppr) ;
  - par ligne et par texte, sous macOS : ⌘← et ⌘→ vont au début et à la fin de la ligne, ⌘↑ et ⌘↓ au début et à la fin du texte, avec Maj ils sélectionnent ; ⌘⌫ efface jusqu'au début de la ligne. Sous Windows : Début et Fin pour la ligne, Ctrl+Début et Ctrl+Fin pour le texte ;
  - Maj+Début et Maj+Fin sélectionnent jusqu'au début et à la fin de la ligne ;
  - annuler et rétablir : ⌘Z et ⇧⌘Z (Ctrl+Z et Ctrl+Y sous Windows). L'historique est propre à chaque champ ; une frappe continue s'annule d'un seul coup ; il se vide quand le champ est vidé par l'application (message envoyé, formulaire fermé) ;
  - un double-clic sélectionne le mot, un triple-clic la ligne.

  Dans un champ masqué (mot de passe), le champ entier compte pour un seul mot.
- **F226** — Les actions d'un message ne sont plus des liens texte. Au survol, une barre d'icônes flotte en haut à droite du message, par-dessus son coin, sans déplacer le texte : « Réagir », « Répondre », « Modifier », puis « … » ; chaque icône a son infobulle. Un clic droit sur le message, ou « … », ouvre un menu de toutes les actions permises, icône et texte : « Réagir », « Répondre », « Modifier », « Épingler » ou « Désépingler », « Copier le texte », puis « Supprimer » à part, en rouge. Le menu se ferme par un choix, un clic à côté ou Échap. Les droits ne changent pas (F33, F34, F206, F211, F217) : une action interdite n'apparaît ni dans la barre ni dans le menu.
- **F227** — « Copier le texte » copie dans le presse-papiers le texte du message tel qu'il a été écrit, signes de mise en forme compris. Tout lecteur du message a cette action.
- **F228** — La fenêtre principale n'a plus de barre de titre native : sa rangée du haut, dessinée par le client, en tient lieu sur tous les écrans. On déplace la fenêtre en la glissant, un double-clic l'agrandit. Les boutons de la fenêtre s'y fondent : ceux du système à gauche sous macOS ; réduire, agrandir et fermer à droite sous Windows. Dans un serveur, cette rangée porte la barre de recherche (F220). Les fenêtres du partage d'écran gardent leur barre native.

### Rôles (ajouts V1.5)

| Action | Membre | Admin |
| --- | --- | --- |
| Mettre en forme, poster un lien, un emoji | Oui | Oui |
| Réagir à un message, retirer sa réaction | Oui | Oui |
| Retirer la réaction d'un autre | Non | Oui |
| Répondre à un message | Oui | Oui |
| Voir les messages épinglés | Oui | Oui |
| Épingler et désépingler | Non | Oui |
| Chercher dans ce qu'on peut lire | Oui | Oui |
| Régler la mise en forme d'un canal | Non | Oui |

### Choix techniques V1.5

| Brique | Choix V1.5 |
| --- | --- |
| Mise en forme | Analyseur maison, fonction pure d'un nouveau crate `crates/text`, partagé par le serveur et le client |
| Stockage des messages | Inchangé : le texte tel qu'écrit ; la mise en forme n'est qu'un affichage |
| Emojis | Table Unicode et noms courts GitHub de la crate `emojis`, dans `crates/protocol` |
| Recherche | Index plein texte FTS5 de SQLite (sous réserve du prototype T57), sur les mots pliés par `crates/text` |
| Police du code | Geist Mono, embarquée comme Geist (sous réserve du prototype T56) |

### Exigences non fonctionnelles V1.5

Celles de la V1.4 ne changent pas : ports, image Docker, mémoire du serveur et du client, latences, démarrage. Sa phrase « le serveur et `crates/protocol` ne changent pas » ne vaut plus, ni celle de la V1.3 « le serveur n'ajoute aucune dépendance » : la V1.5 change le serveur et le protocole, et ajoute au serveur les deux dépendances notées dans [v1.5/decisions.md](v1.5/decisions.md). Les cibles marquées « prototype » sont vérifiées par T56 et T57 de [PLAN.md](PLAN.md), qui donnent aussi le repli.

| Exigence | Cible V1.5 |
| --- | --- |
| Une page de résultats de recherche, base d'un million de messages | p95 < 100 ms (prototype) |
| Envoi d'un message pendant 10 recherches par seconde | p95 < 50 ms (prototype) |
| Base alourdie par l'index de recherche | < 50 % (prototype) |
| Fil de 300 messages mis en forme, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Frappe dans la saisie, brouillon de 2 000 caractères | frappe → dessin p95 < 16,7 ms (prototype) |
| Fenêtre au repos | rien ne se redessine, spoilers et sélecteur d'emojis compris |
| Image Docker du serveur, avec les deux dépendances ajoutées | inchangée : < 50 Mo (mesurée par T60, quand le serveur a les deux, puis par T70) |
| Une trame d'historique, d'épinglés ou de résultats | tient dans 64 Kio, quels que soient les messages |

## Spécifications fonctionnelles V1.6

La V1.6 s'ajoute à la V1.5 et porte sur les fichiers et le stockage : images, pièces jointes, banque de GIF du serveur, vue et nettoyage du stockage, rétention, quotas. Les choix fonctionnels viennent de `docs/v1.6/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [v1.6/plan.md](v1.6/plan.md), les changements de protocole (version 6) dans [PROTOCOL.md](PROTOCOL.md). L'audio, la vidéo et le partage d'écran ne changent pas, à part les trois retours RS5 à RS7 (F263 à F265). Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.6/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.6/decisions.md](v1.6/decisions.md), section « V1.6 — choix du cadrage ».

Avant toute autre tâche, le code est traduit en anglais (§ 0, tâche T74) : aucune exigence F, le comportement ne change pas.

### Exigences modifiées

- **F30 (étendue)** — Un message porte du texte, des fichiers, ou les deux : 5 fichiers au plus (F234), et un message sans fichier garde au moins un caractère de texte. La limite de 2 000 caractères ne change pas.
- **F33, F34 (étendues)** — En modifiant son message, l'auteur peut en retirer des fichiers (F238). Supprimer un message efface ses fichiers du disque tout de suite.
- **F76 (étendue)** — Le fichier de configuration décrit aussi, pour chaque canal, le droit d'envoyer des fichiers (F236) et la rétention (F258), et pour le serveur les quotas (F259) et l'état de la banque de GIF (F252).
- **F83, F84 (étendues)** — Un canal supprimé perd aussi ses fichiers. La sauvegarde de F84 copie la base, pas les fichiers.
- **F87 à F90, F93 (étendues)** — Le MCP et le bot gagnent les outils de stockage et de nettoyage (F262).
- **F96 (étendue)** — Dans le contexte du bot, un fichier joint se lit par son nom (F261).
- **F193 (étendue)** — L'extrait d'un message sans texte est le nom de son premier fichier.
- **F200 (étendue)** — Un canal sans mise en forme affiche quand même ses images et ses fichiers (F246).
- **F203 (étendue)** — Le sélecteur d'emojis de la saisie a un second onglet, « GIF » (F250).
- **F221 (étendue)** — Le nom d'un fichier se cherche comme un mot du message (F245).
- **F61 (étendue)** — Les réglages du client ont le dossier de téléchargement (F243).

### Transport et stockage (§ 1)

- **F229** — Les fichiers circulent en HTTPS sur le port TCP du serveur, celui du WebSocket, avec le même certificat épinglé. Aucun port n'est ajouté : 1 TCP et 1 UDP.
- **F230** — Chaque requête de fichier porte un jeton donné par le serveur à la session WebSocket, et qui meurt avec elle. Sans jeton valide, rien n'est servi ni reçu. Le jeton ne figure jamais dans une adresse : aucun lien vers un fichier ne fonctionne hors du client.
- **F231** — Le serveur garde les fichiers sur le disque, dans son dossier de données, et leurs informations (nom, taille, message, auteur) dans SQLite. Il ne décode jamais une image et ne contacte aucun site extérieur.
- **F232** — Un fichier suit les droits de son message : on ne télécharge, miniature comprise, que le fichier d'un message qu'on peut lire au moment de la demande (canal réservé aux admins, historique « depuis l'arrivée », invité au vocal d'un canal réservé). Un fichier illisible et un fichier inconnu reçoivent la même réponse.
- **F233** — Le serveur vérifie tout envoi : droit d'envoyer dans le canal (F236), taille (F234), nombre de fichiers, quotas (F259), avant de recevoir le premier octet, puis pendant la réception (un envoi plus long qu'annoncé est coupé). Un fichier reçu qui n'est joint à aucun message dans les 10 minutes, ou dont la session se ferme, est effacé. *Étendue en V1.7.*

### Envoyer un fichier (§ 2)

- **F234** — Tout type de fichier est accepté. Un message porte 5 fichiers au plus, avec ou sans texte. Un fichier pèse 10 Mo au plus par défaut, limite réglable par un admin (F259). Au-delà : « Fichier trop volumineux (maximum {taille}). » et « 5 fichiers au plus par message. », sans rien envoyer. Un fichier vide est refusé.
- **F235** — Trois façons de joindre : le bouton « Joindre » de la saisie, qui ouvre le sélecteur de fichiers du système (plusieurs fichiers à la fois) ; le glisser-déposer sur la fenêtre du chat ; le collage (Ctrl+V, ⌘V) d'une image copiée. Un fichier copié ne se colle pas : il passe par « Joindre » ou le glisser-déposer. Les fichiers joints s'affichent au-dessus de la saisie, chacun avec son nom, sa taille et un bouton pour le retirer ; une image y montre sa miniature. Ils sont propres au canal, comme le brouillon. Depuis F266, « Joindre » est le bouton « + » de la saisie.
- **F236** — Chaque canal, texte ou vocal, a un réglage « Fichiers : tout le monde / admins / personne », « tout le monde » par défaut, pour les nouveaux canaux comme pour les canaux existants. Un admin le change dans le client et dans le fichier de configuration ; un membre est refusé. Le changement s'applique à chaud. Là où je ne peux pas envoyer, le bouton « Joindre » et l'onglet « GIF » sont absents, et un dépôt de fichiers ou le collage d'une image affiche « Ce canal n'accepte pas les fichiers. » (le collage d'un fichier copié est retiré de la V1.6, tranché par Bastien le 11/12/2026 : voir F235). Le serveur refuse de toute façon. *Étendue en V1.8.*
- **F237** — Entrée envoie le message : les fichiers partent d'abord, avec une barre de progression par fichier, puis le message. « Annuler » arrête l'envoi ; le texte et les fichiers reviennent alors dans la saisie. Un envoi qui échoue (réseau, refus du serveur) les y laisse aussi, avec la raison. Pendant l'envoi, la saisie du canal reste utilisable pour le message suivant.
- **F238** — En modifiant son message, on peut retirer un fichier joint, pas en ajouter. Un fichier retiré est effacé du disque tout de suite. Retirer le dernier fichier d'un message sans texte est refusé : il faut écrire un texte ou supprimer le message.
- **F239** — PNG, JPEG, WebP et GIF sont des images, reconnues par le début du fichier, pas par son extension. Avant l'envoi d'un PNG, d'un JPEG ou d'un WebP, le client applique l'orientation de la photo, retire les métadonnées (EXIF, position GPS), réduit l'image à 2 560 px sur son côté le plus long si elle est plus grande, et fabrique la miniature (F240). Un GIF part tel quel, avec une miniature fixe de sa première image. Une image que le client n'arrive pas à lire part comme un fichier ordinaire.

### Afficher et télécharger (§ 3)

- **F240** — Dans le fil, une image s'affiche en miniature sous le texte du message : 400 px au plus sur le côté le plus long (chiffre retenu après le prototype T75, tranché par Bastien le 11/12/2026). Sa place est réservée avant le chargement, d'après ses dimensions : le fil ne saute pas. Plusieurs images d'un message se suivent en rangée et passent à la ligne. Une miniature se charge quand le message approche de la zone visible.
- **F241** — Les GIF sont figés dans le fil (leur miniature fixe) et s'animent au survol et dans la visionneuse, décodés image par image (repli retenu après le prototype T75, tranché par Bastien le 11/12/2026). L'image en grand n'est chargée que dans la visionneuse. Depuis F273, les GIF s'animent par défaut dans le fil ; ce comportement au survol est celui du réglage désactivé.
- **F242** — Un clic sur une miniature ouvre la visionneuse : l'image en grand dans la fenêtre, à sa taille ou réduite pour tenir, « Enregistrer sous », des flèches (et ← →) pour passer aux autres images du message, Échap ou un clic à côté pour fermer. Pas de zoom. « Enregistrer sous » ouvre la boîte d'enregistrement du système.
- **F243** — Un autre fichier s'affiche en carte : nom, taille, bouton « Télécharger ». Le fichier va dans le dossier Téléchargements du système, ou dans le dossier choisi dans les réglages du client (onglet « Apparence », « Dossier de téléchargement »). Un nom déjà pris reçoit un numéro (« notes (1).pdf »). La carte montre la progression, puis « Téléchargé ». Le client n'ouvre jamais un fichier lui-même, et n'écrit jamais hors du dossier choisi, quel que soit le nom reçu.
- **F244** — La mémoire du client reste sous 150 Mo. Les images sorties de la zone visible sont rendues. Depuis le prototype T75, ces critères se lisent au-dessus d'un fil témoin sans image (tranché par Bastien le 11/12/2026) : le coût des images en pointe reste sous 66 Mo, la mémoire revient à moins de 20 Mo au-dessus du départ une fois le fil quitté, et la visionneuse ne grossit pas d'une ouverture à l'autre (moins de 5 Mo de la 2ᵉ à la 20ᵉ).
- **F245** — Le nom d'un fichier se cherche comme un mot du message (F221) : « capture » trouve le message qui porte « capture-ecran.png ». Un résultat trouvé par un nom de fichier montre ce nom.
- **F246** — Un canal dont la mise en forme est désactivée (F200) affiche ses images et ses fichiers comme les autres.
- **F247** — Un message dont un fichier a été retiré par un nettoyage ou par la rétention (F256, F258) ne montre plus ce fichier, sans marque. Un message sans texte qui perd ainsi son dernier fichier est supprimé avec lui.

### Banque de GIF du serveur (§ 4)

- **F248** — Le serveur tient sa propre banque de GIF. Aucune banque extérieure n'est contactée, ni par le serveur ni par le client.
- **F249** — Elle se remplit seule : un GIF envoyé dans un canal ouvert à tous les membres y entre, sous le nom de son fichier sans extension. Un GIF d'un canal réservé aux admins n'y entre pas. Le même fichier n'y est qu'une fois. Un GIF retiré par un admin n'y rentre pas tout seul. *Étendue en V1.8.*
- **F250** — Le sélecteur d'emojis de la saisie a un onglet « GIF » : d'abord les plus envoyés, puis une recherche par nom, selon la règle de F221. Les GIF s'affichent en miniature, par pages. Un clic envoie le GIF dans le canal, comme une pièce jointe, dans un message à part (en réponse si une bande « Réponse à » est affichée) ; le brouillon ne bouge pas. Le droit d'envoyer des fichiers du canal s'applique (F236). Banque vide : « Aucun GIF pour l'instant. ».
- **F251** — Un admin gère la banque depuis le menu admin, onglet « GIF » : importer des GIF (plusieurs à la fois), en renommer, en retirer. Un GIF retiré reste dans les messages déjà envoyés. Un fichier importé qui n'est pas un GIF est refusé. Un membre est refusé.
- **F252** — Un réglage du serveur, dans le client et dans le fichier de configuration, désactive la banque. Désactivée, l'onglet « GIF » de la saisie n'apparaît pas, rien n'y entre et rien ne s'y importe ; son contenu est gardé, et un admin peut encore en retirer.
- **F253** — La banque compte dans le quota total et dans la vue du stockage, sur sa propre ligne, pas dans le quota des membres. La rétention d'un canal et les nettoyages ne la touchent pas.
- **F254** — Le client ne sait pas d'où vient un GIF proposé : il affiche le nom et la miniature que le serveur lui donne, et désigne un GIF par un identifiant qui n'est jamais celui d'un fichier stocké.

### Stockage côté admin (§ 5)

- **F255** — Le menu admin a un onglet « Stockage » : taille de la base, des fichiers, de la banque de GIF, place libre sur le disque ; les quotas et ce qui en est utilisé ; par canal, nombre de messages, nombre de fichiers et leur poids ; les 20 plus gros fichiers, avec leur canal, leur auteur et leur date. « Actualiser » relit les chiffres. *Étendue en V1.7.* *Étendue en V1.8.*
- **F256** — Nettoyages, depuis cet onglet : vider un canal (tous ses messages, épinglés compris, et leurs fichiers) ; supprimer les fichiers d'un canal ; supprimer les fichiers de plus de N jours, sur tout le serveur ; supprimer un fichier de la liste des plus gros. Chaque action montre d'abord ce qui va partir (« 312 fichiers, 1,4 Go ») et demande une confirmation. Supprimer des fichiers laisse les messages (F247). Un membre est refusé. *Étendue en V1.8.*
- **F257** — Avant de vider un canal, le serveur sauvegarde la base comme en F84. Ceux qui ont le canal ouvert voient le changement sans relancer.
- **F258** — Rétention automatique, par canal, dans le client et dans le fichier de configuration : « Fichiers gardés » et « Messages gardés », chacun « toujours » (par défaut), 7, 30, 90 ou 365 jours. Le serveur l'applique au démarrage puis toutes les heures. Un message épinglé et ses fichiers sont épargnés. Raccourcir une rétention montre d'abord ce qui va partir tout de suite et demande une confirmation ; par le fichier, c'est une suppression au sens de F89. *Étendue en V1.8.*
- **F259** — Quotas, réglés par un admin dans l'onglet « Stockage » et dans le fichier de configuration : taille maximale d'un fichier (10 Mo par défaut, de 1 Mo à 1 Go), quota total du serveur et quota par membre (aucun par défaut). Le quota total compte les fichiers et la banque de GIF ; le quota par membre compte les fichiers de ses messages. Quand un quota est atteint, l'envoi est refusé avec « Le serveur n'a plus de place pour les fichiers. » ou « Vous avez atteint votre quota de fichiers sur ce serveur. » ; rien n'est supprimé sans un admin. Les admins ne sont pas limités par le quota par membre. *Étendue en V1.7.* *Étendue en V1.8.*
- **F260** — Alerte : à partir de 80 % du quota total, ou du disque du dossier de données, un bandeau « Le stockage du serveur est presque plein. » s'affiche chez les admins connectés, avec un lien « Voir le stockage » vers l'onglet. Le serveur écrit une ligne dans ses journaux quand le seuil est franchi. Le bandeau disparaît quand on repasse sous le seuil. Depuis F267, le seuil de 80 % est une valeur par défaut, réglée par les admins, et le bandeau se ferme.

### Bot et MCP (§ 6)

- **F261** — Le bot lit le nom des fichiers d'un message : « [image : capture.png] », « [fichier : notes.pdf] ». Il ne télécharge ni n'envoie de fichier.
- **F262** — Le MCP lit et règle, par le fichier de configuration, les réglages de la V1.6 (fichiers par canal, rétention, quotas, banque de GIF activée ou non). Il a trois outils de plus : lire le stockage (F255), préparer un nettoyage (ce qui partirait, sans rien toucher) et l'appliquer, refusé sans `allow_deletions` comme les autres suppressions. Le bot a les mêmes outils, avec la confirmation de F94. Ni l'un ni l'autre ne gère le contenu de la banque de GIF. *Étendue en V1.8.*

### Retours de la séance du 10/12/2026, suite (RS5 à RS7)

- **F263** — Les boutons du partage regardé (« Plein écran », « Ouvrir dans une fenêtre », « Ne plus regarder ») ne débordent jamais de la vue d'appel : quand la place manque, ils ne gardent que leur icône, avec leur infobulle (RS5).
- **F264** — Sous Windows, les boutons de la fenêtre (réduire, agrandir, fermer) sont collés au coin en haut à droite, sans marge, sur toute la hauteur de la rangée, à la taille des boutons de Windows (46 × 32 px à 100 %), « fermer » en rouge au survol (RS6, précise F228).
- **F265** — Sous Windows, « Plein écran » met le partage regardé en plein écran, et Échap en sort (RS7).

### Retours d'essais du 15/12/2026 (R1 à R11)

Choix dans [v1.6/spec.md](v1.6/spec.md#8-retours-dessais-du-15122026).

- **F266** — « Joindre » est un petit bouton « + » à côté de l'émoticône et du GIF (R1).
- **F267** — Le bandeau d'alerte du stockage se ferme et reste masqué 7 jours, sauf si le seuil change ; le seuil est réglé par les admins (client, fichier de configuration, MCP) (R2).
- **F268** — Dans la visionneuse, l'image est centrée ; « Enregistrer sous » et « Fermer » ne passent pas sous la barre de la fenêtre (Windows, macOS) ; « Enregistrer sous » enregistre le fichier (R3).
- **F269** — Une carte de fichier téléchargé propose d'afficher le fichier dans l'explorateur du système, sinon son dossier ; le client n'ouvre jamais le fichier (R4).
- **F270** — Un canal peut être exclu du nettoyage automatique, et les réglages de rétention d'un canal sont toujours visibles (R5).
- **F271** — Le quota total peut être fixé par une variable d'environnement ; il est alors non modifiable par le protocole et affiché en lecture seule (R6).
- **F272** — Les confirmations de nettoyage et la ligne de réglages d'un canal ne débordent pas de leur cadre (R7).
- **F273** — Les GIF s'animent par défaut dans le fil ; un réglage du client les limite au survol (R8).
- **F274** — Le serveur importe dans la banque les GIF déposés dans `<données>/gifs/` (sous-dossiers compris), selon les règles de R9.
- **F275** — Le curseur d'un champ de texte clignote quand le champ a le focus et que la fenêtre est active (R10).
- **F276** — Tab et Maj+Tab (F71) sélectionnent toute la valeur du champ où ils arrivent quand il n'est pas vide ; un clic place le curseur sans rien sélectionner (R11).

### Rôles (ajouts V1.6)

| Action | Membre | Admin |
| --- | --- | --- |
| Envoyer des fichiers et des GIF de la banque, canal « tout le monde » | Oui | Oui |
| Envoyer des fichiers et des GIF, canal « admins » | Non | Oui |
| Envoyer des fichiers et des GIF, canal « personne » | Non | Non |
| Télécharger les fichiers des messages qu'on peut lire | Oui | Oui |
| Retirer un fichier de son message | Oui | Oui |
| Régler les fichiers et la rétention d'un canal | Non | Oui |
| Régler les quotas et la taille maximale d'un fichier | Non | Oui |
| Importer, renommer, retirer un GIF ; activer ou désactiver la banque | Non | Oui |
| Voir le stockage, nettoyer | Non | Oui |
| Dépasser le quota par membre | Non | Oui |

### Choix techniques V1.6

| Brique | Choix V1.6 |
| --- | --- |
| Transport des fichiers | HTTP/1.1 sur le port TLS du WebSocket, corps envoyé et reçu au fil de l'eau, par `hyper` 1.x côté serveur et côté client (piste A, retenue après le prototype T76) |
| Stockage | Un fichier sur le disque par contenu (nommé par son SHA-256), partagé par les messages et la banque qui le portent ; informations dans SQLite |
| Images côté client | Crate `image` : lecture, orientation, réduction, miniature. Le serveur ne lit que les six premiers octets d'un fichier, pour reconnaître un GIF |
| Affichage | Notre cache d'images (T83), posé sur chaque image et jamais autour du fil, qui ne garde que les images demandées par le dernier dessin ; miniatures de 400 px ; GIF décodés image par image, jamais par `img()` seul (retenu après le prototype T75, tranché par Bastien le 11/12/2026) |
| Banque de GIF | Derrière un trait « source de GIF » du serveur ; identifiants et curseurs opaques dans le protocole |

### Exigences non fonctionnelles V1.6

Celles de la V1.5 ne changent pas. Les cibles marquées « prototype » ont été vérifiées par T75 et T76 de [v1.6/plan.md](v1.6/plan.md) ; les critères de mémoire du client sont ceux tranchés par Bastien le 11/12/2026 après T75 (voir F244).

| Exigence | Cible V1.6 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Mémoire du client, fil de 200 images parcouru | coût des images au-dessus d'un fil témoin sans image : < 66 Mo (tranché le 11/12/2026, après le prototype) |
| Mémoire du client, fil quitté ou visionneuse fermée | fil quitté : revient à moins de 20 Mo au-dessus du départ ; visionneuse : moins de 5 Mo de croissance de la 2ᵉ à la 20ᵉ ouverture (tranché le 11/12/2026, après le prototype) |
| Fil avec images, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Mémoire du serveur pendant 5 envois de 100 Mo à la fois | moins de 32 Mo ajoutés (prototype) ; < 256 Mo au total |
| Réponse du WebSocket pendant ces envois | p95 < 50 ms (prototype) |
| Image Docker du serveur | inchangée : < 50 Mo (mesurée par T76, puis par T88) |
| Le serveur | ne décode aucune image, ne contacte aucun site |

## Spécifications fonctionnelles V1.7

La V1.7 s'ajoute à la V1.6 et porte sur le profil des membres : page de profil, pseudo, statut, accroche, liens, photo, fiche d'un membre. Les choix fonctionnels viennent de `docs/v1.7/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](PLAN.md), les changements de protocole (version 8) dans [PROTOCOL.md](PROTOCOL.md), les choix de cadrage à valider dans [v1.7/decisions.md](v1.7/decisions.md). L'audio, la vidéo, le partage d'écran et les fichiers hors photo de profil ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

### Exigences modifiées

- **F01 (étendue)** — Le pseudo saisi à l'ajout d'un serveur ne sert qu'à la première connexion de l'identité sur ce serveur. Ensuite, c'est le serveur qui donne le pseudo (F279).
- **F04 (étendue)** — L'unicité vaut aussi pour un changement de pseudo (F278, F283). Un pseudo quitté est libre tout de suite.
- **F24, F141 (étendues)** — Le volume local d'un utilisateur se règle dans sa fiche, sous son profil (F310).
- **F60, F138 (étendues)** — En « Ne pas déranger », aucun son d'interface n'est joué (F291). Les quatre actions d'admin sur un profil partagent un seul son nouveau, distinct de tous les autres.
- **F61, F63 (modifiées)** — L'onglet « Identité » des réglages devient « Profil » (F304) ; l'export et l'import de l'identité y restent, avec leur explication.
- **F76 (étendue)** — Le fichier de configuration décrit aussi les parties du profil activées (F312).
- **F90 (étendue)** — L'outil qui liste les connectés donne aussi leur profil (F313).
- **F112, F115, F116 (étendues)** — Une mention suit l'identité mentionnée, pas le pseudo écrit (F281, F282).
- **F134, F135 (étendues)** — Le bandeau annonce aussi les actions d'un admin sur mon profil : pseudo changé, accroche supprimée, lien retiré, photo retirée (F283, F296, F302), avec un même son, « Profil modifié par un admin », distinct des autres (F138).
- **F160 (étendue)** — Une personne qui a une photo de profil est montrée par sa photo ; sans photo, par ses initiales (F300).
- **F169 (étendue)** — La carte d'un serveur montre « {n} en ligne · {m} membres » (F314).
- **F183 (étendue)** — Dans la liste des membres, chacun a sa photo ou ses initiales et la pastille de son statut (F285). Un membre Invisible n'y est pas (F286). Les membres hors ligne ne sont toujours pas listés.
- **F233 (étendue)** — Une photo de profil s'envoie comme un fichier, avec ses propres vérifications (F298).
- **F255, F259 (étendues)** — La vue du stockage a une ligne « Photos de profil » ; la photo compte dans le quota total et dans le quota de son membre (F299).

### Portée (§ 1)

- **F277** — Chaque membre a un profil par serveur : pseudo, accroche, liens, photo. Rien ne se copie d'un serveur à l'autre, et le serveur ne contacte toujours rien d'extérieur. Tout membre connecté peut lire le profil de n'importe quel membre connu du serveur, connecté ou non. Un identifiant inconnu est refusé.

### Pseudo (§ 2)

- **F278** — Je change mon pseudo depuis la page de profil (F304), aussi souvent que je veux. Les règles sont celles de F04 : un pseudo lié à une autre identité est refusé, avec « Ce pseudo est déjà pris sur ce serveur. », sans tenir compte de la casse. Changer seulement la casse de son pseudo est accepté. L'ancien pseudo est libre tout de suite. Le changement se voit chez tous les connectés sans relancer.
- **F279** — Le serveur fait foi pour le pseudo d'une identité qu'il connaît : celui que le client envoie à la connexion ne sert qu'à la première connexion de l'identité. À chaque connexion, le serveur donne au client son pseudo, et le client met à jour celui qu'il garde pour ce serveur.
- **F280** — Un message suit l'identité de son auteur, pas son pseudo : après un changement, le fil, les messages cités, les épinglés, les résultats de recherche, la liste de qui a réagi, les plus gros fichiers du stockage et l'accueil affichent le nouveau pseudo, pour les anciens messages comme pour les nouveaux. Chez un client connecté, les messages déjà affichés changent sans recharger.
- **F281** — Un `@pseudo` déjà écrit suit aussi : il affiche le pseudo actuel de la personne désignée, y compris quand il ne compte pas comme une mention (soi-même, quelqu'un qui ne peut pas lire le message, F116). Une mention reste mise en évidence et reste une mention (surlignage, pastilles, F115, F116). Le texte gardé par le serveur n'est pas réécrit. Quand je modifie un message, la saisie part du texte tel qu'il s'affiche, avec les pseudos actuels ; s'il dépasse alors 2 000 caractères, la limite ordinaire s'applique (F30). Le texte copié d'un message est celui qui s'affiche.
- **F282** — Une mention ne change jamais de personne : si un pseudo quitté est repris par quelqu'un d'autre, les anciens messages continuent de désigner le premier, sous son pseudo actuel. Seul un message écrit ou modifié après la reprise mentionne le nouveau porteur. Pour les messages écrits avant la V1.7, seules les mentions dont le pseudo écrit est encore celui de la personne suivent ; les autres restent des mentions, affichées telles qu'écrites.
- **F283** — Un admin change le pseudo d'un membre depuis sa fiche (F310), avec les mêmes règles de validité. Le membre voit dans le bandeau de F134 « Un admin a changé votre pseudo en {pseudo}. ». S'il était hors ligne, il voit à sa prochaine connexion « Votre pseudo sur {serveur} est maintenant {pseudo}. ». Un membre qui tente de changer le pseudo d'un autre est refusé.

### Statut (§ 3)

- **F284** — Quatre statuts : « En ligne », « Absent », « Ne pas déranger », « Invisible ». Pas de texte libre. Je choisis mon statut dans la page de profil et dans un menu ouvert par un clic sur mon avatar du panneau du bas ; il vaut pour tous mes serveurs à la fois.
- **F285** — Le statut d'un membre connecté se voit par une pastille sur son avatar dans la liste des membres et par son nom dans sa fiche : verte pour « En ligne », ambre pour « Absent », rouge pour « Ne pas déranger ». Sur mon propre avatar, « Invisible » se voit par une pastille grise creuse. Un changement se voit chez les autres sans relancer.
- **F286** — Un membre « Invisible » apparaît hors ligne pour tous les autres, admins compris : absent de la liste des membres et du nombre « en ligne », « Hors ligne » dans sa fiche, aucune annonce de son arrivée ni de son départ, et un admin ne peut pas l'expulser (il peut le bannir). Lui se voit avec son statut. Ce qu'il fait reste visible comme pour un membre hors ligne : ses messages, ses réactions, un changement de son profil. Tant qu'il est dans un canal vocal, il est visible de tous comme « En ligne », quel que soit le statut qu'il choisit ensuite ; il redevient invisible en le quittant. *Étendue en V1.8.*
- **F287** — Au lancement du client, le statut est « En ligne ». Tant que le client tourne, une reconnexion, ou la connexion à un serveur de plus, part avec le statut du moment (le statut choisi, ou « Absent » si l'absence automatique est en cours) : un membre Invisible ne paraît pas en ligne pendant la reconnexion. Un membre hors ligne n'a pas de statut : sa fiche affiche « Hors ligne ».
- **F288** — Absent automatique : quand mon statut choisi est « En ligne » et que le système entier n'a reçu ni clavier ni souris depuis 15 minutes, je passe « Absent ». Dès que le clavier ou la souris sert de nouveau, je reviens « En ligne ». Deux réglages du client, dans la page de profil : « Passer absent automatiquement » (coché par défaut) et la durée (5, 10, 15, 30 ou 60 minutes, 15 par défaut).
- **F289** — L'écran verrouillé ou l'écran mis en veille me passe « Absent » tout de suite, sans attendre la durée, si « Passer absent automatiquement » est coché.
- **F290** — Seul le passage automatique est annulé par l'activité : un statut choisi à la main (« Absent », « Ne pas déranger », « Invisible ») n'est jamais changé par le client. Tant que je suis dans un canal vocal, je ne passe pas « Absent » automatiquement, écran verrouillé compris ; la règle reprend quand je quitte le vocal.
- **F291** — « Ne pas déranger » coupe tous les sons d'interface, sur tous mes serveurs : mention, réponse, actions d'admin, sons du canal vocal, bascules du micro et du casque. Les bandeaux et les pastilles restent affichés. Les voix et le son des partages ne sont pas touchés. *Étendue en V1.8.*
- **F292** — Sur un système où le client ne sait pas lire l'inactivité, « Passer absent automatiquement » est grisé avec « Indisponible sur ce système. », et je ne passe jamais « Absent » tout seul.

### Accroche et liens (§ 4)

- **F293** — L'accroche est un texte d'une ligne, de 100 caractères au plus, affiché tel quel : ni mise en forme, ni lien cliquable, ni mention. Les espaces du début et de la fin sont retirés à la saisie. Une accroche vide retire l'accroche.
- **F294** — Liens : 5 au plus, vers des sites d'une liste fixe : GitHub, GitLab, Twitch, YouTube, X, Bluesky, Instagram, TikTok, Steam, Reddit, LinkedIn. Je saisis l'adresse de mon compte ou mon identifiant après avoir choisi le site. Une adresse d'un autre site est refusée avec « Ce site n'est pas dans la liste. », un identifiant invalide avec « Identifiant invalide pour {site}. », un sixième lien et un doublon aussi. Le serveur ne garde que le site et l'identifiant : aucune adresse libre n'entre dans un profil.
- **F295** — Dans une fiche, un lien s'affiche avec l'icône de son site et l'identifiant. Un clic affiche d'abord « Ouvrir ce lien dans votre navigateur ? » avec l'adresse entière, « Ouvrir » et « Annuler ». Le client ne contacte jamais l'adresse lui-même.
- **F296** — Un admin supprime l'accroche d'un membre, ou l'un de ses liens, depuis sa fiche. Le membre, s'il est connecté, voit dans le bandeau « Un admin a supprimé votre accroche. » ou « Un admin a retiré un lien de votre profil. ». Un membre est refusé.

### Photo de profil (§ 5)

- **F297** — Je choisis ma photo dans la page de profil, par le sélecteur de fichiers du système. PNG, JPEG et WebP sont acceptés, reconnus par le début du fichier, pas par l'extension. Un GIF est refusé avec « Les GIF ne sont pas acceptés comme photo de profil. », un fichier de plus de 2 Mo avec « Image trop lourde (2 Mo au plus). », un fichier illisible ou d'un autre type avec « Ce fichier n'est pas une image PNG, JPEG ou WebP. ». Rien n'est envoyé dans ces cas.
- **F298** — Avant l'envoi, le client applique l'orientation de la photo, la recadre en carré autour de son centre, la réduit à 256 px de côté (une image plus petite n'est pas agrandie) et retire les métadonnées. Il montre le résultat ; « Enregistrer » l'envoie, « Annuler » ne change rien. Le serveur ne décode rien : il vérifie le poids (256 Kio au plus), le début du fichier (PNG, JPEG ou WebP) et que l'envoi vient bien de cette session.
- **F299** — La photo compte dans le quota du membre et dans le quota total (F259) ; dans le quota du membre, une photo qui remplace l'ancienne n'est pas comptée en plus d'elle. Quota atteint : le refus de F259. L'ancienne photo est effacée du disque. La vue du stockage a une ligne « Photos de profil ». Ni la rétention ni les nettoyages ne touchent aux photos.
- **F300** — La photo remplace l'avatar d'initiales partout où il apparaît : liste des membres, panneau du bas et barre du haut (mon avatar), participants du vocal, vue d'appel, partage regardé, accueil, fiche. Le fil gagne l'avatar de l'auteur à côté de chaque message. Sans photo, ou tant qu'elle n'est pas chargée, les initiales restent. Un changement de photo se voit chez les connectés sans relancer.
- **F301** — Un réglage du client, onglet « Apparence » : « Masquer les photos de profil », décoché par défaut. Coché, les initiales s'affichent partout et aucune photo n'est téléchargée. *Étendue en V1.8.*
- **F302** — Je retire ma photo depuis la page de profil. Un admin retire celle d'un membre depuis sa fiche ; le membre, s'il est connecté, voit dans le bandeau « Un admin a retiré votre photo de profil. ». Un membre est refusé. Il n'y a pas de validation préalable d'une photo. *Étendue en V1.8.*
- **F303** — Une photo ne se télécharge qu'avec le jeton de la session (F230), par tout membre connecté. Aucun lien vers une photo ne fonctionne hors du client.

### Page de profil (§ 1)

- **F304** — L'onglet « Profil » des réglages remplace « Identité ». Il montre, pour un serveur connecté choisi dans une liste (par défaut le serveur affiché) : ma photo, mon pseudo, mon accroche, mes liens. Il montre ensuite, pour tous les serveurs : mon statut et l'absence automatique. L'export et l'import de l'identité (F63) y restent. Sans serveur connecté, seuls le statut, l'absence automatique et l'identité s'affichent. *Étendue en V1.8.*
- **F305** — Chaque partie s'enregistre par son propre bouton et affiche le refus du serveur avec sa raison. Une partie désactivée par le serveur (F312) n'apparaît pas. *Étendue en V1.8.*

### Fiche d'un membre (§ 6)

- **F306** — Un clic sur un membre ouvre sa fiche : une fenêtre flottante placée près du clic, qui tient entière dans la fenêtre du client. Une seule fiche à la fois : en ouvrir une autre ferme la première. Échap, un clic à côté ou sa croix la ferment.
- **F307** — En haut, le profil : photo, pseudo, statut, accroche, liens, « Membre depuis le {date} » (première connexion au serveur), rôle (« Membre » ou « Admin »), « {n} messages » (ses messages encore présents sur le serveur). Pas de bouton de message privé. *Étendue en V1.8.*
- **F308** — La fiche s'ouvre depuis : la liste des membres ; l'avatar ou le pseudo de l'auteur dans le fil, les épinglés et les résultats de recherche ; une mention `@pseudo` dans un message ; la liste de qui a réagi ; les participants d'un canal vocal (colonne des canaux, vue d'appel, partage regardé) ; l'accueil (avatars des cartes « En direct », auteur d'une entrée « On parle de vous »). Une mention `@tous` n'ouvre rien.
- **F309** — La fiche s'ouvre aussi pour un membre hors ligne, par exemple l'auteur d'un ancien message : son statut affiche « Hors ligne ». Un membre Invisible y apparaît « Hors ligne » (F286).
- **F310** — Sous le profil, dans la même fenêtre : le volume local (F24), absent de ma propre fiche, qui porte à la place « Modifier mon profil ». Puis, pour un admin et sur un autre que lui : couper ou rétablir le micro, déplacer, sortir du vocal (si le membre est en vocal) ; expulser (s'il est connecté) ; bannir ; nommer admin ou retirer le rôle ; changer le pseudo ; supprimer l'accroche ; retirer un lien ; retirer la photo. Un membre ne voit aucune de ces actions. *Étendue en V1.8.*
- **F311** — Une fiche ouverte reste à jour : un changement de pseudo, de photo, de statut, d'accroche ou de liens du membre s'y voit sans la rouvrir.

### Serveur et MCP (§ 7)

- **F312** — Le fichier de configuration a une section `[profile]` : `photos`, `links`, `taglines`, chacun activé par défaut. Une partie désactivée n'est plus affichée ni modifiable par les membres, et le serveur refuse de la changer ; ce qui était enregistré est gardé et revient quand on la réactive. Un admin voit encore l'accroche et les liens des autres dans leur fiche, et peut encore retirer leur photo, leur accroche ou un lien. Le changement s'applique à chaud. Désactiver une partie n'est pas une suppression au sens de F89.
- **F313** — L'outil `list_users` du MCP donne, pour chaque connecté visible : pseudo, rôle, statut, accroche, liens, présence d'une photo, date d'arrivée, nombre de messages. Le MCP lit et règle `[profile]` par le fichier de configuration. Il n'a aucun outil qui modifie un profil. Le bot ne gagne aucun outil.
- **F314** — Sous le nom du serveur, et sur sa carte de l'accueil (F169) : « {n} en ligne · {m} membres ». Les membres sont les identités qui se sont connectées au moins une fois au serveur, bannies comprises. Le nombre se met à jour sans relancer quand une identité arrive pour la première fois.

### Rôles (ajouts V1.7)

| Action | Membre | Admin |
| --- | --- | --- |
| Lire le profil d'un membre du serveur | Oui | Oui |
| Changer son pseudo, son statut, son accroche, ses liens, sa photo | Oui | Oui |
| Changer le pseudo d'un autre | Non | Oui |
| Supprimer l'accroche, un lien ou la photo d'un autre | Non | Oui |
| Changer l'accroche, les liens ou la photo d'un autre | Non | Non |
| Voir qu'un membre Invisible est connecté | Non | Non |
| Dépasser le quota par membre avec sa photo | Non | Oui |
| Activer ou désactiver photos, liens, accroches (fichier de configuration) | Non | Oui |

### Choix techniques V1.7

| Brique | Choix V1.7 |
| --- | --- |
| Mentions qui suivent | Le texte du message reste tel qu'écrit ; le serveur garde, pour chaque `@pseudo` reconnu (mention retenue ou non), sa place dans le texte et l'identité visée, et les donne avec le pseudo actuel |
| Statut | Tenu en mémoire par le serveur, par session ; jamais écrit dans la base |
| Inactivité | Lue par `crates/platform` (macOS : `CGEventSource`, Windows : `GetLastInputInfo`), toutes les 5 secondes, derrière un trait de `client-core` ; la règle est une fonction pure |
| Photo | Préparée par le client (crate `image`), envoyée par le transport de fichiers de la V1.6, gardée comme un contenu du disque ; le serveur ne lit que les douze premiers octets |
| Liens | Un site d'une liste fixe et un identifiant ; l'adresse est reconstruite par le client |

### Exigences non fonctionnelles V1.7

Celles de la V1.6 ne changent pas. Les cibles marquées « prototype » sont à vérifier par T99 et T100 de [PLAN.md](PLAN.md) avant les tâches qui en dépendent.

| Exigence | Cible V1.7 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Lecture de l'inactivité | moins de 1 ms par lecture, sans permission du système en plus (prototype) |
| Mémoire du client, fil de 200 messages avec avatars et liste de 50 membres avec photo | coût des photos au-dessus du même fil en initiales : < 20 Mo (prototype) |
| Fil avec avatars, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Une fiche demandée | réponse du serveur en moins de 50 ms pour un membre de 100 000 messages |
| Image Docker du serveur | inchangée : < 50 Mo |
| Le serveur | ne décode aucune photo, ne contacte aucun site |

## Spécifications fonctionnelles V1.8

La V1.8 s'ajoute à la V1.7 et porte sur « rester joignable » : messages privés et petits groupes, blocage, notifications système, arrière-plan avec icône de zone de notification, amis en ligne, réglage des sons, photo du serveur, profil plus fluide. Les choix fonctionnels viennent de `docs/v1.8/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](PLAN.md), les changements de protocole (version 9) dans [PROTOCOL.md](PROTOCOL.md), les choix de cadrage à valider dans [v1.8/decisions.md](v1.8/decisions.md). Le vocal, la vidéo et le partage d'écran ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). « Conversation » désigne un message privé à deux ou un groupe ; « lieu » désigne un canal ou une conversation.

### Exigences modifiées

- **F33, F34 (étendues)** — Dans une conversation, chacun modifie et supprime ses propres messages, comme dans un canal ; un admin n'y supprime pas le message d'un autre (F326).
- **F35 (étendue)** — Les conversations ont leurs non-lus, comptés sur le serveur et sur l'accueil (F324).
- **F59, F138 (étendues)** — Deux sons de plus, générés dans le code et distincts de tous les autres : « Message privé » et « Message » (F360).
- **F60, F62 (étendues)** — Sous la case « Sons d'interface » et son volume, chaque son a son interrupteur, rangé par catégorie (F357 à F359).
- **F61 (étendue)** — Un onglet « Notifications » s'ajoute aux réglages, entre « Raccourcis » et « Apparence » (F349).
- **F65 (étendue)** — Le menu du serveur gagne « Notifications » (F342) et, pour un admin, « Photo du serveur » (F361).
- **F76 (étendue)** — Le fichier de configuration décrit aussi les messages privés et la photo du serveur (F367).
- **F90, F262 (étendues)** — Le MCP lit l'état des messages privés et de la photo du serveur, et sait purger les anciens messages privés ; il ne lit aucun contenu (F371).
- **F114 (étendue)** — Dans une conversation, `@tous` est du texte ordinaire, pour tout le monde (F316).
- **F115, F215 (modifiées)** — Une mention ou une réponse donne aussi une notification du système (F341). Leur son ne joue plus quand je regarde le lieu où le message arrive (F344).
- **F116 (étendue)** — Dans une conversation, seuls ses participants peuvent être mentionnés (F316).
- **F129 (étendue)** — L'icône de zone de notification, les notifications du système, la pastille et le lancement au démarrage passent aussi par des traits ; là où le système ne les offre pas, le réglage est grisé avec « Indisponible sur ce système. ».
- **F153, F168, F169, F170, F171, F174, F177, F180 (étendues)** — Un message privé non lu compte comme une mention personnelle partout où le client compte, affiche ou trie par mentions (F324). La bande de chiffres de l'accueil gagne « messages privés ». L'accueil gagne « Amis en ligne » (F372).
- **F160, F169, F174, F180 (étendues)** — Un serveur qui a une photo est montré par sa photo ; sans photo, par ses initiales (F363).
- **F164 (modifiée)** — Les notifications existent : ce sont celles du système (F341). La barre du haut n'a toujours pas de cloche.
- **F180 (étendue)** — Le panneau des salons a une section « Messages privés » sous les salons (F323).
- **F216 (modifiée)** — La case « Me prévenir quand on répond à mes messages » passe de l'onglet « Apparence » à l'onglet « Notifications » (F349).
- **F217, F218 (étendues)** — Dans une conversation, tout participant épingle et désépingle ; la limite de 50 vaut par conversation (F316).
- **F220, F223 (étendues)** — La recherche « Ce canal » marche dans une conversation ; « Tout le serveur » ne parcourt aucune conversation (F316).
- **F236, F249 (étendues)** — Dans une conversation, tout participant envoie des fichiers et des GIF ; un GIF envoyé dans une conversation n'entre jamais dans la banque (F316, F317).
- **F255, F256, F258, F259 (étendues)** — La vue du stockage a une ligne « Messages privés » et une ligne « Photo du serveur » ; un nettoyage purge les anciens messages privés ; leur rétention est unique pour tout le serveur ; leurs fichiers comptent dans les quotas (F317, F365, F368 à F370).
- **F286 (étendue)** — Un membre Invisible hors vocal ne montre ni « écrit… » ni accusé de lecture (F327, F328).
- **F291 (étendue)** — « Ne pas déranger » coupe aussi les notifications du système (F344).
- **F301 (modifiée)** — Le réglage s'appelle « Masquer les photos » et masque aussi la photo des serveurs (F364).
- **F302 (étendue)** — Retirer sa photo demande une confirmation (F377).
- **F304, F305 (modifiées)** — Les champs de la page de profil s'enregistrent seuls, sans bouton (F376). La page gagne « Refuser les messages privés » (F339) et « Membres bloqués » (F335).
- **F307, F310 (modifiées)** — La fiche d'un autre membre porte « Envoyer un message privé » et « Bloquer » ou « Débloquer » (F378).

### Conversations (§ 1.1 à 1.3)

- **F315** — Les messages privés sont propres à chaque serveur : aucune conversation ne passe d'un serveur à l'autre. Une conversation réunit 2 à 10 membres du serveur. À deux, c'est un message privé, et il n'y en a qu'un par paire de membres ; à trois ou plus, c'est un groupe. On écrit à un membre connecté ou non : il retrouve ses messages à son retour. Une conversation ne porte que du texte et des fichiers : ni appel, ni vocal. On ne s'écrit pas à soi-même.
- **F316** — Une conversation reprend le chat des canaux, avec les mêmes limites : mise en forme (toujours activée), liens, emojis et réactions, réponses, images, pièces jointes, GIF de la banque, mentions, modification (F33), messages épinglés, recherche dans la conversation. Quatre différences : `@tous` y est du texte ordinaire ; seuls les participants peuvent y être mentionnés ; tout participant épingle et désépingle (50 épinglés au plus par conversation) ; aucun admin n'y a de droit en plus, et il n'y lit rien s'il n'en est pas participant (F330).
- **F317** — Dans une conversation, tout participant envoie des fichiers et des GIF, quel que soit le réglage « Fichiers » des canaux. La taille maximale d'un fichier s'applique (F234), et les fichiers comptent dans le quota de leur auteur et dans le quota total (F259). Un GIF envoyé dans une conversation n'entre pas dans la banque du serveur. Les fichiers d'un participant parti ou retiré d'un groupe restent comptés dans son quota tant que le groupe les garde.
- **F318** — Un groupe se crée en choisissant 2 à 9 autres membres. Son créateur en est le gestionnaire : lui seul ajoute un participant, en retire un et renomme le groupe. Un onzième participant est refusé avec « Un groupe compte 10 participants au plus. ». Un membre participe à 100 groupes au plus : au-delà, la création ou l'ajout est refusé avec « Limite de 100 groupes atteinte. ». Le nom fait 1 à 64 caractères sur une ligne ; un nom vide retire le nom. Sans nom, le groupe s'affiche par les pseudos de ses autres participants, dans l'ordre de leur arrivée (« Alice, Bob, Chloé »). Un membre qui n'est pas gestionnaire est refusé.
- **F319** — Tout participant quitte un groupe, après « Quitter ce groupe ? ». Quand le gestionnaire quitte, le plus ancien des participants restants devient gestionnaire. Quand le dernier participant quitte, le groupe est supprimé avec ses messages et ses fichiers. Un groupe réduit à un ou deux participants reste un groupe, distinct du message privé de la même paire. On ne quitte pas un message privé à deux : on le masque (F325).
- **F320** — Un participant ajouté à un groupe ne voit que les messages envoyés depuis son arrivée : historique, épinglés, recherche, messages cités (un message d'avant s'affiche « Message indisponible ») et non-lus suivent la règle, appliquée par le serveur. Un participant qui quitte ou qui est retiré n'a plus accès à rien du groupe, qui disparaît de sa liste ; rajouté plus tard, il ne voit que depuis sa nouvelle arrivée. Les participants qui ont le groupe ouvert voient une ligne discrète, non gardée dans l'historique : « {pseudo} a rejoint le groupe. », « {pseudo} a quitté le groupe. », « {pseudo} a été retiré du groupe. », « Le groupe s'appelle maintenant {nom}. ».
- **F321** — Trois entrées pour démarrer : « Envoyer un message privé » dans la fiche d'un membre (F378) ; « + » dans la section « Messages privés », qui ouvre le choix d'un ou plusieurs membres ; un clic sur un membre de « Amis en ligne » (F375). Le choix du « + » montre d'abord les membres connectés que je vois ; une recherche par pseudo, selon la règle de F221 (ou par début de pseudo pour une saisie d'un seul caractère), trouve aussi les membres hors ligne (25 résultats au plus ; ni moi, ni les bannis). Un membre choisi ouvre le message privé ; plusieurs créent un groupe.
- **F322** — Ouvrir un message privé à deux montre la conversation existante, ou la crée. Tant qu'aucun message n'y est écrit, une conversation à deux n'apparaît pas chez l'autre. Un groupe apparaît chez tous ses participants dès sa création, et chez un participant ajouté dès son ajout.

### Liste, lecture, suppression (§ 1.4 et 1.5)

- **F323** — Le panneau des salons a, sous les salons, une section « Messages privés » avec son bouton « + ». Elle liste mes conversations non masquées, triées par dernier message (par date de création pour une conversation sans message), les 50 premières puis « Voir plus ». Une ligne montre la photo ou les initiales de l'autre (pour un groupe : celles de deux participants, superposées), le nom, un extrait du dernier message au sens de F193 (précédé de « Vous : », ou de « {pseudo} : » dans un groupe) et la pastille de non-lus. Un clic ouvre le fil au centre, comme un canal ; la colonne de droite montre alors les participants. Sans conversation : « Aucun message privé. ».
- **F324** — Chaque conversation a son compteur de non-lus, tenu par le serveur, hors ligne compris. À la connexion, le client reçoit les non-lus des 100 conversations les plus récentes qui en ont ; les autres arrivent avec les pages de la liste (F323). Un lieu, canal ou conversation, n'est marqué lu que si la fenêtre du client est au premier plan et que ce lieu est affiché : fenêtre cachée ou en arrière-plan, un message reste non lu et aucun « Vu » ne part. Un message privé non lu est toujours « personnel » : sa pastille a la couleur des mentions, distincte de celle des simples non-lus d'un canal ; il compte avec les mentions personnelles sur la carte du serveur, dans les tris et dans l'accueil (qui n'est donc pas « calme » tant qu'il en reste). La bande de chiffres de l'accueil gagne « messages privés », et « On parle de vous » a une entrée par conversation non lue, « {serveur} · {conversation} ».
- **F325** — « Masquer » retire une conversation de ma liste, sans rien effacer et sans prévenir personne. Elle réapparaît, avec tout son historique, au premier message qui y arrive (sauf, dans un groupe, celui d'un membre que j'ai bloqué). Un message privé à deux revient aussi quand je le rouvre moi-même (fiche, « + ») ; un groupe masqué ne revient qu'au message suivant. Le serveur garde le masquage : il vaut sur tous mes postes.
- **F326** — Chacun supprime ses propres messages ; la suppression vaut pour tous les participants, tout de suite, fichiers compris. Personne ne supprime le message d'un autre, admin compris. La modification est celle de F33, inchangée : « modifié », mentions recalculées, retrait de fichiers.
- **F327** — Quand un autre participant écrit dans la conversation que j'affiche, « {pseudo} écrit… » s'affiche sous le fil (« {a} et {b} écrivent… », puis « Plusieurs personnes écrivent… » à partir de trois). La ligne disparaît à l'envoi du message, ou 6 secondes après la dernière frappe. Rien n'est gardé. L'indicateur n'existe que dans les conversations. Un membre Invisible hors vocal n'en émet pas.
- **F328** — Accusé de lecture : sous le dernier de mes messages que l'autre a lu, « Vu ». Dans un groupe, « Vu par {pseudos} » nomme les participants qui ont lu ce message (trois pseudos, puis « et {n} autres »). L'accusé avance en direct. Les lectures d'un membre Invisible hors vocal ne sont pas publiées tant qu'il l'est.
- **F329** — L'historique d'une conversation est gardé sans limite, sauf rétention fixée par le serveur (F368).

### Confidentialité et départs (§ 1.6 et 1.7)

- **F330** — Seuls ses participants lisent une conversation. Pour tout autre, admin compris, elle n'existe pas : toute requête qui la vise répond comme pour un identifiant inconnu. Aucun outil ne montre le contenu des messages privés : ni le menu admin (la vue du stockage n'en donne qu'un total, F369, et aucun de leurs fichiers n'apparaît dans « les plus gros fichiers »), ni le fichier de configuration, ni le MCP, ni le bot, ni la ligne de commande. Les journaux du serveur n'en écrivent ni texte, ni nom de fichier, ni liste de participants.
- **F331** — Les messages privés ne sont pas chiffrés de bout en bout. C'est écrit tel quel dans le client, en haut du choix des membres du « + » et à côté de « Refuser les messages privés » : « Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque. », et dans le `README.md`.
- **F332** — Quand l'autre membre d'un message privé à deux est banni, la conversation reste lisible et passe en lecture seule : la saisie est remplacée par « Vous ne pouvez plus écrire à {pseudo}. ». Elle redevient ouverte quand le bannissement est levé. Un membre banni n'a accès à rien tant qu'il l'est ; débanni, il retrouve ses conversations. Dans un groupe, les autres continuent ; si le banni en était le gestionnaire, le plus ancien des autres le devient. Le banni reste participant et compte dans les 10 ; débanni, il retrouve le groupe sans redevenir gestionnaire. Un membre expulsé n'est que déconnecté : ses conversations ne changent pas, et il les retrouve en revenant.
- **F333** — Un changement de pseudo ou de photo se voit dans toutes les conversations sans relancer : liste, titre, fil, « Vu par », « écrit… » (F280, F300).

### Blocage et messages privés fermés (§ 2)

- **F334** — Tout membre du serveur peut écrire à tout autre, sans demande d'accord préalable.
- **F335** — Je bloque et je débloque un membre depuis sa fiche (F378). Le blocage est enregistré par le serveur, suit l'identité bloquée (pas son pseudo) et vaut sur tous mes postes. La page de profil liste « Membres bloqués », avec « Débloquer » sur chacun. On ne se bloque pas soi-même ; on peut bloquer un admin. 100 membres bloqués au plus : au-delà, « Vous avez déjà bloqué 100 membres. ».
- **F336** — Un membre que j'ai bloqué ne peut plus m'écrire dans notre message privé : son envoi est refusé avec « MP impossible. », sans autre détail. Rien d'autre ne le lui dit : aucun message ne l'en prévient, et mon profil, mon statut et ma présence lui apparaissent comme avant. De mon côté, la saisie de cette conversation est remplacée par « Vous avez bloqué {pseudo}. » et « Débloquer » ; l'historique reste lisible. Entre nous deux, « écrit… » et les accusés de lecture ne circulent plus.
- **F337** — Un membre que j'ai bloqué ne peut ni créer un groupe avec moi, ni m'ajouter à un groupe (« MP impossible. »). Les groupes que nous partageons déjà restent ; ses messages s'y affichent, mais ne me donnent ni notification, ni son, ni non-lu.
- **F338** — Dans les canaux, le blocage ne change rien : ses messages restent visibles, ses mentions comptent.
- **F339** — La page de profil a, pour chaque serveur, « Refuser les messages privés », décoché par défaut, gardé par le serveur. Coché, les autres membres ne peuvent plus ouvrir de nouvelle conversation avec moi ni m'ajouter à un groupe (« MP impossible. ») ; les conversations déjà ouvertes restent actives, et un admin peut toujours m'écrire. Sur ma fiche, « Envoyer un message privé » est alors grisé avec « {pseudo} n'accepte pas les messages privés. », sauf pour un admin et pour un membre avec qui j'ai déjà échangé au moins un message privé. Un message privé à deux ouvert mais resté vide ne compte pas comme déjà ouvert. Je peux toujours écrire le premier.
- **F340** — Le serveur peut désactiver les messages privés, ou les groupes seulement (F367). Messages privés désactivés : la section, le « + » et le bouton de la fiche disparaissent, toute requête de conversation est refusée, et « Amis en ligne » ouvre la fiche au lieu du message privé. Groupes désactivés : les groupes disparaissent de la liste, et on n'en crée plus. Rien n'est effacé : tout revient à la réactivation, et la rétention continue de s'appliquer entre-temps. Le changement s'applique à chaud.

### Notifications système (§ 3)

- **F341** — Le client affiche une notification du système (macOS, Windows) pour un message d'un autre que moi, reçu en direct : un message privé (à deux ou en groupe) ; un message qui me mentionne par `@pseudo` ; un message qui mentionne `@tous`, si « Me notifier pour @tous » est coché ; une réponse à l'un de mes messages, si la case de F216 est cochée ; tout message d'un lieu réglé sur « Tout ». Un message donne une notification au plus. Les messages reçus dans l'historique ou comptés à la connexion n'en donnent pas.
- **F342** — Chaque serveur, chaque canal et chaque conversation a un niveau : « Tout », « Mentions seulement » ou « Rien », choisi par le menu « Notifications » (clic droit sur le canal ou la conversation, menu du serveur de F65). Un canal sans réglage suit son serveur ; un serveur sans réglage suit le « Niveau par défaut » du client (« Mentions seulement » au départ). Une conversation sans réglage vaut « Tout », sauf si son serveur est réglé sur « Rien ». Ces réglages sont gardés par le client, d'un lancement à l'autre, et ne sont jamais envoyés au serveur. Ceux d'un serveur retiré sont oubliés.
- **F343** — « Mentions seulement » : seuls me préviennent `@pseudo`, `@tous` et les réponses (et, dans une conversation réglée ainsi, les messages qui ne me mentionnent pas ne préviennent plus). « Tout » : chaque message prévient. « Rien » : ni notification, ni son de message, ni pastille de non-lus ; le lieu ne compte plus sur la carte du serveur, dans la pastille de l'application ni sur l'accueil, et il porte une cloche barrée. Il reste lisible, et le serveur continue de compter ses non-lus.
- **F344** — Aucune notification et aucun son de message : quand la fenêtre du client est au premier plan et que le lieu du message est affiché ; pour un lieu réglé sur « Rien » ; en « Ne pas déranger » (F291) ; dans une conversation, pour le message d'un membre que j'ai bloqué (F337 ; dans un canal rien ne change, F338) ; quand « Notifications système » est décoché (la notification seule : le son suit ses propres réglages, F358).
- **F345** — Une notification montre l'auteur, le lieu (« {serveur} · #{canal} », « {serveur} · {groupe} », ou « {serveur} · message privé ») et un aperçu : l'extrait du message au sens de F193, 100 caractères au plus (spoiler masqué, pseudos actuels, nom du premier fichier pour un message sans texte). Avec « Masquer l'aperçu » coché, l'aperçu est remplacé par « Nouveau message ».
- **F346** — Un clic sur la notification ramène la fenêtre au premier plan, même cachée dans la zone de notification (F350), et ouvre le serveur et le lieu du message. Si le lieu n'existe plus, le serveur s'ouvre.
- **F347** — La notification est muette : seul le son d'interface joue (F360), pour ne pas doubler.
- **F348** — Au premier lancement, le client demande au système l'autorisation de notifier. Si elle est refusée, l'onglet « Notifications » affiche « Les notifications sont bloquées par le système. » et « Ouvrir les réglages du système », qui ouvre la page concernée. Là où le système n'offre pas de notification au client : « Indisponible sur ce système. ».
- **F349** — L'onglet « Notifications » des réglages regroupe : « Notifications système » (coché par défaut), l'état de l'autorisation (F348), « Niveau par défaut » (F342), « Me notifier pour @tous » (coché par défaut), « Me prévenir quand on répond à mes messages » (F216), « Masquer l'aperçu » (décoché par défaut). Tout est gardé d'un lancement à l'autre.

### Rester en arrière-plan (§ 4)

- **F350** — Un réglage du client, onglet « Apparence » : « La croix réduit dans la zone de notification », coché par défaut. Coché, fermer la fenêtre la cache : le client reste lancé et connecté, l'appel vocal et le partage d'écran continuent, les notifications arrivent. Décoché, fermer la fenêtre quitte le client. Là où l'icône de F351 n'existe pas, le réglage est grisé et la croix quitte.
- **F351** — Tant que le client tourne, une icône est présente près de l'horloge : barre des menus sous macOS, zone de notification sous Windows. Son image dit mon état vocal : hors vocal, en vocal, micro coupé, casque coupé (le casque coupé l'emporte ; un micro coupé par un admin s'affiche « micro coupé »). Elle change en moins d'une seconde.
- **F352** — Le menu de l'icône : « Ouvrir Disvoice » ; « Couper le micro » ou « Rétablir le micro » ; « Couper le son » ou « Rétablir le son » ; les quatre statuts, le mien coché ; « Quitter ». Chaque entrée fait ce que fait son bouton dans le client, sons compris (F137, F284) ; « Couper le micro » est inactif quand un admin m'a coupé. Le menu suit la langue du client. Un clic sur l'icône rouvre la fenêtre ; le clic droit ouvre le menu.
- **F353** — La fenêtre cachée revient, à sa place et sur l'écran où elle était : par un clic sur l'icône, « Ouvrir Disvoice », un clic sur l'icône du Dock (macOS), un second lancement du client, un clic sur une notification (F346) ou un lien d'invitation.
- **F354** — L'icône du Dock (macOS) ou de la barre des tâches (Windows) porte une pastille : le nombre de mentions personnelles, de réponses (F216) et de messages privés non lus sur tous les serveurs connectés, hors lieux réglés sur « Rien » (« 99+ » au-delà de 99) ; un point quand il n'y a que des non-lus ordinaires ; rien quand tout est lu. L'icône de zone de notification porte un point dans les deux premiers cas, là où le système le permet. La pastille suit en direct.
- **F355** — Deux réglages du client, onglet « Apparence » : « Lancer Disvoice au démarrage de la session », décoché par défaut, et sous lui « Démarrer réduit », actif seulement quand le premier est coché et que l'icône de F351 existe sur ce système. Lancé par la session avec « Démarrer réduit », le client démarre sans montrer sa fenêtre, icône seule. La case montre l'état réel du système : si le lancement est retiré depuis les réglages du système, elle se décoche.
- **F356** — « Quitter » du menu de l'icône et la commande Quitter de l'application ferment vraiment le client, quel que soit le réglage de F350 : il quitte le vocal et se déconnecte.

### Réglage des sons (§ 5)

- **F357** — Sous la case « Sons d'interface » et son volume, l'onglet « Audio et micro » liste tous les sons, rangés en cinq catégories, chacun avec son interrupteur (activé par défaut) et un bouton « Écouter » : « Arrivées et départs en vocal » (arrivée, départ, déplacé dans mon salon, déplacé hors de mon salon) ; « Micro et casque » (micro coupé, micro rétabli, casque coupé, casque rétabli) ; « Messages et mentions » (mention, message privé, message) ; « Actions d'admin » (micro coupé par un admin, micro rétabli par un admin, sorti du vocal, expulsé, banni, nommé admin, rôle admin retiré, profil modifié par un admin) ; « Partage d'écran » (partage démarré, partage arrêté par un admin). Les choix sont gardés d'un lancement à l'autre.
- **F358** — Chaque catégorie a son interrupteur, qui coupe tous ses sons d'un coup sans toucher à leurs interrupteurs : rétablie, chaque son retrouve son réglage. Un son joue si « Sons d'interface », sa catégorie et lui-même sont activés, et si les règles existantes le permettent (casque coupé, F138 ; « Ne pas déranger », F291). Les sons existants gardent leurs déclencheurs.
- **F359** — « Écouter » joue le son une fois, au volume réglé, sur la sortie choisie, quels que soient les interrupteurs et le statut.
- **F360** — Deux sons nouveaux, distincts de tous les autres (F138). « Message privé » : pour un message d'une conversation qui me prévient (F341 à F344). « Message » : pour un message ordinaire d'un canal réglé sur « Tout » ; il est plus discret, joué à la moitié du volume des autres. Un message joue un seul son, dans cet ordre : « Message privé » dans une conversation, sinon « Mention » s'il me mentionne ou me répond (F115, F215), sinon « Message ». Aucun son à l'envoi.

### Photo du serveur (§ 6)

- **F361** — Un admin choisit la photo du serveur depuis le menu du serveur (F65), « Photo du serveur ». Les règles sont celles de la photo de profil (F297, F298) : PNG, JPEG ou WebP reconnus par le début du fichier, pas de GIF, 2 Mo au plus avant traitement ; le client applique l'orientation, recadre en carré, réduit à 256 px et retire les métadonnées, montre le résultat, et « Enregistrer » l'envoie. Les refus sont ceux de F297, avec « photo du serveur ». Le serveur vérifie le rôle, le poids (256 Kio au plus) et le début du fichier, sans rien décoder. Un membre est refusé.
- **F362** — Un admin retire la photo depuis le même menu, après « Retirer la photo ? » (F377). Le serveur revient à ses initiales.
- **F363** — La photo remplace les initiales du serveur partout où elles apparaissent : carte de l'accueil (F169) et accueil calme, cartes de « Vos serveurs » (F174), en-tête du panneau des salons (F180). Elle garde la forme des initiales. Un changement se voit chez les connectés sans relancer. Pour un serveur qui n'est pas connecté, le client montre la dernière photo qu'il en a reçue, gardée dans son dossier ; à la connexion suivante, il la met à jour ou l'efface.
- **F364** — Le réglage « Masquer les photos » (F301) masque aussi la photo des serveurs : initiales partout, rien n'est téléchargé.
- **F365** — La photo du serveur compte dans le quota total, dans aucun quota de membre ; quota atteint : le refus de F259. La vue du stockage a une ligne « Photo du serveur ». L'ancienne photo est effacée du disque. Ni la rétention ni les nettoyages n'y touchent. Elle ne se télécharge qu'avec le jeton de la session (F230).
- **F366** — Le serveur peut désactiver la photo du serveur (F367) : elle n'est plus affichée ni modifiable, « Photo du serveur » disparaît du menu ; la photo enregistrée est gardée et revient à la réactivation.

### Serveur, stockage, MCP (§ 6)

- **F367** — Le fichier de configuration a une section `[direct_messages]` : `enabled` (messages privés, activés par défaut), `groups` (groupes, activés par défaut), `keep` (rétention : `"forever"` par défaut, ou 7, 30, 90 ou 365 jours, comme F258) ; et, à côté du nom du serveur, `server_photo` (activée par défaut). Tout s'applique à chaud. Désactiver n'est pas une suppression au sens de F89 ; raccourcir `keep` en est une quand des messages partiraient tout de suite, comme en F258. Ces réglages ne se font que par le fichier (donc aussi par le MCP), pas par le menu admin du client.
- **F368** — La rétention des messages privés est une seule durée pour toutes les conversations du serveur, sans réglage par conversation. Elle passe par la mécanique de F258 : au démarrage, toutes les heures et aussitôt après un changement ; un message plus vieux que la durée part avec ses fichiers ; un message épinglé est épargné. Les participants voient les messages partir sans relancer.
- **F369** — La vue du stockage a une ligne « Messages privés » : nombre de conversations, de messages, de fichiers, et leur poids. Rien d'autre n'en est montré : les conversations sont absentes de la liste par canal et des plus gros fichiers.
- **F370** — Nettoyage, depuis l'onglet « Stockage » : « Supprimer les messages privés de plus de N jours ». Il montre d'abord ce qui va partir (« 1 240 messages, 85 fichiers, 310 Mo »), sans rien montrer du contenu, et demande une confirmation. Il retire les mêmes messages que retirerait une rétention de N jours, par la même mécanique, épinglés épargnés. Les autres nettoyages de F256 ne touchent à aucune conversation. Un membre est refusé.
- **F371** — Le MCP lit et règle `[direct_messages]` et `server_photo` par le fichier de configuration ; `read_storage` donne la ligne « Messages privés » et dit si le serveur a une photo, avec son poids ; `plan_cleanup` et `apply_cleanup` prennent la purge de F370, refusée sans `allow_deletions`. Le bot la prend aussi, avec sa confirmation habituelle (F262). Ni le MCP, ni le bot, ni la ligne de commande n'ouvrent, ne listent ni ne lisent une conversation, et un message privé qui leur est écrit reste sans réponse.

### Amis en ligne (§ 7)

- **F372** — L'accueil, calme ou non, a une section « Amis en ligne » : pour chaque serveur connecté, dans l'ordre de `servers.json`, les autres membres que je vois « En ligne », « Absent » ou « Ne pas déranger », chacun avec sa photo ou ses initiales, son pseudo et la pastille de son statut (F285). Un membre Invisible n'y est pas (F286). Une même personne présente sur deux serveurs apparaît deux fois, sous son pseudo de chaque serveur. Un serveur où je suis seul en ligne n'est pas listé ; sans personne nulle part, la section n'apparaît pas.
- **F373** — Dans un serveur, les membres sont triés par nombre de messages échangés avec moi dans notre message privé à deux, du plus grand au plus petit (les groupes ne comptent pas), puis par pseudo, sans tenir compte de la casse ni des accents ; ceux avec qui je n'ai aucun message privé viennent après, par pseudo.
- **F374** — Un membre en vocal dans un salon que je vois affiche « en vocal dans {salon} » ; un clic sur ce texte ouvre le serveur et rejoint le salon (F169). Dans un salon que je ne vois pas, rien ne s'affiche.
- **F375** — 10 membres au plus par serveur, puis « Voir tout ({n}) », qui déplie le reste. Un clic sur un membre ouvre le serveur sur notre message privé (F322) ; si les messages privés sont désactivés, ou si l'ouverture est refusée (« MP impossible. », quelle qu'en soit la raison), sa fiche s'ouvre à la place.

### Profil plus fluide (§ 7)

- **F376** — Dans la page de profil, le pseudo et l'accroche s'enregistrent quand je quitte le champ ou que j'appuie sur Entrée ; un lien, dès qu'il est ajouté ou retiré. « Enregistré ✓ » s'affiche deux secondes à côté du champ. Les boutons « Enregistrer » de ces champs disparaissent. Une valeur inchangée n'envoie rien. En cas de refus (pseudo déjà pris, valeur invalide), le message s'affiche à côté du champ et l'ancienne valeur y revient. La photo garde son aperçu et son « Enregistrer » (F298).
- **F377** — « Retirer la photo » ouvre une petite boîte « Retirer la photo ? » avec « Annuler » et « Retirer » ; Échap annule. Il en va de même pour la photo du serveur (F362) et pour un admin qui retire la photo d'un membre (F302).
- **F378** — La fiche d'un autre membre porte, sous son profil : « Envoyer un message privé », qui ferme la fiche et ouvre la conversation (F322) ; et « Bloquer » ou « Débloquer » (F335). « Envoyer un message privé » est absent quand les messages privés sont désactivés, et grisé avec son explication quand le membre les refuse (F339) ou qu'il est banni (« Vous ne pouvez plus écrire à {pseudo}. », F332). Ma propre fiche n'a ni l'un ni l'autre.

### Rôles (ajouts V1.8)

| Action | Membre | Admin |
| --- | --- | --- |
| Ouvrir un message privé, créer un groupe, y écrire, y envoyer des fichiers | Oui | Oui |
| Lire une conversation dont on n'est pas participant | Non | Non |
| Écrire à un membre qui refuse les messages privés, sans conversation déjà ouverte | Non | Oui |
| Écrire à un membre qui m'a bloqué | Non | Non |
| Ajouter, retirer un participant, renommer un groupe | Son gestionnaire | Son gestionnaire |
| Quitter un groupe, masquer une conversation | Oui | Oui |
| Supprimer ou modifier son message dans une conversation | Oui | Oui |
| Supprimer le message d'un autre dans une conversation | Non | Non |
| Épingler dans une conversation dont on est participant | Oui | Oui |
| Bloquer, débloquer un membre ; refuser les messages privés | Oui | Oui |
| Choisir ou retirer la photo du serveur | Non | Oui |
| Voir le poids des messages privés, purger les anciens | Non | Oui |
| Désactiver messages privés, groupes, photo du serveur ; fixer la rétention (fichier de configuration) | Non | Oui |

### Choix techniques V1.8

| Brique | Choix V1.8 |
| --- | --- |
| Conversation | Un lieu de chat de plus, désigné par un `ChannelId` et rangé dans la table des canaux sous un genre à part, avec une table de participants ; elle n'entre jamais dans la disposition du serveur. Tout le chat existant sert tel quel |
| Droit de lire | Par participant, avec un plancher d'arrivée par participant ; une fonction pure, dans le module des droits |
| Blocage, refus des messages privés | Enregistrés par le serveur, par identité ; appliqués par lui seul |
| « écrit… », accusé de lecture | Diffusés aux seuls participants ; « écrit… » n'est jamais gardé |
| Niveaux de notification | Réglages du client, par serveur ; le serveur n'en sait rien |
| Notifications, icône, pastille, démarrage | `crates/platform`, derrière des traits de `client-core` ; macOS : `NSStatusItem`, `UNUserNotificationCenter`, pastille du Dock, `SMAppService` ; Windows : `Shell_NotifyIconW`, toasts WinRT, `ITaskbarList3`, clé `Run` (prototypes) |
| Photo du serveur | Le transport et les vérifications de la photo de profil, avec une cible d'envoi de plus |

### Exigences non fonctionnelles V1.8

Celles de la V1.7 ne changent pas. Les cibles marquées « prototype » sont à vérifier par T116 à T118 de [PLAN.md](PLAN.md) avant les tâches qui en dépendent.

| Exigence | Cible V1.8 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Liste des conversations d'un membre qui en a 1 000 | première page en moins de 50 ms (prototype) |
| Non-lus à la connexion, 1 000 conversations et 1 000 000 de messages privés | calcul en moins de 50 ms (prototype) |
| Passe de rétention sur 1 000 000 de messages privés | le WebSocket répond en moins de 50 ms au p95 pendant la passe (prototype) |
| Poids d'un message privé dans la base | moins de 1,2 fois celui du même message dans un canal (prototype) |
| Icône de zone de notification | image changée en moins de 1 s après un changement d'état vocal ; fenêtre revenue en moins de 500 ms après le clic (prototype) |
| Client caché dans la zone de notification, hors vocal | moins de 1 % d'un cœur en moyenne sur une minute (prototype) |
| Notification | affichée moins de 1 s après la réception du message (prototype) |
| Mémoire du client | inchangée : < 150 Mo |
| Image Docker du serveur | inchangée : < 50 Mo |
| Le serveur | ne décode aucune photo, ne contacte aucun site, n'écrit aucun contenu de message privé dans ses journaux |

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

La V1.5 fait entrer dans le périmètre la mise en forme des messages (le « Markdown » écarté en V1, réduit à F190 et F191), les liens cliquables, les emojis et les réactions, les réponses, les messages épinglés et la recherche dans l'historique d'un serveur. Restent dehors : fichiers, images, avatars, messages privés, notifications système, couleurs dans les blocs de code, aperçu des liens, emojis personnalisés, texte cliquable qui cache une adresse, recherche sur plusieurs serveurs à la fois, liste des membres hors ligne, et tout ce que la feuille de route place après la 1.5.

La V1.6 fait entrer dans le périmètre le partage de fichiers : images et pièces jointes dans le chat, banque de GIF tenue par le serveur, vue du stockage, nettoyage, rétention et quotas. Restent dehors : spoiler sur une image, zoom dans la visionneuse, réduction des GIF, lecture des images par le bot, lien public vers un fichier, banque de GIF publique (Klipy, GIPHY…), favoris de GIF par membre, aperçu ou lecture d'un PDF, d'un son ou d'une vidéo, sauvegarde et restauration des fichiers, avatars, messages privés, et tout ce que la feuille de route place après la 1.6.

La V1.7 fait entrer dans le périmètre le profil des membres : pseudo changé depuis le client, statut (quatre valeurs, absence automatique), accroche, liens vers une liste fixe de sites, photo de profil (les « avatars » écartés jusque-là), fiche d'un membre, nombre total de membres. Restent dehors : bannière, couleur d'accent, pronoms, fuseau horaire, activité en cours, texte libre de statut, statut automatique « en jeu », recadrage de la photo à la main, photo animée, liens vers un site hors de la liste, liste des membres hors ligne, copie d'un profil entre serveurs, modification d'un profil par le MCP ou le bot, et tout ce que la feuille de route place après la 1.7.

La V1.8 fait entrer dans le périmètre les messages privés (écartés depuis la V1), à deux ou en groupe de 10 au plus, le blocage entre membres, les notifications système, l'arrière-plan avec icône de zone de notification, pastille et lancement au démarrage, la liste « Amis en ligne », le réglage son par son, la photo du serveur et la sauvegarde automatique du profil. Restent dehors : appels et vocal dans un message privé, chiffrement de bout en bout, demande d'accord avant un premier message privé, messages d'un membre bloqué repliés dans les canaux, notifications sur mobile, bannière de serveur, conversations entre serveurs, liste des membres hors ligne (hors recherche du « + »), accusés de lecture et « écrit… » dans les canaux, réglage de rétention par conversation, réponse depuis la notification, sons personnalisés, recadrage à la main, lecture ou envoi de messages privés par le MCP, le bot ou la ligne de commande, et tout ce que la feuille de route place après la 1.8.
