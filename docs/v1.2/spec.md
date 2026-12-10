# Disvoice V1.2 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.2, arrêtés avec Bastien le 29/11/2026. Les exigences numérotées (F99…) sont dans `docs/SPEC.md`, les choix techniques et les tâches (T18…) dans `docs/PLAN.md`, les changements de protocole dans `docs/PROTOCOL.md`.

## Consigne pour les agents

Lis d'abord `CLAUDE.md`, `docs/SPEC.md`, `docs/PLAN.md` et `docs/PROTOCOL.md`. Une tâche ne commence que si les prototypes dont elle dépend ont rendu leurs mesures.

Le découpage respecte les sections « Règles de code » et « Conception » de `CLAUDE.md` : logique pure séparée du réseau, de la base et du matériel, droits vérifiés à un seul endroit, protocole modifié uniquement dans `crates/protocol` avec `docs/PROTOCOL.md` à jour, code propre à un OS derrière un trait.

Chaque nouvelle exigence F a au moins un test, et les tests d'intégration démarrent un vrai serveur. Ce qui ne se vérifie qu'à la main (capture d'un vrai écran, touche dans un vrai jeu, son à l'oreille, Windows) est listé comme tel.

## 1. Push-to-talk

- Deux modes d'activation du micro, au choix dans les réglages : activation vocale (par défaut) ou push-to-talk.
- La touche est configurable : n'importe quelle touche du clavier ou bouton de souris, choisie par « appuyez sur une touche ». Pas de combinaison de touches, pas de clic gauche.
- La touche est globale : elle marche quand un jeu en plein écran a le focus.
- La touche n'est pas avalée : le jeu la reçoit aussi.
- Le micro s'ouvre à l'appui et se ferme 200 ms après le relâchement (délai fixe).
- Micro coupé, casque coupé et coupure par un admin (§ 3) passent avant la touche.
- Si le système demande une autorisation (macOS), le client l'explique et propose d'ouvrir les réglages du système. Sans elle, le push-to-talk est indisponible et l'activation vocale reste.

## 2. Lien d'invitation

- Forme : `disvoice://hôte:port?fp=<empreinte du certificat>`.
- Le lien ne contient jamais de mot de passe ni de pseudo.
- Tout membre le copie depuis le menu du serveur (« Copier le lien d'invitation ») : il ne contient aucun secret.
- Un clic sur le lien ouvre le client, lancé ou non, sur l'ajout de serveur prérempli. L'hôte et l'empreinte sont affichés, et rien n'est ajouté sans validation. Il reste à saisir le pseudo, et le mot de passe si le serveur en a un.
- L'ajout de serveur accepte aussi un lien collé : `disvoice://` n'est pas cliquable dans toutes les messageries.
- L'empreinte du lien est épinglée : pas d'alerte à la première connexion. Si le certificat présenté ne correspond pas, c'est l'alerte d'empreinte habituelle.
- Serveur déjà dans la liste : le lien l'ouvre. S'il porte une autre empreinte, l'alerte d'empreinte s'affiche, et l'empreinte connue n'est jamais remplacée en silence.
- Pas d'invitation à jeton (expiration, nombre d'usages) en V1.2.

## 3. Modération vocale

- Un admin coupe le micro d'un utilisateur. La coupure est faite par le serveur, qui cesse de relayer sa voix.
- La coupure est visible de tous par une icône. La cible est prévenue et ne peut pas la lever.
- Elle est conservée : ni une reconnexion ni un redémarrage du serveur ne la lèvent. Seul un admin la lève.
- Un admin peut couper le micro d'un autre admin.
- Un admin déplace un utilisateur en vocal vers n'importe quel autre canal vocal, y compris un canal réservé aux admins.
- Un membre déplacé dans un canal réservé le voit et y parle tant qu'il y est, sans accès à son chat. Il le perd en le quittant.
- Un admin sort un utilisateur du vocal. L'utilisateur reste connecté au serveur.
- Pas de « casque coupé par le serveur » : sortir quelqu'un du vocal fait le même travail.

## 4. Mentions

