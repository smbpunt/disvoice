# Disvoice V1.10 — Exigences numérotées

Écrites le 22/12/2026 à partir de `docs/v1.10/spec.md`, qui fait foi (le § cité entre parenthèses). Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.10

La V1.10 s'ajoute à la V1.9 et porte sur le **vocal** : la parole prioritaire d'un admin et l'alerte micro coupé. Les choix techniques et le découpage en tâches sont dans [PLAN.md](../PLAN.md) ; le protocole 11 y est décrit et entrera dans [PROTOCOL.md](../PROTOCOL.md) avec la tâche qui le code ; les choix de cadrage à valider sont dans [decisions.md](decisions.md). Le chat, les fichiers et le partage d'écran ne changent pas. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

« Micro fermé » désigne les quatre cas où ma voix ne doit pas partir : micro coupé par moi, micro coupé par un admin (F108), casque coupé (F21), push-to-talk touche non enfoncée, passé les 200 ms de F102, quand la touche de parole prioritaire n'ouvre pas le micro non plus (F430, F431). Une coupure par un admin compte dès que mon client l'apprend. « Prioritaire » désigne un admin dont la parole prioritaire est en cours.

F447 est **exigée avec ses tests** : ils font partie de l'exigence.

### Exigences modifiées

- **F20, F102 (étendues)** — Une troisième façon d'ouvrir le micro : la touche de parole prioritaire, quel que soit le mode d'activation (F430).
- **F25, F181 (étendues)** — Un prioritaire a un anneau distinct de celui de « parle » (F439).
- **F59, F138, F357 (étendues)** — Un son de plus, généré dans le code et distinct de tous les autres : « On ne vous entend pas », dans la catégorie « Micro et casque » (F445, F446).
- **F62 (étendue)** — L'onglet « Audio et micro » gagne « Alerte micro coupé » et « Aussi en push-to-talk » (F446).
- **F65 (étendue)** — L'onglet « Serveur » du menu d'administration gagne « Atténuation de la parole prioritaire » (F438).
- **F76 (étendue)** — Le fichier de configuration décrit aussi l'atténuation de la parole prioritaire (F438).
- **F90, F262 (étendues)** — Le MCP et le bot lisent et règlent l'atténuation par la configuration (F438).
- **F139 (étendue)** — Le bouton micro clignote pendant l'alerte micro coupé (F445).
- **F140 (étendue)** — Un prioritaire porte une icône de plus, visible dans son canal seulement (F439, F440).
- **F142, F145 (étendues)** — L'onglet « Raccourcis » a une quatrième ligne, « Parole prioritaire », pour les admins (F432).

### Parole prioritaire : qui et comment (§ 1)

