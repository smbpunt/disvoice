# Disvoice V1.15 — Décisions et mesures

## Cadrage (29 et 30/12/2026)

Les choix fonctionnels de Bastien sont au § 9 de [spec.md](spec.md) et dans [server-header.md](server-header.md). Repris ici sous un numéro, pour pouvoir les citer :

- **D46** — Livraison `0.15`, avec l'en-tête du serveur.
- **D47** — Les catégories ont un trait et un signe à elles.
- **D48** — Les bannis se voient et se débannissent dans « Membres » ; la durée peut se taper.
- **D49** — Supprimer un message demande un second clic.
- **D50** — Micro et casque restent accessibles sur la page d'administration.
- **D51** — Trois colonnes côte à côte ; réglages par-dessus la liste seulement sous 1 140 pixels.
- **D52** — Son propre pseudo ne se change que depuis son profil.
- **D53** — « Voir plus » pour les membres hors ligne ; un Invisible en vocal est dans « En ligne ».
- **D54** — Le panneau de réglages suit la maquette « 1.15, avant les rôles ».
- **D55** — La voix perdue est corrigée dans cette livraison.
- **D56** — Une maison à gauche de la loupe remplace « ← Accueil » ; bandeaux de 68 pixels.
- **D57** — La dernière connexion est la date du départ, pas celle de l'arrivée (ancien X164).
- **D58** — « Rendre public » demande un second clic (ancien X165).
- **D59** — « Retirer mes demandes » garde son texte, sans croix (ancien X166).
- **D60** — Un membre dont la date n'est pas connue n'en affiche aucune : le projet est en bêta, rien n'est à reconstituer (ancien X170).

## Ce que l'analyse a trouvé (30/12/2026)

Trois sous-agents en lecture seule (serveur et protocole ; interface ; voix perdue), puis contrôle des points critiques et lecture des maquettes par la session principale. Code de `479d5073`. **[V]** : lu dans le code ou mesuré. **[S]** : supposé.

**Aucun choix fonctionnel n'est impossible à tenir.**

### Voix perdue : cause prouvée

- **[V] À chaque arrivée, l'offre de la session vocale des autres gagne une ligne, jamais retirée.** Un départ arrête la ligne (`voice/tracks.rs`, `stop_track`), et str0m 0.26 ne sait pas rouvrir une ligne arrêtée : elle reste dans toutes les offres suivantes.
- **[V] À 49 152 caractères (`MAX_SDP_CHARS`), le serveur refuse sa propre offre** (`voice/peer.rs`, `renegotiate`). Le nouveau venu n'a jamais de piste. Seule trace, au journal du serveur : `SDP offer not sent`.
- **[V] « Environ 90 » était faux.** Reproduit sur un vrai serveur, un résident et des arrivées une à une : tout s'entend jusqu'à la 60e (48 719 octets), plus rien à partir de la **61e**. Avec d'autres résidents, sur la négociation seule, la panne arrive à la 55e (5 autres), la 49e (10), la 37e (20) ou la 25e (30).
- **[V] À sens unique** : le nouveau venu, lui, entend le résident. Sortir du vocal et y revenir répare.
- **[V] Agrandir la limite ne règle rien** : une trame WebSocket fait 64 Kio au plus, atteinte vers la 78e arrivée, et la dépasser coupe la connexion.
- **[V] Partages, webcams et spectateurs ne sont pas touchés** : leurs lignes sont en nombre fixe et réutilisées. La musique garde une seule ligne.
- **[V] Correctif essayé dans une copie** : 1 000 arrivées réelles, toutes entendues, 13 lignes, 12 348 octets, aucune voix attribuée à un autre.

### Serveur et protocole

