# Disvoice V1.1 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.1

La V1.1 s'ajoute à la V1. Les choix fonctionnels viennent de `docs/v1.1/spec.md` ; le découpage en tâches est dans [v1.1/history.md](../v1.1/history.md).

### Exigences V1 modifiées

- **F50 (modifiée)** — Le serveur lit un fichier TOML au démarrage : nom, réseau (adresse, ports), nombre maximum d'utilisateurs, débit audio par défaut, admins (clés publiques), bannissements, catégories et canaux. Le mot de passe n'y figure plus.
- **F51 (étendue)** — Le fichier fourni par défaut et le fichier réécrit par le serveur sont entièrement commentés, pour qu'un LLM les comprenne sans autre doc.
- **F52 (remplacée)** — Le fichier est le miroir vivant de l'état du serveur. Base vide : elle est créée depuis le fichier. Ensuite, un changement du fichier est appliqué à la base, et un changement fait depuis un client est réécrit dans le fichier (F76 à F84).

### Historique des canaux et non-lus

- **F53** — Chaque canal a un réglage d'historique : « complet » ou « depuis l'arrivée ». Valeur par défaut : « depuis l'arrivée », pour les nouveaux canaux comme pour les canaux existants (migration).
- **F54** — En « depuis l'arrivée », un utilisateur ne reçoit que les messages postés après sa première connexion au serveur. Le serveur applique la règle sur toutes les pages de l'historique. *Modifiée en V1.16.*
- **F55** — En « depuis l'arrivée », un message antérieur à l'arrivée n'atteint jamais l'utilisateur : ni sa modification, ni sa suppression ne lui sont envoyées, et il ne peut pas le marquer comme lu. *Modifiée en V1.16.*
- **F56** — Quel que soit le réglage, les messages antérieurs à l'arrivée d'un utilisateur ne comptent jamais comme non-lus. *Modifiée en V1.16.*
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

- **F73** — Un canal, texte ou vocal, peut être « réservé aux admins ». Le réglage se fait dans le client et dans le fichier de configuration. Un membre est refusé. *Remplacée en V1.16 par F604.*
- **F74** — Un canal réservé est invisible et inaccessible aux membres : liste des canaux, historique, non-lus, présence vocale, « qui parle », envoi de messages et entrée en vocal. Pour un membre, ce canal n'existe pas. *Remplacée en V1.16 par F604.*
- **F75** — Les changements à chaud sont suivis : un membre promu voit aussitôt les canaux réservés, un admin rétrogradé les perd et quitte leur vocal, un canal qui devient réservé fait sortir les membres de son vocal.

### Fichier de configuration miroir

- **F76** — Le fichier décrit : catégories et canaux (identifiant stable, nom, ordre, type, débit, historique, réservé aux admins), réglages du serveur (nom, nombre maximum d'utilisateurs, débit par défaut), admins (clés publiques) et bannissements (clé publique, définitif ou date de fin). *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.7.* *Étendue en V1.8.* *Modifiée en V1.16.*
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
- **F87** — Outil « lire la configuration » : rend le même TOML que le fichier. *Modifiée en V1.16.*
- **F88** — Outil « plan » : dit en clair ce qui va changer, par exemple « supprime #général et ses 340 messages », sans rien modifier. *Modifiée en V1.16.*
- **F89** — Outil « appliquer » : refuse toute suppression sans l'option explicite `allow_deletions`, et refuse si l'état du serveur a changé depuis la lecture. *Modifiée en V1.16.*
- **F90** — Outils : lister les connectés, expulser, bannir et débannir. *Étendue en V1.7.* *Étendue en V1.8.* *Modifiée en V1.16.*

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
