# Disvoice V1.5 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.5

La V1.5 s'ajoute à la V1.4 et porte sur le chat texte : mise en forme, liens, emojis et réactions, réponses, messages épinglés, recherche. Les choix fonctionnels viennent de `docs/v1.5/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [PLAN.md](../PLAN.md), les changements de protocole (version 5) dans [PROTOCOL.md](../PROTOCOL.md). L'audio, la vidéo et le partage d'écran ne changent pas. Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.5/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.5/decisions.md](../v1.5/decisions.md), section « V1.5 — choix du cadrage ».

### Exigences modifiées

- **F30 (modifiée)** — Un message n'est plus affiché en texte brut : son texte porte une mise en forme (F190 à F194). La limite reste de 2 000 caractères, signes de mise en forme compris. Le serveur garde et envoie le texte tel qu'il a été écrit.
- **F32 (étendue)** — L'historique se charge aussi autour d'un message donné, et en redescendant (F214). Une page porte 50 messages au plus, et moins si elle ne tiendrait pas dans une trame.
- **F33, F34 (étendues)** — Supprimer un message supprime ses réactions (F207) et son épingle (F219), le retire des résultats de recherche (F224), et ses réponses affichent « Message supprimé » (F213).
- **F76 (étendue)** — Le fichier de configuration décrit aussi la mise en forme de chaque canal (F199).
- **F112, F114 (modifiées)** — `@pseudo` et `@tous` écrits dans du code ne mentionnent personne (F198).
- **F35 (précisée)** — Un message qui arrive pendant que le fil est remonté ou placé sur un message ancien (F214) reste non lu jusqu'à ce que le fil revienne en bas.
- **F115, F152 (étendues)** — Une réponse à l'un de mes messages me prévient comme une mention, et le serveur la compte à part (F215, F216).
- **F164 (modifiée)** — La recherche existe, dans un serveur (F220). Les notifications restent absentes.
- **F153, F168, F169, F170, F171, F174, F177, F180 (étendues)** — Partout où le client compte, affiche ou trie par mentions personnelles (accueil, accueil calme ou non, cartes, « On parle de vous », tri « Activité », panneau des salons), les réponses à mes messages comptent avec elles, si la case de F216 est cochée. Le texte montré par « On parle de vous » est un extrait au sens de F193, sur deux lignes au plus.
- **F183 (modifiée)** — La colonne de droite montre les membres, ou la liste des épinglés (F218), ou les résultats de recherche (F222), un seul à la fois.

### Mise en forme (§ 1)

