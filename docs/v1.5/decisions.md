# Disvoice V1.5 — Décisions et mesures

Partie V1.5 de [DECISIONS.md](../DECISIONS.md).

## V1.5 — choix du cadrage

Choix faits le 09/12/2026 en écrivant F190 à F224, là où `docs/v1.5/spec.md` ne dit rien. **Tous sont à valider par Bastien** (liste à cocher dans [v1.5/manual-tests.md](manual-tests.md), écrite par T70). Les choix de `docs/v1.5/spec.md` lui-même ne sont pas rouverts.

Mise en forme :

- **Signes (F190, F191)** : `**`, `*`, `~~`, `` ` ``, ` ``` `, `> `, `- `, `1. `, `||`, comme Discord. Un signe collé à un blanc ne met rien en forme (`2 * 3 * 4`). Une liste numérotée garde les numéros écrits. Pas de `_italique_`, pas de `__souligné__`, pas de barre oblique d'échappement : pour écrire un signe tel quel, on le met dans du code. Pas d'emboîtement de blocs (liste dans une citation, liste dans une liste).
- **Nom de langage (F192)** : un mot collé aux ` ``` ` d'ouverture n'est pas affiché, pour qu'un bloc copié d'ailleurs (` ```rust `) ne commence pas par « rust ». Il ne colore rien.
- **Spoiler (F193)** : révélé jusqu'au changement de canal ou à la modification du message ; jamais révélé dans un extrait sur une ligne.
- **Boutons (F195)** : « Code » donne du code en ligne, ou un bloc si la sélection couvre plusieurs lignes ; « Liste » donne une liste à puces (la liste numérotée s'écrit au clavier). Sur plusieurs lignes, gras, italique, barré et spoiler entourent chaque ligne (une mise en forme ne traverse pas un saut de ligne), et les blancs du bord de la sélection restent hors des signes. Le second clic n'enlève que si les signes sont juste à l'intérieur ou juste autour de la sélection (au début de chaque ligne pour « Citation » et « Liste »), ou si le curseur, sans sélection, est entre une paire vide ; sinon il ajoute. Un curseur posé dans un mot déjà en gras, sans sélection, insère donc une nouvelle paire. Un bouton qui ferait dépasser 2 000 caractères ne fait rien. La barre sert aussi pendant la modification d'un message.
- **Extrait (F193)** : le début du texte, sans signes ni mot de langage, sauts de ligne remplacés par des espaces, coupé à la place disponible, rien de cliquable, mentions en texte ordinaire, spoiler masqué. Un clic sur un spoiler n'en révèle qu'un ; dans un spoiler masqué, un lien ne s'ouvre pas ; changer le réglage du canal remasque tout.
- **Liens dans le code (F192)** : pas cliquables, comme les mentions n'y sont pas actives : le code s'affiche tel quel. `docs/v1.5/spec.md` ne le dit que pour les mentions.
- **Saisie (F197)** : jusqu'à 8 lignes visibles, puis elle défile. Un collage est nettoyé à l'insertion (`\r\n` et `\r` deviennent `\n`, autres caractères de contrôle retirés) : sans cela, le serveur refuserait le message.
- **Mentions dans le code (F198)** : la règle ne regarde que le texte, pas le réglage du canal. Dans un canal sans mise en forme, `` `@alice` `` ne mentionne donc pas alice non plus. Raison : une seule règle, et une mention ne change pas de sens quand un admin bascule le réglage.
- **Option du canal (F199)** : elle vaut pour le chat des canaux vocaux aussi, et elle est dans le fichier de configuration (`formatting`), parce que le fichier est le miroir de tous les réglages d'un canal (F52, F76). `docs/v1.5/spec.md` ne parle que du réglage dans le client.
- **Canal sans mise en forme (F200)** : les extraits (message cité, épinglés, résultats) sont en texte brut aussi, spoilers visibles, puisqu'il n'y a plus de spoiler. Les raccourcis de F196 ne font rien. Mentions, réponses, épingles et recherche restent actifs, comme les liens, emojis et réactions que nomme `docs/v1.5/spec.md`.

Liens :

- **Adresse (F201)** : `http://` et `https://` seulement ; ni `www.` seul, ni `disvoice://` (un lien d'invitation collé dans le chat se copie à la main). Ponctuation finale retirée du lien, ainsi que les signes de mise en forme collés à la fin (`**https://exemple.fr**`), avec ou sans mise en forme, pour que le lien ouvert soit le même dans les deux cas. Pas de confirmation avant d'ouvrir le navigateur : l'adresse affichée est l'adresse ouverte.

Emojis et réactions :

- **Noms (F204, F205)** : les noms courts de GitHub (`:smile:`, `:thumbsup:`), ceux que donne la crate `emojis`, en français comme en anglais. Les noms propres à Discord (`:slight_smile:`) n'y sont pas. Des noms français demanderaient les données CLDR, bien plus lourdes.
- **Complétion (F204)** : à partir de deux caractères après un `:` en début de texte ou après un blanc, hors du code (sinon « 10:10 » ou `std::fmt` ouvriraient la liste et Entrée la validerait), avec les touches de la liste des pseudos (F113). Un `:nom:` tapé en entier sans passer par la liste reste du texte.
- **Teintes de peau (F209)** : le sélecteur ne montre que l'emoji de base ; le serveur accepte les variantes venues d'un autre client. Deux teintes sont deux emojis différents, donc deux pastilles et deux places sur cinq.
- **Pastilles (F206, F210)** : une pastille nouvelle se place après les autres ; celle où j'ai réagi est mise en avant ; l'action d'un admin s'appelle « Retirer ».
- **Sélecteur (F203)** : Échap ou un clic à côté le ferme.
- **Qui a réagi (F208)** : 50 pseudos au plus, puis « et {n} autres ». Les pseudos sont demandés au serveur au survol : le client ne connaît que les membres en ligne.
- **À 5 emojis (F209)** : texte « Ce message a déjà 5 réactions différentes. », à la place de la grille, mis à jour en direct si le sélecteur est ouvert, et repris quand le serveur refuse un choix arrivé trop tard.
- **« Retirer n'importe quelle réaction » (F210)** : lu comme « retirer une pastille », c'est-à-dire l'emoji entier, pour tous ceux qui l'ont mis. Retirer la réaction d'une seule personne demanderait de choisir la personne dans l'infobulle ; non retenu.

Réponses :

- **Message cité illisible (F213)** : un lecteur arrivé après le message cité, dans un canal « depuis l'arrivée », lit « Message supprimé ». F55 interdit de lui envoyer ce texte ; un second texte (« Message non visible ») dirait qu'il existe quelque chose qu'il n'a pas le droit de voir, alors que partout ailleurs un message illisible n'existe pas pour lui.
- **Cible supprimée pendant la saisie (F211)** : la bande disparaît, le brouillon reste et part comme un message ordinaire. Si la suppression arrive pendant l'envoi, le serveur refuse et le texte revient dans la saisie, sans la bande. La bande est propre au canal : elle disparaît quand on en change. Échap l'annule aussi. La ligne du message cité suit une modification de ce message.
- **Réponse à un message supprimé (F215)** : elle ne prévient plus. Le serveur ne garde pas l'auteur d'un message supprimé, et le client ne peut plus savoir à qui la réponse s'adressait.
- **Réponses dans les cartes et les tris** : là où le client compte ou trie par mentions personnelles (F153, F168 à F171, F174, F177, F180 ; une réponse non lue empêche donc l'accueil calme), les réponses comptent avec elles.
- **Case « Me prévenir… » (F216)** : dans l'onglet « Apparence », faute d'onglet de notifications (prévu avec la 1.8). Le serveur compte toujours les réponses ; c'est le client qui les ignore si la case est décochée.
- **Réponse et mention à la fois (F215)** : comptée une fois, comme une mention. Modifier une réponse ne change pas le message auquel elle répond (F211).
- **Réactions et non-lus (F207)** : une réaction n'est ni un non-lu ni une mention, et ne prévient personne.

Épinglés :

- **Ligne discrète (F219)** : « Un message a été épinglé. », sans le nom de l'admin (comme les actions d'admin sur le vocal, où le serveur ne dit pas qui a agi), affichée à ceux qui ont le canal ouvert à ce moment, pas gardée dans l'historique. La garder demanderait un nouveau genre de message (ni modifiable, ni citable, ni cherchable), que `docs/v1.5/spec.md` ne demande pas. Rien à la désépingle.
- **Ordre de la liste (F218)** : par date du message, le plus récent en premier, et non par date d'épinglage : c'est l'ordre qui se pagine avec les identifiants de message.
- **Textes** : « Aucun message épinglé. », « Aucun résultat. », « Revenir aux derniers messages », « Tapez au moins deux caractères. ».
- **Limite (F217)** : texte « Ce canal a déjà 50 messages épinglés. ». Les 50 comptent tous les épinglés du canal, même ceux qu'un lecteur ne voit pas (antérieurs à son arrivée).

Recherche :

- **Place (F220, F222)** : la barre dans l'en-tête du chat, les résultats dans la colonne de droite à la place des membres ; la liste des épinglés s'ouvre au même endroit. « Ce canal » par défaut. Entrée lance la recherche. La liste des épinglés se ferme par son bouton ou en changeant de canal ; les résultats restent quand on change de canal, puisque cliquer un résultat en change.
- **Extrait d'un résultat (F222)** : il commence peu avant le premier mot trouvé visible. Un mot trouvé seulement dans un spoiler ou dans le mot de langage d'un bloc donne un résultat sans rien en évidence.
- **« Tout le serveur »** : le serveur ouvert seulement. Chercher dans tous les serveurs à la fois n'est pas dans `docs/v1.5/spec.md`.
- **Correspondance (F221)** : par début de mot (« chat » ne trouve pas « achat »), tous les mots cherchés devant être présents, sans ordre. Les mots d'un caractère sont ignorés, et il en faut au moins un de deux. Emojis et ponctuation ne se cherchent pas. Une recherche fait 100 caractères au plus.
- **Pages (F222)** : 25 résultats, du plus récent au plus ancien (pas de tri par pertinence), puis « Voir plus de résultats ».
- **Résultat devenu illisible (F224)** : texte « Ce message n'est plus disponible. » ; le résultat est retiré. Un résultat dont le message est modifié suit le nouveau texte, ou disparaît s'il ne correspond plus. Quand le réglage d'historique d'un canal change, ses résultats sont retirés et sa liste d'épinglés redemandée.

Saut à un message (F214) : le message visé reste en évidence jusqu'au saut suivant ou au retour aux derniers messages, sans animation (rien ne se redessine au repos). Tant que le fil n'est pas en bas, un message qui arrive ne déplace pas le fil et reste non lu (F35 précisée). Le bouton « Revenir aux derniers messages » s'affiche aussi après un défilement à la main. Envoyer un message ramène en bas. Un canal rouvert s'affiche toujours sur ses derniers messages.

## V1.5 — choix techniques

Arrêtés le 09/12/2026 en écrivant le plan. Ceux qui dépendent d'un prototype le disent.

- **Le texte reste le texte.** Le serveur garde `MessageBody` tel qu'écrit ; la mise en forme est un affichage. Conséquences : l'option par canal (F199) ne touche aucun message et vaut pour les anciens sans migration ; un client sans mise en forme (bot, ligne de commande) lit toujours le message ; la limite de 2 000 caractères ne change pas.
- **Analyseur maison plutôt que `pulldown-cmark`** ([IDEAS.md](../IDEAS.md) § 3 le proposait). CommonMark fait des titres, des tableaux, des images, du HTML et des liens `[texte](adresse)` qui cachent une adresse : tout cela est hors de `docs/v1.5/spec.md` et il faudrait le défaire. Il n'a pas de spoiler, et son italique `_` et ses règles de blancs ne sont pas celles de F190. Le serveur aurait aussi dû le compiler, pour les mentions hors du code. La grammaire de F190 et F191 est petite et sans emboîtement de blocs : une fonction pure, testée par propriétés.
- **Nouveau crate `crates/text`.** Le serveur a besoin des plages de code (F198), du pliage et de la correspondance (F221) ; le client de tout. Ces règles ne doivent exister qu'une fois. `crates/protocol` reste réservé à ce qui voyage ; `client-core` n'est pas une dépendance du serveur. Dépendance : `unicode-normalization` 0.1.26, pour retirer les accents (décomposition NFD, marques retirées). Elle est déjà dans `Cargo.lock`, mais seulement pour le MCP (par `rmcp`) : elle est nouvelle pour le serveur et le client. Sans dépendance à elle. Poids **non mesuré** : T60 le relève, quand le serveur dépend de `crates/text`.
- **Emojis : crate `emojis` 0.9.1**, dans `crates/protocol` (donc dans le serveur et le client). Table Unicode avec les noms courts de GitHub, cherchable sans allocation. Le serveur s'en sert pour refuser une réaction qui n'est pas un emoji ; le client pour le sélecteur et la complétion. Version relevée le 09/12/2026 par `cargo search`, épinglée exactement (`=0.9.1`) : client et serveur valident le type `Emoji` contre la même table, qui fait donc partie du protocole 5, et la changer demande une nouvelle version du protocole. Son poids dans le binaire du serveur est **non mesuré** : T59 le relève ; T60 mesure l'image Docker avec les deux dépendances (cible inchangée : < 50 Mo). Écarté : une table écrite à la main (à tenir à jour à chaque version d'Unicode) ; valider une réaction par « un seul graphème » (laisserait passer une lettre).
- **Les emojis sont du texte.** Un message contient le caractère Unicode, dessiné par la police d'emojis du système ; aucune image d'emoji n'est embarquée. Rendu sous Windows : essai à la main (T56).
- **Réactions hors de `ChatMessage`.** « J'ai réagi » dépend du lecteur. Les réactions voyagent donc dans `history` (réponse faite à un seul demandeur) et dans des événements qui nomment l'utilisateur ; `ChatMessage`, diffusé à tous, reste le même pour tous, sauf le message cité.
- **Message cité : texte entier, choisi par destinataire.** Le serveur envoie le texte entier du message cité (pas un extrait coupé, qui pourrait trancher un spoiler et le révéler) ; le client fait l'extrait selon le réglage du canal. Le hub envoie la variante `unavailable` aux lecteurs qui ne peuvent pas lire le message cité.
- **Prévenir d'une réponse : compteur à part (`unread.replies`)** plutôt qu'ajouter l'auteur cité aux mentions. La case de F216 est un réglage du client : avec un seul compteur, une case décochée ne pourrait pas retirer les réponses des pastilles reçues à la connexion.
- **Historique ancré.** `fetch_history` prend une ancre (`latest`, `before`, `after`, `around`) et `history` dit s'il reste des messages de chaque côté. Le client garde une seule fenêtre de messages par canal, aux derniers messages ou détachée.
- **Pages bornées en octets (48 Kio).** Une trame fait 64 Kio au plus dans les deux sens (`MAX_FRAME_BYTES`), et rien ne borne aujourd'hui une page de 50 messages : 50 messages de 2 000 caractères dépassent 64 Kio. Relevé par le calcul, pas reproduit. Les blocs de code et les textes cités rendent le cas probable : la version 5 borne `history`, `pins` et `search_results`.
- **Recherche : FTS5 sur nos mots pliés** (sous réserve de T57). SQLite embarqué 3.54.1, FTS5 déjà compilé par `rusqlite` `bundled` : aucune dépendance. Le texte indexé est la suite des mots pliés par `crates/text`, pour que l'index et la règle pure (`text::matches`) ne divergent pas ; le résultat est revérifié par la règle pure. Repli : colonne pliée et `LIKE`. Écarté : un moteur à part (`tantivy`), trop lourd pour l'image.
- **Droits de la recherche dans la requête.** Les canaux visibles et le plancher viennent de `rights.rs` et sont appliqués avant la limite de page, pour ne jamais compter ni rendre un message illisible.
- **Police du code : Geist Mono** (même auteur et même licence OFL que Geist), une graisse, embarquée comme Geist (sous réserve de T56). Poids **non mesuré**.
- **Aucune dépendance de plus pour le client que `emojis` et `unicode-normalization`** : pas de moteur Markdown, pas de bibliothèque d'emojis en images, pas de champ de saisie tiers (GPUI 0.2.2 n'en fournit pas ; le champ maison gagne les lignes multiples).

