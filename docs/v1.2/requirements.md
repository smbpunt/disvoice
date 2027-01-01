# Disvoice V1.2 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.2

La V1.2 s'ajoute à la V1.1. Les choix fonctionnels viennent de `docs/v1.2/spec.md` ; les choix techniques, les prototypes et le découpage en tâches sont dans [v1.2/plan.md](../v1.2/plan.md).

### Exigences modifiées

- **F01 (étendue)** — Un serveur s'ajoute aussi par un lien d'invitation, cliqué ou collé (F104 à F107).
- **F20 (modifiée)** — Deux modes d'activation du micro au choix : activation vocale, avec son seuil et son indicateur de niveau, ou push-to-talk (F99 à F103).
- **F23 (modifiée)** — La réduction de bruit a trois niveaux au lieu de deux (F126). Gain et annulation d'écho ne changent pas.

### Push-to-talk

- **F99** — Les réglages proposent le mode d'activation du micro : « Activation vocale » (par défaut) ou « Push-to-talk ». Le choix est conservé d'un lancement à l'autre.
- **F100** — La touche de push-to-talk est choisie par l'utilisateur par « appuyez sur une touche » : n'importe quelle touche du clavier ou bouton de souris, sauf le clic gauche. Pas de combinaison de touches.
- **F101** — La touche est globale : elle est vue quand une autre application a le focus, jeu en plein écran compris. Elle n'est pas avalée : l'application au premier plan la reçoit aussi.
- **F102** — En push-to-talk, le micro s'ouvre à l'appui et se ferme 200 ms après le relâchement. Micro coupé, casque coupé et coupure par un admin (F108) passent avant la touche.
- **F103** — Si le système demande une autorisation pour lire la touche, le client l'explique et propose d'ouvrir les réglages du système. Sans elle, le push-to-talk est signalé indisponible et l'activation vocale reste utilisable.

### Lien d'invitation

- **F104** — Le menu du serveur propose « Copier le lien d'invitation » à tout membre. Le lien a la forme `disvoice://hôte:port?fp=<empreinte>` et ne contient jamais de mot de passe ni de pseudo.
- **F105** — Un clic sur un lien ouvre le client, lancé ou non, sur l'ajout de serveur prérempli. L'hôte et l'empreinte sont affichés, et rien n'est ajouté ni contacté sans validation. Un lien invalide est refusé avec un message clair.
- **F106** — L'ajout de serveur accepte un lien collé à la place de l'adresse.
- **F107** — L'empreinte du lien est épinglée : pas d'alerte à la première connexion, et un certificat différent déclenche l'alerte d'empreinte. Pour un serveur déjà dans la liste, le lien l'ouvre ; s'il porte une autre empreinte, l'alerte d'empreinte s'affiche et l'empreinte connue n'est jamais remplacée en silence.

### Modération vocale

- **F108** — Un admin coupe ou rétablit le micro d'un utilisateur, admin compris. Le serveur cesse de relayer sa voix. La cible ne peut pas lever la coupure. Un membre est refusé. *Modifiée en V1.16.*
- **F109** — La coupure est visible de tous par une icône, et la cible en est prévenue. Elle survit à une reconnexion et à un redémarrage du serveur, jusqu'à ce qu'un admin la lève. *Modifiée en V1.16.*
- **F110** — Un admin déplace un utilisateur en vocal vers n'importe quel autre canal vocal, canal réservé aux admins compris. Un membre déplacé dans un canal réservé le voit et y parle tant qu'il y est, sans accès à son chat ; il le perd en le quittant. *Modifiée en V1.16.*
- **F111** — Un admin sort un utilisateur du vocal. L'utilisateur reste connecté au serveur. *Modifiée en V1.16.*

### Mentions

