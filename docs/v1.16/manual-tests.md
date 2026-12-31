# Disvoice V1.16 — Essais à la main

Partie V1.16 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Rien ici ne bloque une tâche ; triés par T281.

## Étape 151

- **T265.1** — Un admin et un membre ; le membre est en vocal et partage son écran. Réserver le canal aux admins : le membre sort avec la raison, son partage s'arrête, le canal disparaît chez lui.
- **T265.2** — Par le fichier de configuration, retirer un admin et réserver un canal en même temps : il perd les deux d'un coup, sans revoir le canal.
- **T266.1** — Avec un admin puis un membre, ouvrir le menu d'un message, la fiche d'un membre, la file et le menu du serveur : les mêmes entrées qu'avant.

## Étape 152

- **T267.1** — Mettre à jour une copie d'un serveur `0.15` avec un admin et deux membres : l'admin le reste, les autres deviennent visiteurs (X193), tous les messages sont là.
- **T267.2** — Onglet « Membres », passer un membre connecté en Admin puis en Membre, puis un absent : le menu suit, le membre connecté voit la bannière. *(Remplacé par T272.)*
- **T267.3** — Retirer Admin au dernier admin : refus clair.
- **T267.4** — Se connecter avec un client `0.15` : refus, avec l'invitation à mettre à jour.
- **T268.1** — Onglet « Canaux » : glisser un canal puis une catégorie, flèches sur la poignée, Échap pendant un glisser : comme avant.
- **T268.2** — Glisser un titre dans la file, au-delà des bouts d'une longue file : comme avant.
- **T268.3** — Réglages d'un canal à 860 pixels, puis en grande fenêtre : même aspect, la croix ferme.