## V1.5 — relecture de la spec et du plan

Relecture par un sous-agent Opus qui ne voyait que `docs/v1.5/spec.md`, `CLAUDE.md` et les quatre fichiers modifiés (09/12/2026).

**Tour 1** : 27 constats (2 bloquants). Corrigés : nombre de réactions à 0 impossible à annoncer ; refus « dépendance ajoutée au serveur » de la V1.3 non levé ; ancres `after` et `around` imprécises ; réponse qui prévenait un auteur incapable de la lire, ou après la suppression du message cité ; collage venu de Windows refusé par le serveur ; boutons sur plusieurs lignes ; fin d'une adresse collée à des signes ; extrait non défini ; exigences touchées non listées (F35, F153, F169, F174, F177, F180, F183) ; choix non notés « à valider » ; noms d'emojis « de Discord » que la crate ne donne pas ; forme exacte d'un emoji et teintes ; envoi d'une réponse refusé ; mots d'un caractère ; cas limites de la recherche et du sélecteur à 5 ; trous du protocole ; tests manquants ; listes de fichiers et croisements ; repli du saut ; nombre de migrations. T59 et T67, trop grosses, sont découpées : le plan va maintenant de T56 à T70.

Écarté, ou corrigé autrement que proposé :

- **Une règle unique pour les liens et les mentions dans le code** (constat 8) — Non retenu. La mention est résolue par le serveur à l'envoi : sa règle ne peut pas dépendre d'un réglage qui change ensuite. Le lien n'est qu'un affichage : dans un canal sans mise en forme il n'y a pas de code, donc toute adresse y est cliquable. Deux règles, chacune notée plus haut.
- **Ordre des pastilles identique en direct et au rechargement** (constat 19) — Non retenu. Il faudrait garder en base la date d'arrivée de chaque emoji à part de ses réactions, ou envoyer des dates au client. Après le retrait du premier à avoir réagi, l'ordre peut différer au rechargement ; écrit comme limite connue dans [PROTOCOL.md](../PROTOCOL.md).
- **Messages déjà chargés quand un canal passe à « depuis l'arrivée »** (constat 17) — Corrigé pour les résultats et les épinglés (retirés ou redemandés). Rien pour les messages et les textes cités déjà à l'écran : c'est déjà le cas des messages du fil depuis la V1.1 (F54), le client ne connaît pas son plancher. Limite connue, inchangée.

