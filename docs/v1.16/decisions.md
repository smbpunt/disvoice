# Disvoice V1.16 — Décisions et mesures

## Cadrage (29 au 31/12/2026)

Les choix fonctionnels de Bastien sont au § 8 de [spec.md](spec.md). Repris ici sous un numéro, pour pouvoir les citer :

- **D61** — Un rôle hérite d'un parent ; deux familles de droits, serveur et canal ; rien ne s'interdit.
- **D62** — Visiteur est un rôle sans droits à lui : ceux de « Tout le monde ». Aucune exception pour lui.
- **D63** — Un non-admin ouvre la page d'administration et n'y voit que ses onglets.
- **D64** — « Gérer les canaux » ne touche pas à « Qui peut ? ». On n'agit pas sur plus haut que soi.
- **D65** — Un visiteur ne voit que les admins et les modérateurs, tant qu'on ne lui donne pas plus.
- **D66** — « Voir comme » est un œil, pas un onglet.
- **D67** — Pas de mot de passe par canal. Un visiteur va en vocal là où c'est ouvert à « Tout le monde ».
- **D68** — Un serveur neuf a « accueil », ouvert à tous.
- **D69** — Un canal sorti de sa catégorie suit le serveur ; s'il s'ouvre à plus de monde, on demande.
- **D70** — « Réagir » est un droit de canal.
- **D71** — Redevenu visiteur, on garde ses messages privés en lecture seule.
- **D72** — « Depuis l'arrivée » compte à partir de l'accès au canal en lecture.
- **D73** — L'ordre d'une file va avec « Contrôler celle des autres », tout arrêter avec « Modérer le vocal ».
- **D74** — Au départ, seul Membre existe en plus des rôles d'office ; un nouveau venu est visiteur.
- **D75** — Les valeurs de départ se changent toutes dans l'administration.
- **D76** — Un admin écrit en privé à tout le monde, visiteurs compris.
- **D77** — L'admin range les rôles à la main ; le pseudo a la couleur du plus haut.
- **D78** — L'écran dit « A aussi les droits de », jamais « hérite de ».
- **D79** — « Places », « Invitations » et « Journal » des maquettes sont pour la 1.17.
- **D80** — Une personne déplacée dans un vocal qu'elle ne voit pas y parle le temps du passage, comme avant (F110), même si ses rôles ne le permettent pas (ancien X198, décidé le 31/12/2026).
- **D81** — « Donner des rôles » est un droit qui se coche sur un rôle. Seul un admin donne ou retire Admin (décidé le 31/12/2026).
- **D82** — Expulser et bannir restent ensemble dans « Gérer les membres », sans droit à part (décidé le 31/12/2026).

## Ce que l'analyse a trouvé (31/12/2026)

Quatre sous-agents en lecture seule (rôles et visiteur ; réglages et configuration ; effets en direct ; client), puis lecture des maquettes, contrôle dans le code et deux essais par la session principale. Code de `8468bc98`. **[V]** : lu dans le code ou essayé. **[S]** : supposé.

**Aucun choix fonctionnel n'est impossible à tenir, aucun problème technique critique.**

### Serveur

- **[V] Le rôle est dans `admin_keys`** : être admin, c'est avoir sa clé dans cette table. `rights` décide presque tout, mais une quinzaine d'endroits comparent encore `Role::Admin` eux-mêmes (`rights/playback.rs`, `rights/video.rs`, `hub/scope.rs`, `playback/requests.rs`, `rights/direct/access.rs`…).
- **[V] Défaut existant** : plusieurs gestes jugent le rôle gardé par la session (`Caller.role`), qui peut être en retard sur celui du registre. Un admin rétrogradé peut encore supprimer un message ou bannir pendant un court instant. Corrigé par T265.
- **[V] Aucun geste contre un membre ne regarde le rôle de la cible.**
- **[V] Écrire, réagir et parler n'ont aucun droit propre** : voir le canal suffit.
- **[V] « Parler » ne coûte rien par paquet** : `admits_frame` (`voice/peer.rs`) jette déjà la voix d'une personne coupée, sur un simple booléen de sa session.
- **[V] Un changement de rôle et un changement de canal se publient à part**, le premier sans numéro d'ordre. Une liste resserrée et un rôle élargi en même temps peuvent donc se croiser.
- **[V] Les étapes d'un changement de canaux ne sont pas dans une même transaction** (`layout/store.rs`). Seule la configuration l'est.
- **[V] L'historique « depuis l'arrivée » tient à une seule valeur par personne** (`users.history_floor`), lue partout, non-lus compris même en historique complet.
- **[V] Arrivées, départs, statuts, pseudos et photos partent à tous**, y compris quand une session tombe (`hub/roster/entries.rs`).
- **[V] En vocal, seul l'identifiant voyage** : sans la liste des membres, un visiteur verrait « #12 ».
- **[V] Un `@pseudo` crée un repère même pour qui ne lit pas le canal** : un visiteur pourrait tester des pseudos.
- **[V] Pour un groupe privé, le contrôle rend « oui » avant de regarder quoi que ce soit** (`rights/direct/access.rs`, `admit`).
- **[V] Aperçu et application d'une garde plus courte sont deux demandes sans lien**, et un déplacement ne déclenche jamais le nettoyage.
- **[V] Une trame fait 64 Kio au plus**, et rien ne borne le nombre de canaux. L'état envoyé à la connexion déborde déjà vers 150 à 180 canaux [S]. Envoyer dix listes par canal l'aggraverait.
- **[V] Un fichier de configuration fait 32 Kio au plus** par le MCP et le bot.