- **F190** — Mise en forme dans une ligne : `**gras**`, `*italique*`, `~~barré~~`, `` `code` `` et `||spoiler||`. Gras, italique, barré et spoiler se combinent et s'emboîtent. Un signe ouvrant est suivi d'un caractère qui n'est pas un blanc, un signe fermant est précédé d'un caractère qui n'est pas un blanc (`2 * 3 * 4` reste tel quel). Une mise en forme ne traverse pas un saut de ligne.
- **F191** — Mise en forme par blocs : un bloc de code entre deux lignes ` ``` ` ; une citation, faite des lignes qui commencent par `> ` ; une liste à puces (`- `) ; une liste numérotée (`1. `, `2. `…, affichée avec les numéros écrits). Des lignes voisines du même genre forment un seul bloc. Citations et listes portent la mise en forme de F190 ; les blocs ne s'emboîtent pas.
- **F192** — Le code, en ligne ou en bloc, est affiché tel quel, dans une police à chasse fixe, sur un fond distinct, sans couleurs : ni mise en forme, ni lien, ni mention n'y sont actifs. Un mot collé aux ` ``` ` d'ouverture (nom de langage) n'est pas affiché.
- **F193** — Un spoiler est masqué jusqu'à ce que je clique dessus. Le clic révèle ce spoiler-là, chez moi seulement ; il le reste jusqu'à ce que je change de canal, que le message soit modifié ou que le réglage du canal change (F199). Un lien dans un spoiler masqué ne s'ouvre pas : le premier clic révèle. Un extrait (message cité, liste des épinglés, résultat de recherche, « On parle de vous ») est le début du texte sans ses signes de mise en forme ni le mot de langage, les sauts de ligne remplacés par des espaces, coupé à la place disponible ; rien n'y est cliquable, les mentions y sont du texte ordinaire, et un spoiler y reste masqué sans pouvoir être révélé. *Étendue en V1.6.*
- **F194** — Aucun texte n'est refusé pour sa mise en forme : un signe sans son pendant (`**gras`, ` ``` ` jamais refermé) s'affiche comme du texte ordinaire. L'analyse est une fonction pure, la même pour tous les clients.
- **F195** — Au-dessus de la saisie, une barre d'outils : « Gras », « Italique », « Barré », « Code », « Citation », « Liste », « Spoiler ». Avec un texte sélectionné, « Gras », « Italique », « Barré » et « Spoiler » entourent la sélection de leurs signes, ligne par ligne si elle en couvre plusieurs, les blancs du début et de la fin laissés hors des signes ; « Code » fait de même sur une ligne, et entoure d'un bloc de code une sélection de plusieurs lignes ; « Citation » et « Liste » posent leur signe au début de chaque ligne touchée. Sans sélection, un bouton insère ses signes et place le curseur dedans. Un second clic enlève : pour une sélection dont les signes sont juste à l'intérieur ou juste autour (au début de chaque ligne touchée pour « Citation » et « Liste »), et, sans sélection, pour un curseur placé entre une paire vide de ces signes. Une sélection mise en forme en partie seulement en reçoit de nouveaux. Un bouton qui ferait dépasser 2 000 caractères ne fait rien. La barre sert aussi pendant la modification d'un message (F33).
- **F196** — Raccourcis dans la saisie : Ctrl+B (⌘B sous macOS) pour le gras, Ctrl+I (⌘I) pour l'italique. Ils font ce que font les boutons.
- **F197** — La saisie accepte plusieurs lignes : Maj+Entrée insère un retour à la ligne, Entrée envoie. Un texte collé garde ses retours à la ligne ; ceux de Windows (`\r\n`, `\r`) deviennent `\n` et les autres caractères de contrôle, tabulation exceptée, sont retirés à l'insertion dans le brouillon. La saisie grandit avec le texte jusqu'à 8 lignes, puis défile.
- **F198** — `@pseudo` et `@tous` écrits dans du code (en ligne ou en bloc) ne mentionnent personne : ni mise en évidence, ni pastille, ni son. La règle ne dépend que du texte du message, pas du réglage du canal (F199).
- **F199** — Chaque canal, texte ou vocal, a un réglage « Mise en forme : activée / désactivée », activée par défaut, pour les nouveaux canaux comme pour les canaux existants. Un admin le change dans le client et dans le fichier de configuration ; un membre est refusé. Le changement s'applique à chaud chez tous ceux qui voient le canal. *Modifiée en V1.16.*
- **F200** — Mise en forme désactivée : la barre d'outils disparaît, les raccourcis de F196 ne font rien, et tous les messages du canal, anciens compris, s'affichent en texte brut, signes compris. Leurs extraits (F193) aussi : il n'y a alors ni signe retiré ni spoiler masqué. Les liens (dans tout le texte, puisqu'il n'y a plus de code), les emojis, les réactions, les mentions (toujours selon F198), les réponses, les épingles et la recherche restent actifs. Réactivée, tous les messages retrouvent leur mise en forme, sans rechargement. *Étendue en V1.6.*

### Liens (§ 2)