**Tour 2** : 18 constats (aucun bloquant), tous corrigés. Table d'emojis figée avec le protocole 5 ; `after` qui ne se bloque plus sur un message supprimé ; extrait d'un résultat de recherche décalé vers le mot trouvé ; complétion `:nom:` qui s'ouvrait dans « 10:10 » ; mesure de l'image Docker déplacée de T59 à T60 ; F171 ajoutée aux exigences étendues ; F195 réécrite (« Code » sur plusieurs lignes, second clic) ; fichiers et croisements des étapes 42 et 43 ; fil détaché, épinglés et résultats au changement de canal ; tests manquants ; replis de T56 ; refus de la V1.4 levé pour le protocole et le serveur seulement ; choix non notés. Une limite connue ajoutée au protocole : la pastille des réponses reçues hors ligne peut rester trop haute après la suppression du message cité.

**Tour 3** (dernier) : 6 constats (aucun bloquant, 2 à corriger), tous corrigés, sans nouvelle relecture derrière. Suite d'une page `after` demandée avec le mauvais message, et côté coupé d'une page ; fichiers parents des nouveaux modules et `servers/` ajoutés aux croisements des étapes 42 et 43 ; titre « aucune dépendance de plus pour le client » contredit par `emojis` et `unicode-normalization` ; mot de langage en évidence dans un canal sans mise en forme ; trois choix non notés ; mention « en V1.5 » sur F32 à F35 et F76. Le relecteur n'a trouvé de défaut ni dans les dépendances entre tâches, ni dans les migrations, ni dans les quatre cas limites demandés (message cité supprimé, limite de 5 emojis, canal sans mise en forme, résultat non lisible).

## V1.5 — mesures des prototypes

**T57 — recherche dans SQLite** (09/12/2026, Apple M3 Pro, 11 cœurs, 18 Go, SSD interne, SQLite embarqué de `rusqlite` 0.43 ; sorties brutes dans `docs/proto-v1.5/` de la branche `proto/v1.5`). Base d'un million de messages (82,9 caractères en moyenne, 132,7 Mo sans index), 20 canaux dont 5 « depuis l'arrivée » et 2 réservés (un canal est les deux). Demandeur : un membre arrivé à la moitié de l'historique. Page de 25, médiane de trois p95 (pire des trois entre parenthèses), cache chaud. Un autre agent mesurait des temps de dessin sur la même machine.

| Critère | A, après `optimize` | A, index vivant | B (colonne pliée, `LIKE`) |
| --- | --- | --- | --- |
| Mot fréquent, ce canal / serveur | 11,1 (11,3) / 10,6 (10,7) ms | 15,5 (16,0) / 15,4 (15,4) ms | 45,7 / **717,6 ms** |
| Mot rare, ce canal / serveur | 0,12 / 0,09 ms | 0,15 (0,33) / 0,10 ms | 51,8 / **611,4 ms** |
| Trois mots, ce canal / serveur | 7,6 (8,0) / 7,7 (7,8) ms | 10,8 / 10,8 (10,9) ms | 51,1 / **610,6 ms** |
| Mot présent seulement dans les canaux réservés (pire cas des droits) | 25,2 (26,0) / 24,6 (26,1) ms | 25,0 / 24,7 ms | 50,3 / 528,9 ms |
| Surcoût médian d'un envoi | +0,03 ms | +0,03 ms | +0,002 ms |
| Envoi p95 pendant 10 recherches/s et 50 envois/s, connexion unique | — | 8,3 (9,9) ms | **85 054 ms** |
| Même essai, connexion de lecture à part | — | 0,9 (1,1) ms | 0,14 ms |
| Base alourdie de | +36,6 % | +33,6 % | **+67,6 %** |
| Construction de l'index | 6,2 s (`optimize` compris) | — | 3,5 s |
| Mémoire résidente du banc (processus nu, pas le serveur) | 12,9 Mo, dont 4,5 ajoutés par la recherche | — | 26,0 Mo |
| Écarts avec la règle pure | — | 0 sur 1 000 requêtes comparées (761 non vides), 520 pages | 0 (contrôle de la première version) |

« Index vivant » : après la construction, 100 000 envois indexés un par un, 10 000 modifications et 5 000 suppressions, sans `optimize`. Les chiffres de B sont ceux de la première passe (avant les corrections de la relecture, qui ne touchent pas à la raison de son échec : elle lit tous les messages lisibles et les trie).

- **Piste retenue : A**, `tokenize='ascii', detail=none, prefix='2'`, sur la connexion unique du serveur. Aucun repli. Options écartées sur une passe : valeurs par défaut (+47,8 %, 50 ms), `detail=none` seul (65 ms), `prefix='2'` seul (+74,8 %).
- **Schéma pour T64 (migration `0008`)** : `CREATE VIRTUAL TABLE message_words USING fts5(words, content='', contentless_delete=1, tokenize='ascii', detail=none, prefix='2')`, `rowid` = identifiant du message, `words` = mots pliés dédoublonnés joints par une espace (pas de ligne pour un message sans mot). Le tokenizer `ascii` redécoupe nos mots à l'identique : aucune règle ne dépend des tables Unicode de SQLite.
- **Tenue à jour** : dans la transaction qui écrit, modifie ou supprime le message. Un trigger `AFTER DELETE ON messages` retire la ligne d'index ; il se déclenche aussi sur la cascade d'une suppression de canal (mesuré : 0 ligne orpheline, contre 51 869 sans lui ; suppression d'un canal de 51 869 messages en 1,9 s au lieu de 1,4 s). Les messages existants sont indexés par une étape en Rust après le SQL de la migration (`fold` n'existe pas en SQL).
- **Requête** : `message_words CROSS JOIN messages` (FTS5 pilote la jointure), `MATCH '"mot1"* "mot2"*'`, bornes sur `rowid` (page précédente, plancher), canaux lisibles « complets » et « depuis l'arrivée » passés en deux listes venues de `rights.rs`, `ORDER BY rowid DESC LIMIT 26`. Les droits sont appliqués avant la limite. Les mots d'une requête ne contiennent que des lettres et des chiffres et sont mis entre guillemets : une saisie ne peut pas détourner la syntaxe `MATCH`.
- **`optimize`** : une fois, à la fin de la migration. Pas au démarrage ni sur minuterie : sur l'index vivant il prend 1 s, bloque le fil de la base, et l'index non optimisé reste à 1,4 fois les temps optimisés.
- **Limites relevées** : supprimer un gros canal bloque le fil de la base environ 1,5 s, index ou non (déjà vrai avant la V1.5). Le pire cas des droits (mot fréquent qui n'existe que dans des canaux illisibles) coûte environ 25 ms par requête sur ce fil.
- **Pliage et mots, pour T58** : minuscules caractère par caractère, NFD, retrait de toute la catégorie Mark, table écrite à la main (œ, æ, ß, ς, et ø, ł, đ, ﬁ, ﬂ ajoutés après la relecture), touches (`1️⃣`) en séparateurs. Mots : suites de caractères alphanumériques, moins les symboles qu'Unicode range parmi les lettres (ℹ, lettres encerclées). Pas de NFKD : il changerait des symboles et des emojis en lettres (™ → tm). **À valider par Bastien**, avec deux limites connues : les formes de compatibilité hors table ne sont pas pliées (« ２０２６ » n'est pas « 2026 ») ; dans les écritures indiennes les signes voyelles sont retirés, ce qui donne des résultats en trop.

