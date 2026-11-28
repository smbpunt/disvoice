# Disvoice V1.1 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.1. Il sert d'entrée à l'agent qui rédige la spec technique.

## Consigne pour l'agent

Lis d'abord `docs/SPEC.md`, `docs/PLAN.md`, `docs/PROTOCOL.md` et `CLAUDE.md`. Ensuite :

- mets à jour `docs/SPEC.md` : nouvelles exigences F numérotées et nouveau périmètre ;
- ajoute dans `docs/PLAN.md` une étape « V1.1 » découpée en tâches T7… au format des tâches existantes, avec les décisions ci-dessous dans « Décisions prises en cours de route ».

N'implémente rien.

Le découpage respecte les sections « Règles de code » et « Conception » de `CLAUDE.md` : logique pure séparée du réseau et de la base, droits vérifiés à un seul endroit, protocole modifié uniquement dans `crates/protocol` avec `docs/PROTOCOL.md` à jour. Pour chaque tâche, indique les fichiers concernés et celles qui peuvent tourner à deux en parallèle sur des fichiers disjoints.

Chaque nouvelle exigence F a au moins un test, et les tests d'intégration démarrent un vrai serveur. Les points non vérifiables automatiquement (rendu de l'interface, sons à l'oreille, réponses d'un vrai LLM) sont listés comme tels.

## 1. Historique des canaux et non-lus