- **[V] La dernière connexion est notée avant la fin de la connexion**, Invisible compris, et même si le serveur est plein (`auth/login.rs`). Personne ne la lit aujourd'hui.
- **[V] Une deuxième date est inutile** (§ 8 de la spec) : il suffit de noter les départs, et de ne plus noter ce qui ne se montre pas. La base ne garde alors aucune trace d'une connexion Invisible.
- **[V] Rien ne prévient les autres admins** d'un bannissement, de sa levée ou d'un rôle changé hors ligne. Un bannissement qui expire n'envoie rien non plus.
- **[V] Pseudo, rôle et bannissement d'un membre hors ligne sont déjà acceptés**, comme tous les gestes du § 6. Expulser un Invisible hors vocal répond comme pour un hors ligne.
- **[V] « Déjà pris » n'existe que pour un pseudo.** Canaux, catégories, GIF et groupes peuvent porter le même nom.
- **[V] GIF et déplacements : rien à changer au protocole**, comme le dit la spec. Une demande suffit pour changer de catégorie et de place. La position se compte sans l'élément déplacé.

### Interface

- **[V] La fiche fermerait la page** : un seul panneau s'ouvre à la fois.
- **[V] Le bandeau d'information et Tab ne marcheraient pas sur la page** : le premier est dessiné ailleurs, le second est coupé dès qu'une fenêtre couvre l'écran.
- **[V] Perdre le focus ne suffit pas** pour « un clic ailleurs enregistre » : un clic dans le vide ne l'enlève pas. gpui prévient d'un appui hors du champ avant que la commande visée ne parte (`on_mouse_down_out`).
- **[V] Tout geste ferme les menus aujourd'hui** : le premier clic d'une suppression doit faire exception.
- **[V] Le § 6 de la spec se trompe sur quatre lignes d'« Aujourd'hui »**, sans effet sur « Après » : l'aperçu d'un lien se retire par une croix sur la carte ; « Vider la file » et « Retirer du groupe » demandent déjà confirmation ; les GIF sont une liste, pas une grille.
- **[V] Rien ne permet à un lecteur d'écran de lire le client** : gpui 0.2.2 ne le propose pas.

## Choix techniques

### Vocal

- **Réutiliser les lignes.** Un départ met la ligne au repos (`Inactive`), une arrivée la rouvre (`SendOnly`). Le protocole le permet déjà : `voice_track` dit à qui est une piste.
- **Une ligne se repose 1 seconde** avant de porter une autre voix : un paquet en retard de l'ancien sortirait sous le nom du nouveau. Sans ligne reposée, on en ajoute une.
- **50 lignes au plus**, en plus de celle du client : 49 autres et une musique tiennent dans l'offre. Au plafond, la ligne libre la plus ancienne sert sans attendre ; s'il n'y en a pas, l'arrivée attend la prochaine, avec un avertissement au journal.
- **Piège** : str0m change le sens d'une ligne tout de suite, avant l'offre, et ne le défait pas si elle est abandonnée. L'essai suivant ne verrait aucun changement : le serveur croirait la ligne ouverte sans que le client l'apprenne. `rollback()` doit donc la remettre à `Inactive` dans str0m, aux trois endroits de `peer.rs` qui abandonnent une offre (`accept_offer`, `accept_answer`, `renegotiate`).
- **La marge est faible** : 51 lignes actives font environ 48 000 octets sur 49 152. Un test la vérifie avec de grands identifiants.
- **L'heure est passée en paramètre**, pour les tests.
- **Écarté** : agrandir la limite ; 50 lignes d'avance (48 Ko par entrée, même à deux) ; refaire la session (coupe le son).

### Protocole 16

- **Demandes** (admins), sous `ClientMessage::Members(MemberRequest)` : `fetch_offline_members { query, after }` et `fetch_bans { query, after }`. `query` : `MemberQuery` ou `null` ; `after` : curseur ou `null`.
- **Curseurs par valeur**, tirés de la dernière ligne reçue : `{ last_seen, user_id }` et `{ banned_at, public_key }`. Une ligne qui part ne fait rien sauter. Les membres sans date viennent en dernier, par identifiant.
- **Réponses**, au seul demandeur, sous `ServerMessage::Members(MemberEvent)` :
  - `offline_members { request_id, members, total, state }`, chaque membre : `{ user_id, nickname, avatar, role, last_seen }`, `last_seen` valant `null` si la date n'est pas connue ;
  - `bans { request_id, bans, total, state }`, chaque banni : `{ public_key, member: { user_id, nickname, avatar } | null, banned_at, expiry }`.
