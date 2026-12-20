# Disvoice V1.8 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.8

La V1.8 s'ajoute à la V1.7 et porte sur « rester joignable » : messages privés et petits groupes, blocage, notifications système, arrière-plan avec icône de zone de notification, amis en ligne, réglage des sons, photo du serveur, profil plus fluide. Les choix fonctionnels viennent de `docs/v1.8/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](../PLAN.md), les changements de protocole (version 9) dans [PROTOCOL.md](../PROTOCOL.md), les choix de cadrage à valider dans [v1.8/decisions.md](../v1.8/decisions.md). Le vocal, la vidéo et le partage d'écran ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). « Conversation » désigne un message privé à deux ou un groupe ; « lieu » désigne un canal ou une conversation.

### Exigences modifiées

- **F33, F34 (étendues)** — Dans une conversation, chacun modifie et supprime ses propres messages, comme dans un canal ; un admin n'y supprime pas le message d'un autre (F326).
- **F35 (étendue)** — Les conversations ont leurs non-lus, comptés sur le serveur et sur l'accueil (F324).
- **F59, F138 (étendues)** — Deux sons de plus, générés dans le code et distincts de tous les autres : « Message privé » et « Message » (F360).
- **F60, F62 (étendues)** — Sous la case « Sons d'interface » et son volume, chaque son a son interrupteur, rangé par catégorie (F357 à F359).
- **F61 (étendue)** — Un onglet « Notifications » s'ajoute aux réglages, entre « Raccourcis » et « Apparence » (F349).
- **F65 (étendue)** — Le menu du serveur gagne « Notifications » (F342) et, pour un admin, « Photo du serveur » (F361).
- **F76 (étendue)** — Le fichier de configuration décrit aussi les messages privés et la photo du serveur (F367).
- **F90, F262 (étendues)** — Le MCP lit l'état des messages privés et de la photo du serveur, et sait purger les anciens messages privés ; il ne lit aucun contenu (F371).
- **F114 (étendue)** — Dans une conversation, `@tous` est du texte ordinaire, pour tout le monde (F316).
- **F115, F215 (modifiées)** — Une mention ou une réponse donne aussi une notification du système (F341). Leur son ne joue plus quand je regarde le lieu où le message arrive (F344).
- **F116 (étendue)** — Dans une conversation, seuls ses participants peuvent être mentionnés (F316).
- **F129 (étendue)** — L'icône de zone de notification, les notifications du système, la pastille et le lancement au démarrage passent aussi par des traits ; là où le système ne les offre pas, le réglage est grisé avec « Indisponible sur ce système. ».
- **F153, F168, F169, F170, F171, F174, F177, F180 (étendues)** — Un message privé non lu compte comme une mention personnelle partout où le client compte, affiche ou trie par mentions (F324). La bande de chiffres de l'accueil gagne « messages privés ». L'accueil gagne « Amis en ligne » (F372).
- **F160, F169, F174, F180 (étendues)** — Un serveur qui a une photo est montré par sa photo ; sans photo, par ses initiales (F363).
- **F164 (modifiée)** — Les notifications existent : ce sont celles du système (F341). La barre du haut n'a toujours pas de cloche.
- **F180 (étendue)** — Le panneau des salons a une section « Messages privés » sous les salons (F323).
- **F216 (modifiée)** — La case « Me prévenir quand on répond à mes messages » passe de l'onglet « Apparence » à l'onglet « Notifications » (F349).
- **F217, F218 (étendues)** — Dans une conversation, tout participant épingle et désépingle ; la limite de 50 vaut par conversation (F316).
- **F220, F223 (étendues)** — La recherche « Ce canal » marche dans une conversation ; « Tout le serveur » ne parcourt aucune conversation (F316).
- **F236, F249 (étendues)** — Dans une conversation, tout participant envoie des fichiers et des GIF ; un GIF envoyé dans une conversation n'entre jamais dans la banque (F316, F317).
- **F255, F256, F258, F259 (étendues)** — La vue du stockage a une ligne « Messages privés » et une ligne « Photo du serveur » ; un nettoyage purge les anciens messages privés ; leur rétention est unique pour tout le serveur ; leurs fichiers comptent dans les quotas (F317, F365, F368 à F370).
- **F286 (étendue)** — Un membre Invisible hors vocal ne montre ni « écrit… » ni accusé de lecture (F327, F328).
- **F291 (étendue)** — « Ne pas déranger » coupe aussi les notifications du système (F344).
- **F301 (modifiée)** — Le réglage s'appelle « Masquer les photos » et masque aussi la photo des serveurs (F364).
- **F302 (étendue)** — Retirer sa photo demande une confirmation (F377).
- **F304, F305 (modifiées)** — Les champs de la page de profil s'enregistrent seuls, sans bouton (F376). La page gagne « Refuser les messages privés » (F339) et « Membres bloqués » (F335).
- **F307, F310 (modifiées)** — La fiche d'un autre membre porte « Envoyer un message privé » et « Bloquer » ou « Débloquer » (F378).