- Nouveau réglage par canal : « Historique : complet » ou « depuis l'arrivée ».
- « Depuis l'arrivée » : l'utilisateur ne voit que les messages postés après sa première connexion au serveur (date de création de l'utilisateur). Le serveur applique la règle, pagination comprise.
- Valeur par défaut : « depuis l'arrivée », pour les nouveaux canaux comme pour les canaux existants (migration).
- Réglable par un admin dans le client et dans le fichier de configuration (§ 8).
- Correction du bug : aujourd'hui, un nouvel utilisateur voit tout l'historique en non-lu. Désormais, quel que soit le réglage, les messages antérieurs à son arrivée ne comptent jamais comme non-lus.

## 2. Sons du canal vocal

- Un son court quand quelqu'un rejoint ou quitte mon canal vocal, et quand moi je rejoins ou quitte un canal.
- Sons générés dans le code (aucun fichier audio, aucune licence), mixés localement, jamais envoyés aux autres.
- Dans les réglages : case « Sons d'interface » et volume.
- Aucune allocation ni verrou dans les callbacks audio.

## 3. Page de réglages

- Les petits boutons en bas à gauche (Réglages audio, Identité, Jeton admin / Administration, Logs) sont remplacés par une seule icône engrenage.
- L'engrenage ouvre une page plein écran avec des onglets à gauche :
  - **Audio et micro** : tous les réglages audio et micro sur une même page (périphériques, gain, seuil et niveau, bruit, écho, sons d'interface).
  - **Identité** : export et import, avec une explication en langage simple (à quoi sert le fichier, ce qu'on perd sans lui, où le garder).
  - **Journaux** : lecture des logs dans l'appli. On y voit les dernières lignes, mises à jour en direct tant que la page est ouverte, avec un filtre par niveau et des boutons « Copier » et « Ouvrir le fichier ».
- Administration et jeton admin, qui sont propres à chaque serveur, passent dans un menu sur le nom du serveur, en haut de la liste des canaux.

## 4. Serveur protégé par mot de passe

- Si le serveur demande un mot de passe et que l'utilisateur n'en a pas saisi, le client affiche « Serveur protégé par mot de passe. Veuillez le saisir. »
- « Mot de passe du serveur incorrect » reste réservé à un mot de passe faux.
- Une tentative sans mot de passe ne compte pas comme un échec dans la limite de tentatives par IP.

## 5. Popups

- Un clic hors d'une popup la ferme si l'utilisateur n'a rien modifié.
- S'il a modifié quelque chose, le clic extérieur ne fait rien.
- L'alerte d'empreinte de certificat ne se ferme jamais par un clic extérieur.
- Échap garde son comportement actuel.

## 6. Retirer un serveur

- « Retirer un serveur » demande une confirmation.

## 7. Formulaires

- Tab et Maj+Tab passent d'un champ à l'autre dans tous les formulaires (ajout de serveur, mot de passe, administration…).
- Entrée valide le formulaire.

## 8. Administration par fichier de configuration et MCP

But : pouvoir donner la configuration du serveur à un LLM pour qu'il l'administre.

### Le fichier

- Un fichier TOML décrit l'état du serveur, entièrement commenté pour qu'un LLM le comprenne sans autre doc (dans l'esprit de F51).
- Il gère :
  - canaux et catégories : création, nom, ordre, type, débit, réglage d'historique (§ 1), réservé aux admins (§ 9) ;
  - réglages serveur : nom, nombre maximum d'utilisateurs, débit par défaut ;
  - admins ;
  - bannissements, avec leur durée.
- Le mot de passe du serveur n'est jamais dans le fichier :
  - il se change dans le client ;
  - pour un serveur neuf, il vient de la variable d'environnement `DISVOICE_INITIAL_PASSWORD`, lue seulement quand la base est vide ;
  - le champ `password` du TOML actuel disparaît.
- Les réglages réseau (ports, adresses) restent dans le fichier mais ne s'appliquent qu'au redémarrage, et le fichier le dit.
- Chaque canal et chaque catégorie porte un identifiant stable, pour distinguer un renommage d'une suppression suivie d'une recréation.
- Cela remplace F52 (« la base fait foi après le premier démarrage »).

### Fichier miroir surveillé

- Le fichier sur le disque du serveur est un miroir vivant de l'état.
- Une modification faite depuis le client réécrit le fichier, sans perdre les commentaires.
- Une modification du fichier est appliquée à chaud, sans redémarrage.
- Un fichier invalide est ignoré, avec une erreur claire dans les logs, et n'est pas écrasé.
- Un élément absent du fichier est supprimé. Un canal supprimé perd son historique.
- Avant chaque application qui supprime quelque chose, le serveur sauvegarde la base (copie horodatée, les 10 dernières gardées) et l'indique dans les logs.

### MCP

- Nouveau binaire `disvoice-mcp` (stdio), lancé chez l'admin, à côté de son LLM.
- Il se connecte au serveur à distance, par le WebSocket, comme un client admin. Les droits restent vérifiés par le serveur, au même endroit que pour le client. Ça fonctionne avec un serveur sur un VPS ou sous Docker.
- Il utilise une identité dédiée créée par `disvoice-mcp init` :
  - une identité n'a qu'une session à la fois, donc réutiliser celle de l'utilisateur déconnecterait son client ;
  - sa clé publique est ajoutée aux admins, par le fichier ou depuis le client ;
  - elle apparaît comme un utilisateur pendant qu'elle est connectée.
- Outils :
  - lire la configuration courante (le même TOML que le fichier) ;
  - « plan » : ce qui va changer, en clair, par exemple « supprime #général et ses 340 messages » ;
  - « appliquer » : refuse toute suppression sans l'option explicite `allow_deletions` ;
  - lister les connectés ;
  - expulser ;
  - bannir et débannir.
- Le fichier miroir, le MCP et le bot (§ 9) partagent le même format et le même moteur de différence et d'application.
- Documenter l'installation du MCP dans un client LLM (par exemple Claude Code).

## 9. Bot LLM administrateur

But : discuter directement avec un LLM dans un canal d'administration du serveur. L'admin du serveur fournit son propre LLM (clé API ou modèle local).

### Canal réservé aux admins

- Nouveau réglage de canal (texte ou vocal) : « réservé aux admins ».
- Le serveur le rend invisible et inaccessible aux membres : liste des canaux, historique, non-lus, présence vocale et envoi de messages.
- Le réglage sert aussi de salon admin entre humains.
- Réglable dans le client et dans le fichier (§ 8).

### Le bot

- Nouveau binaire `disvoice-bot`, processus séparé : conteneur optionnel dans le `docker-compose`, ou lancé chez l'admin. Le serveur lui-même ne contacte toujours aucun service externe.
- Il se connecte comme un client, avec sa propre identité dédiée, distincte de celle du MCP. Cette identité est déclarée admin, comme pour le MCP.
- Il ne lit qu'un canal, réservé aux admins, désigné dans sa configuration. Il n'obéit qu'aux admins, et ce statut vient du serveur. Il ne lit jamais les autres canaux, pour limiter l'injection de prompt.
- Outils : les mêmes que le MCP (lire la config, plan, appliquer, lister les connectés, expulser, bannir et débannir), sur le même moteur.
- Confirmation des actions destructives : le bot poste le plan en clair et n'applique une suppression, une expulsion ou un bannissement qu'après la réponse explicite d'un admin dans le canal.
- Fournisseurs : l'API Anthropic et toute API compatible OpenAI (OpenAI, Mistral, Ollama et autres modèles locaux). Fournisseur, URL, modèle et clé se choisissent dans sa configuration.
- La clé API est un secret : elle est fournie par variable d'environnement, jamais écrite dans le fichier miroir ni dans les logs.
- Le contexte de conversation est formé des derniers messages du canal.
- La réponse s'affiche au fil de l'eau en éditant le message du bot. Une réponse de plus de 2 000 caractères est découpée en plusieurs messages.
- Garde-fous de coût : nombre maximum de requêtes par minute et taille maximale du contexte, réglables. Une erreur de l'API (clé invalide, quota, réseau) est expliquée dans le canal.
- Tests : avec un faux fournisseur LLM qui renvoie des réponses et des appels d'outils scénarisés, contre un vrai serveur.

### Périmètre

- La spec V1 met « bots et API publique » hors périmètre. La V1.1 y fait entrer le MCP admin et ce bot admin unique.
- Les bots non admins qui discutent dans les canaux publics restent hors périmètre.
- MCP et bot sont tous les deux dans la V1.1. Le bot est la dernière tâche et réutilise le moteur d'outils du MCP.