### Client

- **[V] Environ 45 endroits décident d'après le rôle ou une politique de canal**, dans 35 fichiers, sans fonction commune.
- **[V] Un message ne porte que l'identifiant, le pseudo et la photo de son auteur** : absent, son rôle est inconnu.
- **[V] Une fenêtre (`Modal`) remplace la page d'administration** au lieu de la couvrir.
- **[V] La liste déroulante ne permet qu'un choix** et se ferme à chaque clic.
- **[V] Répondre, modifier et réagir dépendent du même état de la saisie** : à séparer, puisque « Réagir » a son droit.
- **[V] Un canal affiché qui disparaît est remplacé sans rien dire.**
- **[V] Aucun choix de couleur n'existe** ; `crates/theme` sait déjà calculer un contraste.

## Choix techniques

### Un seul calcul des droits

- **`rights` rend une décision et sa raison** : `Allowed(Why)` ou `Denied(WhyNot)`. Le reste du serveur ne lit que oui ou non ; « Voir comme » affiche la raison. Si plusieurs rôles donnent le droit, le plus haut est cité, pour une réponse stable.
- **`RightsTable`, immuable, remplacée d'un bloc.** Un ensemble de rôles tient dans un `u64`. Pour chaque (canal, action) et chaque droit du serveur, un masque des rôles permis, déjà étendu aux descendants. Décider = un `ET` entre deux nombres. Elle porte aussi les rôles de chaque identité et les réglages effectifs. La raison se calcule à la demande.
- **Échec fermé** : une identité, un canal ou un rôle absent de la table n'a aucun droit. Les `Role::Member` mis par défaut aujourd'hui disparaissent, comme `Caller.role`.
- **Agir contre quelqu'un** : une seule fonction, `act_on(acteur, cible, geste)`. Ordre : droit de l'acteur, soi-même, cible visible (pour un message : le message lisible), rang de la cible, puis présence. Dans l'autre ordre, un admin Invisible répondrait autrement qu'un admin présent.
- **Écarté** : une table par combinaison de rôles (rien à gagner) ; recalculer l'héritage à chaque destinataire ; un `Arc<Mutex>` partagé.

### Un seul chemin quand les droits changent