- **F112** — `@pseudo` dans un message mentionne cet utilisateur. Le serveur résout les mentions, et le client les met en évidence dans le message. *Étendue en V1.7.*
- **F113** — Taper `@` dans la saisie propose les pseudos, filtrés à la frappe. Les flèches choisissent, Entrée ou Tab valide, Échap ferme la liste.
- **F114** — `@tous` mentionne tous ceux qui peuvent lire le canal. Il est réservé aux admins : écrit par un membre, c'est du texte ordinaire. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F115** — Un message qui me mentionne est surligné, ajoute une pastille de mention distincte du compteur de non-lus (sur le canal et sur le serveur) et joue un son court, soumis au réglage « Sons d'interface ». *Étendue en V1.7.* *Étendue en V1.8.*
- **F116** — Une mention compte pour un utilisateur hors ligne, qui la retrouve à son retour. Seul un utilisateur qui peut lire le message est mentionné (canal réservé, historique « depuis l'arrivée »). On ne se mentionne pas soi-même. *Étendue en V1.7.* *Étendue en V1.8.*

### Partage d'écran

- **F117** — Dans un canal vocal, un participant partage un écran entier ou une fenêtre, choisi dans un sélecteur. Le partage est relayé par le serveur.
- **F118** — Un canal porte au plus 3 partages en même temps, un seul par utilisateur. Le suivant est refusé avec un message clair.
- **F119** — Chaque canal vocal a un droit de partager : « tout le monde » (par défaut), « admins seulement » ou « personne ». Un admin le règle dans le client et dans le fichier de configuration. Un changement à chaud arrête les partages qui ne sont plus autorisés. *Modifiée en V1.16.*
- **F120** — Les partages en cours sont signalés dans le canal, à ceux qui le voient. Un participant du canal clique sur « Regarder » : le serveur n'envoie un partage qu'à ceux qui le regardent. On regarde un seul partage à la fois.
- **F121** — Qualité : 1080p à 30 images par seconde par défaut, réglage « Source » jusqu'à 1440p, mode « Fluide » à 60 images par seconde (sous réserve du prototype, avec un encodeur matériel). Si le réseau faiblit, les images par seconde baissent ; la résolution ne descend pas sous 1080p, sauf source plus petite. Le curseur est visible.
- **F122** — Le partage porte le son : celui du système sans la voix de Disvoice pour un écran, celui de la seule application pour une fenêtre. Si le système ne sait pas le capturer, le partage part sans son, et le partageur comme les spectateurs le voient.
- **F123** — Le spectateur règle le volume du partage à part de celui des voix. « Casque coupé » le coupe aussi. Le partage s'affiche en plein écran sur demande.
- **F124** — Le partageur voit en permanence qu'il partage, et arrête quand il veut. Quitter le vocal, être déplacé, sorti ou déconnecté arrête le partage. Un admin arrête le partage d'un autre. *Modifiée en V1.16.*
- **F125** — Le partage est chiffré comme la voix. Le serveur ne décode rien, et plafonne le débit de chaque partage (réglage du serveur, dans le fichier de configuration).

### Réduction de bruit

- **F126** — La réduction de bruit a trois niveaux : « Désactivée », « Standard » (RNNoise, par défaut), « Avancée » (DeepFilterNet). L'interface dit que « Avancée » peut ajouter de la latence. Un ancien réglage activé devient « Standard », désactivé devient « Désactivée ».
- **F127** — « Tester mon micro » enregistre jusqu'à 20 secondes, s'arrête quand l'utilisateur le veut, puis rejoue l'enregistrement avec le traitement choisi. Rien n'est envoyé au serveur.
- **F128** — « Avancée » est retirable : dans un client construit sans elle, l'option n'apparaît pas et un réglage « Avancée » retombe sur « Standard ».

### Systèmes

- **F129** — Tout le code propre à un système (capture d'écran, son d'une application, touche globale, lien d'invitation, encodeur et décodeur vidéo) passe par un trait. Sur un système sans implémentation, la fonction est signalée indisponible et le reste du client marche. Le client Linux n'est pas développé en V1.2. *Étendue en V1.8.*

### Rôles (ajouts V1.2)

| Action | Membre | Admin |
| --- | --- | --- |
| Copier le lien d'invitation | Oui | Oui |
| Mentionner un utilisateur | Oui | Oui |
| Mentionner `@tous` | Non | Oui |
| Partager son écran, regarder un partage | Selon le canal | Oui |
| Régler le droit de partager d'un canal | Non | Oui |
| Arrêter le partage d'un autre | Non | Oui |
| Couper le micro d'un utilisateur, le déplacer, le sortir du vocal | Non | Oui |

### Choix techniques V1.2

| Brique | Choix V1.2 |
| --- | --- |
| Codec vidéo | H.264, sans images B |
| Encodeur et décodeur vidéo | Ceux du système : VideoToolbox (macOS), Media Foundation (Windows) |
| Transport du partage | Seconde session WebRTC str0m par participant, même port UDP |
| Son du partage | Seconde piste Opus, stéréo, 128 kbit/s |
| Capture | ScreenCaptureKit (macOS), Windows.Graphics.Capture (Windows) |
| Réduction de bruit « Avancée » | DeepFilterNet 3, derrière une feature Cargo |
| Code propre au système | Nouveau crate `crates/platform` |

### Exigences non fonctionnelles V1.2

Les cibles marquées « prototype » sont vérifiées par les tâches T18 à T22 de [v1.2/plan.md](../v1.2/plan.md), qui donnent aussi le repli.

| Exigence | Cible V1.2 |
| --- | --- |
| Partage, qualité de base | 1080p à 30 images par seconde (prototype) |
| Délai capture → affichage, réseau local | < 150 ms (prototype) |
| Première image après « Regarder » | < 1 s (prototype) |
| Débit d'un partage | 4 Mbit/s visés, 6 au plus à 30 images par seconde ; 6 visés, 8 au plus à 60 |
| Voix pendant 3 partages regardés par 10 spectateurs chacun | 0 perte, p95 du relais < 5 ms (prototype) |
| Mémoire serveur, même charge | < 256 Mo |
| Mémoire client | < 150 Mo hors partage, < 300 Mo en partageant ou en regardant |
| Latence ajoutée par la réduction de bruit « Avancée » | ≤ 40 ms (prototype) ; les cibles de latence vocale de la V1 valent pour « Standard » |
| Délai de la touche de push-to-talk | < 20 ms (prototype) |
| Ports ouverts | Inchangés : 1 TCP + 1 UDP |
| Image Docker du serveur | Inchangée : < 50 Mo |
| Partager son écran | macOS 14 ou plus, Windows 10 (1903) ou plus |
| Son d'une application partagée | macOS 14 ou plus, Windows 11 ; sinon partage sans son |
| Regarder un partage | Tous les systèmes du client V1 |