- **F201** — Une adresse qui commence par `http://` ou `https://` est cliquable et s'ouvre dans le navigateur du système. Elle va jusqu'au premier blanc ; n'en font pas partie, en fin d'adresse, la ponctuation (`.`, `,`, `;`, `:`, `!`, `?`, une parenthèse fermante sans son ouvrante) et les signes de mise en forme (`*`, `~`, `|`, `` ` ``), que la mise en forme du canal soit activée ou non. Toute autre adresse (`disvoice://`, `www.` seul, `mailto:`) reste du texte.
- **F202** — Le texte affiché d'un lien est exactement l'adresse ouverte : `[texte](adresse)` s'affiche tel quel, et seule l'adresse y est cliquable. Aucun aperçu n'est chargé ; le client ne contacte jamais l'adresse.

### Emojis et réactions (§ 3)

- **F203** — Un bouton emoji dans la saisie ouvre un sélecteur : la grille des emojis et un champ de recherche par nom. Un clic insère l'emoji à la place du curseur. Échap ou un clic à côté ferme le sélecteur. *Étendue en V1.6.*
- **F204** — Taper `:`, en début de texte ou après un blanc et hors du code, suivi de deux caractères ou plus, propose les emojis dont le nom correspond, comme la liste des pseudos de F113 : les flèches choisissent, Entrée ou Tab valide, Échap ferme. L'emoji choisi remplace ce qui a été tapé. Un message contient l'emoji lui-même, jamais son nom.
- **F205** — Le jeu d'emojis est le jeu Unicode standard, le même pour tous, avec pour noms les noms courts de GitHub (`:smile:`, `:thumbsup:`), en français comme en anglais. Pas d'emoji personnalisé.
- **F206** — Sur un message, l'action « Réagir » ouvre le même sélecteur ; l'emoji choisi devient ma réaction. Les réactions s'affichent sous le message en pastilles, une par emoji, avec le nombre de personnes. Une pastille nouvelle se place après les autres. Une pastille où j'ai réagi est mise en avant.
- **F207** — Un clic sur une pastille ajoute ma réaction ou la retire. Une personne réagit une fois au plus par emoji. Une pastille sans plus personne disparaît. Réagir demande de pouvoir lire le message ; les réactions sont vues en direct par ceux qui peuvent le lire. Une réaction n'est ni un non-lu ni une mention. Supprimer un message supprime ses réactions.
- **F208** — Survoler une pastille montre qui a réagi : les pseudos, 50 au plus, puis « et {n} autres ».
- **F209** — Un message porte 5 emojis différents au plus, vérifié par le serveur ; deux teintes de peau d'un même emoji sont deux emojis différents. À 5, le sélecteur ouvert par « Réagir » dit « Ce message a déjà 5 réactions différentes. » à la place de la grille, y compris s'il était déjà ouvert quand le cinquième est arrivé, et il retrouve la grille si une pastille disparaît ; cliquer une pastille existante reste possible. Un choix que le serveur refuse pour cette limite affiche le même texte.
- **F210** — Un admin retire n'importe quelle réaction : l'action « Retirer » d'une pastille l'enlève pour tout le monde. Un membre ne retire que la sienne. *Modifiée en V1.16.*

### Répondre à un message (§ 4)

- **F211** — L'action « Répondre » d'un message affiche au-dessus de la saisie la bande « Réponse à {pseudo} », avec un bouton pour l'annuler (Échap aussi). Le message envoyé ensuite est une réponse à ce message, dans le même canal ; la bande est propre au canal et disparaît quand on en change. Si le message visé est supprimé avant l'envoi, la bande disparaît et le brouillon reste. Si le serveur refuse l'envoi parce que le message visé n'existe plus, le texte revient dans la saisie, sans la bande. Modifier une réponse ne change pas le message auquel elle répond.
- **F212** — Dans le fil, une réponse montre au-dessus d'elle le message cité, sur une ligne : son auteur et le début de son texte (F193). Si le message cité est modifié, la ligne suit.
- **F213** — Si le message cité est supprimé, la ligne dit « Message supprimé », en direct comme au rechargement, et ne se clique pas. Il en va de même pour un lecteur qui ne peut pas lire le message cité (antérieur à son arrivée, F55) : son texte et son auteur ne lui sont jamais envoyés.
- **F214** — Cliquer sur le message cité saute à ce message, même ancien : le fil se place dessus et le met en évidence. Si le message n'était pas chargé, le fil montre les messages qui l'entourent, et l'historique se charge dans les deux sens. Un bouton « Revenir aux derniers messages » ramène au bas du fil ; il s'affiche tant que le fil n'y est pas, après un saut comme après un défilement à la main. Tant que le fil n'est pas en bas, un message qui arrive ne le déplace pas et reste non lu. Envoyer un message ramène au bas du fil. Un canal qu'on rouvre s'affiche toujours sur ses derniers messages, sans mise en évidence. Les épinglés (F218) et la recherche (F222) sautent de la même façon.
- **F215** — L'auteur du message cité est prévenu comme pour une mention (F115, F116) : réponse surlignée, pastille de mention sur le canal et le serveur, son, y compris s'il était hors ligne. Il n'est prévenu que s'il peut lire la réponse, et tant que le message cité existe : une réponse à un message supprimé ne prévient plus. On ne se prévient pas soi-même. Le serveur compte à part les non-lus qui répondent à un de mes messages sans me mentionner. *Étendue en V1.8.*
- **F216** — L'onglet « Apparence » des réglages a une case « Me prévenir quand on répond à mes messages », cochée par défaut, gardée d'un lancement à l'autre. Décochée, une réponse n'est ni surlignée, ni comptée dans les pastilles et sur l'accueil, ni annoncée par un son ; une réponse qui me mentionne aussi reste une mention. *Étendue en V1.8.*

### Messages épinglés (§ 5)

- **F217** — Un admin épingle et désépingle un message par les actions « Épingler » et « Désépingler ». Un canal porte 50 messages épinglés au plus, vérifié par le serveur : au-delà, l'action est refusée avec « Ce canal a déjà 50 messages épinglés. ». Un membre est refusé. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F218** — Un bouton dans l'en-tête du canal ouvre la liste de ses messages épinglés, visible de tous ceux qui lisent le canal : auteur, date et début du texte (F193), le message le plus récent en premier. Cliquer sur l'un saute à son message (F214). Sans épinglé : « Aucun message épinglé. ». Le même bouton, ou un changement de canal, ferme la liste et rend la colonne aux membres. Un lecteur n'y voit pas un message qu'il ne peut pas lire (F55). *Étendue en V1.8.*
- **F219** — Un message épinglé porte une marque dans le fil. Quand un admin épingle, une ligne discrète, « Un message a été épinglé. », s'affiche dans le fil de ceux qui ont le canal ouvert ; elle n'est pas gardée dans l'historique et ne compte pas comme non-lu. Supprimer un message épinglé retire son épingle.

### Recherche (§ 6)

- **F220 (modifiée le 10/12/2026)** — La barre de titre de la fenêtre porte une barre de recherche, centrée, avec l'invite « Rechercher dans {serveur} », tant qu'un serveur est ouvert ; elle est absente de l'accueil. Entrée lance la recherche, et ses résultats s'affichent dans la colonne de droite (F222). En haut des résultats, le choix « Ce canal » (par défaut) ou « Tout le serveur » ; en changer relance tout de suite la recherche affichée avec la nouvelle portée. « Fermer » ou Échap ferment la recherche et vident la barre. « Tout le serveur » cherche dans le serveur ouvert, pas dans les autres. *Étendue en V1.8.*
- **F221** — La recherche ignore la casse et les accents (« ete » trouve « Été »). Les mots sont des suites de lettres et de chiffres : signes de mise en forme, ponctuation et emojis ne se cherchent pas. Les mots cherchés d'un seul caractère sont ignorés ; il en faut au moins un de deux caractères ou plus, sinon « Tapez au moins deux caractères. ». Un message est trouvé s'il contient tous les mots cherchés, dans n'importe quel ordre ; un mot cherché correspond au début d'un mot du message (« épingl » trouve « épinglé », « chat » ne trouve pas « achat »). Une recherche fait 100 caractères au plus. *Étendue en V1.6.*
- **F222** — Les résultats s'affichent dans la colonne de droite, à la place des membres, du plus récent au plus ancien, par pages de 25 (« Voir plus de résultats »). Chacun donne l'auteur, la date, le canal et un extrait du message (F193) où les mots cherchés sont en évidence ; un mot trouvé dans un spoiler masqué n'est pas mis en évidence. Cliquer saute au message (F214), en ouvrant son canal s'il le faut. Dans un résultat, l'extrait commence peu avant le premier mot trouvé visible ; si, dans un canal dont la mise en forme est activée, les mots ne sont trouvés que dans un spoiler ou dans le mot de langage d'un bloc, l'extrait part du début du texte, sans rien en évidence. Sans résultat : « Aucun résultat. ». Les résultats restent affichés quand on change de canal ; « Ce canal » vaut alors, pour la recherche suivante, le canal affiché. Fermer la recherche rend la colonne aux membres.
- **F223** — Le serveur ne rend jamais un message que le demandeur ne peut pas lire : canal réservé aux admins pour un membre, message antérieur à son arrivée dans un canal « depuis l'arrivée », chat d'un canal réservé où il n'est qu'invité au vocal. La règle vaut pour chaque page. *Étendue en V1.8.*
- **F224** — Un message supprimé disparaît des résultats, y compris de ceux déjà affichés. Un message modifié se trouve par son nouveau texte et plus par l'ancien ; un résultat affiché dont le message est modifié montre le nouveau texte, ou disparaît s'il ne correspond plus. Si un résultat affiché n'est plus lisible au moment du clic (supprimé entre-temps, canal devenu réservé), le client ne saute pas, affiche « Ce message n'est plus disponible. » et retire le résultat. Les résultats d'un canal que je ne vois plus sont retirés dès que je le perds, et ceux d'un canal dont le réglage d'historique change (F53) aussi ; la liste des épinglés ouverte sur ce canal est alors redemandée.

### Retours de la séance du 10/12/2026

Corrections demandées par Bastien après les premiers essais de la V1.5 (version `0.5.0-beta.2`). F220 est modifiée, plus haut.

- **F225** — Tous les champs de saisie (zone d'écriture, recherche, formulaires) se comportent comme un champ texte du système :
  - par mot : ⌥← et ⌥→ déplacent le curseur (Ctrl+← et Ctrl+→ sous Windows), avec Maj ils sélectionnent ; ⌥⌫ efface le mot précédent et ⌥Suppr le mot suivant (Ctrl+Retour arrière, Ctrl+Suppr) ;
  - par ligne et par texte, sous macOS : ⌘← et ⌘→ vont au début et à la fin de la ligne, ⌘↑ et ⌘↓ au début et à la fin du texte, avec Maj ils sélectionnent ; ⌘⌫ efface jusqu'au début de la ligne. Sous Windows : Début et Fin pour la ligne, Ctrl+Début et Ctrl+Fin pour le texte ;
  - Maj+Début et Maj+Fin sélectionnent jusqu'au début et à la fin de la ligne ;
  - annuler et rétablir : ⌘Z et ⇧⌘Z (Ctrl+Z et Ctrl+Y sous Windows). L'historique est propre à chaque champ ; une frappe continue s'annule d'un seul coup ; il se vide quand le champ est vidé par l'application (message envoyé, formulaire fermé) ;
  - un double-clic sélectionne le mot, un triple-clic la ligne.

  Dans un champ masqué (mot de passe), le champ entier compte pour un seul mot.
- **F226** — Les actions d'un message ne sont plus des liens texte. Au survol, une barre d'icônes flotte en haut à droite du message, par-dessus son coin, sans déplacer le texte : « Réagir », « Répondre », « Modifier », puis « … » ; chaque icône a son infobulle. Un clic droit sur le message, ou « … », ouvre un menu de toutes les actions permises, icône et texte : « Réagir », « Répondre », « Modifier », « Épingler » ou « Désépingler », « Copier le texte », puis « Supprimer » à part, en rouge. Le menu se ferme par un choix, un clic à côté ou Échap. Les droits ne changent pas (F33, F34, F206, F211, F217) : une action interdite n'apparaît ni dans la barre ni dans le menu.
- **F227** — « Copier le texte » copie dans le presse-papiers le texte du message tel qu'il a été écrit, signes de mise en forme compris. Tout lecteur du message a cette action.
- **F228** — La fenêtre principale n'a plus de barre de titre native : sa rangée du haut, dessinée par le client, en tient lieu sur tous les écrans. On déplace la fenêtre en la glissant, un double-clic l'agrandit. Les boutons de la fenêtre s'y fondent : ceux du système à gauche sous macOS ; réduire, agrandir et fermer à droite sous Windows. Dans un serveur, cette rangée porte la barre de recherche (F220). Les fenêtres du partage d'écran gardent leur barre native.

### Rôles (ajouts V1.5)

| Action | Membre | Admin |
| --- | --- | --- |
| Mettre en forme, poster un lien, un emoji | Oui | Oui |
| Réagir à un message, retirer sa réaction | Oui | Oui |
| Retirer la réaction d'un autre | Non | Oui |
| Répondre à un message | Oui | Oui |
| Voir les messages épinglés | Oui | Oui |
| Épingler et désépingler | Non | Oui |
| Chercher dans ce qu'on peut lire | Oui | Oui |
| Régler la mise en forme d'un canal | Non | Oui |

### Choix techniques V1.5

| Brique | Choix V1.5 |
| --- | --- |
| Mise en forme | Analyseur maison, fonction pure d'un nouveau crate `crates/text`, partagé par le serveur et le client |
| Stockage des messages | Inchangé : le texte tel qu'écrit ; la mise en forme n'est qu'un affichage |
| Emojis | Table Unicode et noms courts GitHub de la crate `emojis`, dans `crates/protocol` |
| Recherche | Index plein texte FTS5 de SQLite (sous réserve du prototype T57), sur les mots pliés par `crates/text` |
| Police du code | Geist Mono, embarquée comme Geist (sous réserve du prototype T56) |

### Exigences non fonctionnelles V1.5

Celles de la V1.4 ne changent pas : ports, image Docker, mémoire du serveur et du client, latences, démarrage. Sa phrase « le serveur et `crates/protocol` ne changent pas » ne vaut plus, ni celle de la V1.3 « le serveur n'ajoute aucune dépendance » : la V1.5 change le serveur et le protocole, et ajoute au serveur les deux dépendances notées dans [v1.5/decisions.md](../v1.5/decisions.md). Les cibles marquées « prototype » sont vérifiées par T56 et T57 de [PLAN.md](../PLAN.md), qui donnent aussi le repli.

| Exigence | Cible V1.5 |
| --- | --- |
| Une page de résultats de recherche, base d'un million de messages | p95 < 100 ms (prototype) |
| Envoi d'un message pendant 10 recherches par seconde | p95 < 50 ms (prototype) |
| Base alourdie par l'index de recherche | < 50 % (prototype) |
| Fil de 300 messages mis en forme, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Frappe dans la saisie, brouillon de 2 000 caractères | frappe → dessin p95 < 16,7 ms (prototype) |
| Fenêtre au repos | rien ne se redessine, spoilers et sélecteur d'emojis compris |
| Image Docker du serveur, avec les deux dépendances ajoutées | inchangée : < 50 Mo (mesurée par T60, quand le serveur a les deux, puis par T70) |
| Une trame d'historique, d'épinglés ou de résultats | tient dans 64 Kio, quels que soient les messages |
