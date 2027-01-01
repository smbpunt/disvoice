# Disvoice V1.7 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.7

La V1.7 s'ajoute à la V1.6 et porte sur le profil des membres : page de profil, pseudo, statut, accroche, liens, photo, fiche d'un membre. Les choix fonctionnels viennent de `docs/v1.7/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](../PLAN.md), les changements de protocole (version 8) dans [PROTOCOL.md](../PROTOCOL.md), les choix de cadrage à valider dans [v1.7/decisions.md](../v1.7/decisions.md). L'audio, la vidéo, le partage d'écran et les fichiers hors photo de profil ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

### Exigences modifiées

- **F01 (étendue)** — Le pseudo saisi à l'ajout d'un serveur ne sert qu'à la première connexion de l'identité sur ce serveur. Ensuite, c'est le serveur qui donne le pseudo (F279).
- **F04 (étendue)** — L'unicité vaut aussi pour un changement de pseudo (F278, F283). Un pseudo quitté est libre tout de suite.
- **F24, F141 (étendues)** — Le volume local d'un utilisateur se règle dans sa fiche, sous son profil (F310).
- **F60, F138 (étendues)** — En « Ne pas déranger », aucun son d'interface n'est joué (F291). Les quatre actions d'admin sur un profil partagent un seul son nouveau, distinct de tous les autres.
- **F61, F63 (modifiées)** — L'onglet « Identité » des réglages devient « Profil » (F304) ; l'export et l'import de l'identité y restent, avec leur explication.
- **F76 (étendue)** — Le fichier de configuration décrit aussi les parties du profil activées (F312).
- **F90 (étendue)** — L'outil qui liste les connectés donne aussi leur profil (F313).
- **F112, F115, F116 (étendues)** — Une mention suit l'identité mentionnée, pas le pseudo écrit (F281, F282).
- **F134, F135 (étendues)** — Le bandeau annonce aussi les actions d'un admin sur mon profil : pseudo changé, accroche supprimée, lien retiré, photo retirée (F283, F296, F302), avec un même son, « Profil modifié par un admin », distinct des autres (F138).
- **F160 (étendue)** — Une personne qui a une photo de profil est montrée par sa photo ; sans photo, par ses initiales (F300).
- **F169 (étendue)** — La carte d'un serveur montre « {n} en ligne · {m} membres » (F314).
- **F183 (étendue)** — Dans la liste des membres, chacun a sa photo ou ses initiales et la pastille de son statut (F285). Un membre Invisible n'y est pas (F286). Les membres hors ligne ne sont toujours pas listés.
- **F233 (étendue)** — Une photo de profil s'envoie comme un fichier, avec ses propres vérifications (F298).
- **F255, F259 (étendues)** — La vue du stockage a une ligne « Photos de profil » ; la photo compte dans le quota total et dans le quota de son membre (F299).

### Portée (§ 1)

- **F277** — Chaque membre a un profil par serveur : pseudo, accroche, liens, photo. Rien ne se copie d'un serveur à l'autre, et le serveur ne contacte toujours rien d'extérieur. Tout membre connecté peut lire le profil de n'importe quel membre connu du serveur, connecté ou non. Un identifiant inconnu est refusé.

### Pseudo (§ 2)

- **F278** — Je change mon pseudo depuis la page de profil (F304), aussi souvent que je veux. Les règles sont celles de F04 : un pseudo lié à une autre identité est refusé, avec « Ce pseudo est déjà pris sur ce serveur. », sans tenir compte de la casse. Changer seulement la casse de son pseudo est accepté. L'ancien pseudo est libre tout de suite. Le changement se voit chez tous les connectés sans relancer.
- **F279** — Le serveur fait foi pour le pseudo d'une identité qu'il connaît : celui que le client envoie à la connexion ne sert qu'à la première connexion de l'identité. À chaque connexion, le serveur donne au client son pseudo, et le client met à jour celui qu'il garde pour ce serveur.
- **F280** — Un message suit l'identité de son auteur, pas son pseudo : après un changement, le fil, les messages cités, les épinglés, les résultats de recherche, la liste de qui a réagi, les plus gros fichiers du stockage et l'accueil affichent le nouveau pseudo, pour les anciens messages comme pour les nouveaux. Chez un client connecté, les messages déjà affichés changent sans recharger.
- **F281** — Un `@pseudo` déjà écrit suit aussi : il affiche le pseudo actuel de la personne désignée, y compris quand il ne compte pas comme une mention (soi-même, quelqu'un qui ne peut pas lire le message, F116). Une mention reste mise en évidence et reste une mention (surlignage, pastilles, F115, F116). Le texte gardé par le serveur n'est pas réécrit. Quand je modifie un message, la saisie part du texte tel qu'il s'affiche, avec les pseudos actuels ; s'il dépasse alors 2 000 caractères, la limite ordinaire s'applique (F30). Le texte copié d'un message est celui qui s'affiche.
- **F282** — Une mention ne change jamais de personne : si un pseudo quitté est repris par quelqu'un d'autre, les anciens messages continuent de désigner le premier, sous son pseudo actuel. Seul un message écrit ou modifié après la reprise mentionne le nouveau porteur. Pour les messages écrits avant la V1.7, seules les mentions dont le pseudo écrit est encore celui de la personne suivent ; les autres restent des mentions, affichées telles qu'écrites.
- **F283** — Un admin change le pseudo d'un membre depuis sa fiche (F310), avec les mêmes règles de validité. Le membre voit dans le bandeau de F134 « Un admin a changé votre pseudo en {pseudo}. ». S'il était hors ligne, il voit à sa prochaine connexion « Votre pseudo sur {serveur} est maintenant {pseudo}. ». Un membre qui tente de changer le pseudo d'un autre est refusé. *Modifiée en V1.16.*

### Statut (§ 3)

- **F284** — Quatre statuts : « En ligne », « Absent », « Ne pas déranger », « Invisible ». Pas de texte libre. Je choisis mon statut dans la page de profil et dans un menu ouvert par un clic sur mon avatar du panneau du bas ; il vaut pour tous mes serveurs à la fois.
- **F285** — Le statut d'un membre connecté se voit par une pastille sur son avatar dans la liste des membres et par son nom dans sa fiche : verte pour « En ligne », ambre pour « Absent », rouge pour « Ne pas déranger ». Sur mon propre avatar, « Invisible » se voit par une pastille grise creuse. Un changement se voit chez les autres sans relancer.
- **F286** — Un membre « Invisible » apparaît hors ligne pour tous les autres, admins compris : absent de la liste des membres et du nombre « en ligne », « Hors ligne » dans sa fiche, aucune annonce de son arrivée ni de son départ, et un admin ne peut pas l'expulser (il peut le bannir). Lui se voit avec son statut. Ce qu'il fait reste visible comme pour un membre hors ligne : ses messages, ses réactions, un changement de son profil. Tant qu'il est dans un canal vocal, il est visible de tous comme « En ligne », quel que soit le statut qu'il choisit ensuite ; il redevient invisible en le quittant. *Étendue en V1.8.*
- **F287** — Au lancement du client, le statut est « En ligne ». Tant que le client tourne, une reconnexion, ou la connexion à un serveur de plus, part avec le statut du moment (le statut choisi, ou « Absent » si l'absence automatique est en cours) : un membre Invisible ne paraît pas en ligne pendant la reconnexion. Un membre hors ligne n'a pas de statut : sa fiche affiche « Hors ligne ».
- **F288** — Absent automatique : quand mon statut choisi est « En ligne » et que le système entier n'a reçu ni clavier ni souris depuis 15 minutes, je passe « Absent ». Dès que le clavier ou la souris sert de nouveau, je reviens « En ligne ». Deux réglages du client, dans la page de profil : « Passer absent automatiquement » (coché par défaut) et la durée (5, 10, 15, 30 ou 60 minutes, 15 par défaut).
- **F289** — L'écran verrouillé ou l'écran mis en veille me passe « Absent » tout de suite, sans attendre la durée, si « Passer absent automatiquement » est coché.
- **F290** — Seul le passage automatique est annulé par l'activité : un statut choisi à la main (« Absent », « Ne pas déranger », « Invisible ») n'est jamais changé par le client. Tant que je suis dans un canal vocal, je ne passe pas « Absent » automatiquement, écran verrouillé compris ; la règle reprend quand je quitte le vocal.
- **F291** — « Ne pas déranger » coupe tous les sons d'interface, sur tous mes serveurs : mention, réponse, actions d'admin, sons du canal vocal, bascules du micro et du casque. Les bandeaux et les pastilles restent affichés. Les voix et le son des partages ne sont pas touchés. *Étendue en V1.8.*
- **F292** — Sur un système où le client ne sait pas lire l'inactivité, « Passer absent automatiquement » est grisé avec « Indisponible sur ce système. », et je ne passe jamais « Absent » tout seul.

### Accroche et liens (§ 4)

- **F293** — L'accroche est un texte d'une ligne, de 100 caractères au plus, affiché tel quel : ni mise en forme, ni lien cliquable, ni mention. Les espaces du début et de la fin sont retirés à la saisie. Une accroche vide retire l'accroche.
- **F294** — Liens : 5 au plus, vers des sites d'une liste fixe : GitHub, GitLab, Twitch, YouTube, X, Bluesky, Instagram, TikTok, Steam, Reddit, LinkedIn. Je saisis l'adresse de mon compte ou mon identifiant après avoir choisi le site. Une adresse d'un autre site est refusée avec « Ce site n'est pas dans la liste. », un identifiant invalide avec « Identifiant invalide pour {site}. », un sixième lien et un doublon aussi. Le serveur ne garde que le site et l'identifiant : aucune adresse libre n'entre dans un profil.
- **F295** — Dans une fiche, un lien s'affiche avec l'icône de son site et l'identifiant. Un clic affiche d'abord « Ouvrir ce lien dans votre navigateur ? » avec l'adresse entière, « Ouvrir » et « Annuler ». Le client ne contacte jamais l'adresse lui-même.
- **F296** — Un admin supprime l'accroche d'un membre, ou l'un de ses liens, depuis sa fiche. Le membre, s'il est connecté, voit dans le bandeau « Un admin a supprimé votre accroche. » ou « Un admin a retiré un lien de votre profil. ». Un membre est refusé. *Modifiée en V1.16.*

### Photo de profil (§ 5)

- **F297** — Je choisis ma photo dans la page de profil, par le sélecteur de fichiers du système. PNG, JPEG et WebP sont acceptés, reconnus par le début du fichier, pas par l'extension. Un GIF est refusé avec « Les GIF ne sont pas acceptés comme photo de profil. », un fichier de plus de 2 Mo avec « Image trop lourde (2 Mo au plus). », un fichier illisible ou d'un autre type avec « Ce fichier n'est pas une image PNG, JPEG ou WebP. ». Rien n'est envoyé dans ces cas.
- **F298** — Avant l'envoi, le client applique l'orientation de la photo, la recadre en carré autour de son centre, la réduit à 256 px de côté (une image plus petite n'est pas agrandie) et retire les métadonnées. Il montre le résultat ; « Enregistrer » l'envoie, « Annuler » ne change rien. Le serveur ne décode rien : il vérifie le poids (256 Kio au plus), le début du fichier (PNG, JPEG ou WebP) et que l'envoi vient bien de cette session.
- **F299** — La photo compte dans le quota du membre et dans le quota total (F259) ; dans le quota du membre, une photo qui remplace l'ancienne n'est pas comptée en plus d'elle. Quota atteint : le refus de F259. L'ancienne photo est effacée du disque. La vue du stockage a une ligne « Photos de profil ». Ni la rétention ni les nettoyages ne touchent aux photos.
- **F300** — La photo remplace l'avatar d'initiales partout où il apparaît : liste des membres, panneau du bas et barre du haut (mon avatar), participants du vocal, vue d'appel, partage regardé, accueil, fiche. Le fil gagne l'avatar de l'auteur à côté de chaque message. Sans photo, ou tant qu'elle n'est pas chargée, les initiales restent. Un changement de photo se voit chez les connectés sans relancer.
- **F301** — Un réglage du client, onglet « Apparence » : « Masquer les photos de profil », décoché par défaut. Coché, les initiales s'affichent partout et aucune photo n'est téléchargée. *Étendue en V1.8.*
- **F302** — Je retire ma photo depuis la page de profil. Un admin retire celle d'un membre depuis sa fiche ; le membre, s'il est connecté, voit dans le bandeau « Un admin a retiré votre photo de profil. ». Un membre est refusé. Il n'y a pas de validation préalable d'une photo. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F303** — Une photo ne se télécharge qu'avec le jeton de la session (F230), par tout membre connecté. Aucun lien vers une photo ne fonctionne hors du client.

### Page de profil (§ 1)

- **F304** — L'onglet « Profil » des réglages remplace « Identité ». Il montre, pour un serveur connecté choisi dans une liste (par défaut le serveur affiché) : ma photo, mon pseudo, mon accroche, mes liens. Il montre ensuite, pour tous les serveurs : mon statut et l'absence automatique. L'export et l'import de l'identité (F63) y restent. Sans serveur connecté, seuls le statut, l'absence automatique et l'identité s'affichent. *Étendue en V1.8.*
- **F305** — Chaque partie s'enregistre par son propre bouton et affiche le refus du serveur avec sa raison. Une partie désactivée par le serveur (F312) n'apparaît pas. *Étendue en V1.8.*

### Fiche d'un membre (§ 6)

- **F306** — Un clic sur un membre ouvre sa fiche : une fenêtre flottante placée près du clic, qui tient entière dans la fenêtre du client. Une seule fiche à la fois : en ouvrir une autre ferme la première. Échap, un clic à côté ou sa croix la ferment.
- **F307** — En haut, le profil : photo, pseudo, statut, accroche, liens, « Membre depuis le {date} » (première connexion au serveur), rôle (« Membre » ou « Admin »), « {n} messages » (ses messages encore présents sur le serveur). Pas de bouton de message privé. *Étendue en V1.8.*
- **F308** — La fiche s'ouvre depuis : la liste des membres ; l'avatar ou le pseudo de l'auteur dans le fil, les épinglés et les résultats de recherche ; une mention `@pseudo` dans un message ; la liste de qui a réagi ; les participants d'un canal vocal (colonne des canaux, vue d'appel, partage regardé) ; l'accueil (avatars des cartes « En direct », auteur d'une entrée « On parle de vous »). Une mention `@tous` n'ouvre rien.
- **F309** — La fiche s'ouvre aussi pour un membre hors ligne, par exemple l'auteur d'un ancien message : son statut affiche « Hors ligne ». Un membre Invisible y apparaît « Hors ligne » (F286).
- **F310** — Sous le profil, dans la même fenêtre : le volume local (F24), absent de ma propre fiche, qui porte à la place « Modifier mon profil ». Puis, pour un admin et sur un autre que lui : couper ou rétablir le micro, déplacer, sortir du vocal (si le membre est en vocal) ; expulser (s'il est connecté) ; bannir ; nommer admin ou retirer le rôle ; changer le pseudo ; supprimer l'accroche ; retirer un lien ; retirer la photo. Un membre ne voit aucune de ces actions. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F311** — Une fiche ouverte reste à jour : un changement de pseudo, de photo, de statut, d'accroche ou de liens du membre s'y voit sans la rouvrir.

### Serveur et MCP (§ 7)

- **F312** — Le fichier de configuration a une section `[profile]` : `photos`, `links`, `taglines`, chacun activé par défaut. Une partie désactivée n'est plus affichée ni modifiable par les membres, et le serveur refuse de la changer ; ce qui était enregistré est gardé et revient quand on la réactive. Un admin voit encore l'accroche et les liens des autres dans leur fiche, et peut encore retirer leur photo, leur accroche ou un lien. Le changement s'applique à chaud. Désactiver une partie n'est pas une suppression au sens de F89. *Modifiée en V1.16.*
- **F313** — L'outil `list_users` du MCP donne, pour chaque connecté visible : pseudo, rôle, statut, accroche, liens, présence d'une photo, date d'arrivée, nombre de messages. Le MCP lit et règle `[profile]` par le fichier de configuration. Il n'a aucun outil qui modifie un profil. Le bot ne gagne aucun outil.
- **F314** — Sous le nom du serveur, et sur sa carte de l'accueil (F169) : « {n} en ligne · {m} membres ». Les membres sont les identités qui se sont connectées au moins une fois au serveur, bannies comprises. Le nombre se met à jour sans relancer quand une identité arrive pour la première fois.

### Rôles (ajouts V1.7)

| Action | Membre | Admin |
| --- | --- | --- |
| Lire le profil d'un membre du serveur | Oui | Oui |
| Changer son pseudo, son statut, son accroche, ses liens, sa photo | Oui | Oui |
| Changer le pseudo d'un autre | Non | Oui |
| Supprimer l'accroche, un lien ou la photo d'un autre | Non | Oui |
| Changer l'accroche, les liens ou la photo d'un autre | Non | Non |
| Voir qu'un membre Invisible est connecté | Non | Non |
| Dépasser le quota par membre avec sa photo | Non | Oui |
| Activer ou désactiver photos, liens, accroches (fichier de configuration) | Non | Oui |

### Choix techniques V1.7

| Brique | Choix V1.7 |
| --- | --- |
| Mentions qui suivent | Le texte du message reste tel qu'écrit ; le serveur garde, pour chaque `@pseudo` reconnu (mention retenue ou non), sa place dans le texte et l'identité visée, et les donne avec le pseudo actuel |
| Statut | Tenu en mémoire par le serveur, par session ; jamais écrit dans la base |
| Inactivité | Lue par `crates/platform` (macOS : `CGEventSource`, Windows : `GetLastInputInfo`), toutes les 5 secondes, derrière un trait de `client-core` ; la règle est une fonction pure |
| Photo | Préparée par le client (crate `image`), envoyée par le transport de fichiers de la V1.6, gardée comme un contenu du disque ; le serveur ne lit que les douze premiers octets |
| Liens | Un site d'une liste fixe et un identifiant ; l'adresse est reconstruite par le client |

### Exigences non fonctionnelles V1.7

Celles de la V1.6 ne changent pas. Les cibles marquées « prototype » sont à vérifier par T99 et T100 de [PLAN.md](../PLAN.md) avant les tâches qui en dépendent.

| Exigence | Cible V1.7 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Lecture de l'inactivité | moins de 1 ms par lecture, sans permission du système en plus (prototype) |
| Mémoire du client, fil de 200 messages avec avatars et liste de 50 membres avec photo | coût des photos au-dessus du même fil en initiales : < 20 Mo (prototype) |
| Fil avec avatars, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Une fiche demandée | réponse du serveur en moins de 50 ms pour un membre de 100 000 messages |
| Image Docker du serveur | inchangée : < 50 Mo |
| Le serveur | ne décode aucune photo, ne contacte aucun site |