Pour un rôle, un parent, une liste, un déplacement, une suppression, le fichier **ou une première connexion** (sinon un nouveau venu, absent de la table, n'aurait pas même les droits de « Tout le monde ») :

1. Sur le fil de la base, une transaction : écrire, calculer avant et après, mettre à jour les dates d'accès.
2. **Depuis ce même fil, après la validation**, envoyer la nouvelle table, numérotée, au registre, puis au vocal, puis à la lecture. Publiée depuis la tâche de la demande, les courses reviendraient.
3. Chacun applique d'une traite : le registre refiltre et annonce ; le vocal sort, arrête, coupe ; la lecture retire les éléments interdits.
4. Ensuite : envois de fichiers coupés, vue renvoyée à ceux qui gagnent, nettoyage.

- **Pas d'interblocage [V]** : la base a son propre fil, le registre n'attend personne, le vocal n'attend que le registre, la file de la lecture n'est pas bornée.
- **Écrire, réagir, modifier, envoyer** : le droit se lit sur le fil de la base, dans le même travail que l'écriture. **Entrer, partager, parler, déplacer** : il se lit dans la tâche vocale, au moment d'agir.
- **Canal disparu** : il garde sa dernière table pour filtrer ses départs, comme aujourd'hui (`hub/scope.rs`).
- Le fichier ne publie plus les canaux avant les rôles : une seule table.

### Base, migrations `0029` à `0031`

- Une par tâche : rôles, réglages, dates d'accès. Une migration déjà passée n'est jamais rejouée : la compléter plus tard laisserait une base incomplète.
- `roles` (nom unique sans casse, genre `admin`, `everyone`, `visitor` ou `custom`, couleur, parent, place), `role_rights`, `role_holders` **par clé publique**, à la place de `admin_keys`, recopiée : un admin du fichier peut n'être jamais venu.
- `permission_lists` et `permission_list_roles` : une ligne de liste veut dire « valeur propre », même vide. Dans le code, `Inherited<T>` vaut `Follow` ou `Own(T)`, jamais une option : une liste vide n'est pas « suit ».
- Autres réglages : colonnes facultatives sur `channels` et `categories`, obligatoires sur `settings`.
- `channel_access (channel_id, user_id, floor_message_id)` : une ligne tant que la personne voit le canal, quel que soit le réglage d'historique. Elle ne donne jamais un droit, seulement une date. Sans ligne, rien n'est lisible.
- **Une seule fonction, `reconcile_access`**, dans la transaction de chaque changement et à la première connexion : elle compare qui voit quoi à la table, ajoute les gains au dernier message connu, retire les pertes. Pas pour un invité du vocal.
- **Piège essayé : ne pas reconstruire `channels`.** Avec les clés étrangères actives, comme à l'ouverture de la base, un `DROP TABLE channels` efface **tous les messages** (0 restant sur 2 à l'essai). Les anciennes colonnes se retirent par `DROP COLUMN` ; `bitrate_kbps` ne le peut pas (contrainte de table) : elle reste, et une nouvelle colonne prend le débit. Personne ne la lit plus, mais la contrainte oblige à l'écrire à chaque vocal créé. Test obligatoire : migration avec des messages, puis création d'un vocal.

### Protocole 17

- **Demandes sur les rôles** (admins) : `create_role`, `rename_role`, `set_role_color`, `move_role`, `set_role_parent`, `set_role_right`, `delete_role`. Avec « Donner des rôles » aussi : `grant_role`, `revoke_role`, jugés dans la transaction, sur les droits du rôle à cet instant. `set_role` disparaît. Un seul code d'erreur nouveau : `role_cycle`.
- **Demandes sur les réglages** (admins) : `fetch_settings { scope }`, `set_setting { scope, value }`, `reset_setting`, `reset_settings`. `scope` : serveur, catégorie ou canal. Les neuf `set_channel_*` de réglage et le débit par défaut disparaissent.
- **Accord** : une demande qui ouvre un canal, raccourcit une garde ou ferme un canal en supprimant un rôle est refusée par `confirmation_required { impact }`, sauf si elle porte `confirmed` avec l'identifiant de cet impact : une empreinte des canaux touchés, de leurs rôles et des durées, avant et après, recalculée dans la transaction. Le nombre de messages n'y entre pas : il vieillit à chaque seconde. 50 canaux listés au plus, avec le total. Un non-admin ne reçoit que les durées et les nombres, jamais les rôles : ce qui ouvre un canal lui est refusé, accord ou non. Une seule mécanique pour tous les cas de F596, F609 et F614.
- **Voir comme** : `explain_access { channel_id, subject }`, `subject` étant un rôle ou un membre.
- **Ce que chacun reçoit** : ses droits du serveur, et par canal `can`, les actions qui lui sont permises, avec les réglages effectifs utiles (historique, mise en forme, gardes, débit). Le client ne recalcule aucun héritage. À tous, `roles_changed` : identifiant, nom, couleur, place ; et le changement du rôle affiché de quelqu'un, le même pour un présent, un absent et un Invisible, envoyé à un visiteur seulement s'il lit un de ses messages ou le voit. Aux admins seuls : parents, droits, listes et nombre de valeurs propres.
- **`role` devient la liste des rôles** dans les membres et les fiches, plus ce qui les protège (admin, « Gérer les membres », « Donner des rôles »), pour griser ce que F594 et F598 refusent. `roles_changed` dit à chacun quels rôles il peut donner. Un message porte l'identifiant du rôle le plus haut de son auteur ; la couleur vient de `roles_changed`.
- **Présents d'un vocal** : leur nom et leur photo sont envoyés à qui voit le vocal sans voir les membres.
- `voice_joined` et l'état vocal disent si la personne écoute seulement. C'est distinct de la coupure par un modérateur.
- **Annonces aux admins**, sans contenu : `settings_changed` et `members_changed` ; le client relit ce qui est ouvert.
- La demande des membres hors ligne gagne un filtre « visiteurs ».

