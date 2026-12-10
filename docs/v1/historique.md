# Disvoice V1 — Tâches terminées

Partie V1 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1

Une tâche = un agent. Les tâches d'une même étape touchent des fichiers disjoints et peuvent tourner à deux en parallèle.

### Étape 1 — Socle (1 agent)

- [x] **T1** — Workspace, crate `protocol` **complet** (tous les messages de la V1, vocal compris, documentés dans `docs/PROTOCOL.md`), serveur : config TOML commentée (F50–F52), schéma SQLite, écoute WebSocket TLS, authentification par défi signé, mot de passe serveur Argon2, pseudo unique (F04), jeton admin du premier démarrage (F42), limite de tentatives par IP, nombre maximum d'utilisateurs. `client-core` : identité (F02, F03), connexion, épinglage du certificat. `client-cli` : commande de connexion. Tests d'intégration serveur réel + client.

### Étape 2 — Fonctions serveur (2 agents)

- [x] **T2a** — Canaux, catégories, rôles, modération, chat : F10, F11, F13, F30–F35, F40 (côté serveur), F41, tableau des rôles. API correspondante dans `client-core`, commandes dans `client-cli`, tests d'intégration (dont historique conservé après redémarrage).
- [x] **T2b** — Vocal : relais str0m dans le serveur, transport vocal dans `client-core`, présence dans les canaux vocaux (F12), débit par canal (F26), indicateur « qui parle » côté protocole (F25). `client-cli` envoie et reçoit des trames Opus synthétiques. Test d'intégration : trois clients dans un canal, chacun reçoit l'audio des deux autres.

### Étape 3 — Audio client et exploitation (2 agents)

- [x] **T3a** — Chaîne audio dans `client-core` : capture et lecture cpal, choix des périphériques (F22), Opus, activation vocale à seuil avec niveau du micro (F20), micro/casque coupés (F21), gain, réduction de bruit, annulation d'écho (F23), volume par utilisateur (F24), tampon de gigue adaptatif. Tests sur des signaux générés, sans carte son.
- [x] **T3b** — Reconnexion automatique avec retour dans le canal vocal (F08), un seul canal vocal actif tous serveurs confondus (F07), multi-serveurs (F06). Dockerfile et `docker-compose.yml`. Test de charge `disvoice-cli loadtest` : 50 clients en vocal sur plusieurs canaux, 5 locuteurs par canal, mesure de la mémoire serveur et du délai de relais.

### Étape 4 — Interface (1 agent à la fois)

- [x] **T4** — Prototype GPUI puis coquille de l'application : fenêtre, barre latérale des serveurs (F05), ajout d'un serveur (F01), alerte d'empreinte, liste des canaux par catégories avec participants (F10–F12), vue chat complète (F30–F35, non-lus). Si GPUI bloque après un essai sérieux, basculer sur Iced et le noter ici.
- [x] **T5** — Vocal dans l'interface : rejoindre/quitter, qui parle (F25), micro/casque (F21), réglages audio (F20, F22–F24), export/import d'identité (F03), menu admin (F13, F26, F40–F42, rôles, nom et mot de passe du serveur).

### Étape 5 — Recette (1 agent)

- [x] **T6** — Passe de bout en bout sur les critères de validation de la spec, corrections, README (installation Docker, lancement du client, limites connues), mise à jour de `docs/PROTOCOL.md`.
