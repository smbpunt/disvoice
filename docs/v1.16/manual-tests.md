# Disvoice V1.16 — Essais à la main

Partie V1.16 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Rien ici ne bloque une tâche ; triés par T281.

## Étape 151

- **T265.1** — Un admin et un membre ; le membre est en vocal et partage son écran. Réserver le canal aux admins : le membre sort avec la raison, son partage s'arrête, le canal disparaît chez lui.
- **T265.2** — Par le fichier de configuration, retirer un admin et réserver un canal en même temps : il perd les deux d'un coup, sans revoir le canal.
- **T266.1** — Avec un admin puis un membre, ouvrir le menu d'un message, la fiche d'un membre, la file et le menu du serveur : les mêmes entrées qu'avant.