### Conversations (§ 1.1 à 1.3)

- **F315** — Les messages privés sont propres à chaque serveur : aucune conversation ne passe d'un serveur à l'autre. Une conversation réunit 2 à 10 membres du serveur. À deux, c'est un message privé, et il n'y en a qu'un par paire de membres ; à trois ou plus, c'est un groupe. On écrit à un membre connecté ou non : il retrouve ses messages à son retour. Une conversation ne porte que du texte et des fichiers : ni appel, ni vocal. On ne s'écrit pas à soi-même.
- **F316** — Une conversation reprend le chat des canaux, avec les mêmes limites : mise en forme (toujours activée), liens, emojis et réactions, réponses, images, pièces jointes, GIF de la banque, mentions, modification (F33), messages épinglés, recherche dans la conversation. Quatre différences : `@tous` y est du texte ordinaire ; seuls les participants peuvent y être mentionnés ; tout participant épingle et désépingle (50 épinglés au plus par conversation) ; aucun admin n'y a de droit en plus, et il n'y lit rien s'il n'en est pas participant (F330).
- **F317** — Dans une conversation, tout participant envoie des fichiers et des GIF, quel que soit le réglage « Fichiers » des canaux. La taille maximale d'un fichier s'applique (F234), et les fichiers comptent dans le quota de leur auteur et dans le quota total (F259). Un GIF envoyé dans une conversation n'entre pas dans la banque du serveur. Les fichiers d'un participant parti ou retiré d'un groupe restent comptés dans son quota tant que le groupe les garde.
- **F318** — Un groupe se crée en choisissant 2 à 9 autres membres. Son créateur en est le gestionnaire : lui seul ajoute un participant, en retire un et renomme le groupe. Un onzième participant est refusé avec « Un groupe compte 10 participants au plus. ». Un membre participe à 100 groupes au plus : au-delà, la création ou l'ajout est refusé avec « Limite de 100 groupes atteinte. ». Le nom fait 1 à 64 caractères sur une ligne ; un nom vide retire le nom. Sans nom, le groupe s'affiche par les pseudos de ses autres participants, dans l'ordre de leur arrivée (« Alice, Bob, Chloé »). Un membre qui n'est pas gestionnaire est refusé.
- **F319** — Tout participant quitte un groupe, après « Quitter ce groupe ? ». Quand le gestionnaire quitte, le plus ancien des participants restants devient gestionnaire. Quand le dernier participant quitte, le groupe est supprimé avec ses messages et ses fichiers. Un groupe réduit à un ou deux participants reste un groupe, distinct du message privé de la même paire. On ne quitte pas un message privé à deux : on le masque (F325).
- **F320** — Un participant ajouté à un groupe ne voit que les messages envoyés depuis son arrivée : historique, épinglés, recherche, messages cités (un message d'avant s'affiche « Message indisponible ») et non-lus suivent la règle, appliquée par le serveur. Un participant qui quitte ou qui est retiré n'a plus accès à rien du groupe, qui disparaît de sa liste ; rajouté plus tard, il ne voit que depuis sa nouvelle arrivée. Les participants qui ont le groupe ouvert voient une ligne discrète, non gardée dans l'historique : « {pseudo} a rejoint le groupe. », « {pseudo} a quitté le groupe. », « {pseudo} a été retiré du groupe. », « Le groupe s'appelle maintenant {nom}. ».
- **F321** — Trois entrées pour démarrer : « Envoyer un message privé » dans la fiche d'un membre (F378) ; « + » dans la section « Messages privés », qui ouvre le choix d'un ou plusieurs membres ; un clic sur un membre de « Amis en ligne » (F375). Le choix du « + » montre d'abord les membres connectés que je vois ; une recherche par pseudo, selon la règle de F221 (ou par début de pseudo pour une saisie d'un seul caractère), trouve aussi les membres hors ligne (25 résultats au plus ; ni moi, ni les bannis). Un membre choisi ouvre le message privé ; plusieurs créent un groupe.
- **F322** — Ouvrir un message privé à deux montre la conversation existante, ou la crée. Tant qu'aucun message n'y est écrit, une conversation à deux n'apparaît pas chez l'autre. Un groupe apparaît chez tous ses participants dès sa création, et chez un participant ajouté dès son ajout.

