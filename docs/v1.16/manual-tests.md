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

## Étape 153

- **T269.1** — Démarrer sur une copie des données et du fichier d'un serveur `0.15` : `disvoice.toml.v2` créé, nouveau fichier en version 3, aucun message perdu, canaux vus des seuls admins.
- **T269.2** — Serveur neuf, arriver avec une nouvelle identité : seul « accueil » est visible, on peut y écrire.
- **T269.3** — Donner Membre à quelqu'un, puis mettre `control = ["Membre"]` sur un vocal dans le fichier : il contrôle la musique d'un autre, sans se reconnecter.
- **T269.4** — Mettre `view = []` sur un vocal occupé par un membre : il en sort et le canal disparaît chez lui.
- **T269.5** — Ouvrir le panneau d'un canal : plus de menus d'accès, les autres réglages marchent. *(Remplacé par T276.)*
- **T269.6** — Ouvrir à Membre le canal du bot, puis le refermer : il explique qu'il ne répond plus, puis répond de nouveau.
- **T270.1** — Créer le rôle « Raid » : il arrive dans la liste avec sa couleur.
- **T270.2** — Glisser un rôle, puis le déplacer aux flèches : Admin reste en haut, Visiteur en bas.
- **T270.3** — Ouvrir un rôle qui descend de Membre : le droit du parent est coché, grisé, avec « vient de Membre ».
- **T270.4** — Ouvrir chaque rôle d'office : seul ce qui peut changer est proposé.
- **T270.5** — Créer un rôle « membre » : refus clair, le nom reste dans le champ.
- **T270.6** — Un autre admin supprime le rôle pendant ses réglages, puis pendant qu'on le renomme : l'écran le dit et se referme.
- **T270.7** — À 860 pixels, puis Échap : rien ne déborde, le panneau se ferme.
- **T270.8** — Ouvrir « Membres », puis les porteurs d'un rôle : les absents y sont. *(Complété par T274.)*