- `@pseudo` dans un message mentionne cet utilisateur. La mention est mise en évidence dans le message.
- Autocomplétion : taper `@` propose les pseudos, filtrés à la frappe, choisis aux flèches puis Entrée ou Tab.
- `@tous` mentionne tous ceux qui peuvent lire le canal. Réservé aux admins : pour un membre, c'est du texte ordinaire.
- Pas de `@admins`.
- Un message qui me mentionne est surligné, ajoute une pastille de mention distincte du compteur de non-lus (sur le canal et sur le serveur) et joue un son court.
- La mention compte aussi pour un utilisateur hors ligne, qui la retrouve à son retour.
- On ne mentionne que quelqu'un qui peut lire le message (canal réservé, historique « depuis l'arrivée »).
- Pas de notification système en V1.2.

## 5. Partage d'écran

- Dans un canal vocal, un participant partage un écran entier ou une fenêtre, choisi dans un sélecteur.
- Le partage est relayé par le serveur, chiffré comme la voix. Le serveur ne décode rien.
- 3 partages au plus en même temps dans un canal, un seul par utilisateur. Le suivant est refusé avec un message clair.
- Droit de partager réglable par canal : « tout le monde » (par défaut), « admins seulement », « personne ». Un admin le règle dans le client et dans le fichier de configuration. Un changement à chaud arrête les partages qui ne sont plus autorisés.
- Les partages en cours sont signalés dans le canal. Un participant du canal clique sur « Regarder » : le serveur n'envoie la vidéo qu'à ceux qui regardent.
- On regarde un seul partage à la fois, et on bascule de l'un à l'autre. Pas de mosaïque.
- Affichage en plein écran possible.
- Qualité : 1080p à 30 images par seconde par défaut. Réglage « Source » jusqu'à 1440p. Mode « Fluide » à 60 images par seconde, gardé seulement si le prototype tient la charge pendant un jeu.
- Si le réseau faiblit, le nombre d'images par seconde baisse. La résolution ne descend pas sous 1080p, sauf si la source est plus petite.
- Le curseur est visible.
- Son : pour un écran, le son du système sans la voix de Disvoice ; pour une fenêtre, le son de cette application seule.
- Si le système ne sait pas capturer le son, le partage part sans son, et le partageur comme les spectateurs le voient.
- Le spectateur règle le volume du partage à part. « Casque coupé » le coupe aussi.
- Le partageur voit en permanence qu'il partage, et arrête quand il veut. Quitter le vocal, être déplacé, sorti ou déconnecté arrête le partage.
- Un admin arrête le partage d'un autre.
- Partager demande macOS 14 ou Windows 10 (1903). Le son d'une application demande Windows 11 ; sous Windows 10, le partage part sans son. Regarder marche sur tous les systèmes du client.

## 6. Réduction de bruit

- Trois niveaux : « Désactivée », « Standard » (RNNoise, par défaut), « Avancée » (DeepFilterNet).
- L'interface dit que « Avancée » peut ajouter de la latence.
- Le réglage actuel est repris : activé devient « Standard », désactivé devient « Désactivée ».
- « Tester mon micro » : on enregistre jusqu'à 20 secondes, on arrête quand on veut, puis on se réécoute avec le traitement choisi. Rien n'est envoyé au serveur.
- « Avancée » est retirable : si elle ne tient pas ses critères au prototype, elle n'est pas livrée, et un réglage « Avancée » retombe sur « Standard ».

## 7. Linux

- Le client Linux n'est pas développé en V1.2.
- Tout le code propre à un OS (capture d'écran, son d'une application, touche globale, lien d'invitation, encodeur vidéo) passe par un trait, pour que Linux s'ajoute sans toucher au reste.
- Sur un OS sans implémentation, la fonction est signalée indisponible et le reste du client marche.

## Périmètre

- Sortent du hors-périmètre de la V1 : push-to-talk, mentions, partage d'écran.
- Restent hors périmètre : webcam, nom de domaine pour l'audio, notifications système, invitations à jeton, mosaïque de partages, casque coupé par le serveur, client Linux.