### Visiteur

- **Une fonction pure, `presence(lecteur, cible)`**, étend `hub/roster/visibility.rs` : soi-même ; tout, avec le droit ; les admins et modérateurs ; les personnes d'un vocal vu, toujours « en ligne » ; sinon rien.
- **Tout refus se décide avant de lire la cible** : inconnu, absent et Invisible donnent la même réponse.
- **Pseudo et photo changés** : envoyés à un visiteur s'il voit la personne, partage une conversation avec elle ou peut lire un de ses messages.
- Un visiteur qui change de droits reçoit une vue neuve. Quand c'est la cible qui change (modérateur nommé, entrée en vocal), elle apparaît ou disparaît chez lui.
- **Messages privés** : le droit se teste en tête de `admit`, avant la sortie des groupes. Refus : `forbidden`, puisqu'il s'agit de mon droit et non de l'autre personne.

### Configuration, version 3

```toml
config_version = 3
admins = ["…"]

[[roles]]                    # l'ordre des blocs est l'ordre affiché
id = 4
name = "Membre"
color = "blue"
parent = "Tout le monde"
rights = ["see_members"]     # manage_channels, moderate_messages, moderate_voice, manage_members, give_roles, manage_gifs

[defaults]                   # « Tous les canaux », tout est écrit
view = ["Membre"]            # write, react, send_files, speak, share, webcam, launch
mention_everyone = []        # vide : Admin seulement ; control aussi
history = "since_join"

[[categories]]
id = 2
name = "Guilde"
view = ["Raid"]              # clé absente : suit au-dessus
```

- Les rôles d'office ont `kind = "admin"`, `"visitor"` ou `"everyone"`. Un rôle est cité par son nom ; le renommer dans le client réécrit les listes.
- **Fichier d'une version plus ancienne** : mis de côté et réécrit depuis la base, comme l'ancien format l'est déjà (`ReplaceLegacy`). Ce chemin ne prend aujourd'hui que les fichiers sans version, et refuse les clés récentes : il doit reconnaître la version 2 et n'en lire que le réseau. Sans cela, un serveur existant ne démarrerait plus (`InvalidWithoutSynced`). À faire en même temps que la version 3.
- **Plan** : une ligne `expose` par canal qui s'ouvre, avec les rôles avant et après, raccourcie : au-delà de 512 caractères, un résumé devient une erreur interne.
- **Bot** : il exige un canal réservé aux admins ; il lira que « Voir et rejoindre » y est « Admin seulement ».

### Client

- **`state/rights.rs`** : `may(droit)`, `may_in(canal, action)`, `may_on(membre, geste)`. Aucune autre lecture d'un rôle pour décider. Écrit d'abord sur les rôles d'aujourd'hui (T266) : le passage au protocole 17 ne touche alors qu'un fichier.
- **Liste à cocher** : nouveau composant, déplié dans le panneau. Ni liste déroulante, ni `deferred`, qui fait planter gpui dans un autre.
- **Fenêtre de confirmation** : gardée dans `AdminPanel`, comme la fiche d'un membre, et dessinée par-dessus la page.
- **Glisser** : la file, les canaux et maintenant les rôles : troisième usage, donc une seule logique.
- **« Voir comme »** : contenu de la page, avec retour à l'onglet d'où l'on vient.
- **Couleurs** : neuf noms (blanc, bleu, vert, violet, rose, orange, turquoise, jaune, gris), comme dans les maquettes. Une fonction pure de `crates/theme` donne la teinte de chaque thème, éclaircie ou assombrie jusqu'à 4,5. Le format des thèmes ne change pas.

### Écarté

