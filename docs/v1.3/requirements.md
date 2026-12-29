# Disvoice V1.3 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.3

La V1.3 s'ajoute à la V1.2 et porte sur l'expérience utilisateur. Les choix fonctionnels, avec les textes exacts de l'interface et le tableau des sons, viennent de `docs/v1.3/spec.md` (le § cité entre parenthèses) ; le découpage en tâches est dans [v1.3/plan.md](../v1.3/plan.md), les changements de protocole (version 4) dans [PROTOCOL.md](../PROTOCOL.md). Les textes entre guillemets sont à reprendre mot pour mot.

### Exigences modifiées

- **F01 (étendue)** — Le mot de passe d'un serveur protégé n'est saisi qu'une fois (F130 à F133).
- **F21 (étendue)** — Micro et casque ont des icônes (F139), des sons de bascule (F137) et des raccourcis globaux (F142 à F145).
- **F24 (modifiée)** — Le volume local d'un utilisateur ne s'affiche plus à côté de son nom (F141).
- **F61, F64 (modifiées)** — L'onglet « Journaux » devient « À propos » (F147 à F149) ; un onglet « Raccourcis » s'ajoute (F142).
- **F62 (modifiée)** — L'onglet « Audio et micro » sépare réglages simples et avancés (F146).
- **F109 (modifiée)** — La coupure par un admin s'affiche par une icône, plus par un texte (F140).

### Mot de passe gardé (§ 1)

- **F130** — Un mot de passe accepté par le serveur est gardé par le client, sans case à cocher, dans un fichier de son dossier lisible par le seul propriétaire. Au lancement et à chaque reconnexion, il est envoyé sans rien demander.
- **F131** — Un mot de passe gardé que le serveur refuse est effacé, et le client le redemande avec les messages de F66. Le nouveau est gardé dès qu'il est accepté. Un mot de passe refusé n'est jamais gardé.
- **F132** — Retirer un serveur efface son mot de passe ; un serveur devenu public aussi. Le mot de passe n'apparaît jamais dans `servers.json`, dans les journaux ni dans l'export de débogage.
- **F133** — Un admin qui change le mot de passe depuis son client garde le nouveau dès que le serveur l'accepte ; s'il le retire, le mot de passe gardé est effacé.

### Actions d'admin et alertes sonores (§ 2 et § 3)

- **F134** — Chaque action d'un admin qui me vise s'affiche dans le bandeau rouge, avec le texte du tableau du § 2, quel que soit le serveur affiché : micro coupé ou rétabli, déplacé, sorti du vocal, partage arrêté, expulsé, banni, nommé admin, rôle admin retiré, canal vocal devenu réservé. Devenir admin par son propre jeton n'affiche pas « nommé admin ». Un admin rétrogradé qui quitte un canal réservé ne voit que « retiré le rôle admin ». *Étendue en V1.7.*
- **F135** — Chaque action de F134 joue aussi le son de son événement (tableau du § 3). *Étendue en V1.7.*
- **F136** — Quand je suis dans un canal vocal, ce qui arrive à un autre participant de ce canal joue le son de son événement (tableau du § 3), sans rien afficher : arrivée, départ, déplacé par un admin (arrivée ou départ), micro coupé ou rétabli par un admin, sorti du vocal, expulsé, banni, partage démarré, partage arrêté par un admin. Un son précis remplace le son d'arrivée ou de départ.
- **F137** — Mes bascules de micro et de casque, au clic comme au raccourci, jouent « Micro coupé », « Micro rétabli », « Casque coupé » ou « Casque rétabli ». « Casque coupé » passe en entier avant que le son se coupe.
- **F138** — Chaque événement a son propre son, généré dans le code (F59), distinct de tous les autres. Tous suivent « Sons d'interface » et son volume ; casque coupé, aucun son n'est joué, sauf « Casque coupé » lui-même. *Étendue en V1.7.* *Étendue en V1.8.*

### Micro, casque et volume (§ 4 à § 6)

- **F139** — Les boutons micro et casque du panneau du bas sont des icônes sans texte (jeu Lucide), avec l'infobulle actuelle. Coupé : icône barrée sur fond rouge ; casque coupé : le micro s'affiche aussi barré ; micro coupé par un admin : icône barrée, bouton inactif.
- **F140** — Chaque participant d'un canal vocal montre à droite de son nom : micro barré gris s'il a coupé son micro, casque barré gris s'il a coupé son casque (sans micro barré gris en plus), micro barré rouge s'il est coupé par un admin. Visible de tous ceux qui voient le canal, en direct, et dès l'arrivée dans le canal.
- **F141** — Le volume local d'un utilisateur ne s'affiche plus à côté de son nom. Il reste réglable dans sa fiche. *Étendue en V1.7.*

### Raccourcis (§ 7)