### Liste, lecture, suppression (§ 1.4 et 1.5)

- **F323** — Le panneau des salons a, sous les salons, une section « Messages privés » avec son bouton « + ». Elle liste mes conversations non masquées, triées par dernier message (par date de création pour une conversation sans message), les 50 premières puis « Voir plus ». Une ligne montre la photo ou les initiales de l'autre (pour un groupe : celles de deux participants, superposées), le nom, un extrait du dernier message au sens de F193 (précédé de « Vous : », ou de « {pseudo} : » dans un groupe) et la pastille de non-lus. Un clic ouvre le fil au centre, comme un canal ; la colonne de droite montre alors les participants. Sans conversation : « Aucun message privé. ».
- **F324** — Chaque conversation a son compteur de non-lus, tenu par le serveur, hors ligne compris. À la connexion, le client reçoit les non-lus des 100 conversations les plus récentes qui en ont ; les autres arrivent avec les pages de la liste (F323). Un lieu, canal ou conversation, n'est marqué lu que si la fenêtre du client est au premier plan et que ce lieu est affiché : fenêtre cachée ou en arrière-plan, un message reste non lu et aucun « Vu » ne part. Un message privé non lu est toujours « personnel » : sa pastille a la couleur des mentions, distincte de celle des simples non-lus d'un canal ; il compte avec les mentions personnelles sur la carte du serveur, dans les tris et dans l'accueil (qui n'est donc pas « calme » tant qu'il en reste). La bande de chiffres de l'accueil gagne « messages privés », et « On parle de vous » a une entrée par conversation non lue, « {serveur} · {conversation} ».
- **F325** — « Masquer » retire une conversation de ma liste, sans rien effacer et sans prévenir personne. Elle réapparaît, avec tout son historique, au premier message qui y arrive (sauf, dans un groupe, celui d'un membre que j'ai bloqué). Un message privé à deux revient aussi quand je le rouvre moi-même (fiche, « + ») ; un groupe masqué ne revient qu'au message suivant. Le serveur garde le masquage : il vaut sur tous mes postes.
- **F326** — Chacun supprime ses propres messages ; la suppression vaut pour tous les participants, tout de suite, fichiers compris. Personne ne supprime le message d'un autre, admin compris. La modification est celle de F33, inchangée : « modifié », mentions recalculées, retrait de fichiers.
- **F327** — Quand un autre participant écrit dans la conversation que j'affiche, « {pseudo} écrit… » s'affiche sous le fil (« {a} et {b} écrivent… », puis « Plusieurs personnes écrivent… » à partir de trois). La ligne disparaît à l'envoi du message, ou 6 secondes après la dernière frappe. Rien n'est gardé. L'indicateur n'existe que dans les conversations. Un membre Invisible hors vocal n'en émet pas.
- **F328** — Accusé de lecture : sous le dernier de mes messages que l'autre a lu, « Vu ». Dans un groupe, « Vu par {pseudos} » nomme les participants qui ont lu ce message (trois pseudos, puis « et {n} autres »). L'accusé avance en direct. Les lectures d'un membre Invisible hors vocal ne sont pas publiées tant qu'il l'est.
- **F329** — L'historique d'une conversation est gardé sans limite, sauf rétention fixée par le serveur (F368).

### Confidentialité et départs (§ 1.6 et 1.7)

- **F330** — Seuls ses participants lisent une conversation. Pour tout autre, admin compris, elle n'existe pas : toute requête qui la vise répond comme pour un identifiant inconnu. Aucun outil ne montre le contenu des messages privés : ni le menu admin (la vue du stockage n'en donne qu'un total, F369, et aucun de leurs fichiers n'apparaît dans « les plus gros fichiers »), ni le fichier de configuration, ni le MCP, ni le bot, ni la ligne de commande. Les journaux du serveur n'en écrivent ni texte, ni nom de fichier, ni liste de participants.
- **F331** — Les messages privés ne sont pas chiffrés de bout en bout. C'est écrit tel quel dans le client, en haut du choix des membres du « + » et à côté de « Refuser les messages privés » : « Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque. », et dans le `README.md`.
- **F332** — Quand l'autre membre d'un message privé à deux est banni, la conversation reste lisible et passe en lecture seule : la saisie est remplacée par « Vous ne pouvez plus écrire à {pseudo}. ». Elle redevient ouverte quand le bannissement est levé. Un membre banni n'a accès à rien tant qu'il l'est ; débanni, il retrouve ses conversations. Dans un groupe, les autres continuent ; si le banni en était le gestionnaire, le plus ancien des autres le devient. Le banni reste participant et compte dans les 10 ; débanni, il retrouve le groupe sans redevenir gestionnaire. Un membre expulsé n'est que déconnecté : ses conversations ne changent pas, et il les retrouve en revenant.
- **F333** — Un changement de pseudo ou de photo se voit dans toutes les conversations sans relancer : liste, titre, fil, « Vu par », « écrit… » (F280, F300).