- Une couleur libre : illisible sur un thème sur deux.
- Écrire dans le fichier qui a quel rôle : il dépasserait 32 Kio vers 300 à 400 membres [S], et chaque rôle donné ferait échouer les plans du MCP et du bot.
- Convertir les anciens réglages d'accès : la spec l'exclut (§ 7).
- Une demande d'aperçu à part : le refus avec l'impact suffit, et il ne peut pas être oublié.

## Cas non prévus, tranchés en préparant (acquis le 31/12/2026)

Dans l'ordre de ce qui mérite le plus d'être relu :

- **X193** — **Mise à jour d'un serveur existant : rien n'est converti.** Les admins le restent ; tous les autres deviennent visiteurs, et tous les canaux suivent « Tous les canaux », « accueil » et les canaux réservés compris. Tant que Membre n'est donné à personne, seuls les admins voient des canaux. **Refermer les canaux réservés avant de donner Membre.** Dans un canal « Depuis l'arrivée », les anciens membres ne revoient pas les messages d'avant ; rien n'est effacé, et « Complet » les montre. Les admins gardent leur ancienne date.
- **X198** — Parler est tranché par D80. Le reste suit ses rôles : partager, allumer sa webcam, lancer une musique ou une vidéo. Le passage n'ouvre jamais le chat.
- **X203** — **« On ne peut rien contre un admin » couvre ses messages** : un modérateur ne supprime ni le message d'un admin, ni son aperçu. Épingler, retirer une réaction, contrôler, vider ou arrêter une lecture, lever un bannissement ne visent personne : permis.
- **X208** — **Un admin ne retire plus l'aperçu d'un autre dans une conversation privée** (F395) : la spec dit que modérer n'y vaut jamais.
- **X205** — **Banque de GIF** : un GIF y entre si « Voir et rejoindre » du canal contient tous les rôles de « Tous les canaux », ou « Tout le monde ». Si « Tous les canaux » est « Admin seulement », seul un canal ouvert à « Tout le monde » l'alimente. Un visiteur qui peut envoyer un fichier verra donc des GIF venus de canaux de Membre.
- **X213** — **Le fichier, le MCP et le bot règlent les rôles, pas qui les a**, sauf les admins. Donner un rôle se fait dans le client.
- **X219** — **Limites de « Donner des rôles »** : un modérateur ne donne pas un rôle qui a un droit sur le serveur que lui n'a pas, sinon il nommerait quelqu'un de plus fort que lui. Il peut donner un rôle égal au sien, mais ne le retire pas à un autre qui donne aussi des rôles. Il peut donner un rôle qui ouvre des canaux qu'il ne voit pas, comme Raid : c'est l'usage attendu.
- **X204** — **« Gérer les membres » ou « Donner des rôles » sans « Voir les membres »** ne donne pas ce dernier : l'onglet ne montre que les personnes visibles et les bannis, et on n'agit que sur eux. Les bannis demandent « Gérer les membres ». Ces droits se cochent donc avec « Voir les membres ».
- **X218** — **Dans un canal qu'il lit, un visiteur voit aussi le nom des personnes citées** : mentionnées, celles qui ont réagi, et qui a demandé la musique ou la vidéo en cours. Sans cela, le canal serait illisible. Le nom seul : ni fiche, ni statut.
- **X194** — Visiteur n'est proposé ni dans une liste, ni comme parent, et ses réglages n'ont pas de droits à cocher : on ouvre à « Tout le monde ».
- **X195** — La couleur de « Tout le monde » ne se voit sur aucun pseudo : chacun a au moins Visiteur, placé au-dessus.
- **X196** — Un rôle supprimé quitte les listes sans que son parent y entre, ce qui ouvrirait des canaux. Une liste vidée devient « Admin seulement ». Ses porteurs ne reçoivent pas le parent ; sans autre rôle, ils sont visiteurs.
- **X197** — 50 rôles au plus, noms de 32 caractères et uniques, neuf couleurs.
- **X199** — Un fichier, un GIF, `@tous` ou une commande `!` demandent « Écrire », comme modifier son message. Supprimer son message et retirer sa réaction restent permis.
- **X200** — Perdre « Écrire » n'arrête pas une musique déjà lancée ; perdre « Lancer » ou « Voir » retire tout ce qu'on a mis, lecture en cours comprise. Un demandeur parti est jugé sur ses rôles.
- **X201** — « Modérer le vocal » donne aussi, dans les canaux qu'on voit : qui regarde un partage, la file vue du dehors. Une coupure de micro vaut partout, même là où le modérateur ne voit pas.
- **X202** — Une personne dans un vocal que le modérateur ne voit pas répond « pas en vocal ».
- **X206** — Un visiteur ne mentionne que les personnes qu'il connaît (admins, modérateurs, auteurs lisibles, présents d'un vocal vu) ; les autres `@pseudo` restent du texte.
- **X207** — Un visiteur ne voit pas le nombre de membres. Un auteur a son nom et sa photo, sans fiche.
- **X209** — Un canal qui s'ouvre ne donne aucun ancien message non lu, même en historique complet.
- **X210** — « Écrire » et « Voir » ouverts à « Tout le monde » dans « accueil », mais ni réaction, ni fichier : la spec ne cite que la lecture et l'écriture.
- **X211** — « Gérer les canaux » : une catégorie vide que je ne pourrais pas voir ne m'est pas montrée ; un déplacement qui raccourcit la garde est permis, avec la même confirmation ; supprimer un canal n'exige que de le voir.
- **X212** — Rendre « Voir et rejoindre » à la catégorie, ou « Tout reprendre », demande confirmation si le canal s'ouvre : on n'y choisit pas les rôles. Un rôle sans porteur compte comme « plus de monde ». Un changement par le fichier ne demande rien ; le journal du serveur le note.
- **X214** — La fiche montre les rôles sans les changer ; cela se fait dans « Membres ».
- **X215** — Aucun canal visible : « Aucun canal ne vous est ouvert pour l'instant. »
- **X216** — Mon pseudo dans le chat prend la couleur de mon rôle, et non plus l'accent du thème. Vocal, épinglés, recherche et fiche gardent leurs couleurs. Sous mon pseudo : le nom de mon rôle le plus haut.
- **X217** — Le jeton admin (F42) reste utilisable par toute personne connectée, visiteur compris.

