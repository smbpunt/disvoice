# Disvoice V1.6 — Essais à la main

Partie V1.6 de [ESSAIS.md](../ESSAIS.md).

## 10. V1.6

Rien ici n'est vérifié. Les cases « Revu » sont à Bastien. La liste se remplit tâche après tâche.

### T74 — code en anglais

- [ ] **T74.1** — Lancer le serveur sur un dossier de données vide : le jeton admin s'affiche dans les journaux, maintenant en anglais (« one-time admin token: … »), et il marche dans le client.
- [ ] **T74.2** — Sous Windows, lancer le client : il démarre, et un partage d'écran regardé s'affiche (le code Windows traduit n'a été compilé que par la CI).

### T76 — transport des fichiers

- [ ] **T76.1** — Construire l'image Docker du serveur avec la dépendance `hyper` (`docker build -t disvoice .` puis `docker image inspect disvoice --format '{{.Size}}'`) : elle reste sous 50 Mo. À faire une fois T78 fusionnée.