- **F429** — La parole prioritaire est réservée aux admins, et ne porte que dans le canal vocal où l'admin se trouve. C'est le serveur qui vérifie le droit, au même endroit que les autres (`rights`) : un membre qui la demande est refusé, et un admin qui perd son rôle pendant qu'il la tient la perd aussitôt (F441). *Modifiée en V1.16.*
- **F430** — Elle se déclenche par une touche dédiée, maintenue : parler normalement ne change rien. La touche ouvre le micro quel que soit le mode d'activation, sans seuil et sans la touche de push-to-talk. Au relâchement, le micro se ferme 200 ms après, comme en F102 (sauf si le mode d'activation le garde ouvert : voix détectée ou touche de push-to-talk tenue), et la parole prioritaire finit au même moment. Tant que la touche tient le micro ouvert, je suis annoncé « parle », comme en push-to-talk.
- **F431** — Micro coupé, casque coupé, coupure par un admin et test du micro passent avant la touche : elle ne fait rien, n'ouvre pas le micro et ne joue aucun son. Elle ne fait rien non plus hors vocal, ni dans un vocal d'un serveur où je ne suis pas admin : le micro n'y est pas ouvert par elle.
- **F432** — La touche se règle dans l'onglet « Raccourcis », sur une ligne « Parole prioritaire » placée sous « Push-to-talk », avec « Modifier » et « Effacer » : une touche du clavier ou un bouton de souris, sauf le clic gauche, sans combinaison (F100), vide par défaut. Elle est globale et non avalée (F101, F103). Une touche déjà prise par une autre ligne est refusée, celle du push-to-talk comprise (F145). La ligne n'apparaît que si je suis admin d'au moins un serveur, parmi ceux auxquels le client s'est connecté depuis son lancement (le rôle des autres n'est pas connu) ; quand elle n'apparaît plus, la touche choisie est gardée et ne fait rien. Le choix est gardé d'un lancement à l'autre et vaut pour tous mes serveurs.

### Parole prioritaire : effet (§ 1)

- **F433** — Tant qu'un admin est prioritaire dans mon canal vocal, j'entends baissés les voix des autres participants et le son du partage d'écran que je regarde, y compris quand ce partage est celui du prioritaire. Les sons d'interface et l'écoute de mon test de micro ne changent pas.
- **F434** — La voix d'un prioritaire n'est jamais baissée : deux admins prioritaires en même temps s'entendent à plein, et chacun des autres les entend tous les deux à plein. Un admin qui parle sans la touche est baissé comme les autres. Chez l'admin qui tient la touche, rien n'est baissé, ni voix ni partage, même si un autre admin est prioritaire en même temps.
- **F435** — La baisse s'ajoute aux volumes existants sans les remplacer : volume local de chaque utilisateur (F24), volume des voix (F182), volume du partage. Le volume local réglé sur l'admin s'applique toujours : un admin que j'ai mis à 0 % reste inaudible, et les autres sont baissés quand même. Un auditeur ne peut pas refuser la parole prioritaire : le client n'a aucun réglage pour cela.
- **F436** — La baisse se fait en fondu de 0,1 s à l'appui, la remontée en fondu de 0,5 s à la fin de la parole prioritaire. Le fondu est continu, sans marche audible, et repart du niveau en cours quand l'état change avant sa fin. Un participant qui commence à parler pendant une parole prioritaire est entendu baissé dès son premier son.

### Parole prioritaire : atténuation (§ 1)

- **F437** — L'atténuation est un réglage du serveur, une seule valeur pour tout le serveur : de 0 à 100 % par pas de 10, 70 % par défaut. À 70 %, les autres sont entendus à 30 % de leur niveau. À 0 %, rien n'est baissé ; l'icône et l'anneau de F439 restent affichés. À 100 %, les autres sont coupés. Une valeur hors de ces onze valeurs est refusée par le serveur.
- **F438** — Un admin règle l'atténuation dans l'onglet « Serveur » du menu d'administration (« Atténuation de la parole prioritaire », boutons − et +, valeur affichée en pour cent) et dans le fichier de configuration (`priority_attenuation_percent`), donc aussi par le MCP et le bot. Les deux s'appliquent à chaud et se tiennent à jour l'un l'autre. Tous les clients connaissent la valeur, à la connexion et à chaque changement ; un changement pendant une parole prioritaire s'entend tout de suite, en fondu. Un membre qui tente de la régler est refusé.

### Parole prioritaire : affichage (§ 1)

- **F439** — Un prioritaire porte une icône (un mégaphone) et un anneau distinct de celui de « parle », dans la liste des participants du canal et dans la vue d'appel, sur les autres comme sur moi. Aucun son n'annonce le début ni la fin d'une parole prioritaire.
- **F440** — La parole prioritaire n'est visible que dans le canal : le serveur n'envoie son début et sa fin qu'aux sessions présentes dans ce canal vocal. Pour tous les autres (liste des canaux, accueil), l'admin apparaît simplement comme en train de parler. Un participant qui rejoint le canal pendant une parole prioritaire l'apprend à son arrivée, et entend aussitôt les autres baissés.
- **F441** — C'est le serveur qui tient l'état. Quand il y met fin alors que la touche est encore tenue (déplacement, liaison audio perdue), il faut la relâcher et réappuyer pour reprendre la parole prioritaire ; d'ici là, la touche garde seulement le micro ouvert. Il refuse le début à un membre, à un admin hors vocal, à un admin qui s'est déclaré micro ou casque coupé, et à un admin coupé par un admin. Il y met fin de lui-même, et l'annonce aux présents, quand l'admin : relâche la touche, se déclare micro ou casque coupé, est coupé par un admin, quitte le canal, est déplacé ou sorti du vocal, se déconnecte, perd sa liaison audio, ou perd son rôle. Un auditeur ne baisse rien sur la seule parole d'un autre client : il n'applique que l'état annoncé par le serveur.

### Alerte micro coupé (§ 2)

- **F442** — Le client m'alerte quand je parle dans un canal vocal alors que personne ne reçoit ma voix, dans trois cas : micro coupé par moi, micro coupé par un admin, push-to-talk touche non enfoncée. Jamais casque coupé (même avec une coupure par un admin en plus), jamais quand je suis seul dans le canal, jamais hors vocal, jamais pendant le test du micro, jamais tant que la touche de parole prioritaire tient le micro ouvert.
- **F443** — La détection est celle de l'activation vocale, avec son seuil (F20), sur le son du micro après gain, annulation d'écho et réduction de bruit. Elle sert aussi en push-to-talk, avec le même seuil. L'alerte se déclenche quand la voix détectée cumule 1,5 s sur les 3 dernières secondes, pour ignorer une toux ou un rire. Le compte repart de zéro à chaque fermeture du micro, et ne compte que le temps où je ne suis pas seul dans le canal.
- **F444** — Une seule alerte par coupure. Elle se réarme quand le micro est rouvert puis recoupé, par moi ou par un admin ; en push-to-talk, après un appui sur la touche. Un appui sur la touche de parole prioritaire qui ouvre le micro réarme aussi. Une coupure entièrement levée réarme, même en push-to-talk sans tenir la touche : micro rétabli par le bouton, puis voix détectée touche relâchée, c'est une nouvelle coupure. Une cause qui s'ajoute ne réarme pas : un admin me coupe alors que je me suis déjà coupé, ou je me coupe touche relâchée après une alerte, il n'y a pas de seconde alerte. Entrer dans un canal vocal micro déjà coupé, ou changer de canal, commence une nouvelle coupure.
- **F445** — L'alerte, c'est un son dédié (« On ne vous entend pas ») et le bouton micro qui clignote, avec le texte « On ne vous entend pas » affiché à côté de lui sans survol, dans la barre d'appel comme dans le panneau du bas. Le son et le texte sont les mêmes dans les trois cas ; coupé par un admin, le bouton reste inactif et clignote quand même. Le visuel reste 5 secondes, ou disparaît dès que le micro est rétabli (micro rouvert, touche de push-to-talk ou de parole prioritaire enfoncée), que je coupe le casque ou que je quitte le vocal.
- **F446** — Réglages, gardés d'un lancement à l'autre et valables pour tous mes serveurs :
  - une case « Alerte micro coupé » dans l'onglet « Audio et micro », cochée par défaut ; décochée, il n'y a ni son ni visuel, et la détection ne tourne pas ;
  - dessous, une case « Aussi en push-to-talk », cochée par défaut ; décochée, le cas du push-to-talk ne déclenche plus rien ;
  - le son « On ne vous entend pas » a son interrupteur et son bouton « Écouter » dans la catégorie « Micro et casque » (F357) ; son coupé, le visuel reste ;
  - en « Ne pas déranger » (F291), « Sons d'interface » décochée ou catégorie coupée (F358) : visuel seulement.

### Ce qui ne quitte pas la machine

- **F447** — Micro fermé, aucune voix ne quitte ma machine.
  - **Pendant la fermeture** (les quatre cas du début de cette page) : aucun échantillon capté n'est encodé ni envoyé, et rien de ce qui en est tiré ne part : ni trame, ni silence, ni niveau, ni « parle ».
  - **Détection de l'alerte** (F443) : elle tourne sur ma machine seulement. Aucun message du protocole ne porte son résultat ; le serveur ne peut pas savoir qu'une alerte a eu lieu, ni que je parlais.
  - **À la fermeture** : elle prend effet tout de suite, sans attendre aucune opération en cours du client (changement de périphérique, démarrage de la chaîne, écriture des réglages, reconnexion d'un serveur). Seules les trames déjà encodées avant la coupure peuvent encore partir.
  - **À la réouverture** : la première trame envoyée ne contient que du son capté après l'ouverture. Sont jetés : la trame en cours, les tampons d'entrée, ce que le système n'avait pas encore livré (d'après l'horodatage de capture du périphérique, ou à défaut une période d'entrée), et tout ce que la chaîne de traitement sort dont le contenu a été capté avant l'ouverture, compte tenu du retard du traitement en cours. Rien de ce qui est capté après l'ouverture n'est jeté. Un réducteur de bruit qui reprend la main repart d'un état neuf.
  - **Au démarrage** : la chaîne audio démarre avec l'état de fermeture déjà connu (micro coupé, casque coupé, coupure par un admin, mode d'activation) ; un démarrage et un changement de micro comptent comme une réouverture.
  - *Tests, moteur audio* (faux périphériques, horloge de test) : pour chacun des quatre cas, 3 secondes de voix micro fermé ne mettent aucune trame dans la file d'envoi et n'annoncent jamais « parle », alors que l'alerte se déclenche dans les trois cas de F442. En push-to-talk, la touche de parole prioritaire tenue sans le droit d'admin n'envoie aucune trame (à partir de T159). Micro coupé pendant une ouverture de périphérique bloquée (faux périphérique), puis pendant une commande lente qui n'est pas audio : aucune trame. Chaîne démarrée déjà coupée par un admin, tampon d'entrée déjà rempli : aucune trame.
  - *Tests, réouverture* : un son A joué micro fermé, puis l'ouverture et un son B distinct, tous deux proches de la voix (ou un faux réducteur de bruit au retard connu, en plus d'un passage par chaque vrai niveau) : aucune des trames envoyées, une fois décodée, ne porte le son A au-dessus du plancher de bruit du test. Deux témoins : sans le rejet, le son A est retrouvé ; avec lui, le son B est retrouvé dès la première trame, sans retard de plus que celui du traitement. Vérifié à l'ouverture par le bouton micro, par le casque rétabli, par la levée d'une coupure d'admin, par la touche de push-to-talk, par la touche de parole prioritaire (à partir de T159), au démarrage de la chaîne et au changement de micro ; pour les trois niveaux de réduction de bruit (F126), annulation d'écho activée ; avec un passage de « Standard » à « Avancée » juste après l'ouverture, et un retour à « Standard » ; et quand la coupure et le rétablissement arrivent dans le même pas du fil audio.
  - *Tests, bout en bout* (vrai serveur, deux clients) : Alice, micro coupé, parle 3 secondes. Le compteur d'envoi de sa session vocale n'avance pas, Bob ne reçoit aucune trame d'elle, l'alerte se déclenche chez elle, et elle n'envoie aucun message au serveur pendant ce temps (relevé de tout ce qu'elle émet sur le WebSocket, hors ping, à partir de l'annonce de sa coupure). Même test en push-to-talk touche relâchée, et coupée par un admin (compté à l'envoi chez Alice, puisque le serveur jetterait ses trames). Avec un témoin avant et après : micro ouvert, le compteur avance et Bob l'entend.