- **Annonce** aux admins : `members_changed`, sans contenu. Elle part après l'écriture d'une date de départ, et à la fin d'un bannissement, d'une levée et d'un changement de rôle, d'où qu'ils viennent (client, jeton, fichier, MCP, bot), que la personne soit là ou non : sa seule absence trahirait un Invisible.
- **`state`** : le type `HistoryState` existant, `more` ou `complete`. **`total`** : le nombre de résultats de la recherche, ou du groupe entier sans recherche.
- **50 par page.** Aucun code d'erreur nouveau ; un membre reçoit `forbidden`.
- **Deux demandes plutôt qu'une** (écart avec le § 8 de la spec) : un membre et une clé jamais venue n'ont ni les mêmes champs ni le même curseur.
- `members` existe déjà comme réponse de recherche : ne pas reprendre ce nom.

### Serveur et base

- **`server/members/`**, nouveau module. Droit : `Action::Moderate`, vérifié dans `rights`. Nouvelle portée d'annonce sur le modèle de `Scope::PlaybackStatus`.
- **« Hors ligne »** : toutes les identités, sauf celles que l'appelant voit en ligne, lui-même et les bannis. Un Invisible y reste donc sans règle à part.
- **Tri et filtre en Rust**, sur toutes les lignes : il faut le total, et une base compte quelques centaines d'identités. Pas d'index.
- **Dernière connexion** (D57) : une seule date, `last_seen_at`, écrite quand une session non Invisible se termine ou passe en Invisible, y compris remplacée par une session Invisible. Elle l'est aussi à l'entrée au registre et à la sortie d'Invisible, pour qu'il en reste une si le serveur s'arrête brutalement. La fin d'une session Invisible, ou d'une session déjà remplacée par une visible, n'écrit rien.
- **Qui le dit** : le registre (`hub/roster`), seul à connaître le statut au moment du départ. Il couvre ainsi déconnexion, expulsion et bannissement. L'écriture se fait hors du registre, qui n'attend jamais la base.
- **Arrêt du serveur** : les dates des sessions encore ouvertes et non Invisibles sont écrites en une fois, avant la fermeture de la base.
- **Ordre** : `user_disconnected` peut partir avant l'écriture. `members_changed` suit donc toute écriture faite au départ ou au passage en Invisible, sinon la liste garderait l'ancienne date. Les deux cas donnent les mêmes messages. Il part aussi quand un Invisible sort du vocal, sans rien écrire.
- **Migration `0028`** : `last_seen_at` devient facultative et repart vide pour les membres existants (D60) : l'ancienne date a pu être notée en Invisible. À la création d'un membre, elle vaut toujours son arrivée, sinon une ligne sans date trahirait celui qui n'est venu qu'en Invisible.
- **Bannissements expirés** : filtrés à la lecture. Le client redemande la liste quand la première échéance affichée passe.
- **Règle de recherche des pseudos** (`direct/search.rs`, `answers`) déplacée dans `crates/text` : le client filtre « En ligne » avec la même.

### Client

- **Gestes** : logique pure dans `client-core/app` (`arming.rs`, `inline_edit.rs`), heure en paramètre ; un seul état de chaque dans le modèle, désigné par identifiant et jamais par rang. Deux composants dans `client/views/widgets`. Un seul champ, `Field::Rename`, pour tous les crayons.
- **Clic ailleurs** : `on_mouse_down_out` part à l'appui, la commande visée au relâchement : le nom s'enregistre d'abord. La ligne garde sa hauteur et la raison d'un refus s'affiche en calque, sinon le relâchement tomberait sur une autre ligne.
- **Refus du serveur** : le champ reste jusqu'à la réponse, avec un numéro d'envoi. Si un autre champ est ouvert entre-temps, la raison va dans le bandeau.
- **Entrée** : traitée à l'appui, répétitions ignorées.
- **Texte sélectionné** : une arrivée de plus dans un champ (`FocusArrival`), car seul Tab sélectionne aujourd'hui.
- **Page** : sur le modèle des réglages. `Panel::Admin` reste le même type ; seuls changent l'affichage, `covers_chat`, le clic dehors et le fond animé. Ce qui est dessous n'est pas dessiné, donc Tab n'y va pas.
- **Fiche sur la page** : gardée dans `AdminPanel`, lue par les mêmes fonctions qu'ailleurs.
- **Panneau sous 1 140 pixels** : posé en `absolute`, jamais `deferred` : gpui plante sur un `deferred` dans un autre, et le panneau a des listes déroulantes.
- **Liste des membres** : le client retire de « Hors ligne » qui est dans ses connectés. Sur `user_connected`, `user_disconnected`, `members_changed`, `member_count_changed` ou une reconnexion, il redemande les pages déjà affichées, une à une, et remplace d'un bloc. Une seule relecture à la fois : un événement reçu pendant qu'elle court en lance une autre après. Entre deux, 200 ms par page lue, une seconde au moins, pour ne pas ralentir les autres gestes (le serveur freine une session à 10 messages par seconde). Pseudo et photo se corrigent sur place.
- **GIF** : le mécanisme du sélecteur sert aussi ici (une demande à la fois, la dernière gagne), avec deux différences : une recherche trop courte vaut une recherche vide (X169), et un renommage ou une suppression corrige la case sur place. `reload_admin_gifs`, qui repart du début, ne sert plus qu'après un import.
- **Glisser** : sur le modèle de la file. Un glisser vers le bas dans la même catégorie retire 1 à la position.
- **Hauteur de 68** : nouvelle mesure pour les bandeaux ; `header` (52) sert aussi à l'écran des serveurs et ne change pas. La vue d'appel passe de 79 à 68.