## Limites connues d'avance

- Les identifiants se suivent : un visiteur devine l'ordre de grandeur du nombre de membres.
- « Ce pseudo est déjà pris » révèle qu'un pseudo existe : inévitable (F04).
- Refuser de supprimer une catégorie, avec la raison, dit qu'elle contient un canal caché.
- Un téléchargement commencé va au bout après la perte de l'accès.
- Les nombres de messages d'une confirmation sont une estimation, comme aujourd'hui.
- Un admin banni ou jamais venu compte pour « le dernier admin » : un serveur peut rester sans admin utilisable.
- Au-delà de 150 canaux environ, l'état de connexion peut dépasser une trame : limite d'aujourd'hui, à ne pas aggraver.

## Mesures (31/12/2026)

SQLite 3.54 sur ce Mac, base sur disque, hors du dépôt, en Python. Ordre de grandeur seulement : à refaire avec le vrai code et sur le NAS.

| Dates d'accès écrites en une transaction | Ajout | Retrait |
| --- | --- | --- |
| 100 000 (1 000 identités, 100 canaux) | 52 ms | 102 ms |
| 200 000 (1 000 identités, 200 canaux) | 117 ms | 201 ms |

Non mesuré : la reconstruction de la table des droits, le calcul avant et après, la taille de l'état de connexion.

## Choix pris pendant le développement

À valider par Bastien à la fin. Numéros à la suite de X219. Onze validés le 01/01/2027, aucun refusé ; les 27 autres restent ouverts, dont X247, présenté ce jour-là et laissé tel quel sans être tranché.

