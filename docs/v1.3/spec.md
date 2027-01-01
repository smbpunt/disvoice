# Disvoice V1.3 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.3, arrêtés avec Bastien le 05/12/2026. Le partage regardé dans une fenêtre (§ 11) et le correctif des curseurs (§ 12) ont été ajoutés le même jour. Les exigences numérotées (F130 à F155) sont dans `docs/SPEC.md`, les tâches (T34…) dans `docs/PLAN.md`, les changements de protocole dans `docs/PROTOCOL.md` (section « V1.3 — prévu »).

La V1.3 porte sur l'expérience utilisateur. Elle ne touche ni à l'audio, ni à la vidéo, ni à l'hébergement. Le serveur ne change que pour trois informations qu'il ne transmet pas encore : l'état micro/casque choisi par chacun, la raison d'une entrée ou d'une sortie du vocal, et les mentions `@tous` comptées à part.

## Consigne pour les agents

Lis d'abord `CLAUDE.md`, `docs/SPEC.md` (section V1.3), `docs/PLAN.md` (section V1.3) et `docs/PROTOCOL.md`. Les textes entre guillemets de ce fichier et de `docs/SPEC.md` sont à reprendre mot pour mot dans l'interface. Ce qui n'est pas écrit ici n'est pas dans la V1.3 : en cas de doute, ne pas l'ajouter.

## 1. Mot de passe gardé