### Blocage et messages privés fermés (§ 2)

- **F334** — Tout membre du serveur peut écrire à tout autre, sans demande d'accord préalable.
- **F335** — Je bloque et je débloque un membre depuis sa fiche (F378). Le blocage est enregistré par le serveur, suit l'identité bloquée (pas son pseudo) et vaut sur tous mes postes. La page de profil liste « Membres bloqués », avec « Débloquer » sur chacun. On ne se bloque pas soi-même ; on peut bloquer un admin. 100 membres bloqués au plus : au-delà, « Vous avez déjà bloqué 100 membres. ».
- **F336** — Un membre que j'ai bloqué ne peut plus m'écrire dans notre message privé : son envoi est refusé avec « MP impossible. », sans autre détail. Rien d'autre ne le lui dit : aucun message ne l'en prévient, et mon profil, mon statut et ma présence lui apparaissent comme avant. De mon côté, la saisie de cette conversation est remplacée par « Vous avez bloqué {pseudo}. » et « Débloquer » ; l'historique reste lisible. Entre nous deux, « écrit… » et les accusés de lecture ne circulent plus.
- **F337** — Un membre que j'ai bloqué ne peut ni créer un groupe avec moi, ni m'ajouter à un groupe (« MP impossible. »). Les groupes que nous partageons déjà restent ; ses messages s'y affichent, mais ne me donnent ni notification, ni son, ni non-lu.
- **F338** — Dans les canaux, le blocage ne change rien : ses messages restent visibles, ses mentions comptent.
- **F339** — La page de profil a, pour chaque serveur, « Refuser les messages privés », décoché par défaut, gardé par le serveur. Coché, les autres membres ne peuvent plus ouvrir de nouvelle conversation avec moi ni m'ajouter à un groupe (« MP impossible. ») ; les conversations déjà ouvertes restent actives, et un admin peut toujours m'écrire. Sur ma fiche, « Envoyer un message privé » est alors grisé avec « {pseudo} n'accepte pas les messages privés. », sauf pour un admin et pour un membre avec qui j'ai déjà échangé au moins un message privé. Un message privé à deux ouvert mais resté vide ne compte pas comme déjà ouvert. Je peux toujours écrire le premier.
- **F340** — Le serveur peut désactiver les messages privés, ou les groupes seulement (F367). Messages privés désactivés : la section, le « + » et le bouton de la fiche disparaissent, toute requête de conversation est refusée, et « Amis en ligne » ouvre la fiche au lieu du message privé. Groupes désactivés : les groupes disparaissent de la liste, et on n'en crée plus. Rien n'est effacé : tout revient à la réactivation, et la rétention continue de s'appliquer entre-temps. Le changement s'applique à chaud.

### Notifications système (§ 3)

