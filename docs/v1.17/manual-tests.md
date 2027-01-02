# Disvoice V1.17 — Essais à la main

Partie V1.17 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Remplie au fil des tâches.

## Publication

- **T287.1** — Lancer « Release » à la main sur `main` : « Channels (dry run) » vert, décision dans le résumé, rien de publié.
- **T287.2** — À la `0.17.0-beta.1` : les deux images `:beta`, la préversion `beta` avec ses deux fichiers et sa version, le tag git `beta`.
- **T287.3** — À la `0.17.0-beta.2` : fichiers et texte de `beta` remplacés.
- **T287.4** — À la `0.17.0` : `stable` et `latest` sur Docker Hub, les deux liens `releases/latest/download/…`.

## Protocole 18

- **T283.1** — Mettre à jour serveur et client, se connecter avec un compte existant : même identité, mêmes rôles.
- **T283.2** — Lancer un client `0.16.0-beta.1` sur ce serveur : il annonce une version incompatible et n'insiste pas.
- **T283.3** — Seulement si un proxy est devant le serveur : la connexion passe en TCP direct (X263).

## Base de données

- **T284.1** (NAS, Docker) — Mettre à jour un serveur dont la base est plus ancienne, puis relancer l'image d'avant (`0.17` ou plus) : copie dans `data/backups/`, refus clair dans `docker logs`. Le suivre à la lettre fait redémarrer l'ancien serveur.

## Dossier en lecture seule

- **T286.1** (Docker) — Ajouter un bloc `[[channels]]` sans `id`, `disvoice.toml` monté seul, puis son dossier monté en `:ro` avec les données ailleurs ; redémarrer trois fois. Le serveur démarre, un avertissement par démarrage, un seul canal.

## Serveur entre versions

- **T288.1** — En admin, changer une limite de stockage, une limite vidéo, puis un réglage d'aperçus : chacun est gardé, les autres ne bougent pas, un second admin connecté voit les nouvelles valeurs.
- **T288.2** — Sortir un canal de sa catégorie, puis retirer le mot de passe du serveur : les deux marchent comme avant.

## Client entre versions

- **T289.1** — Application trop ancienne pour le serveur : « mettez l'application à jour », sans nouvelle tentative.
- **T289.2** — Serveur trop ancien (une bêta d'avant la `0.17.0`) : « demandez à son admin de le mettre à jour ».
- **T289.3** — Deux admins dans l'onglet Stockage : l'un change la taille maximale, l'autre le quota par membre sans actualiser. Les deux valeurs restent.

## Programme de musique entre versions

- **T290.1** (à partir de la `0.18`) — Programme de musique laissé en `0.17.0` avec un serveur `0.18` : lancer une musique et une recherche. Les deux marchent ; le journal dit au plus `the server is newer, message ignored`.