### Écarté

- Rendre un nom de canal ou de GIF unique : la spec ne le demande pas.
- Un déplacement groupé ou un numéro de version de la liste des canaux : le dernier admin gagne, comme aujourd'hui.
- Prévoir les rôles de la 1.16 dans ces messages.

## Choix pris en préparant (acceptés par Bastien)

X164 à X166 sont tranchés le 30/12/2026 (D57 à D59), les autres acceptés le même jour.

- **X167** — La ligne qui montre où tombe un canal prend la couleur d'accent du thème, comme dans la file : rouge en « Noir et rouge », le thème de la maquette (F581).
- **X168** — Le bandeau de la vue d'appel passe aussi à 68 pixels (F590).
- **X169** — Avec une seule lettre, la recherche de GIF montre toute la banque : le serveur ne cherche qu'à partir de deux (F588). Pour les membres, une lettre suffit.
- **X170** — Remplacé par D60 : sans date connue, rien n'est affiché.
- **X171** — Sur ma fiche ouverte depuis l'administration, « Modifier mon profil » reste, et quitte la page pour les réglages (F587).
- **X172** — Au-delà de 50 personnes dans un canal, la voix des suivantes peut manquer. L'entrée n'est pas refusée ; le journal du serveur le dit (F591).

## Limites connues d'avance

- Changer le rôle d'un Invisible répond avec environ 0,7 ms d'écart par rapport à un absent : visible seulement en répétant la mesure.
- Un Invisible qui sort du vocal se devine : tout le monde l'a vu, puis sa ligne dit « il y a 3 jours ». C'est la règle de la spec.
- Un admin nommé dans le fichier mais jamais venu n'est pas dans la liste. Un admin banni garde son rôle, et le retrouve à la levée.
- Le pseudo d'un banni n'est pas libéré.
- Une personne refusée à sa première venue parce que le serveur est plein est déjà un membre, donc dans « Hors ligne ».
- Des arrivées très rapprochées peuvent monter une session à 50 lignes, qui restent jusqu'à la sortie : des offres de 48 Ko, mais tout s'entend.
- Les documents de la V1.14 disent encore « environ 90 arrivées » : lire « environ 60 ».

## Mesures de la voix perdue (30/12/2026)

Vrai serveur en local, un résident, arrivées et départs un à un. Copie du dépôt, aucun son joué.

| Arrivée | Offre, aujourd'hui | Entendu | Offre, avec le correctif | Entendu |
| --- | --- | --- | --- | --- |
| 30 | 24 989 octets, 31 lignes | oui | — | oui |
| 60 | 48 719 octets, 61 lignes | oui | — | oui |
| 61 à 65 | refusée | **non** | — | oui |
| 1 000 | — | — | 12 348 octets, 13 lignes | oui |

Non prouvé : le NAS, un vrai réseau avec des pertes, le client graphique, l'oreille.