### Rôles (ajouts V1.10)

| Action | Membre | Admin |
| --- | --- | --- |
| Prendre la parole prioritaire dans son canal vocal | Non | Oui |
| Voir qui est prioritaire dans le canal vocal où je suis | Oui | Oui |
| Voir qui est prioritaire dans un autre canal | Non | Non |
| Refuser d'être baissé par une parole prioritaire | Non | Non |
| Régler l'atténuation | Non | Oui |
| Régler la touche de parole prioritaire | Non | Oui |
| Recevoir l'alerte micro coupé, la régler | Oui | Oui |

### Choix techniques V1.10

| Brique | Choix V1.10 |
| --- | --- |
| Ouverture du micro | Toujours la porte unique `MicGate`, qui reçoit en plus la touche de parole prioritaire et le droit de s'en servir sur le serveur du vocal |
| État prioritaire | Tenu par le serveur, hors de l'état vocal diffusé ; envoyé aux présents du canal par une nouvelle portée |
| Atténuation | Appliquée par chaque auditeur, dans le fil de traitement audio, par un gain par source avec rampe ; le serveur ne décode toujours rien |
| Réglage d'atténuation | Type borné au pas de 10 dans le protocole, colonne de `settings`, clé à la racine du fichier, requête d'admin |
| Détection de l'alerte | Une seconde instance du détecteur de voix, dans le fil de traitement audio, sans lien avec « parle » ; fenêtre glissante de taille fixe |
| Réouverture du micro | Chaque sortie de la chaîne est jugée sur l'instant où son contenu a été capté ; ce qui précède l'ouverture est jeté |

### Exigences non fonctionnelles V1.10

Celles de la V1.9 ne changent pas.

| Exigence | Cible V1.10 |
| --- | --- |
| Délai de la touche de parole prioritaire | comme le push-to-talk : < 20 ms pour ouvrir le micro |
| Début de la baisse chez les auditeurs, réseau local | moins de 200 ms après l'appui |
| Latence bouche-oreille | inchangée (< 80 ms en réseau local) : ni le fondu ni la détection n'ajoutent de retard |
| Callbacks audio temps réel | inchangés : aucune allocation, aucun verrou ; fondu et détection tournent dans le fil de traitement, sans allocation par bloc |
| Voix captée micro fermé | rien ne quitte la machine (F447) |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Le serveur | ne décode toujours aucun son |