- **F142** — Les réglages ont un onglet « Raccourcis », entre « Audio et micro » et « Identité », avec trois lignes : « Push-to-talk », « Couper ou rétablir le micro », « Couper ou rétablir le son ». Chacune montre son raccourci, « Modifier » (appuyez sur une touche) et « Effacer ». En push-to-talk, l'onglet audio montre la touche et un lien « Changer la touche » vers cet onglet.
- **F143** — Les raccourcis micro et casque sont une touche ou un bouton de souris (pas le clic gauche) avec 0 à 3 modificateurs parmi Ctrl, Maj, Alt (Option) et Cmd (Windows). Un modificateur seul n'est pas un raccourci. Le push-to-talk garde F100.
- **F144** — Par défaut : « Ctrl+Maj+M » et « Ctrl+Maj+D » sous Windows, « ⌘⇧M » et « ⌘⇧D » sous macOS. Les choix sont gardés d'un lancement à l'autre.
- **F145** — Les raccourcis sont globaux et non avalés, comme le push-to-talk (F101, F103). Un raccourci déjà pris par une autre ligne est refusé : « Déjà utilisé par « {ligne} » ». Un raccourci fait ce que fait le bouton ; micro coupé par un admin, le raccourci micro ne fait rien et ne joue aucun son.

### Réglages audio (§ 8)

- **F146** — L'onglet « Audio et micro » montre toujours les périphériques, le mode d'activation, et le seuil avec l'indicateur de niveau ou la touche. Le reste (gain, réduction de bruit et son avertissement, annulation d'écho, « Tester mon micro », « Sons d'interface » et leur volume) est replié sous « Afficher les réglages avancés » / « Masquer les réglages avancés ». Replié par défaut ; l'état est gardé d'un lancement à l'autre.

### À propos (§ 9)

- **F147** — L'onglet « À propos », dernier onglet, montre : « Disvoice » et la version ; le commit (7 caractères) et la date de construction ; « AGPL-3.0-or-later » et le lien https://github.com/smbpunt/disvoice, ouvert dans le navigateur ; le système, sa version et l'architecture ; le dossier des données, avec « Ouvrir le dossier ».
- **F148** — « Exporter les journaux » fait choisir un dossier et y écrit `disvoice-debug-AAAAMMJJ-HHMMSS.zip` : les fichiers de journaux du client et un `resume.txt` (version, commit, date de construction, système, architecture, périphériques audio, réglages audio, serveurs avec adresse, pseudo et état de connexion). Jamais la clé d'identité ni un mot de passe. Le chemin écrit, ou l'erreur, s'affiche sous le bouton.
- **F149** — Un triple clic sur le numéro de version ouvre sous la page la vue des journaux de F64 (lignes en direct, filtre, « Copier », « Ouvrir le fichier »), jusqu'à ce qu'on quitte les réglages. Rien n'indique cet accès.

### Accueil (§ 10)

- **F150** — Une icône « Accueil » en haut de la barre des serveurs, séparée d'eux par un trait, ouvre l'accueil. Le client s'ouvre sur l'accueil. Sans serveur, l'accueil montre l'invitation à en ajouter un.
- **F151** — L'accueil montre « À lire », sur les serveurs connectés et en direct : « Serveurs actifs » (au moins un non-lu), « Messages non lus », « Mentions @tous », « Mentions personnelles ». Tout à zéro : « Tout est lu ». Serveurs hors ligne ou en connexion : « {n} serveur(s) injoignable(s) », hors des chiffres.
- **F152** — Le serveur compte à part, pour chaque canal, les non-lus qui mentionnent `@tous` et ceux qui me mentionnent par `@pseudo`. Les pastilles de mention existantes gardent leur total.
- **F153** — « Serveurs les plus actifs » : 5 cartes au plus, serveurs avec au moins un non-lu, triés par mentions personnelles, puis `@tous`, puis non-lus, puis ordre de la barre. Une carte montre le nom, les non-lus, les mentions personnelles et `@tous`, et « {n} en vocal » s'il y a quelqu'un. Un clic ouvre le serveur sur son canal qui a le plus de mentions personnelles, puis `@tous`, puis de non-lus, puis le premier de la liste. *Étendue en V1.8.*

### Partage regardé et curseurs (§ 11 et § 12)

- **F154** — « Ouvrir dans une fenêtre » met le partage regardé dans une fenêtre normale (« {pseudo} — partage d'écran »), avec la vidéo, le volume du partage, « Plein écran », « Ramener » et « Arrêter de regarder ». La fenêtre principale perd son panneau de partage et montre « Partage de {pseudo} ouvert dans une fenêtre » avec « Ramener ». Fermer la fenêtre ou « Ramener » remet le partage dans le panneau. Un autre partage regardé remplace la vidéo ; ne plus regarder ferme la fenêtre. Taille et position sont gardées d'un lancement à l'autre, et un écran disparu la ramène au centre de l'écran principal.
- **F155** — Correctif : sur chaque curseur à cases, la case cliquée devient la dernière case allumée et la valeur affichée est la sienne (aujourd'hui, un clic sur 100 % du volume du partage donne 90 %).

### Rôles (V1.3)

Aucun droit nouveau. Les droits de la V1.2 s'appliquent ; l'état micro/casque choisi par chacun est visible de tous ceux qui voient le canal, comme sa présence.

### Exigences non fonctionnelles V1.3

Celles de la V1.2 ne changent pas : ports, image Docker, mémoire, latences. Le serveur n'ajoute aucune dépendance.