- **F341** — Le client affiche une notification du système (macOS, Windows) pour un message d'un autre que moi, reçu en direct : un message privé (à deux ou en groupe) ; un message qui me mentionne par `@pseudo` ; un message qui mentionne `@tous`, si « Me notifier pour @tous » est coché ; une réponse à l'un de mes messages, si la case de F216 est cochée ; tout message d'un lieu réglé sur « Tout ». Un message donne une notification au plus. Les messages reçus dans l'historique ou comptés à la connexion n'en donnent pas.
- **F342** — Chaque serveur, chaque canal et chaque conversation a un niveau : « Tout », « Mentions seulement » ou « Rien », choisi par le menu « Notifications » (clic droit sur le canal ou la conversation, menu du serveur de F65). Un canal sans réglage suit son serveur ; un serveur sans réglage suit le « Niveau par défaut » du client (« Mentions seulement » au départ). Une conversation sans réglage vaut « Tout », sauf si son serveur est réglé sur « Rien ». Ces réglages sont gardés par le client, d'un lancement à l'autre, et ne sont jamais envoyés au serveur. Ceux d'un serveur retiré sont oubliés.
- **F343** — « Mentions seulement » : seuls me préviennent `@pseudo`, `@tous` et les réponses (et, dans une conversation réglée ainsi, les messages qui ne me mentionnent pas ne préviennent plus). « Tout » : chaque message prévient. « Rien » : ni notification, ni son de message, ni pastille de non-lus ; le lieu ne compte plus sur la carte du serveur, dans la pastille de l'application ni sur l'accueil, et il porte une cloche barrée. Il reste lisible, et le serveur continue de compter ses non-lus.
- **F344** — Aucune notification et aucun son de message : quand la fenêtre du client est au premier plan et que le lieu du message est affiché ; pour un lieu réglé sur « Rien » ; en « Ne pas déranger » (F291) ; dans une conversation, pour le message d'un membre que j'ai bloqué (F337 ; dans un canal rien ne change, F338) ; quand « Notifications système » est décoché (la notification seule : le son suit ses propres réglages, F358).
- **F345** — Une notification montre l'auteur, le lieu (« {serveur} · #{canal} », « {serveur} · {groupe} », ou « {serveur} · message privé ») et un aperçu : l'extrait du message au sens de F193, 100 caractères au plus (spoiler masqué, pseudos actuels, nom du premier fichier pour un message sans texte). Avec « Masquer l'aperçu » coché, l'aperçu est remplacé par « Nouveau message ».
- **F346** — Un clic sur la notification ramène la fenêtre au premier plan, même cachée dans la zone de notification (F350), et ouvre le serveur et le lieu du message. Si le lieu n'existe plus, le serveur s'ouvre.
- **F347** — La notification est muette : seul le son d'interface joue (F360), pour ne pas doubler.
- **F348** — Au premier lancement, le client demande au système l'autorisation de notifier. Si elle est refusée, l'onglet « Notifications » affiche « Les notifications sont bloquées par le système. » et « Ouvrir les réglages du système », qui ouvre la page concernée. Là où le système n'offre pas de notification au client : « Indisponible sur ce système. ».
- **F349** — L'onglet « Notifications » des réglages regroupe : « Notifications système » (coché par défaut), l'état de l'autorisation (F348), « Niveau par défaut » (F342), « Me notifier pour @tous » (coché par défaut), « Me prévenir quand on répond à mes messages » (F216), « Masquer l'aperçu » (décoché par défaut). Tout est gardé d'un lancement à l'autre.

### Rester en arrière-plan (§ 4)

- **F350** — Un réglage du client, onglet « Apparence » : « La croix réduit dans la zone de notification », coché par défaut. Coché, fermer la fenêtre la cache : le client reste lancé et connecté, l'appel vocal et le partage d'écran continuent, les notifications arrivent. Décoché, fermer la fenêtre quitte le client. Là où l'icône de F351 n'existe pas, le réglage est grisé et la croix quitte.
- **F351** — Tant que le client tourne, une icône est présente près de l'horloge : barre des menus sous macOS, zone de notification sous Windows. Son image dit mon état vocal : hors vocal, en vocal, micro coupé, casque coupé (le casque coupé l'emporte ; un micro coupé par un admin s'affiche « micro coupé »). Elle change en moins d'une seconde.
- **F352** — Le menu de l'icône : « Ouvrir Disvoice » ; « Couper le micro » ou « Rétablir le micro » ; « Couper le son » ou « Rétablir le son » ; les quatre statuts, le mien coché ; « Quitter ». Chaque entrée fait ce que fait son bouton dans le client, sons compris (F137, F284) ; « Couper le micro » est inactif quand un admin m'a coupé. Le menu suit la langue du client. Un clic sur l'icône rouvre la fenêtre ; le clic droit ouvre le menu.
- **F353** — La fenêtre cachée revient, à sa place et sur l'écran où elle était : par un clic sur l'icône, « Ouvrir Disvoice », un clic sur l'icône du Dock (macOS), un second lancement du client, un clic sur une notification (F346) ou un lien d'invitation.
- **F354** — L'icône du Dock (macOS) ou de la barre des tâches (Windows) porte une pastille : le nombre de mentions personnelles, de réponses (F216) et de messages privés non lus sur tous les serveurs connectés, hors lieux réglés sur « Rien » (« 99+ » au-delà de 99) ; un point quand il n'y a que des non-lus ordinaires ; rien quand tout est lu. L'icône de zone de notification porte un point dans les deux premiers cas, là où le système le permet. La pastille suit en direct.
- **F355** — Deux réglages du client, onglet « Apparence » : « Lancer Disvoice au démarrage de la session », décoché par défaut, et sous lui « Démarrer réduit », actif seulement quand le premier est coché et que l'icône de F351 existe sur ce système. Lancé par la session avec « Démarrer réduit », le client démarre sans montrer sa fenêtre, icône seule. La case montre l'état réel du système : si le lancement est retiré depuis les réglages du système, elle se décoche.
- **F356** — « Quitter » du menu de l'icône et la commande Quitter de l'application ferment vraiment le client, quel que soit le réglage de F350 : il quitte le vocal et se déconnecte.