**T56 — texte riche, saisie et emojis dans GPUI 0.2.2** (09/12/2026, Apple M3 Pro, 18 Go, écran intégré à l'échelle 2 et à 120 Hz, fenêtre de 1440×900 ; sorties brutes dans `docs/proto-v1.5/t56/` de la branche `proto/v1.5`). Médiane de trois passages, clair / sombre, chaque essai dans un processus neuf. D'autres agents compilaient pendant une partie des passages.

| Essai | Critère | Mesuré | Tenu |
| --- | --- | --- | --- |
| (a) Fil en `list`, 300 messages : intervalle p95 pendant un défilement piloté du bas jusqu'en haut (980 pas) | < 16,7 ms | 9,9 / 10,9 ms | oui |
| (a) Mémoire ajoutée, fil entièrement défilé | < 30 Mo | +20,3 / +20,3 Mo | oui |
| (a) Dessins en 10 s au repos | 0 | 0 / 0 | oui |
| (a) Clics sur le bon lien ou spoiler | 20 sur 20 | 40 sur 40 (5 cas, 16 sur une rangée repliée ; 16 spoilers basculés sur 16) | oui |
| (a) Conteneur défilant ordinaire (première piste) | < 30 Mo | +46 Mo, et 24 ms par frappe dans la saisie | non |
| (b) Frappe → dessin, p95 | < 16,7 ms | 7,9 / 8,3 ms | oui |
| (b) Clics au bon caractère | 50 sur 50 | 60 sur 60 (moitié gauche et droite, lignes repliées, fin de ligne, ligne vide) | oui |
| (b) Flèches haut et bas, sélection sur 3 lignes | — | 30 sur 30, 15 sur 15 | oui |
| (c) Sélecteur : ouverture | < 100 ms | 21,7 / 21,9 ms (première passe) | oui |
| (c) Sélecteur : frappe → dessin, p95 | < 16,7 ms | 7,9 / 9,0 ms (première passe) | oui |
| (c) Sélecteur : mémoire ajoutée | < 20 Mo | +45,1 Mo (plus grosse catégorie, 390 emojis) ; +44,4 Mo (10 recherches, 541 emojis) ; +133,8 Mo (les 1 923 emojis) ; +107,6 Mo à 14 points | **non** |
| (d) Sauts qui amènent le message visé dans la zone visible | 20 sur 20 | 20 sur 20 par `scroll_to` ; 10 sur 20 par `scroll_to_reveal_item` | oui |

- **Pistes retenues.** Fil : `list` de GPUI, un `StyledText::with_runs` dans un `InteractiveText` par bloc ; le fil borné à 100 messages n'est pas nécessaire. Saisie : élément maison sur `TextField`, lignes repliées lues dans `shape_text`, aucun repli. Saut : `ListState::scroll_to(ListOffset { item_ix, offset_in_item: 0 })`. Italique : fichier `Geist-Italic.ttf` (sans lui, GPUI rend Geist droite : pas d'italique simulé). Code : `GeistMono-Regular.ttf`. Spoiler masqué : un rectangle opaque par-dessus, la couleur seule laisse voir les emojis.
- **Sélecteur d'emojis : critère non tenu, aucun repli ne le tient.** La mémoire suit le nombre d'emojis distincts dessinés (environ 70 Ko chacun, presque indépendant de leur taille) et n'est pas rendue quand la vue est détruite : GPUI 0.2.2 ne retire jamais un glyphe de son atlas. T66 applique le repli « une catégorie à la fois, plus la recherche », qui borne l'usage courant à quelques dizaines de Mo, pas le pire cas (+134 Mo après avoir tout vu). **À trancher par Bastien** : accepter cette limite, ou une autre façon de dessiner les emojis (non essayées : emojis en images, sélecteur dans une fenêtre à part).
- **Polices embarquées** (publication officielle `vercel/geist-font`, tag `v1.9.2`, licence OFL, fichiers statiques) : `GeistMono-Regular.ttf` 149 284 octets, `Geist-Italic.ttf` 128 284 octets, `OFL.txt`. Le gras reste en graisse 600 (la 700 n'est pas embarquée).
- **Réserves sur les chiffres.** Un « dessin » est un passage dans `paint`, pas une image présentée. Les clics appellent le hit-test que suit l'événement (`TextLayout::index_for_position`, `Composer::mouse_down`) : le routage par GPUI n'est pas exercé. La frappe passe par `TextField`, pas par de vraies touches. Le repos est mesuré fenêtre inactive, sans curseur clignotant, souris dehors. Le rendu de `Geist-Italic.ttf` et de Geist Mono n'est pas vu à l'écran, le sombre non plus.
- **Consignes pour T61** : `list`, pas un conteneur ordinaire. Les méthodes de `TextLayout` paniquent sur un élément mesuré mais pas mis en place : ne garder une mise en page qu'après la mise en place, par identifiant de message, et la purger. Spoiler : couvrir toutes les lignes d'un paragraphe, pas la première. Identifiants d'éléments composés (message, bloc, morceau), sans arithmétique qui se chevauche.
- **Consignes pour T63** : donner à `TextField` un vrai mode à plusieurs lignes (le prototype gardait U+2028, visible de tout lecteur du texte). Défaut de GPUI : `LineLayout::closest_index_for_x` rend la fin de ligne pour tout point du dernier glyphe ; comparer au milieu du glyphe. Ne pas utiliser `WrappedLineLayout::position_for_index` pour une position de repli : lire nos lignes dans `wrap_boundaries`. Garde quand la mise en forme échoue (aucune ligne). Flèches : ne pas lire une mise en page périmée quand deux touches arrivent avant un dessin. `replace_and_mark_text_in_range` (composition) doit nettoyer comme la frappe.
- **Consignes pour T65** : avec `ListAlignment::Bottom`, le haut logique est vide tant que le fil est en bas ; un `scroll_by` par programme revient en bas au dessin suivant. Poser d'abord la position par `scroll_to`. `scroll_to_reveal_item` se trompe pour une cible plus bas.
- **Consignes pour T66** : `uniform_list`, une rangée par élément, teinte de base seulement (1 923 emojis), une catégorie à la fois.

## V1.5 — en cours de route

Choix faits par les tâches là où la spec ne dit rien. **Tous sont à valider par Bastien** (repris dans [v1.5/manual-tests.md](manual-tests.md) par T70).

**T58 — crate `text`** (09/12/2026) :

- **Blocs** : reconnus strictement en début de ligne (`> `, `- `, chiffres puis `. `) ; `>texte` ou ` - x` restent du texte. L'ouverture d'un bloc de code est ` ``` ` suivi d'au plus un mot ; ` ```rust extra ` n'ouvre pas de bloc. Les lignes vides du début et de la fin d'un message ne donnent pas de paragraphe ; celles du milieu sont gardées.
- **Signes** : `2*3*4` met le 3 en italique (la règle ne regarde que les blancs, comme Discord). Une fermeture ne s'apparie qu'avec une ouverture du même signe : `**a*b*c**` est du gras avec « b » en italique, `**5*3**` du gras avec un `*` tel quel ; `***x***` est gras et italique. Quand des signes se croisent, la paire intérieure gagne. Un code en ligne tient entre deux accents graves simples, sans blanc au bord. Un spoiler dans un spoiler se fond dans celui qui l'entoure.
- **Liens** : `http://` et `https://` sans tenir compte de la casse ; une adresse ne commence qu'après un caractère qui n'est ni lettre ni chiffre ; une parenthèse fermante est gardée si son ouvrante est dans l'adresse. Limites connues : `<https://ex.fr>` et `"https://ex.fr"` gardent le signe fermant dans le lien ; `https://a.fr,https://b.fr` fait un seul lien.
- **Extrait** : les numéros d'une liste numérotée sont gardés, `> ` et `- ` retirés ; le code est montré comme du texte ; le texte est entier, c'est l'affichage qui coupe.
- **Extrait d'un résultat** : c'est le mot affiché entier qui est mis en évidence (« épinglé » pour « épingl ») ; l'extrait est décalé s'il y a plus de 20 caractères avant le premier mot trouvé, et commence alors par « … ». Limite connue : un mot coupé par des signes (`épi**nglé**`) est trouvé par « ngl » sans rien en évidence, et `mo**t** motif` met « mot » en évidence ; la règle de correspondance est la même, seule la découpe diffère.
- **Recherche** : la longueur d'un mot cherché est comptée après pliage : « œ » devient « oe » et se cherche.

**T59 — protocole 5** (09/12/2026) :

- **Poids de `emojis`** : 664 736 octets (649 Kio, +3,9 %) dans `disvoice-server` en release. Mesuré en remplaçant la table par un bouchon, même profil.
- **Droit de régler la mise en forme** : l'action `ManageChannels` de `rights.rs`, sans nouvelle action.
- **Fichier miroir** : le rendu complet écrit toujours `formatting` ; le miroir n'ajoute la ligne que quand la valeur change ; absente, elle vaut `enabled`.
- **Page `around` coupée en octets** : le côté le plus long est coupé d'abord, le côté récent à égalité ; le message visé est toujours gardé. Taille comptée : le JSON de chaque message plus un séparateur, enveloppe retirée du budget.
- **`older` et `newer`** : pour `before X`, `newer` dit s'il reste un message lisible après le plus récent de la page (ou dans le canal si la page est vide) ; `after` suit la même règle en sens inverse.
- **Requêtes pas encore livrées** : `invalid_state`, avant toute vérification de droit ou d'existence.
- **`SearchQuery`** : blancs acceptés au bord, pas une requête faite seulement de blancs.
- **À retenir pour T62** : l'enveloppe d'une page ne compte pas encore les réactions ; elles entrent dans le budget de 48 Kio quand elles sont servies.

**T60 — réponses côté serveur** (09/12/2026) :

- **Mesures** : image Docker 18,4 Mo (18 396 017 octets, `docker image inspect`), avec `emojis` et `disvoice-text`. `unicode-normalization` pèse 133,5 Kio (136 720 octets, +0,77 %) dans `disvoice-server` en release une fois le pliage appelé ; rien tant que le serveur n'appelle que `code_ranges`.
- **`reply_to` sans clé étrangère** : la réponse garde l'identifiant du message cité supprimé (jamais réutilisé) et le reçoit `unavailable`. `replies` est calculé à la lecture, d'où la remise à zéro après la suppression du message cité.
- **Priorité des compteurs** : une réponse qui me mentionne compte comme mention, une réponse avec `@tous` comme `@tous`, sinon comme réponse. Une réponse modifiée pour y ajouter mon pseudo passe donc de `replies` à `mentions`.
- **« L'auteur cité ne lit plus le canal »** : repose sur le filtre des non-lus par canal lisible, déjà en place.
- **Limite connue** (écrite dans [PROTOCOL.md](../PROTOCOL.md)) : si le message cité est supprimé entre la lecture et la diffusion d'une réponse, `message_deleted` peut arriver avant un `message_created` qui porte encore le texte cité. Seuls des lecteurs qui pouvaient le lire le reçoivent ; le texte disparaît au rechargement.
- **Le trait `Atomic`** de `provisioning` sert aussi au chat. Le déplacer dans `storage` est hors de la fiche ; non fait.

**T61 — affichage de la mise en forme** (09/12/2026) :

- **Spoiler masqué** : son texte est remplacé par des `x` (blancs gardés) dessinés de la couleur du fond `spoiler`, au lieu du rectangle opaque du prototype. Aucun emoji ne peut transparaître et la mise en page du vrai texte n'est pas gardée ; seule la longueur des mots se devine. Le texte bouge un peu quand on révèle.
- **Spoilers révélés** : gardés si l'on passe par l'accueil et qu'on revient au même canal ; oubliés au changement de canal, à la modification du message et au changement de réglage.
- **Fil court** : avec la `list` alignée en bas, « Début du canal » et les premiers messages s'affichent en bas de la zone, pas en haut comme en V1.4.
- **Couleurs ajoutées au thème** (absentes de la maquette). Clair : lien `#B23A17`, code encre à 6 %, spoiler `#C9CBD3`, spoiler révélé encre à 7 %. Sombre : lien `#F08A68`, spoiler `#3A3D4A`, code et spoiler révélé clair à 8 %. Citations en couleur secondaire, puces et numéros en couleur atténuée.
- **Bloc de code** : une ligne longue passe à la ligne au lieu de déborder.
- **Texte anglais** : « Formatting: on / off ».
- **Limites connues** : `**@bob**` est mis en évidence si bob est mentionné ailleurs dans le message, alors que le serveur ne compte pas cette occurrence (précédée de `*`). GPUI 0.2.2 : un appui sur un lien ou un spoiler relâché hors du texte reste armé, et un relâchement ultérieur au même endroit le déclenche ; l'adresse ouverte reste celle du lien. Une page plus ancienne chargée depuis la ligne « Charger plus ancien » fait remonter le premier message de la hauteur de cette ligne (GPUI n'accepte pas de décalage négatif).
- **Coût** : tous les `MessageView` sont reconstruits et comparés à chaque écran publié (l'analyse, elle, ne l'est pas). Même ordre de grandeur que la V1.4 ; à mesurer si un fil long rame.
- **Capture du client** : le client se met au premier plan tout seul à son lancement (`cx.activate`) ; pendant les dix secondes de la capture, une frappe faite ailleurs pouvait arriver dans sa saisie (serveur local, rien n'est parti).

**T62 — réactions et épinglés côté serveur** (09/12/2026) :

- **Invité d'un canal réservé : `not_found` au lieu de `forbidden`** pour toute requête adressée par identifiant de message (réagir, retirer, lister qui a réagi, épingler, désépingler). Le protocole prévu disait `forbidden` ; avec lui, l'invité distinguait un message existant d'un identifiant inconnu et pouvait deviner l'activité d'un chat qu'il ne lit pas. `forbidden` reste pour `fetch_pins`, qui nomme un canal qu'il connaît. Décidé par le chef d'orchestre à la relecture.
- **Ordre des vérifications** : le droit de lire le message passe avant le rôle. Un membre reçoit `not_found` pour un message qu'il ne lit pas et `forbidden` pour un message qu'il lit.
- **Requête sans effet** (réaction déjà mise ou absente, message déjà épinglé ou pas épinglé) : acquittée, rien n'est diffusé. Un message déjà épinglé est accepté même quand le canal en a 50.
- **Ordre des pastilles** : par la plus ancienne réaction encore présente (`reactions.id`). **Pages d'épinglés** : 50 au plus, puis coupe en octets qui garde les plus récents.
- **Base** : `pins` ne garde ni l'admin qui a épinglé ni la date. Les réactions d'un utilisateur qui ne lit plus le canal restent comptées et listées.
- **Limites connues** (dans [PROTOCOL.md](../PROTOCOL.md)) : deux réactions au même emoji traitées presque en même temps peuvent être diffusées dans l'ordre inverse (un lecteur peut afficher l'avant-dernier compte jusqu'au rechargement) ; `message_deleted` peut arriver avant le `reaction_changed` ou le `message_pinned` du même message.
- **Coût relevé, non mesuré** : une requête SQLite par message de la page pour ses réactions (jusqu'à 51, une centaine pour `around`). À regrouper si T64 ou la recette mesurent un coût.

**T63 — saisie à plusieurs lignes et barre d'outils** (09/12/2026), choix à valider par Bastien :

- **Ce qui est « déjà mis en forme »** est lu par l'analyseur (`text::parse`), pas par les signes aux bords de la sélection. Si toutes les lignes le sont, le bouton enlève ; sinon il met en forme les autres.
- **Paire vide** : celle que l'analyseur laisse affichée ; le second clic l'enlève, même au milieu d'un mot. Des signes qui ferment une mise en forme et en ouvrent une autre (`*a*‸*b*`) ne comptent pas.
- **Ajout que l'analyseur ne lirait pas** : les signes du même bouton déjà dans la sélection sont fondus dans la nouvelle paire (`«*a* b»` donne `*a b*`). Sans écriture correcte, la ligne est laissée telle quelle.
- **Limites connues** : un accent grave seul dans une sélection passée en code (pas d'échappement dans la grammaire) ; sortir du gras un mot entouré de blancs ; Code sur un texte déjà entre trois accents graves. Le bouton ne change rien.
- **Plusieurs lignes** : chaque ligne est entourée à part, sans les blancs du bord et après le signe de liste ou de citation (`- **un**`). Citation et Liste sautent les lignes vides ; sans sélection, elles agissent sur la ligne du curseur.
- **Bloc de code au milieu d'une ligne** : il part sur ses propres lignes. Le second clic enlève les clôtures mais laisse le saut de ligne ajouté.
- **Après un bouton** : la sélection reste sur le texte, signes exclus ; son sens est perdu (curseur à la fin). Une sélection faite de blancs est traitée comme un curseur.
- **Barre** : cachée hors ligne (non prévu par F200 ; le champ est alors inactif). Un clic sur un bouton ne prend pas le focus au champ. Infobulles sans le raccourci.
- **Clavier** : ⌘B / ⌘I, Maj+Entrée et Maj+↑ / ↓ n'existent que dans la zone d'écriture. Début et Fin vont au bout de la ligne écrite, pas de la ligne repliée. Haut sur la première ligne va au début du texte, Bas sur la dernière à la fin.
- **Message modifié contenant `\r`** : nettoyé à l'ouverture, comme un collage.
- **Icônes** : sept SVG écrits de mémoire d'après Lucide (`bold`, `italic`, `strikethrough`, `code`, `quote`, `list`, `eye-off` pour le spoiler), non comparés au dépôt officiel.
- **Non testé** : la lecture des glyphes dans la mise en page de GPUI (ils ne se fabriquent pas hors de GPUI) ; le reste du calcul des lignes repliées l'est.

**T64 — recherche côté serveur** (09/12/2026). Mesures refaites sur le vrai serveur : Apple M3 Pro, 11 cœurs, 18 Go, un million de messages (82,9 caractères en moyenne), mêmes tirages que T57. Médiane de trois p95, pire des trois entre parenthèses. **Machine chargée** (charge de 11,6 au départ, 7,1 à la fin : un autre agent compilait). Les temps de T64 sont des allers-retours d'un client WebSocket au serveur ; ceux de T57 sont des appels SQL directs.

| Critère | T57 (après `optimize`) | T64, vrai serveur |
| --- | --- | --- |
| Aller-retour à vide, ce canal / serveur | non mesuré | 0,83 (1,01) / 0,92 (0,96) ms |
| Mot fréquent, ce canal / serveur | 11,1 / 10,6 ms | 15,3 (18,4) / 14,8 (15,4) ms |
| Mot rare, ce canal / serveur | 0,12 / 0,09 ms | 2,08 (2,17) / 2,81 (3,06) ms |
| Trois mots, ce canal / serveur | 7,6 / 7,7 ms | 10,9 (11,7) / 10,7 (11,1) ms |
| Pire cas des droits, ce canal / serveur | 25,2 / 24,6 ms | 22,7 (22,9) / 22,9 (23,2) ms |
| Surcoût médian d'un envoi, SQL direct | +0,03 ms | +0,040 (0,043) ms |
| Surcoût d'un envoi vu du client | non mesuré | +0,124 (0,129) ms |
| Envoi p95 pendant 10 recherches/s et 50 envois/s | 8,3 (9,9) ms | 14,0 (14,1) ms, médiane 1,0 ms |
| p95 des recherches pendant ces envois | non mesuré | 34,7 (35,9) ms |
| Base alourdie de | +36,6 % | +36,3 % (133,8 → 182,3 Mo) |
| Migration `0008` | 6,2 s | 6,58 (6,61) s |
| Mémoire du serveur pendant les recherches | 12,9 Mo (banc nu) | 22,3 Mo en pointe, 24,5 Mo avec les envois, 17,8 Mo au repos |

Les temps de page sont plus hauts que ceux de T57 ; la part de l'aller-retour, de la charge et du serveur n'a pas été séparée. À refaire sur machine calme à la recette (T70). Le banc n'a pas été relancé par le chef d'orchestre.

Choix à valider par Bastien :

- **Ordre des vérifications** : les droits sur le canal visé passent avant « aucun mot utilisable ». Un canal inconnu ou réservé répond `not_found` ou `forbidden` même avec une requête vide.
- **`before`** est une simple borne : un identifiant inexistant n'est pas une erreur.
- **Revérification** : une ligne de l'index que la règle pure refuse est écartée, avec une ligne `warn` au journal ; la page reste `more` s'il y avait une suite, et une page vide n'est jamais `more`.
- **Coupe en octets** : une page trop grosse garde les résultats les plus récents et répond `more`.
- **Démarrage** : la migration `0008` retarde l'écoute de 6,6 s pour un million de messages, une fois. Chaque migration écrit sa durée au journal.
- **Réponses et `ack`** : [PROTOCOL.md](../PROTOCOL.md) disait « avant l'`ack` » pour `search_results`, `pins`, `reactors` et la configuration ; le serveur les envoie juste après, comme `history` depuis la V1. Le texte est aligné sur le code.
- **Limite connue** : un mot très employé dans des canaux que le demandeur ne lit pas répond plus lentement (environ 24 ms au lieu de moins de 3 ms). Un membre patient peut en déduire que ce mot y est fréquent.
- **Non fait** : une méthode commune pour retrouver un canal dans la disposition (le même parcours existe à six endroits hors T64).

**T65 — saut à un message et retour aux derniers messages** (09/12/2026), choix à valider par Bastien :

- **Chargement vers le bas** : par un lien « Charger les messages suivants » (« Load later messages »), comme « Charger plus ancien ». La page s'affiche depuis son premier message, même si l'on a défilé pendant le chargement ; rien n'est lu avant que le fil soit en bas.
- **« Revenir aux derniers messages »** : redemande les derniers messages si la fenêtre est détachée, et ne la remplace qu'à l'arrivée de la page ; sinon le bouton fait seulement redescendre le fil.
- **Canal quitté détaché** (ou caché par la vue d'appel) : il se rouvre en bas, sans mise en évidence. **Envoyer un message** ramène aux derniers messages.
- **Mise en évidence** : elle reste quand on défile à la main, et part au saut suivant ou au retour. Un saut refusé rétablit celle d'avant. Couleur `target` ajoutée au thème, absente de la maquette.
- **Saut hors ligne** vers un message non chargé : ignoré, sans message. **Saut refusé vers un autre canal** : on reste sur ce canal, avec l'avis.
- **Place du fil** : le modèle la tient seul ; l'interface la rapporte avec le numéro du dernier défilement appliqué, jamais depuis une liste pas encore dessinée. Entre un défilement demandé et le rapport, le modèle suppose le fil en bas pour un retour en bas, remonté pour un saut.
- **Message reçu pendant qu'une page rejoint la fin** : la fenêtre reste détachée tant qu'elle ne le contient pas ; il faut alors un clic de plus sur « Charger les messages suivants ».
- **`view_refreshed`** (changement de rôle ou d'accès) : ramène en bas un fil détaché et recharge le canal.
- **Mention reçue fil détaché** : le texte de la dernière mention non lue est gardé pour « On parle de vous ». Si elle est supprimée, la précédente n'a plus que son nombre.
- **Dette** : trois marqueurs disent « une page est en route » (`slot.loading`, `awaited`, `Focus::Awaiting`) ; `awaited` n'est pas nettoyé après un refus (sans effet trouvé) ; `ServerState::add_history` ne sert plus qu'à des tests ; la fenêtre de messages n'est bornée dans aucun sens, comme en V1.4.

**T67 — épinglés et colonne de droite** (10/12/2026), choix à valider par Bastien :

- **Ligne « Un message a été épinglé. »** : elle ne s'affiche que si le fil montre ses derniers messages, sous le message le plus récent. **Pas de ligne dans un fil détaché après un saut : écart à F219**, qui dit « ceux qui ont le canal ouvert ». Elle disparaît quand le fil change ou que sa fenêtre est remplacée (autre canal, vue d'appel, saut, retour, reconnexion).
- **Liste** : visible seulement sur le chat affiché ; elle se ferme au changement de canal et à l'ouverture de la vue d'appel (F218 ne nomme que le bouton et le changement de canal). « Désépingler » n'est que dans les actions du message dans le fil, pas dans la liste.
- **Première page refusée ou perdue** : « Messages épinglés indisponibles. Rouvrez la liste pour réessayer. », sans bouton « Réessayer ».
- **Redemandes** : une seule en route à la fois ; un épinglage annoncé pendant qu'une page est attendue la rend due. Un saut refusé (`not_found`) redemande la liste ouverte.
- **Rattachement des pages** : la page `pins` ne dit pas à quelle demande elle répond (seulement son canal). Le client tient une file par connexion ; une redemande rend caduques les demandes d'avant, et une page qui ne peut pas suivre le curseur attendu est lue comme une première page. Reste : une page mal rattachée peut être montrée un instant avant que le refus fasse redemander la liste. Un identifiant de demande dans `pins` lèverait le doute (changement de protocole, non fait).
- **Textes absents de la spec** : « Messages épinglés », « Épinglé », « Épinglage impossible : {raison} », « Désépinglage impossible : {raison} », et l'anglais.
- **Reste** : si un saut est refusé, les lignes d'épinglage déjà affichées ont été retirées à l'envoi du saut. `ChatView.pins_open` répète ce que dit `ServerView.side`.
- **Icône** `pin.svg` : écrite de mémoire d'après Lucide, non comparée au dépôt officiel.

**T66 — emojis et réactions côté client** (10/12/2026), choix à valider par Bastien :

- **Noms des emojis** : les noms courts de GitHub, en anglais dans les deux langues. Un nom correspond s'il commence par le texte tapé ou si l'un de ses mots (après `_`) commence par lui ; une espace tapée vaut `_`. Ordre : le nom qui commence par le texte, puis le plus court. 53 emojis sur 1 923 n'ont pas de nom court : la recherche ne les trouve pas, leur infobulle donne le nom long.
- **Teintes de peau** : seule la teinte de base se choisit. Une autre teinte venue d'ailleurs s'affiche en pastille, comptée à part.
- **`:smile:` tapé en entier** sans passer par la liste : reste du texte (conforme au cadrage).
- **Sélecteur** : il se ferme après un choix ; Entrée prend le premier résultat ; clic dehors ou Échap le ferment. Il s'ouvre toujours au-dessus de la zone d'écriture, même depuis « Réagir » sur un message. Recherche limitée à 40 caractères, 80 résultats au plus. Il se ferme au changement de canal, à la suppression du message visé, à une coupure.
- **À 5 emojis** : le texte de la limite remplace la grille et les onglets sont inactifs. Un emoji déjà porté peut encore partir (recherche et Entrée) ; le serveur reste juge.
- **Pas d'état optimiste** : une pastille ne change qu'à la diffusion du serveur. L'ordre des pastilles peut différer de celui du serveur jusqu'au rechargement.
- **Infobulle « qui a réagi »** : une demande à l'ouverture, une de plus quand cet emoji change pendant qu'elle est ouverte ; réponse gardée tant que l'emoji ne change pas, oubliée à une coupure ; « Liste indisponible » en cas d'échec, un nouveau survol réessaie.
- **Brouillon** : un emoji qui ferait dépasser 2 000 caractères n'est pas inséré ; il s'insère au curseur sans remplacer la sélection.
- **Textes absents de la spec** : « Réagir », « Retirer », « Emoji », « Rechercher un emoji », « Aucun emoji trouvé », « Liste indisponible », « Réaction refusée : {raison} », noms des neuf catégories, et l'anglais.
- **Limites connues** : une réaction reçue pour un message hors de la fenêtre chargée est ignorée, la page fait foi quand elle arrive ; `message_deleted` avant un `reaction_changed` du même message : ce dernier est ignoré.
- **Icône** `smile.svg` : Lucide.

**T68 — réponses côté client** (10/12/2026), choix à valider par Bastien :

- **Bande « Réponse à {pseudo} »** : perdue dès que le canal affiché change, accueil compris (F211) ; le brouillon reste. Pendant une modification elle est cachée et revient ensuite ; « Répondre » reste affiché mais ne fait rien. Bouton « Annuler », sans icône.
- **Envoi refusé** : `not_found` rend le texte sans la bande, avec « Réponse non envoyée : le message auquel vous répondiez a été supprimé. ». Toute autre erreur rend le texte avec la bande, si le canal est toujours affiché et le message visé toujours chargé. Comme pour un message ordinaire, le texte ne revient que si la saisie est restée vide.
- **Échap** : ferme d'abord une liste ouverte (pseudos, emojis), puis le sélecteur d'emojis, puis la modification, puis la bande. Derrière la vue d'appel, il ne touche ni à la bande ni à la modification du chat caché.
- **Réglage** : clé `reply_notice` (`"on"` / `"off"`) dans `interface.json`, cochée par défaut ; un ancien fichier se lit comme « cochée ». Décochée : les réponses ne sont ni surlignées, ni comptées, ni sonores ; l'état continue de les compter, seul l'affichage les ignore.
- **Ordre des actions d'un message** : Réagir, Répondre, Modifier, Épingler, Supprimer.
- **Ligne citée** : style atténué, au-dessus de l'en-tête du message.
- **Limites connues** : les réponses non lues comptées à la connexion ne sont pas décomptées si le message cité est supprimé ensuite (le protocole ne donne pas leurs identifiants) ; un canal supprimé pendant l'envoi d'une réponse donne aussi `not_found`, et l'avis dit « supprimé » à tort ; après un échec, la bande ne revient pas si l'on avait répondu loin dans l'historique (message visé plus chargé) ; le texte rendu l'est dans le canal affiché, même si ce n'est plus celui de l'envoi (déjà vrai avant).
- **Dette** : l'extrait de « On parle de vous » est calculé à l'affichage (trois entrées au plus), pas en cache.

**T69 — recherche côté client** (10/12/2026), choix à valider par Bastien :

- **Une seule demande de recherche en route**, tous serveurs confondus : `search_results` ne dit pas à quelle demande il répond. Une recherche lancée pendant ce temps attend son tour ; une plus récente la remplace. Une recherche sur un serveur peut donc attendre la page d'un autre, plus lent. Un identifiant de demande dans `search_results` (et dans `pins`) lèverait la contrainte : changement de protocole, non fait.
- **Barre vide** : Entrée n'ouvre rien. **Mots d'un seul caractère** : rien n'est envoyé, la colonne dit « Tapez au moins deux caractères. ».
- **Portée** : « Ce canal » par défaut, c'est le canal affiché au moment où l'on lance ; un changement de portée vaut pour la recherche suivante.
- **Durée de vie des résultats** : gardés au changement de canal, en vue d'appel du même serveur et sur l'accueil ; fermés dès que le serveur affiché change ; les épinglés les remplacent, et l'inverse. Toute fermeture vide la barre et remet « Ce canal » ; « Fermer » et Échap rendent en plus le focus à la zone d'écriture. Échap ferme d'abord le sélecteur d'emojis s'il est ouvert.
- **Canal perdu, réglage d'historique changé, `view_refreshed`, reconnexion** : la recherche est relancée depuis la première page (F224 dit « retirés » : le client ne trie pas lui-même, il redemande). Les pages chargées par « Voir plus » sont perdues. Si le canal cherché n'est plus dans la disposition, les résultats se ferment.
- **Nouveaux messages** : ils n'entrent pas dans des résultats déjà affichés.
- **Saut refusé faute de droits** : dit comme un message disparu (« Ce message n'est plus disponible. »), pour tous les sauts, épinglés et réponses compris ; le résultat est retiré.
- **Apparence** : mots trouvés sur fond `accent_soft`, texte `accent_ink` ; barre large de 360 px au plus (jeton `search.bar_width`, absent de la maquette). Textes absents de la spec : « Rechercher », « Résultats », « Recherche… », « Recherche impossible : {raison} », et l'anglais.
- **Connexion** : seule une vraie perte de connexion (`Connecting`, `Reconnecting`, `Stopped`) fait oublier les demandes en route de la recherche et des épinglés ; l'état `Connected` arrive après la synchronisation et ne doit rien oublier.
- **Limite connue** : hors ligne, « Réessayer » reste sans effet jusqu'à la reconnexion, qui relance la recherche.

**T70 — recette V1.5** (10/12/2026) :

- **Mesures refaites, machine calme** (charge 1,8 à 2,9, Apple M3 Pro) : temps de recherche proches de T64 (mot fréquent 16,0 / 14,3 ms, pire cas des droits 22,9 / 23,6 ms, envoi p95 14,1 ms pendant les recherches) ; l'écart avec le prototype T57 ne vient donc pas de la charge. Image du serveur 18 704 328 octets, du bot 17 220 448. Détail dans [v1.5/acceptance.md](acceptance.md).
- **Index contre règle** : 0 écart sur 1 000 recherches tirées au hasard après 2 000 modifications et 1 000 suppressions, sur le vrai serveur (`search_bench --only-checks`). Le serveur rend des pages de 25 : la première page et `more` sont comparés, une recherche sur cinq est suivie jusqu'à 4 pages (T57 comparait la liste entière).
- **Réactions d'une page d'historique** (suivi de T62) : 1,60 ms avec 3 emojis par message contre 1,26 ms sans, pour 50 messages. Les deux pages font leurs 50 requêtes SQLite : l'écart mesure la lecture et l'envoi des réactions, pas le coût des requêtes elles-mêmes. Laissé tel quel.
- **Mémoire du client** (fil de 300 messages, sélecteur d'emojis ouvert) : non mesurée. À faire par Bastien, ESSAIS T70.2.
- **F193, écart trouvé et corrigé** : `view/excerpt.rs::parts` masque les spoilers des quatre extraits avec la règle du fil (`rich::mask`, un `x` par caractère) ; la vue ne reçoit plus le vrai texte. Un mot trouvé dans un spoiler n'est jamais mis en évidence.
- **Écarts mineurs, à valider par Bastien** : la complétion `:nom` s'ouvre entre accents graves dans un canal sans mise en forme (F204, essai T70.3) ; le bouton emoji est caché hors ligne (F200, essai T70.4).
- **Limite du champ de recherche** : la création du contenu d'un champ passe de `crates/client` à `client-core` (`Field::empty_text`), pour que le test exerce la vraie limite de 100 caractères.
- **Test de la dernière visite** (`the_relaunch_tells_the_previous_visit`) : dépend de l'horloge murale (même milliseconde, ou horloge qui recule) ; 50 passages sur 50 réussis en local, un échec sur la CI à T63. Non corrigé.
- **CI** : rouge de T63 à T68 sans être regardée. `cargo test --workspace` active toujours la feature `share` de `client-core` et ne voit ni le bot et le MCP compilés seuls, ni le code mort que la CI Windows refuse. Corrigé à T69 ; la vérification d'après fusion comprend maintenant ces configurations et la lecture de la CI.

**T72 — raccourcis de saisie** (10/12/2026, à valider par Bastien) :

| Action | macOS | Windows (et Linux) |
| --- | --- | --- |
| Mot précédent / suivant | ⌥← / ⌥→ (fin du mot) | Ctrl+← / Ctrl+→ (début du mot suivant) |
| Sélection par mot | ⌥⇧← / ⌥⇧→ | Ctrl+Maj+← / Ctrl+Maj+→ |
| Effacer le mot précédent / suivant | ⌥⌫ / ⌥Suppr | Ctrl+Retour arrière / Ctrl+Suppr |
| Début / fin de ligne | ⌘← / ⌘→ | Début / Fin |
| Sélection jusqu'au début / à la fin de ligne | ⌘⇧← / ⌘⇧→, Maj+Début / Maj+Fin | Maj+Début / Maj+Fin |
| Début / fin du texte | ⌘↑ / ⌘↓ | Ctrl+Début / Ctrl+Fin |
| Sélection jusqu'au début / à la fin du texte | ⌘⇧↑ / ⌘⇧↓ | Ctrl+Maj+Début / Ctrl+Maj+Fin |
| Effacer jusqu'au début de la ligne | ⌘⌫ | — |
| Annuler / rétablir | ⌘Z / ⇧⌘Z | Ctrl+Z / Ctrl+Y, Ctrl+Maj+Z |

- **Ligne** : la ligne écrite, pas la ligne repliée (comme S6). Dans un long paragraphe replié, ⌘← va au début du paragraphe et ⌘⌫ efface tout ce qui précède le curseur ; ⌘Z le rend.
- **Mots** : segments Unicode (UAX #29) ; « l'été » est un seul mot ; un emoji, même composé, est un mot ; €, ± et → comptent comme des lettres.
- **Annulation** : 100 pas par champ. Une frappe continue, une suite de Retour arrière et une suite de Suppr font chacune un pas ; un déplacement du curseur ferme le pas ; collage, couper, mot ou ligne effacés : un pas chacun. Rien n'entre dans l'historique pendant une composition au clavier. Le champ masqué accepte annuler et rétablir.
- **Clics** : le triple-clic prend la ligne sans son saut de ligne ; au-delà de trois clics, toujours la ligne ; un double-clic ne prend jamais un saut de ligne (rien sur une ligne vide).
- **Limites** : après un double ou un triple clic, glisser n'étend pas la sélection par mot ou par ligne, et Maj+double-clic non plus ; un double-clic après la fin d'un texte fini par un blanc sélectionne le blanc.
- **Code** : `ModalView::AddServer` porte un `Box<AddServerView>` (clippy `large_enum_variant` après l'ajout de `FieldView.rewrite`). Aucune dépendance ajoutée.

**T71 — barre de titre et recherche** (10/12/2026, à valider par Bastien) :

- **Rangée d'un serveur hors ligne** : vide, elle ne sert qu'à déplacer la fenêtre.
- **Portée** : choisir la portée déjà active ne relance rien ; la relance reprend le texte de la recherche affichée, pas celui de la barre s'il a changé depuis ; sans canal affiché, la pastille ne change pas.
- **Barre** : 340 px, jamais moins de 200 ; vidée en passant à un autre serveur, même sans résultats, gardée par un détour par l'accueil ; la loupe est à gauche du champ, hors de son cadre.
- **Rangée** : 60 px de haut ; 76 px laissés aux boutons de macOS, rien en plein écran ; chaque bouton de Windows fait 46 px, sans infobulle.
- **Boutons de macOS** : placés à (18, 12), dans la barre native de 28 pt, donc un peu au-dessus du centre de la rangée. Plus bas, ils sortaient de la vue du système et leur moitié basse risquait de ne plus répondre.
- **Glisser sous macOS** : GPUI 0.2.2 ne sait pas déplacer une fenêtre sous macOS. `disvoice_platform::window::WindowDrag` retient le clic et appelle `performWindowDragWithEvent:` depuis une tâche de premier plan, hors de l'emprunt de l'application (`AsyncApp::update` panique sur un double emprunt). Dépendance directe ajoutée à `crates/platform` : `objc2 = "=0.6.5"`, déjà tirée par `dispatch2` (aucun crate nouveau).
- **Modales** : une bande transparente de la hauteur de la rangée est peinte par-dessus les modales, pour le glisser, le double-clic et, sous Windows, les boutons de la fenêtre (non assombris par le voile). Un clic dans cette hauteur ne ferme plus la modale. La page de réglages laisse cette bande vide en haut.
- **Icônes** : `search`, `minus`, `square`, `copy`, `x`, écrites de mémoire d'après Lucide, non comparées au dépôt officiel.
- **Limites** : rien n'est vu à l'écran ; Windows n'est compilé que par la CI ; l'ombre et le bord haut de la fenêtre sous Windows sont supposés « comme Zed ».

**T73 — actions d'un message** (10/12/2026, à valider par Bastien) :

- **Ordre** : celui de F226 (Réagir, Répondre, Modifier, Épingler ou Désépingler, Copier le texte, Supprimer) ; il remplace R10.
- **Hors ligne** : Modifier, Supprimer et Épingler restent proposés, comme avant (le serveur reste juge) ; seuls Réagir et Répondre disparaissent. « Copier le texte » reste.
- **Fermeture du menu** : en plus d'un choix, d'un clic à côté et d'Échap, il se ferme quand on fait défiler le fil (il reste au point de la fenêtre où il s'est ouvert) et à toute autre action dans le client. Un clic gauche à côté ne fait que le fermer ; un clic droit sur un autre message ouvre le menu de celui-ci ; « … » d'un autre message demande deux appuis (le premier ferme).
- **Sélecteur d'emojis** : ouvrir le menu ferme le sélecteur ; ils ne sont jamais ouverts ensemble.
- **Place du menu** : par « … », il s'ouvre au point de l'appui, vers le bas et la gauche, et non calé sous le bouton ; au clic droit, vers le bas et la droite ; il bascule s'il sortait de la fenêtre.
- **Surlignage** : le message garde son fond de survol tant que son menu est ouvert ; ce fond remplace alors ceux de la mention, du saut et de la modification.
- **Textes nouveaux** : « Copier le texte » / « Copy text », « Plus » / « More ».
- **Icônes** : `reply`, `pencil`, `trash-2`, `pin-off`, écrites de mémoire d'après Lucide, non comparées au dépôt officiel ; « copier » reprend `copy.svg` de T71.
- **Limites** : un menu dont la ligne sort de l'écran parce que des messages arrivent reste ouvert dans le modèle, et le prochain Échap ne fait que le fermer ; le menu ne suit pas sa ligne quand le fil se décale tout seul ; au survol d'un interstice de la barre, le curseur peut prendre la forme d'une main au-dessus d'un lien caché dessous. `keeps_menu` fait environ 55 lignes (liste exhaustive des actions, non découpée).

