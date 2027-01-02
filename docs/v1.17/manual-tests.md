# Disvoice V1.17 — Essais à la main

Partie V1.17 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Rangée le 02/01/2027 par T293 : 18 essais, dont T287.1 et T287.2 faits à la publication de la `0.17.0-beta.1`. Trois sont essentiels avant la stable.

## Préparation

- Serveur, application et musique en `0.17.0-beta.1`, sur une **copie** des données d'un vrai serveur `0.16`, jamais sur le vrai.
- Un conteneur Docker, sur le NAS si possible, avec le dossier `data/` monté en entier.
- Deux comptes admins. L'application `0.16.0-beta.1` gardée à côté.

## Essentiels avant la stable

Une séance, dans cet ordre. Avec quelques jours d'usage sans défaut bloquant, ils suffisent pour publier la `0.17.0`.

- **T291.1** (Docker) — Mettre à jour un vrai conteneur dont le fichier annoté vient d'une version plus ancienne : les options nouvelles apparaissent avec leur commentaire et les valeurs en place, le reste est identique, une ligne de journal `options added to …` les cite. Un second redémarrage n'écrit rien.
- **T283.1** — Sur ce serveur, se connecter avec la nouvelle application et un compte existant : même identité, mêmes rôles, anciens messages lisibles, la voix passe à deux.
- **T283.2** — Lancer l'application `0.16.0-beta.1` sur ce serveur : elle annonce une version incompatible et n'insiste pas.

## À la publication

L'orchestrateur les fait avec Bastien, au moment de chaque version.

- **T287.1** — Avant le tag, lancer « Release » à la main sur `main` : « Channels (dry run) » vert, décision dans le résumé, rien de publié. **Fait le 02/01/2027** pour la `0.17.0-beta.1`.
- **T287.2** — À la `0.17.0-beta.1` : les deux images `:beta`, la préversion `beta` avec ses deux fichiers et sa version, le tag git `beta`. **Fait le 02/01/2027**.
- **T287.3** — À la `0.17.0-beta.2`, s'il y en a une : fichiers et texte de `beta` remplacés, tag git `beta` déplacé par le workflow.
- **T287.4** — À la `0.17.0` : `stable` et `latest` sur Docker Hub, les deux liens `releases/latest/download/…`.

## Les autres

Ils ne bloquent pas la stable.

### Application, seul puis à deux admins

- **T289.2** — Nouvelle application devant un serveur `0.16` : « demandez à son admin de le mettre à jour ».
- **T288.1** — En admin, changer une limite de stockage, une limite vidéo, puis un réglage d'aperçus : chacun est gardé, les autres ne bougent pas, un second admin connecté voit les nouvelles valeurs.
- **T289.3** — Deux admins dans l'onglet Stockage : l'un change la taille maximale, l'autre le quota par membre sans actualiser. Les deux valeurs restent.
- **T288.2** — Sortir un canal de sa catégorie, puis retirer le mot de passe du serveur : les deux marchent comme avant.

### Serveur

- **T286.1** (Docker) — Ajouter un bloc `[[channels]]` sans `id`, `disvoice.toml` monté seul, puis son dossier monté en `:ro` avec les données ailleurs ; redémarrer trois fois. Le serveur démarre, un avertissement par démarrage, un seul canal.
- **T286.2** (Docker, Linux) — `disvoice.toml` en `0600` appartenant à l'utilisateur du conteneur, puis une limite changée depuis l'application : le fichier est réécrit, toujours en `0600` et au même propriétaire.
- **T283.3** — Seulement si un proxy est devant le serveur : la connexion passe en TCP direct (X263).

### Plus tard, quand une version le permettra

- **T284.1** (NAS, Docker ; dès qu'une version change le format de la base) — Mettre à jour, puis relancer l'image d'avant (`0.17` ou plus) : copie dans `data/backups/`, refus clair dans `docker logs`. Suivre le [README](../../README.md#mettre-à-jour-et-revenir-en-arrière) à la lettre fait redémarrer l'ancien serveur.
- **T293.1** (Docker ; dès qu'une version ajoute une option) — Revenir à l'image d'avant sans toucher au fichier : le serveur s'arrête et cite l'option inconnue et sa ligne. Une fois l'option retirée, il redémarre avec les mêmes réglages.
- **T289.1** (à la prochaine rupture) — Application trop ancienne pour le serveur : « mettez l'application à jour », sans nouvelle tentative.
- **T290.1** (à partir de la `0.18`) — Programme de musique laissé en `0.17.0` avec un serveur `0.18` : lancer une musique et une recherche. Les deux marchent ; le journal dit au plus `the server is newer, message ignored`.