- **X220** (T265) — `layout_changed` et `role_changed` partent dès l'écriture : pour une configuration, avant `config_applied` et `server_renamed`. Musique coupée : les lectures s'arrêtent avant `server_features_changed`. Canal vocal supprimé : la fin de sa file peut être annoncée avant `voice_left`.
- **X221** (T265) — Un nettoyage par pages s'arrête si l'admin qui l'a demandé est rétrogradé en route ; ce qui est déjà parti reste effacé.
- **X222** (T267) — Un modérateur invité dans un vocal réservé (F110) ne « voit » pas ce canal : il n'y modère pas et n'y fait venir personne. **Validé par Bastien le 01/01/2027.**
- **X223** (T267) — Cible inconnue : `not_found`, sauf déplacer ou sortir du vocal, qui répondent « pas en vocal ». Couper le micro d'un inconnu : `not_found` pour un admin, « pas en vocal » pour un modérateur.
- **X224** (T267) — Un admin change ses propres rôles, sauf le dernier admin. Retirer sa propre accroche ou un lien par le geste de modération reste aux admins : chacun passe par son profil.
- **X225** (T268) — « Oui » ferme la fenêtre de confirmation tout de suite ; un refus se lit sur la page, et la fenêtre se rouvre si le serveur redemande. L'ouvrir ferme la fiche et enregistre le nom en cours.
- **X226** (T269) — Une liste ne peut pas exclure un admin : là où « Personne » le refusait, il passe désormais. Seul l'interrupteur du serveur (F542) l'arrête. **Validé par Bastien le 01/01/2027.**
- **X227** (T269) — Parcourir la banque de GIF demande de pouvoir envoyer un fichier quelque part, ou « Voir les membres et leur écrire », ou « Gérer les GIF ». **Validé par Bastien le 01/01/2027.**
- **X228** (T269) — Un nom de rôle inconnu dans le fichier n'empêche pas le serveur de démarrer : le fichier est laissé tel quel, signalé, et le serveur garde ses derniers réglages.
- **X229** (T270) — À la création d'un rôle, la couleur se choisit par son nom dans un menu ; au départ, parent « Tout le monde » et couleur bleue. Un droit venu de plusieurs ancêtres cite le plus proche.
- **X230** (T271) — L'accord vaut pour un effet précis : mêmes canaux, mêmes rôles, mêmes durées, même nombre de porteurs. Le nombre de messages et de fichiers, qui change à chaque seconde, n'en fait pas partie. Un accord devenu sans objet est accepté. 50 canaux listés au plus, avec le total.
- **X231** (T271) — Supprimer un rôle ne demande rien si personne ne perd la vue d'un canal. Le filtre des membres par rôle prend les porteurs directs, pas ceux des rôles enfants. **Validé par Bastien le 01/01/2027.**
- **X232** (T271) — « Voir comme » dit « ne voit pas le canal » avant « musique et vidéos désactivées ».
- **X233** (T272) — Les nombres du filtre me comptent, avec connectés et absents, et suivent la recherche. « + » est masqué quand il n'y a rien à donner.
- **X234** (T272) — « Gérer les membres » perdu pendant qu'on tape le pseudo d'un autre : il n'est pas envoyé, le bandeau le dit, et un bannissement en préparation se ferme. Un membre qui sort du filtre « Visiteurs » pendant la saisie : le pseudo tapé est enregistré.
- **X235** (T273) — Un bannissement retire l'accès aux canaux. Levé, l'accès repart de ce moment ; temporaire et fini, du retour de la personne : ce qui s'est dit entre-temps reste illisible. **Validé par Bastien le 01/01/2027.**
- **X236** (T273) — Accès perdu et retrouvé dans une même transaction : jamais perdu. Après un vrai retour, ses propres anciens messages ne sont plus lisibles, donc ni modifiables ni supprimables. **Validé par Bastien le 01/01/2027.**
- **X237** (T273) — Un nouvel admin lit un canal « Depuis l'arrivée » qu'il ne voyait pas à partir de sa promotion, comme tout le monde. **Validé par Bastien le 01/01/2027.**
- **X238** (T274) — « Voir comme » s'ouvre sur le premier canal pour un rôle ou un membre, sur « Tout le monde » pour un canal. Les membres proposés sont les connectés, plus l'absent ouvert par son œil.
- **X239** (T274) — Un rôle que seuls des bannis portent affiche « Personne, hors membres bannis. »
- **X240** (T275) — Un invité du vocal parle pendant tout son passage, même s'il vient à voir le canal sans avoir « Parler ». Ce qu'il y a lancé part avec lui. S'il modère ailleurs, il ne modère rien là où il est invité. **Validé par Bastien le 01/01/2027.**
- **X241** (T275) — Sans « Écrire », un fichier est refusé pour cette raison, avant « Envoyer des fichiers ». Un fichier déjà reçu en entier mais pas encore joint n'est pas effacé : son envoi dans le canal est refusé.
- **X242** (T276) — Décocher « Comme la catégorie » garde les mêmes rôles en valeur propre. Choisir une valeur égale à celle qu'on suit la rend propre. **Validé par Bastien le 01/01/2027.**
- **X243** (T276) — « Débit », « Historique » et « Mise en forme » perdent « du canal » : les textes servent aux trois niveaux.
- **X244** (T277) — Quelqu'un que le visiteur ne croise qu'en vocal apparaît avec le seul rôle affiché à côté de son pseudo, « en ligne » quel que soit son statut.
- **X245** (T277) — Gagner ou perdre « Voir les membres » renvoie toute la vue. Un modérateur nommé ou un vocal ouvert passe une personne à la fois.
- **X246** (T277) — En privé, « est en train d'écrire » d'un visiteur est accepté sans être transmis. Désépingler lui est refusé.
- **X247** (T277) — Un visiteur qui gérait un groupe en garde le titre, mais ne peut plus que le quitter. Le gérant suivant est choisi d'abord parmi ceux qui voient les membres.
- **X248** (T277) — Bloquer quelqu'un dont on ne peut pas connaître le pseudo répond « introuvable ». Un bloqué garde son pseudo dans la liste, sans sa photo si on ne le connaît plus.
- **X249** (T278) — Si aucune teinte n'est lisible sur un thème, le pseudo devient blanc ou noir, au plus lisible. Sur un thème clair, « Blanc » devient presque noir.
- **X250** (T278) — La couleur du rôle vaut aussi en privé, dans les groupes et dans la colonne des participants. Un pseudo cité garde la sienne ; un rôle inconnu donne la couleur normale du texte.
- **X251** (T279) — Dans le fichier, un bloc sans `id` est le rôle d'office de ce `kind`, ou le rôle de ce nom s'il existe ; sinon il est créé. Un `id` inconnu est refusé, un rôle d'office mal placé aussi, avec la ligne.
- **X252** (T279) — Supprimer un rôle par le fichier fait passer ses enfants à son parent, comme dans le client. Un rôle encore cité dans une liste est refusé à cette ligne.
- **X253** (T279) — Dans un plan, un rôle créé compte comme celui dont il descend, et un canal créé n'est pas une ouverture. Au-delà de 50 canaux, une ligne dit combien d'autres s'ouvrent.
- **X254** (T279) — En ligne de commande, l'accord se donne par le code affiché, pas par un « oui » : on n'accepte que ce qu'on a lu. Le bot n'exige un code que pour les suppressions ; pour une ouverture, il a la consigne de demander. **Validé par Bastien le 01/01/2027.**
- **X255** (T280) — Si un admin a coupé mon micro et que je n'ai pas « Parler », c'est la coupure qui s'affiche. Sans « Parler », pas d'alerte « On ne vous entend pas ».
- **X256** (T280) — Un canal qui se ferme affiche un bandeau qui le nomme, un seul si je quitte aussi son vocal. La fiche de quelqu'un croisé en vocal ou en privé reste ouverte, même si le serveur ne la donne plus.
- **X257** (T281) — Ce qu'un rôle peut maintenant faire se dit « un modérateur », et non plus « un admin » : expulsé, banni, déplacé, sorti du vocal, micro coupé, partage ou webcam arrêté, profil changé, aperçu retiré. « Un admin » reste pour « nommé admin » et « retiré le rôle admin ». Une action refusée dit « Vous n'avez pas ce droit » au lieu de « Action réservée aux admins ». **Validé par Bastien le 01/01/2027.**

## Arrêt prévu de T269 : taille de l'état de connexion

Mesuré le 31/12/2026, en octets, pour une limite de 65 536 (`MAX_FRAME_BYTES`) : 100 vocaux, 10 catégories, 50 connectés tous en vocal, des non-lus partout, vu par un admin, noms de la longueur maximale. Partages, webcams et lectures vides : le vrai pire cas est plus haut.

| Écriture | Noms en « m » | en « é » | en emoji |
| --- | --- | --- | --- |
| Avant T269 (calculé) | 58 600 | 67 464 | 85 192 |
| `can` en liste de noms | 61 059 | 69 923 | 87 651 |
| `can` en nombre | 51 459 | 60 323 | 78 051 |

Le dépassement existait donc déjà avec des noms accentués ou en emoji de longueur maximale. Écartés : garder 64 Kio avec `can` en nombre, sans couvrir les noms tout en emoji ; envoyer l'état en plusieurs messages, une tâche à part.

- **D83** — L'état de connexion peut faire **128 Kio**, du serveur vers le client seulement ; `can` s'écrit en nombre. Ce que le client envoie reste à 64 Kio (décidé par Bastien le 31/12/2026).