- Un mot de passe accepté par le serveur est gardé par le client, sans case à cocher.
- Il est rangé dans un fichier du dossier du client, lisible par le seul propriétaire, comme la clé d'identité. Jamais dans `servers.json`, jamais dans les journaux, jamais dans l'export de débogage.
- Au lancement et à chaque reconnexion, le client l'envoie sans rien demander.
- Si le serveur le refuse (un admin l'a changé), le client l'efface et redemande, avec les messages actuels (F66). Le nouveau mot de passe remplace l'ancien dès qu'il est accepté.
- Retirer le serveur efface son mot de passe. Un serveur devenu public efface aussi le mot de passe gardé.
- Un admin qui change le mot de passe depuis son client garde le nouveau dès que le serveur l'accepte ; s'il le retire, le mot de passe gardé est effacé.

## 2. Actions d'admin qui me visent : bandeau rouge et son

Chaque action d'un admin sur moi s'affiche dans le bandeau rouge actuel (un seul message, le dernier remplace le précédent, « Fermer » pour le retirer), quel que soit le serveur affiché, et joue le son de l'événement (§ 3).

Depuis la V1.16, ces textes disent « un modérateur », car un rôle peut donner ces droits (F598) ; « un admin » reste pour les deux derniers, « nommé admin » et « retiré le rôle admin ».

| Action | Texte du bandeau |
| --- | --- |
| Micro coupé | « Un admin de « {serveur} » a coupé votre micro : seul un admin peut le rétablir » (existant) |
| Micro rétabli | « Un admin de « {serveur} » a rétabli votre micro » (existant) |
| Déplacé | « Un admin de « {serveur} » vous a déplacé dans « {canal} » » |
| Sorti du vocal | « Un admin de « {serveur} » vous a sorti du canal vocal » |
| Partage arrêté | « Un admin de « {serveur} » a arrêté votre partage d'écran » |
| Expulsé | « Un admin de « {serveur} » vous a expulsé du serveur » |
| Banni | « Un admin de « {serveur} » vous a banni définitivement » ou « … vous a banni jusqu'au {date et heure} » |
| Promu admin | « Un admin de « {serveur} » vous a nommé admin » |
| Rétrogradé | « Un admin de « {serveur} » vous a retiré le rôle admin » |
| Canal devenu réservé | « Le canal « {canal} » de « {serveur} » est maintenant réservé aux admins : vous avez quitté son vocal » |

- Devenir admin avec son propre jeton admin n'affiche pas « nommé admin » (le message actuel du jeton reste).
- Un admin rétrogradé qui quitte un canal réservé ne voit que « retiré le rôle admin ».
- Expulsé et banni : la page « hors ligne » du serveur ne change pas, le bandeau s'y ajoute.

## 3. Alertes sonores (à la TeamSpeak)

- Quand je suis dans un canal vocal, ce qui arrive aux autres participants de ce canal joue un son. Rien n'est affiché pour ces témoins : l'effet se voit déjà (icônes, liste des participants).
- Un son par événement, généré dans le code comme les sons actuels. Plus tard, ces sons pourront être remplacés par des voix enregistrées (« A user was kicked from the server ») : chaque événement a donc son propre son, même s'il ressemble à un autre.
- Le son d'un événement est le même pour la cible et pour les témoins.
- Un son précis remplace le son d'arrivée ou de départ : un participant déplacé par un admin hors de mon canal joue « Déplacé (départ) », pas « Départ ».

| Événement | Cible (moi) | Témoin (mon canal vocal) |
| --- | --- | --- |
| Arrivée d'un participant | — | « Arrivée » (existant) |
| Départ volontaire, perte de connexion, canal devenu réservé | — | « Départ » (existant) |
| Déplacé par un admin dans mon canal | « Déplacé (arrivée) » | « Déplacé (arrivée) » |
| Déplacé par un admin hors de mon canal | — | « Déplacé (départ) » |
| Micro coupé par un admin | « Micro coupé par un admin » | même son |
| Micro rétabli par un admin | « Micro rétabli par un admin » | même son |
| Sorti du vocal | « Sorti du vocal » | même son |
| Expulsé du serveur | « Expulsé » | même son |
| Banni du serveur | « Banni » | même son |
| Partage démarré | — | « Partage démarré » |
| Partage arrêté par un admin | « Partage arrêté par un admin » | même son |
| Nommé admin | « Promu » | — |
| Rôle admin retiré | « Rétrogradé » | — |
| Canal devenu réservé (je quitte son vocal) | « Sorti du vocal » | « Départ » |

- Mes propres bascules jouent aussi un son, au clic comme au raccourci : « Micro coupé », « Micro rétabli », « Casque coupé », « Casque rétabli ». « Casque coupé » est le seul son joué en coupant le casque : il passe en entier, puis le son se coupe.
- Tous ces sons suivent « Sons d'interface » et son volume. Casque coupé : aucun son, sauf « Casque coupé » lui-même.

## 4. Icônes micro et casque

- Les boutons micro et casque du panneau du bas deviennent des icônes, sans texte, avec l'infobulle actuelle. Coupé : icône barrée sur fond rouge. Casque coupé : le micro s'affiche aussi barré.
- Micro coupé par un admin : icône barrée, bouton inactif (comme aujourd'hui).
- Icônes : jeu Lucide (licence ISC), fichiers SVG copiés dans le dépôt : `mic`, `mic-off`, `headphones`, `headphone-off`, `house`. Pas d'autre changement visuel : l'identité visuelle est pour la V1.4.

## 5. État micro/casque des autres

- Chaque participant d'un canal vocal montre à droite de son nom :
  - micro barré **gris** s'il a coupé son micro lui-même ;
  - casque barré **gris** s'il a coupé son casque (le micro barré n'est alors pas affiché, sauf coupure admin) ;
  - micro barré **rouge** s'il est coupé par un admin (remplace le texte « micro coupé » actuel).
- Visible de tous ceux qui voient le canal, mis à jour en direct, et dès l'arrivée dans le canal.

## 6. Volume d'un utilisateur

- Le pourcentage n'est plus affiché à côté du nom. Le volume reste réglable dans la fiche de l'utilisateur.

## 7. Raccourcis clavier

- Nouvel onglet « Raccourcis » dans les réglages, entre « Audio et micro » et « Identité ». Trois lignes : « Push-to-talk », « Couper ou rétablir le micro », « Couper ou rétablir le son ». Chacune montre le raccourci, avec « Modifier » (appuyez sur une touche) et « Effacer ».
- Le choix « Activation vocale / Push-to-talk » reste dans « Audio et micro ». En push-to-talk, l'onglet audio montre la touche et un lien « Changer la touche » qui ouvre l'onglet « Raccourcis ».
- Le push-to-talk garde ses règles : une touche ou un bouton de souris, sans combinaison (F100).
- Micro et casque : une touche ou un bouton de souris (pas le clic gauche), avec 0 à 3 modificateurs parmi Ctrl, Maj, Alt (Option) et Cmd (Windows). Un modificateur seul n'est pas un raccourci.
- Valeurs par défaut : Windows « Ctrl+Maj+M » et « Ctrl+Maj+D » ; macOS « ⌘⇧M » et « ⌘⇧D ».
- Globaux comme le push-to-talk : ils marchent jeu en plein écran compris, et ne sont pas avalés. Même autorisation du système (F103).
- Un raccourci déjà pris par une autre ligne est refusé : « Déjà utilisé par « {ligne} » ».
- Un raccourci fait exactement ce que fait le bouton. Micro coupé par un admin : le raccourci micro ne fait rien et ne joue aucun son.

## 8. Réglages audio : simple et avancé

- Toujours visibles : périphériques (micro, sortie), mode d'activation, puis le seuil et l'indicateur de niveau (activation vocale) ou la touche et « Changer la touche » (push-to-talk).
- Repliés sous « Afficher les réglages avancés » (« Masquer les réglages avancés » une fois ouverts) : gain du micro, réduction de bruit et son avertissement, annulation d'écho, « Tester mon micro », « Sons d'interface » et leur volume.
- Repliés par défaut. Ouvert ou fermé est gardé d'un lancement à l'autre.

## 9. À propos (remplace « Journaux »)

- L'onglet « Journaux » devient « À propos », dernier onglet. Il montre :
  - « Disvoice » et la version (ex. 0.3.0-beta.1) ;
  - le commit (7 caractères) et la date de construction ;
  - la licence « AGPL-3.0-or-later » et le lien vers https://github.com/smbpunt/disvoice, ouvert dans le navigateur ;
  - le système, sa version et l'architecture ;
  - le dossier des données du client, avec « Ouvrir le dossier ».
- « Exporter les journaux » ouvre le choix d'un dossier. Le client y écrit `disvoice-debug-AAAAMMJJ-HHMMSS.zip` qui contient les fichiers de journaux du client et un `resume.txt` : version, commit, date de construction, système, architecture, périphériques audio, réglages audio, et la liste des serveurs (adresse, pseudo, état de connexion). Jamais la clé d'identité ni un mot de passe. Le chemin du fichier écrit, ou l'erreur, s'affiche sous le bouton.
- Un triple clic sur le numéro de version ouvre, sous la page, la vue « Journaux » actuelle (lignes en direct, filtre par niveau, « Copier », « Ouvrir le fichier »), jusqu'à ce qu'on quitte les réglages. Rien n'indique cet accès.

## 10. Accueil

- Une icône « Accueil » en haut de la barre des serveurs, séparée d'eux par un trait. Au lancement, le client affiche l'accueil. Sans serveur, l'accueil montre l'invitation actuelle à en ajouter un.
- Récap « À lire », sur les serveurs connectés, mis à jour en direct, basé sur les non-lus actuels (ce que le serveur compte déjà, pas une date de dernière visite) :
  - « Serveurs actifs » : serveurs avec au moins un message non lu ;
  - « Messages non lus » : total ;
  - « Mentions @tous » : messages non lus avec `@tous` ;
  - « Mentions personnelles » : messages non lus qui me citent par `@pseudo`.
- Tout à zéro : « Tout est lu », sans cartes.
- « Serveurs les plus actifs » : 5 cartes au plus, serveurs avec au moins un non-lu, triés par mentions personnelles, puis mentions `@tous`, puis non-lus, puis ordre de la barre. Une carte montre le nom du serveur, ses non-lus, ses mentions personnelles et `@tous`, et « {n} en vocal » s'il y a quelqu'un en vocal.
- Clic sur une carte : le serveur s'ouvre sur son canal qui a le plus de mentions personnelles, puis de mentions `@tous`, puis de non-lus, puis le premier dans l'ordre de la liste.
- S'il y a des serveurs hors ligne ou en connexion : « {n} serveur(s) injoignable(s) » sous le récap. Ils ne comptent pas dans les chiffres.
- Les pastilles de mention actuelles (canal, serveur) gardent leur total (`@tous` + personnelles).

## 11. Partage regardé dans une fenêtre à part

- Le panneau du partage regardé gagne un bouton « Ouvrir dans une fenêtre », à côté de « Plein écran ».
- La fenêtre est normale : redimensionnable, déplaçable (sur un autre écran par exemple), avec sa barre de titre « {pseudo} — partage d'écran ». Elle n'est pas toujours au-dessus.
- Elle contient la vidéo, le volume du partage, « Plein écran », « Ramener » et « Arrêter de regarder ». Échap en plein écran revient à cette fenêtre.
- Pendant ce temps, la fenêtre principale n'a plus de panneau de partage : chat et canaux reprennent toute la place. Un rappel « Partage de {pseudo} ouvert dans une fenêtre », avec « Ramener », reste visible au-dessus du chat.
- Fermer la fenêtre, ou « Ramener », remet le partage dans le panneau de la fenêtre principale : on continue de le regarder.
- Regarder un autre partage remplace la vidéo dans la fenêtre ouverte. Quand on ne regarde plus (arrêt du partage, sortie du vocal, déconnexion), la fenêtre se ferme.
- Taille et position de la fenêtre sont gardées d'une ouverture à l'autre (et d'un lancement à l'autre). Si l'écran gardé n'existe plus, elle s'ouvre au centre de l'écran principal.

## 12. Correctif : curseurs de volume

- Bug : sur le volume du partage, un clic sur une case règle la valeur de la case d'avant (clic sur 100 % → 90 %). L'arrondi de la case cliquée tombe sous sa valeur.
- Attendu, pour tous les curseurs à cases (volume du partage, volume d'un utilisateur, volume des sons, gain, seuil) : la case cliquée devient la dernière case allumée, et la valeur affichée est celle de cette case. Un test couvre chaque case de chaque curseur.

## Périmètre

- Version visée à la fin : 0.3.0-beta.1.
- Restent hors périmètre : identité visuelle (nom, logo, couleurs, typographie : V1.4), voix enregistrées à la place des sons, notifications système, récap « depuis la dernière visite » basé sur une date, client Linux, et tout ce qui l'était en V1.2.
