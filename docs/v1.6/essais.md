# Disvoice V1.6 — Essais à la main

Partie V1.6 de [ESSAIS.md](../ESSAIS.md).

## 10. V1.6

Rien ici n'est vérifié. Les cases « Revu » sont à Bastien. La liste se remplit tâche après tâche.

### T74 — code en anglais

- [ ] **T74.1** — Lancer le serveur sur un dossier de données vide : le jeton admin s'affiche dans les journaux, maintenant en anglais (« one-time admin token: … »), et il marche dans le client.
- [ ] **T74.2** — Sous Windows, lancer le client : il démarre, et un partage d'écran regardé s'affiche (le code Windows traduit n'a été compilé que par la CI).

### T76 — transport des fichiers

- [ ] **T76.1** — Construire l'image Docker du serveur avec la dépendance `hyper` (`docker build -t disvoice .` puis `docker image inspect disvoice --format '{{.Size}}'`) : elle reste sous 50 Mo. À faire une fois T78 fusionnée.

### T75 — mémoire des images (prototype)

- [ ] **T75.1** — Windows : fil de 200 miniatures parcouru puis quitté ; mémoire au départ, au pic et 3 s après (Gestionnaire des tâches).
- [ ] **T75.2** — Windows : un GIF animé et un WebP s'affichent dans le fil et dans la visionneuse.
- [ ] **T75.3** — Windows : visionneuse ouverte et fermée 20 fois ; mémoire avant et après.
- [ ] **T75.4** — macOS : netteté des miniatures à la taille retenue sur un écran Retina, à l'œil.
- [ ] **T75.5** — macOS : un vrai survol anime le GIF, et l'animation s'arrête quand la souris sort.
- [ ] **T75.6** — macOS : mesure (a) refaite sur un écran externe à l'échelle 1 et à 60 Hz.

### T79 — préparation des images

À faire une fois T81 et T83 fusionnées (il faut l'envoi et l'affichage).

- [ ] **T79.1** — Joindre une vraie photo de téléphone prise en portrait : elle s'affiche droite, et le fichier téléchargé de l'autre côté n'a plus ni EXIF ni position GPS (`exiftool`).
- [ ] **T79.2** — Joindre une image de 8 000 px de côté : mémoire du client avant, pendant la préparation et 3 s après (Moniteur d'activité).
- [ ] **T79.3** — Joindre un WebP photo de quelques Mo : taille et format du fichier envoyé.

### T78 — transport des fichiers (serveur)

- [ ] **T78.1** — Envoyer puis télécharger un fichier proche de 10 Mo entre deux machines, sur un vrai réseau (à faire avec le client, après T81) : contenu identique, pas de coupure.
- [ ] **T78.2** — Serveur derrière un proxy ou un pare-feu (si tu en utilises un) : le WebSocket et les fichiers passent tous deux par le même port.