### Réglage des sons (§ 5)

- **F357** — Sous la case « Sons d'interface » et son volume, l'onglet « Audio et micro » liste tous les sons, rangés en cinq catégories, chacun avec son interrupteur (activé par défaut) et un bouton « Écouter » : « Arrivées et départs en vocal » (arrivée, départ, déplacé dans mon salon, déplacé hors de mon salon) ; « Micro et casque » (micro coupé, micro rétabli, casque coupé, casque rétabli) ; « Messages et mentions » (mention, message privé, message) ; « Actions d'admin » (micro coupé par un admin, micro rétabli par un admin, sorti du vocal, expulsé, banni, nommé admin, rôle admin retiré, profil modifié par un admin) ; « Partage d'écran » (partage démarré, partage arrêté par un admin). Les choix sont gardés d'un lancement à l'autre.
- **F358** — Chaque catégorie a son interrupteur, qui coupe tous ses sons d'un coup sans toucher à leurs interrupteurs : rétablie, chaque son retrouve son réglage. Un son joue si « Sons d'interface », sa catégorie et lui-même sont activés, et si les règles existantes le permettent (casque coupé, F138 ; « Ne pas déranger », F291). Les sons existants gardent leurs déclencheurs.
- **F359** — « Écouter » joue le son une fois, au volume réglé, sur la sortie choisie, quels que soient les interrupteurs et le statut.
- **F360** — Deux sons nouveaux, distincts de tous les autres (F138). « Message privé » : pour un message d'une conversation qui me prévient (F341 à F344). « Message » : pour un message ordinaire d'un canal réglé sur « Tout » ; il est plus discret, joué à la moitié du volume des autres. Un message joue un seul son, dans cet ordre : « Message privé » dans une conversation, sinon « Mention » s'il me mentionne ou me répond (F115, F215), sinon « Message ». Aucun son à l'envoi.

### Photo du serveur (§ 6)

- **F361** — Un admin choisit la photo du serveur depuis le menu du serveur (F65), « Photo du serveur ». Les règles sont celles de la photo de profil (F297, F298) : PNG, JPEG ou WebP reconnus par le début du fichier, pas de GIF, 2 Mo au plus avant traitement ; le client applique l'orientation, recadre en carré, réduit à 256 px et retire les métadonnées, montre le résultat, et « Enregistrer » l'envoie. Les refus sont ceux de F297, avec « photo du serveur ». Le serveur vérifie le rôle, le poids (256 Kio au plus) et le début du fichier, sans rien décoder. Un membre est refusé.
- **F362** — Un admin retire la photo depuis le même menu, après « Retirer la photo ? » (F377). Le serveur revient à ses initiales.
- **F363** — La photo remplace les initiales du serveur partout où elles apparaissent : carte de l'accueil (F169) et accueil calme, cartes de « Vos serveurs » (F174), en-tête du panneau des salons (F180). Elle garde la forme des initiales. Un changement se voit chez les connectés sans relancer. Pour un serveur qui n'est pas connecté, le client montre la dernière photo qu'il en a reçue, gardée dans son dossier ; à la connexion suivante, il la met à jour ou l'efface.
- **F364** — Le réglage « Masquer les photos » (F301) masque aussi la photo des serveurs : initiales partout, rien n'est téléchargé.
- **F365** — La photo du serveur compte dans le quota total, dans aucun quota de membre ; quota atteint : le refus de F259. La vue du stockage a une ligne « Photo du serveur ». L'ancienne photo est effacée du disque. Ni la rétention ni les nettoyages n'y touchent. Elle ne se télécharge qu'avec le jeton de la session (F230).
- **F366** — Le serveur peut désactiver la photo du serveur (F367) : elle n'est plus affichée ni modifiable, « Photo du serveur » disparaît du menu ; la photo enregistrée est gardée et revient à la réactivation.