## Mesures de T252 (30/12/2026)

Serveur local, build de développement, machine chargée.

| Mesure | Résultat | Cible |
| --- | --- | --- |
| Offre après 1 000 arrivées une à une, toutes entendues | 15 010 caractères | moins de 16 Kio |
| Voix d'un nouveau venu, jusqu'à sa 3e trame | médiane 91 ms, maximum 226 ms | moins de 500 ms |
| Offre à 50 lignes et celle du client, plus grands identifiants, IPv6 longue | environ 47 480 caractères | 49 152 au plus |

La première dépend du rythme : il faut autant de lignes que d'arrivées en une seconde.

## Choix pris pendant le développement

- **X173** — L'étiquette d'une ligne vocale (`a=msid`) vaut `audio` et ne nomme plus personne (T252). Réutilisée, elle désignerait l'ancien occupant ; avec un long identifiant, une offre de 50 lignes ne passerait plus.
- **X174** — Une ligne qui quitte l'écran sans clic (notification, raccourci) enregistre le nom s'il est valide. Connexion coupée, le champ et la saisie restent (T253).
- **X175** — Entrée déclenche crayon et corbeille, pas Espace : tenu, il écrirait dans le champ qui s'ouvre (T253).
- **X176** — Le journal du serveur suit la règle des dates (T255) : passer en Invisible s'y écrit comme un départ, et rien n'y dit la connexion d'un Invisible. S5 de la V1.7, qui notait toutes les connexions, ne vaut plus. Les actions de modération restent nommées.
- **X177** — Passer en Invisible pendant un vocal écrit la date, mais `members_changed` ne part qu'à la sortie du vocal : jusque-là tout le monde le voit en ligne, et l'annonce le trahirait (T257).
- **X178** — Sur la page d'administration (T256) : « Retour au serveur » ferme tout d'un coup ; changer d'onglet abandonne ce qui est en cours dans l'onglet quitté, sauf le texte tapé et un nettoyage déjà envoyé ; en vocal sur un autre serveur, le bloc vocal dit le canal et le serveur.
- **X179** — `members_changed` suit chaque `user_disconnected` : bannir un membre visible en envoie deux. La base est interrogée même sans date à écrire, sinon l'annonce arriverait plus vite pour un Invisible (T257).
- **X180** — Le début de la clé ne trouve qu'un banni jamais venu : pour les autres, la clé n'est pas affichée (T257).
- **X181** — Onglet « Canaux » (T259) : l'engrenage du canal ouvert referme ses réglages ; une durée envoyée s'affiche tout de suite et revient en arrière si le serveur refuse ; raccourcir une durée pendant un nettoyage est refusé, avec un message ; un nom tapé pendant une coupure est perdu en changeant d'onglet, le bandeau le dit.
- **X182** — Toutes les corbeilles disent « Supprimer ? » ; un aperçu et un participant disent « Retirer ? ». Dans la fiche, la photo a sa propre ligne, pour que sa corbeille ne bouge pas entre les deux clics. Photo ou accroche remplacée entre les deux clics : plus rien n'attend (T258).
- **X183** — Une fenêtre venue toute seule par-dessus une fiche garde le pseudo tapé sans l'envoyer ; un serveur arrêté ferme le champ sans rien envoyer (T258).
- **X184** — Onglet « GIF » (T261) : pas de minuterie pour la recherche, une demande à la fois et la dernière frappe gagne ; un GIF renommé reste affiché même s'il ne répond plus à la recherche ; un GIF sorti de l'écran enregistre son nom et sa corbeille n'attend plus ; un import terminé pendant un renommage attend la fin du champ ; la grille repart du début après une coupure.
- **X185** — Glisser un canal (T260) : la moitié survolée décide du côté, et non le sens du geste comme dans la file, sinon on ne pourrait pas viser une catégorie vide. Moitié haute d'une catégorie : fin du groupe au-dessus ; moitié basse : première place dedans. Sur la ligne de création : hors catégorie, en premier ; sous la liste : à la fin. Échap annule le glisser et ne ferme rien d'autre.
- **X186** — « Rendre public » n'est plus affiché quand le serveur l'est déjà : il n'y a rien à effacer (T263).
- **X187** — Expulsé, banni ou rétrogradé pendant la saisie d'un nom sur la page : la saisie est abandonnée, sans envoi, et le bandeau garde la vraie raison (T263).
- **X188** — Onglet « Membres » (T262) : pendant une recherche, les lignes déjà là restent, filtrées et sans nombre, jusqu'à la réponse ; une recherche n'attend que 200 ms par page lue ; un bannissement fini pour nous mais encore donné par le serveur est redemandé toutes les 30 secondes ; une lecture refusée le dit, avec « Réessayer ».
- **X189** — Sous 12 heures, la dernière connexion se dit en heures, même si c'était la veille (T262).
- **X190** — La durée d'un bannissement dit « Définitif », et non « définitivement » comme dans la spec (T262).
- **X191** — Dans l'onglet « Membres », la photo n'ouvre la fiche qu'à la souris, pas avec Tab (T262).
- **X192** — Après Entrée dans un champ de nom, le focus ne revient pas sur le crayon ; la spec n'en dit rien (T253).