### Serveur, stockage, MCP (§ 6)

- **F367** — Le fichier de configuration a une section `[direct_messages]` : `enabled` (messages privés, activés par défaut), `groups` (groupes, activés par défaut), `keep` (rétention : `"forever"` par défaut, ou 7, 30, 90 ou 365 jours, comme F258) ; et, à côté du nom du serveur, `server_photo` (activée par défaut). Tout s'applique à chaud. Désactiver n'est pas une suppression au sens de F89 ; raccourcir `keep` en est une quand des messages partiraient tout de suite, comme en F258. Ces réglages ne se font que par le fichier (donc aussi par le MCP), pas par le menu admin du client.
- **F368** — La rétention des messages privés est une seule durée pour toutes les conversations du serveur, sans réglage par conversation. Elle passe par la mécanique de F258 : au démarrage, toutes les heures et aussitôt après un changement ; un message plus vieux que la durée part avec ses fichiers ; un message épinglé est épargné. Les participants voient les messages partir sans relancer.
- **F369** — La vue du stockage a une ligne « Messages privés » : nombre de conversations, de messages, de fichiers, et leur poids. Rien d'autre n'en est montré : les conversations sont absentes de la liste par canal et des plus gros fichiers.
- **F370** — Nettoyage, depuis l'onglet « Stockage » : « Supprimer les messages privés de plus de N jours ». Il montre d'abord ce qui va partir (« 1 240 messages, 85 fichiers, 310 Mo »), sans rien montrer du contenu, et demande une confirmation. Il retire les mêmes messages que retirerait une rétention de N jours, par la même mécanique, épinglés épargnés. Les autres nettoyages de F256 ne touchent à aucune conversation. Un membre est refusé.
- **F371** — Le MCP lit et règle `[direct_messages]` et `server_photo` par le fichier de configuration ; `read_storage` donne la ligne « Messages privés » et dit si le serveur a une photo, avec son poids ; `plan_cleanup` et `apply_cleanup` prennent la purge de F370, refusée sans `allow_deletions`. Le bot la prend aussi, avec sa confirmation habituelle (F262). Ni le MCP, ni le bot, ni la ligne de commande n'ouvrent, ne listent ni ne lisent une conversation, et un message privé qui leur est écrit reste sans réponse.

### Amis en ligne (§ 7)

- **F372** — L'accueil, calme ou non, a une section « Amis en ligne » : pour chaque serveur connecté, dans l'ordre de `servers.json`, les autres membres que je vois « En ligne », « Absent » ou « Ne pas déranger », chacun avec sa photo ou ses initiales, son pseudo et la pastille de son statut (F285). Un membre Invisible n'y est pas (F286). Une même personne présente sur deux serveurs apparaît deux fois, sous son pseudo de chaque serveur. Un serveur où je suis seul en ligne n'est pas listé ; sans personne nulle part, la section n'apparaît pas.
- **F373** — Dans un serveur, les membres sont triés par nombre de messages échangés avec moi dans notre message privé à deux, du plus grand au plus petit (les groupes ne comptent pas), puis par pseudo, sans tenir compte de la casse ni des accents ; ceux avec qui je n'ai aucun message privé viennent après, par pseudo.
- **F374** — Un membre en vocal dans un salon que je vois affiche « en vocal dans {salon} » ; un clic sur ce texte ouvre le serveur et rejoint le salon (F169). Dans un salon que je ne vois pas, rien ne s'affiche.
- **F375** — 10 membres au plus par serveur, puis « Voir tout ({n}) », qui déplie le reste. Un clic sur un membre ouvre le serveur sur notre message privé (F322) ; si les messages privés sont désactivés, ou si l'ouverture est refusée (« MP impossible. », quelle qu'en soit la raison), sa fiche s'ouvre à la place.

### Profil plus fluide (§ 7)

- **F376** — Dans la page de profil, le pseudo et l'accroche s'enregistrent quand je quitte le champ ou que j'appuie sur Entrée ; un lien, dès qu'il est ajouté ou retiré. « Enregistré ✓ » s'affiche deux secondes à côté du champ. Les boutons « Enregistrer » de ces champs disparaissent. Une valeur inchangée n'envoie rien. En cas de refus (pseudo déjà pris, valeur invalide), le message s'affiche à côté du champ et l'ancienne valeur y revient. La photo garde son aperçu et son « Enregistrer » (F298).
- **F377** — « Retirer la photo » ouvre une petite boîte « Retirer la photo ? » avec « Annuler » et « Retirer » ; Échap annule. Il en va de même pour la photo du serveur (F362) et pour un admin qui retire la photo d'un membre (F302).
- **F378** — La fiche d'un autre membre porte, sous son profil : « Envoyer un message privé », qui ferme la fiche et ouvre la conversation (F322) ; et « Bloquer » ou « Débloquer » (F335). « Envoyer un message privé » est absent quand les messages privés sont désactivés, et grisé avec son explication quand le membre les refuse (F339) ou qu'il est banni (« Vous ne pouvez plus écrire à {pseudo}. », F332). Ma propre fiche n'a ni l'un ni l'autre.

### Rôles (ajouts V1.8)

| Action | Membre | Admin |
| --- | --- | --- |
| Ouvrir un message privé, créer un groupe, y écrire, y envoyer des fichiers | Oui | Oui |
| Lire une conversation dont on n'est pas participant | Non | Non |
| Écrire à un membre qui refuse les messages privés, sans conversation déjà ouverte | Non | Oui |
| Écrire à un membre qui m'a bloqué | Non | Non |
| Ajouter, retirer un participant, renommer un groupe | Son gestionnaire | Son gestionnaire |
| Quitter un groupe, masquer une conversation | Oui | Oui |
| Supprimer ou modifier son message dans une conversation | Oui | Oui |
| Supprimer le message d'un autre dans une conversation | Non | Non |
| Épingler dans une conversation dont on est participant | Oui | Oui |
| Bloquer, débloquer un membre ; refuser les messages privés | Oui | Oui |
| Choisir ou retirer la photo du serveur | Non | Oui |
| Voir le poids des messages privés, purger les anciens | Non | Oui |
| Désactiver messages privés, groupes, photo du serveur ; fixer la rétention (fichier de configuration) | Non | Oui |

### Choix techniques V1.8

| Brique | Choix V1.8 |
| --- | --- |
| Conversation | Un lieu de chat de plus, désigné par un `ChannelId` et rangé dans la table des canaux sous un genre à part, avec une table de participants ; elle n'entre jamais dans la disposition du serveur. Tout le chat existant sert tel quel |
| Droit de lire | Par participant, avec un plancher d'arrivée par participant ; une fonction pure, dans le module des droits |
| Blocage, refus des messages privés | Enregistrés par le serveur, par identité ; appliqués par lui seul |
| « écrit… », accusé de lecture | Diffusés aux seuls participants ; « écrit… » n'est jamais gardé |
| Niveaux de notification | Réglages du client, par serveur ; le serveur n'en sait rien |
| Notifications, icône, pastille, démarrage | `crates/platform`, derrière des traits de `client-core` ; macOS : `NSStatusItem`, `UNUserNotificationCenter`, pastille du Dock, `SMAppService` ; Windows : `Shell_NotifyIconW`, toasts WinRT, `ITaskbarList3`, clé `Run` (prototypes) |
| Photo du serveur | Le transport et les vérifications de la photo de profil, avec une cible d'envoi de plus |

### Exigences non fonctionnelles V1.8

Celles de la V1.7 ne changent pas. Les cibles marquées « prototype » sont à vérifier par T116 à T118 de [PLAN.md](../PLAN.md) avant les tâches qui en dépendent.

| Exigence | Cible V1.8 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Liste des conversations d'un membre qui en a 1 000 | première page en moins de 50 ms (prototype) |
| Non-lus à la connexion, 1 000 conversations et 1 000 000 de messages privés | calcul en moins de 50 ms (prototype) |
| Passe de rétention sur 1 000 000 de messages privés | le WebSocket répond en moins de 50 ms au p95 pendant la passe (prototype) |
| Poids d'un message privé dans la base | moins de 1,2 fois celui du même message dans un canal (prototype) |
| Icône de zone de notification | image changée en moins de 1 s après un changement d'état vocal ; fenêtre revenue en moins de 500 ms après le clic (prototype) |
| Client caché dans la zone de notification, hors vocal | moins de 1 % d'un cœur en moyenne sur une minute (prototype) |
| Notification | affichée moins de 1 s après la réception du message (prototype) |
| Mémoire du client | inchangée : < 150 Mo |
| Image Docker du serveur | inchangée : < 50 Mo |
| Le serveur | ne décode aucune photo, ne contacte aucun site, n'écrit aucun contenu de message privé dans ses journaux |