## Se servir du crayon et de la corbeille

Pour une nouvelle liste (T253). Une cible se désigne par un identifiant, jamais par un rang.

**Crayon**

1. Une variante d'`EditTarget` (`client-core/src/app/inline_edit.rs`), avec sa longueur dans `max_chars`.
2. Ses cas dans `app/model/gestures/names.rs` (l'administration a sa logique dans `gestures/admin.rs`), que le compilateur réclame : `name_of` (nom actuel, `None` sans le droit), `judged`, `save_name` (sur place, ou envoi avec `Purpose::Rename`), `name_refusal` et `name_failed`, `name_row` (existe encore, à l'écran).
3. `model.name_view(texte, cible, Some(infobulle))`, puis `inline_name(…)` avec `Ground::Page`, ou `Ground::Floating` dans une fiche.
4. Les commandes de la ligne vont à droite, après un `flex_1` : elles ne doivent pas bouger entre l'appui et le relâchement.

**Corbeille**

1. Une variante d'`ArmTarget` (`app/arming.rs`) ; `confirmed()` donne l'action du second clic.
2. Son cas dans `can_wait` (`gestures/waits.rs`) : la cible existe, à l'écran, rien par-dessus.
3. `model.confirm_view(cible, (texte, question, infobulle))`, puis `confirm(…)` avec `Look::Trash`, `Look::Entry` (menu), `Look::Named` (« Vider ? ») ou `Look::Icon` (« Expulser ? »).

Délais, Échap, clic ailleurs, une seule attente et Entrée tenue sont déjà gérés. Sur une nouvelle page, étendre `AppView::tab_moves` pour Tab.

## Fichiers des onglets d'administration

Découpés par T256, sous `crates/client-core/src/app/` et `crates/client/src/views/`.

| Onglet | client-core | client |
| --- | --- | --- |
| Canaux (T259, T260) | `intent/admin/channels.rs`, `panels/admin/channels.rs`, `model/admin/{channels,moves}.rs`, `view/admin/{channels,channel}.rs` | `admin_lists.rs`, `admin_moves.rs`, `admin_settings.rs` |
| Membres (T262) | `{intent,panels,model,view}/admin/members.rs` | `admin_members.rs` |
| Serveur (T263) | `{intent,panels,model,view}/admin/server.rs`, `{model,view}/{playback_admin,video_admin,priority_settings}.rs` | `admin_server.rs`, `admin_video.rs` |
| GIF (T261) | `panels/admin/gifs.rs`, `model/gifs/admin.rs`, `view/gifs.rs` | `admin_gifs.rs` |
| Stockage (T263 ; rétention : T259) | `model/storage/`, `{panels,view}/storage.rs`, `intent/storage.rs` | `admin_storage.rs` |
| Aperçus de liens (T263) | `{model,view}/preview_settings.rs`, `panels/previews.rs` | `admin_previews.rs` |
| Thème (T263) | `model/admin_theme/`, `view/admin_theme.rs` | `admin_theme.rs` |

Communs, à toucher le moins possible : `{intent,panels,model,view}/admin.rs`, `model/admin/page.rs`, `view/admin_types.rs`, `views/admin.rs`, `views/admin_nav.rs`.
