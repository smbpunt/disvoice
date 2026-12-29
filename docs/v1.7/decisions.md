# Disvoice V1.7 — Décisions et mesures

Partie V1.7 de [DECISIONS.md](../DECISIONS.md).

## V1.7 — relevé du code (18/12/2026)

Six analyses en lecture seule, vérifiées dans les fichiers cités avant d'écrire le plan.

- **Auteur d'un message** : `messages.author_id` (`migrations/0001_initial.sql`). Aucun pseudo n'est copié dans la base ; le pseudo est lu par jointure sur `users` à chaque lecture. Le protocole porte déjà `author_id` et `author_nickname`.
- **Pseudo** : pas de message de renommage. `record_login` (`storage/sqlite/users.rs`) réécrit le pseudo à chaque connexion ; l'unicité est tenue par `nickname_available` (`auth/login.rs`) et par `users.nickname_key UNIQUE`.
- **Mentions** : résolues par le serveur seul (`chat/mentions.rs`, `resolve`, fonction pure), gardées par identité dans `message_mentions`. Le texte garde `@pseudo`. Le client retrouve la mention en cherchant le pseudo actuel dans le texte (`client-core/src/app/view/mentions.rs`) : après un renommage, une ancienne mention ne serait plus mise en évidence.
- **Avatar** : `Monogram` (`client-core/src/app/monogram.rs`) et `avatar` / `online_avatar` (`client/src/views/widgets.rs`), appelés à huit endroits. Le fil et la fiche actuelle n'affichent aucun avatar.
- **Fiche actuelle** : une modale centrée (`settings::user_card`), ouverte seulement pour un membre connecté, avec le volume local et la modération vocale. Expulser, bannir et le rôle ne sont que dans l'onglet « Membres » du menu admin.
- **Présence** : `Roster` (`server/src/hub/roster.rs`), une session par identité, aucun statut. `ServerSnapshot.users` ne porte que les connectés ; « N en ligne » est compté par le client. Les sons sortent par `Command::Cue`, décidés par `cue_allowed` et par `mention_cue`.
- **Système** : `crates/platform` n'a rien pour l'inactivité, le verrouillage ni la veille. `CGEventSource::seconds_since_last_event_type`, `CGSessionCopyCurrentDictionary` et `CGDisplayIsAsleep` sont dans `objc2-core-graphics 0.3.2`, déjà liée ; `GetLastInputInfo` et `WTSQuerySessionInformationW` sont dans les features de `windows 0.62.2` déjà activées.
- **Fichiers** : un contenu par SHA-256 (`blobs`, compteur `refs` tenu par des déclencheurs). La banque de GIF est le modèle d'un contenu hors message. `member_usage` ne compte que les pièces jointes des messages. `files/signature.rs` ne lit que six octets, pour le GIF. Dernière migration : `0012`.

## V1.7 — choix du cadrage

Choix faits le 18/12/2026 en écrivant F277 à F314 et le protocole 8, là où `docs/v1.7/spec.md` ne dit rien. **Tous sont à valider par Bastien** ; ils sont repris, avec leur lettre, dans [manual-tests.md](manual-tests.md#choix-à-valider-v17). Les choix de `docs/v1.7/spec.md` lui-même ne sont pas rouverts.

Pseudo et mentions :

- **N1 — Le serveur fait foi (F279)** : le pseudo envoyé à la connexion ne sert plus qu'à la première connexion d'une identité. Sans cela, un membre renommé par un admin reprendrait son ancien pseudo à la reconnexion suivante. Conséquence : changer le pseudo dans l'entrée d'un serveur du client ne renomme plus ; il faut passer par la page de profil.
- **N2 — Mentions par plages (F281)** : le texte n'est pas réécrit ; le serveur garde la place de chaque `@pseudo` reconnu (mention retenue ou non : soi-même, quelqu'un qui ne peut pas lire) et le client affiche le pseudo actuel à cet endroit. Écartés : réécrire les anciens messages à chaque renommage (le serveur ne modifie jamais un texte, et un pseudo repris rendrait la réécriture fausse) ; remplacer `@pseudo` par un jeton dans le texte gardé (recherche, copie, modification, bot et limite de 2 000 caractères à revoir).
- **N3 — Recherche (F281)** : elle porte sur le texte tel qu'écrit. Chercher le nouveau pseudo ne trouve pas une mention écrite sous l'ancien.
- **N4 — Messages d'avant la V1.7 (F282)** : la migration ne donne une plage qu'aux mentions déjà retenues, en cherchant le pseudo que la personne porte le jour de la migration. Une mention dont le pseudo avait déjà changé (par une reconnexion) reste une mention, affichée telle qu'écrite et sans mise en évidence : c'est déjà le cas aujourd'hui. Un pseudo repris par quelqu'un d'autre ne lui donne aucune ancienne mention.
- **N5 — Membre renommé hors ligne (F283)** : pas de bandeau différé ; à sa prochaine connexion, une ligne neutre « Votre pseudo sur {serveur} est maintenant {pseudo}. ».
- **N6 — Changer la casse de son pseudo** : accepté (F278).
- **N7 — Texte copié et modifié (F281)** : copier un message, ou commencer à le modifier, part du texte affiché, avec les pseudos actuels. Si des pseudos devenus plus longs font passer ce texte au-dessus de 2 000 caractères, la modification est refusée par la limite ordinaire : à l'auteur de raccourcir.

Statut :

- **S1 — Un statut pour tous les serveurs (F284)** : le profil est par serveur, le statut est un choix du client, envoyé à chaque serveur connecté.
- **S2 — Menu sur mon avatar (F284)** : en plus de la page de profil, un clic sur mon avatar du panneau du bas ouvre le choix du statut. « Ne pas déranger » doit se mettre en deux clics.
- **S3 — Couleurs (F285)** : vert, ambre, rouge ; la pastille n'est affichée que dans la liste des membres et le nom du statut dans la fiche. « Invisible », que je suis seul à voir sur moi, est une pastille grise creuse.
- **S4 — Invisible en vocal (F286)** : tant qu'il est dans un canal vocal, un Invisible est vu de tous comme « En ligne ». On ne peut pas cacher quelqu'un qu'on entend.
- **S5 — Invisible et admins (F286)** : un admin ne voit pas non plus un Invisible, et ne peut pas l'expulser (`kick` répond comme pour un membre hors ligne) ; il peut le bannir. Les journaux du serveur notent toujours les connexions.
- **S12 — Ce qu'un Invisible laisse voir (F286)** : ses actions restent visibles comme celles d'un membre hors ligne : messages, réactions, changement de pseudo, de photo ou d'accroche. Il compte dans le nombre maximum d'utilisateurs : un serveur « plein » peut donc trahir une présence cachée. Une identité qui arrive pour la première fois en Invisible fait monter le nombre de membres sans que personne n'apparaisse.
- **S6 — « Absent » choisi à la main (F290)** : il reste jusqu'à ce que je le change, comme « Ne pas déranger » et « Invisible ».
- **S7 — Écran verrouillé pendant un appel (F290)** : pas d'« Absent » automatique non plus ; la règle « en vocal » passe avant tout.
- **S8 — Mise en veille de la machine (F289)** : le client ne tourne plus, la connexion tombe et le membre est hors ligne ; seuls le verrouillage et la veille de l'écran donnent « Absent ». Aucun code n'est écrit pour la veille de la machine.
- **S9 — Durées (F288)** : 5, 10, 15, 30 ou 60 minutes ; les deux réglages sont dans la page de profil, à côté du statut.
- **S10 — « Ne pas déranger » (F291)** : coupe tous les sons d'interface, bascules du micro et du casque comprises ; les bandeaux et les pastilles restent. Les notifications système n'existent pas encore (1.8) : elles devront suivre la même règle.
- **S11 — Reconnexion (F287)** : le statut du moment (choisi, ou « Absent » si l'absence automatique est en cours) est envoyé dans `auth`, pour qu'un Invisible ne paraisse pas en ligne le temps d'une reconnexion.
- **S13 — Verrouillage et réglage (F289)** : l'écran verrouillé ou en veille ne donne « Absent » que si « Passer absent automatiquement » est coché ; décoché, rien n'est automatique.

Accroche et liens :

- **L1 — Accroche (F293)** : 100 caractères, une ligne.
- **L2 — Liste des sites (F294)** : GitHub, GitLab, Twitch, YouTube, X, Bluesky, Instagram, TikTok, Steam, Reddit, LinkedIn. Mastodon est écarté : pas d'hôte fixe.
- **L3 — Site et identifiant (F294)** : le serveur ne garde jamais une adresse, seulement un site de la liste et un identifiant de 64 caractères au plus (lettres, chiffres, `.`, `_`, `-`). Un compte dont l'adresse ne suit pas la forme du tableau de `docs/PROTOCOL.md` (chaîne YouTube sans `@`, profil Steam numérique) ne peut pas être lié.
- **L4 — Avertissement (F295)** : « Ouvrir ce lien dans votre navigateur ? », l'adresse entière, « Ouvrir » et « Annuler », à chaque clic (pas de « ne plus demander »).
- **L5 — Actions d'admin sur le profil (F296, F302)** : chacune s'affiche dans le bandeau de F134, comme le pseudo forcé, avec un seul son commun, « Profil modifié par un admin » (la spec ne demande le bandeau que pour le pseudo).
- **L6 — Cible hors ligne (F296, F302)** : un membre dont l'accroche, un lien ou la photo est retiré pendant qu'il est hors ligne n'en est pas prévenu à son retour ; seul le pseudo a une ligne (N5).
- **L7 — Icônes des sites (F295)** : une icône par site, prise dans Simple Icons (licence CC0), embarquée en SVG à côté des icônes Lucide ; les marques restent celles de leurs propriétaires.

Photo :

- **P1 — Recadrage (F298)** : automatique, au centre, avec un aperçu avant d'enregistrer. Pas d'outil de recadrage à la main.
- **P2 — Format envoyé (F298)** : PNG si l'image a de la transparence, sinon JPEG, comme les miniatures de la V1.6 ; qualité baissée jusqu'à tenir sous 256 Kio.
- **P3 — Ce que le serveur vérifie (F298)** : 256 Kio et les douze premiers octets. Il ne peut pas vérifier les 2 Mo d'origine ni les 256 px : ce sont des règles du client. Un client modifié peut envoyer une image de 256 Kio plus grande que 256 px ; les autres clients la décodent sous les bornes déjà en place (1 024 px, 4 Mo).
- **P4 — Quota (F299)** : la photo actuelle n'est pas comptée contre celle qui la remplace, pour le quota par membre seulement ; les admins n'ont pas de quota par membre, comme en V1.6.
- **P5 — Avatar dans le fil (F300)** : le fil n'en a pas aujourd'hui ; la V1.7 en ajoute un à côté de chaque message (la spec cite « avatar ou pseudo dans le fil »). Sa forme dépend du prototype T100.
- **P6 — Parties désactivées (F312)** : ce qui est enregistré est gardé, et les photos comptent toujours dans les quotas. Un membre ne peut alors ni changer ni retirer sa propre photo, son accroche ou ses liens ; seul un admin retire, et lui seul lit encore l'accroche et les liens des autres.
- **P7 — WebP animé (F297)** : accepté, la première image est gardée.

Page de profil et fiche :

- **C1 — Choix du serveur (F304)** : la page de profil règle le profil d'un serveur connecté, choisi dans une liste, le serveur affiché par défaut.
- **C2 — Fenêtre flottante (F306)** : dans la fenêtre du client, près du clic, pas une fenêtre du système.
- **C3 — Endroits (F308)** : s'ajoutent à la liste de la spec les épinglés, les résultats de recherche et la liste de qui a réagi.
- **C4 — Actions d'admin (F310)** : expulser, bannir et le rôle entrent dans la fiche ; l'onglet « Membres » du menu admin les garde aussi.
- **C5 — Nombre de messages (F307)** : les messages encore présents, canaux réservés compris ; un message supprimé ou parti par la rétention ne compte plus.
- **C6 — Membre depuis (F307)** : la première connexion de l'identité au serveur.
- **C7 — Volume local (F310)** : affiché pour tout autre membre, même hors ligne.

Serveur et MCP :

- **G1 — Parties du profil (F312)** : réglées par le fichier de configuration seulement (et donc par le MCP), pas par le menu admin du client.
- **G2 — Membres comptés (F314)** : les identités qui se sont connectées au moins une fois, bannies comprises. Exclure les bannis demanderait de suivre la fin de chaque bannissement temporaire et les bannissements du fichier de configuration, pour un chiffre presque identique. Fait : le coût est un champ et un message.
- **G3 — `list_users` (F313)** : toujours les connectés seulement, avec leur profil ; un Invisible n'y est pas. Pas d'outil qui liste les membres hors ligne.
- **G4 — Bot (F313)** : aucun outil de plus.
- **G5 — Carte de l'accueil (F314, F169)** : « {n} en ligne · {m} membres » s'affiche aussi sur la carte du serveur à l'accueil, comme dans la maquette de la V1.4 ; la spec ne cite que le dessous du nom du serveur.

## V1.7 — choix techniques

- **Protocole 8, sans compatibilité** : champs obligatoires, client et serveur mis à jour ensemble (`CLAUDE.md`).
- **Statut en mémoire** : dans le `Roster`, par session. Rien dans la base : un statut ne survit pas à la session.
- **Visibilité** : une fonction pure du serveur, seul endroit qui décide ce qu'une session voit d'un Invisible.
- **Fiche à la demande** : `fetch_profile`, une requête par fiche ouverte. Le `welcome` ne porte pas les membres hors ligne : la liste entière ne tiendrait pas dans une trame de 64 Kio sur un gros serveur.
- **Nombre de messages** : compté à la demande, par un index `messages_by_author`. Pas de compteur tenu par des déclencheurs (moins de code, cible de 50 ms vérifiée par un test de T102).
- **Photo** : cible `avatar` du transport de la V1.6, contenu rangé dans `blobs`. L'identifiant public change à chaque photo : il sert de clé de cache au client.
- **Photos désactivées** : les identifiants restent dans les messages et les listes, c'est le client qui les ignore ; cela évite de renvoyer tout l'état à chaque bascule.
- **Inactivité** : lecture périodique (5 s), sans observateur Objective-C ni fenêtre cachée. Le verrouillage et la veille de l'écran se lisent de la même façon (`CGSessionCopyCurrentDictionary`, `CGDisplayIsAsleep` ; `WTSQuerySessionInformationW`). À confirmer par T99.
- **`list_users`** : un `fetch_profile` par connecté visible, l'un après l'autre, quel que soit leur nombre (la cadence du protocole les étale) ; pas de requête de liste dans le protocole.

## V1.7 — dépendances

Aucune crate nouvelle n'est prévue.

- `crates/platform`, macOS : `objc2-core-graphics` est déjà liée avec toutes ses features (`CGEventSource`, `CGSession`, `CGDirectDisplay`).
- `crates/platform`, Windows : la feature `Win32_System_SystemInformation` de `windows` (déjà liée) s'ajoute pour `GetTickCount64`.
- `client-core` : la préparation de la photo utilise la crate `image` déjà présente (feature `files`).
- Serveur : rien. La signature PNG, JPEG et WebP est une comparaison d'octets.
- `crates/client/assets/icons/` : onze icônes de sites en SVG, de Simple Icons (CC0), ajoutées par T111 ; aucune crate.

## V1.7 — mesures des prototypes

**T99 — inactivité et verrouillage (18/12/2026, macOS, `cargo run -p disvoice-platform --example idle_probe --release`, branche `proto/v1.7`, commit `fa142ff`).**

- **Permission** « Surveillance de l'entrée », lue par `CGPreflightListenEventAccess` : accordée, héritée du terminal qui lance l'exemple. La lecture sans la permission n'a pas été faite (essai T99.6).
- **(a)** `CGEventSource::seconds_since_last_event_type(CombinedSessionState, tout type d'événement)`, 120 lectures à 1 s : 120 lisibles, 46 retombées près de 0, min 0,311 s, max 333,3 s. **7 écarts** au sens strict (tolérance 0,25 s), tous des montées de +0,5 s sous 1,31 s. Aucune valeur au-dessus de la lecture précédente plus le temps écoulé (hausse maximale +1,009 s). Les heures des événements semblent arrondies à 0,5 s. Critère « 0 écart » non atteint tel qu'écrit.
- **(b)** 10 000 lectures : p50 167 ns, p99 209 ns. Atteint.
- **(c)** Session ouverte lue comme telle (`CGSSessionScreenIsLocked` absente), écran allumé lu comme tel (`CGDisplayIsAsleep` faux). 10 000 lectures : dictionnaire de session p50 57 µs, p99 155 µs ; `CGDisplayIsAsleep` p50 17 µs, p99 25 µs. Atteint pour ces deux états ; « verrouillé » et « écran en veille » ne se vérifient qu'à la main (T99.2, T99.3).
- **Windows** : exemple écrit (`GetLastInputInfo`, `GetTickCount64`, `WTSSessionInfoEx`), compilé par la CI de la pull request en brouillon `smbpunt/disvoice#4`. Aucune lecture périodique de l'écran en veille n'existe sous Windows (seul `RegisterPowerSettingNotification`, qui exige une fenêtre, ce que le plan écarte).

**Piste retenue, validée par Bastien le 18/12/2026 (X1)** : la lecture périodique de l'inactivité du système. Les 7 écarts sont des retards de 0,5 s au plus, jamais une valeur trop haute : aucun « Absent » à tort n'est possible. La règle compare l'inactivité au seuil, jamais deux lectures entre elles. **Repli appliqué sous Windows, validé par Bastien le 18/12/2026 (X2)** : F289 n'y couvre que le verrouillage ; l'écran en veille seul n'y est pas détecté, seule la durée joue.

Consignes pour T103 : la constante « tout type d'événement » (`u32::MAX`) n'est pas exportée par `objc2-core-graphics` ; le dictionnaire de session absent vaut « indisponible » et ses valeurs ne se journalisent pas (nom d'utilisateur) ; sous Windows, `(GetTickCount64() as u32).wrapping_sub(dwTime)`, `Level == 1` vérifié avant de lire `WTSINFOEXW`, `WTSFreeMemory` toujours appelé, le module s'appelle `windows` comme dans `input/` et `share/`, avec des chemins `::windows::`.

**T100 — photos dans le fil et la liste (18/12/2026, Apple M3 Pro, machine chargée, `crates/client/examples/proto_avatars/` de la branche `proto/v1.7`, commit `8b20387`).** Le vrai `PictureCache` est inclus tel quel ; 50 photos de 256 px (JPEG et PNG à fond transparent), 200 messages de 50 auteurs.

- **Dessin non mesuré.** Sur deux lancements (21,5 s de fenêtre au total, sans clic ni frappe), la fenêtre n'a jamais été visible (`occlusionState`, 0 dessin) : Bastien utilisait la machine. Le p95 entre deux dessins, l'absence de photo manquante et la netteté du rond restent à mesurer machine libre (T100.3) ; T114 refait la mesure dans le vrai client.
- **Mémoire hors fenêtre** (`proto_avatars --avatars photos --offline [--small 72] [--shared]`, deux passages par cas, journal dans `out/hors-fenetre.txt`). Images décodées par `decode_still` et gardées comme le cache les garde, fil affiché : 17 auteurs à l'écran et 50 membres. La copie dans l'atlas de GPUI n'est pas comptée (à peu près autant, d'après T75).

| Piste | Images | Gardées (RSS) | 1 s après libération (RSS) |
| --- | --- | --- | --- |
| 256 px, une clé par lieu (piste principale) | 67 | +17,5 à +17,7 Mo | +17,6 à +17,7 Mo |
| 256 px, une clé par membre (repli 2 seul) | 50 | +13,0 à +13,1 Mo | +13,1 Mo (−7,7 Mo sur un passage) |
| 72 px, une clé par lieu (repli 1) | 67 | +1,9 Mo | +1,9 Mo |
| 72 px, une clé par membre (replis 1 et 2) | 50 | +1,5 Mo | +1,5 Mo |

Décodage : 0,5 ms par photo en 256 px, 0,07 ms en 72 px ; réduction préalable : 0,7 à 1 ms par photo.

**Piste retenue : replis 1 et 2**, validée par Bastien le 18/12/2026 (X3), à confirmer par la mesure de T114. La photo est décodée à deux fois sa taille d'affichage, avec une image par membre et par taille. En 256 px, le retour à moins de 5 Mo du témoin ne tient pas (les blocs de 256 Kio restent à `malloc`) et le pic est estimé à 34 Mo avec l'atlas. En 72 px, le pic est estimé à 3 à 4 Mo. Le repli 3 n'est pas nécessaire.

Consignes pour T112 et T114 : un seul `PictureCache`, celui de la vue racine, attaché à chaque `img` par `.image_cache(&cache)` ; une clé par photo et par taille, sans le lieu ; la réduction se fait dans le décodage de `client-core`, hors de la tâche de l'interface ; `img(..).rounded_full().object_fit(ObjectFit::Cover)`, sans fond derrière ; initiales pendant le décodage ; une mesure de dessin vérifie `occlusionState` et le nombre de dessins avant de déclarer un chiffre.

## V1.7 — relecture de la préparation

Relecture du 18/12/2026 par un sous-agent qui ne voyait que la spec, `CLAUDE.md` et les fichiers modifiés. Tour 1 : 14 remarques, toutes corrigées ; deux l'ont été autrement que proposé :

- **Expulser un Invisible** : plutôt que d'offrir « Expulser » sur une fiche « Hors ligne », `kick` ne révèle plus rien et l'admin bannit (S5).
- **Nombre de membres faux après un bannissement temporaire** : plutôt que de suivre chaque fin de bannissement, les bannis sont comptés (G2).

Tour 2 : 15 remarques, toutes corrigées. La migration des plages est gardée, réduite aux mentions déjà retenues (N4) : la retirer ferait perdre leur mise en évidence aux mentions de la base en service, ce qui n'est pas une compatibilité avec un ancien client. La fuite par le nombre de membres est acceptée et notée (S12) plutôt que fermée.

Tour 3 (dernier) : 9 remarques, toutes corrigées, sans nouvelle relecture. Une erreur de fait corrigée : le jeton admin se saisit depuis le menu du serveur (F65), pas dans l'onglet « Identité ».

## V1.7 — en cours de route

### T101 — protocole 8

- Deux liens sont un doublon s'ils ont le même site et le même identifiant, casse ASCII ignorée.
- `MemberCount` (0 à 2³²−1) sert à `member_count` et à `message_count` ; le « au moins 1 » n'est pas tenu par le type.
- `status_changed.status` et `OnlineUser.status` gardent le type `Status` à quatre valeurs, comme dans le protocole prévu : « jamais `invisible` pour un autre » est tenu par la fonction de visibilité de T106, pas par le type.
- `ProfileRequest` et `ProfileEvent` sont des `enum` imbriquées dans `ClientMessage` et `ServerMessage`, et `welcome` porte une struct `Welcome`, pour garder les fichiers sous 400 lignes. Le JSON reste plat.
- Un champ nouveau qui peut valoir `null` doit être présent sur le fil (`tagline` de `set_tagline`, `avatar`, `author_avatar`, `Profile.status`, `Profile.tagline`).
- Les plages de mention vivent dans `MessageContent` et `QuotedContent` : début de 0 à 1 998, longueur de 2 à 2 000, en points de code ; plage hors du texte, non triée, recouvrante ou en double refusée à la construction.
- `BeginUpload::new` refuse une cible `avatar` sans contenu de photo, et l'inverse ; côté client, ce refus local est `RequestError::Inconsistent`, pas un refus du serveur.
- Un `auth` d'une autre version, illisible en version 8, reçoit `unsupported_version` ; il passe par le blocage d'adresse et compte comme un essai raté.
- L'accroche refuse aussi U+2028 à U+202E et U+2066 à U+2069 (séparateurs de ligne, contrôles bidi), par la règle des noms de fichiers. Le pseudo les accepte toujours : hors V1.7.
- `ServerEventKind::Message` et `LinkEvent::Message` portent un `Box<ServerMessage>` (320 octets, refusé par `clippy`).
- **Taille du pire message** (2 000 caractères de 4 octets, 100 plages, 5 images, 50 mentionnés, citation du même genre) : `message_created` 64 566 octets, `history` à un message et 5 réactions 65 187 octets, pour `MAX_FRAME_BYTES` 65 536. Il dépasse seul `MAX_PAGE_BYTES` (49 152) : la page part quand même, avec ce seul message. T104 en tient compte.

### T102 — pseudo, fiche, nombre de membres

- Droit du profil : `Action::EditProfile(Ownership)` ; son propre profil pour tous, celui d'un autre pour les admins.
- Connexion d'une identité connue : seul le bannissement est vérifié, le pseudo envoyé est ignoré. Toute la connexion est dans une transaction.
- Les renommages sont numérotés dans l'ordre de la base (`NicknameRevision`) : le registre écarte un renommage en retard, et une connexion ouverte pendant un renommage reçoit le nouveau pseudo. Le `profile_moderated` d'un renommage en retard part quand même à la cible.
- `member_count_changed` part quand une session est admise et que le nombre a monté, aux autres sessions seulement ; le nouveau venu lit le nombre dans son `welcome`. Une connexion refusée (`server_full`) n'annonce rien ; l'identité qu'elle a créée est comptée à la prochaine connexion admise.
- Nombre de messages : `COUNT(*)` par l'index `messages_by_author`, sans compteur tenu à jour. Il compte aussi les messages des canaux réservés et ceux d'avant le plancher d'historique de celui qui regarde : à valider par Bastien (X4).
- Limite connue : un `message_created` ou une page lus juste avant un renommage peuvent arriver après `nickname_changed` avec l'ancien pseudo. Le client affiche le pseudo qu'il tient par `user_id` (T105).
- Non corrigé : le journal de déconnexion écrit le pseudo lu à la connexion ; la table des numéros de renommage du registre n'est pas purgée (bornée par le nombre de membres).

### T103 — inactivité

- Durées proposées : 5, 10, 15, 30 et 60 minutes (F288), 15 par défaut, gardées en minutes dans `interface.json` (`away_delay`) avec `auto_away` (`on` ou `off`, coché par défaut). Une valeur illisible redonne le défaut sans perdre les autres réglages.
- La règle `presence::effective` ne passe « Absent » que depuis « En ligne », réglage coché et hors vocal ; elle compare l'inactivité à la durée, jamais deux lectures. Verrouillé ou en veille : « Absent » tout de suite. Lecture indisponible : jamais « Absent ».
- Seule une durée illisible rend la lecture indisponible ; un état de session illisible vaut « déverrouillé ». Le verrouillage l'emporte sur la veille.
- `IdleSource::supported()` dit si le système a une implémentation : c'est lui qui grise le réglage (F292), pas une lecture indisponible.
- Windows : un `dwTime` en avance sur le compteur (écart au-dessus de 2³¹ ms) vaut 0 s d'inactivité.
- Dépendance : feature `Win32_System_SystemInformation` ajoutée à `windows` 0.62.2, déjà présent (`GetTickCount64`). Aucune crate ajoutée, `Cargo.lock` inchangé.

### T104 — mentions qui suivent

- `resolve` rend une `Resolution { mentions, spans }` ; une plage garde l'identité, jamais le pseudo.
- Un `@` situé à l'intérieur de la plage précédente n'est pas examiné, ni plage ni mention : avec les pseudos « ab @cd » et « cd », `@ab @cd` ne mentionne que « ab @cd » (avant la V1.7, les deux). Les plages d'un message ne se recouvrent donc jamais.
- 100 `@` examinés par message, comme avant ; au-delà, ni mention ni plage. Une fois 50 mentionnés ou `@tous` retenus, plus aucune mention n'est retenue, seules les plages continuent.
- `@tous` n'a pas de plage.
- Migration `0014` : tous les pseudos actuels sont candidats (le plus long l'emporte), seules les plages des utilisateurs de `message_mentions` sont gardées ; un pseudo stocké hors règle est ignoré ; des plages refusées par les types du protocole ne sont pas écrites. Elle replie les pseudos à chaque message (coût utilisateurs × messages qui mentionnent, une fois).
- Limites acceptées des messages d'avant la V1.7, à valider par Bastien (X5) : si deux mentionnés d'un même message ont échangé leurs pseudos depuis, la plage va à celui qui porte le pseudo aujourd'hui ; une mention perd sa mise en évidence quand un pseudo plus long qui commence pareil est apparu depuis ; le `@pseudo` de l'auteur et un `@pseudo` non retenu n'ont pas de plage.
- Taille : les plages comptent dans `MAX_PAGE_BYTES` par la sérialisation du message. Pire message réel (2 000 caractères de 4 octets, 100 plages, 5 images, 5 réactions, citation du même genre) : 58 254 octets dans sa trame la plus lourde (`history`), pour 65 536.

### T105 — pseudo côté client

- L'état du serveur tient le dernier pseudo reçu par `nickname_changed` pendant la session, par `user_id` (`state/nicknames.rs`) ; il l'applique à ce qui est chargé et à ce qui arrive ensuite, ce qui couvre la limite connue du serveur (T102).
- Épinglés, résultats et bande « Réponse à » lisent le pseudo par identité au moment de l'affichage (`ServerState::author_nickname`, `nickname_of`).
- `StoredFile` n'a pas d'`author_id` : un renommage fait relire l'onglet « Stockage » ouvert ; l'infobulle « qui a réagi » ouverte est redemandée.
- Ligne « Votre pseudo sur {serveur} est maintenant {pseudo}. » : une par serveur, fermable, retirée par un renommage en ligne qui me concerne. Elle s'affiche aussi à l'ajout d'un serveur où l'identité est déjà connue sous un autre pseudo, et après un `set_nickname` dont la réponse s'est perdue (N1, N5).
- Le bandeau de `profile_moderated` donne le pseudo tenu par l'état, sans attendre un `nickname_changed`.
- Son « Profil modifié par un admin » : trois notes (sol, si, sol).
- Refus d'un pseudo : « Ce pseudo est déjà pris sur ce serveur. », sinon « Pseudo non changé : {raison} ».

### T106 — statut et visibilité, accroche, liens

- La visibilité est décidée par une seule fonction pure, `hub/roster/visibility.rs` (`presence`, `announcement`) ; listes, annonces, `status_changed`, `role_changed`, `fetch_profile` et `kick` passent par elle. Elle n'est pas dans `rights.rs` : ce n'est pas un droit, un admin y est traité comme un membre.
- Le statut vit dans l'entrée du registre de la session, en mémoire ; un `set_status` d'une session remplacée est ignoré.
- La place en vocal arrive au hub par `Notice::InVoice`, dans le flux ordonné du relais : `user_connected` avant `voice_joined`, `user_disconnected` après `voice_left` ; un changement de canal ne fait pas disparaître l'Invisible.
- `role_changed` part toujours à la cible, et aux autres seulement s'ils la voient ; un Invisible qui redevient visible est annoncé avec son rôle à jour.
- Une session qui en remplace une autre est annoncée à partir de ce que les autres voyaient : rien si rien ne change, `status_changed` si le statut montré change. Elle hérite de la place en vocal de l'ancienne jusqu'à sa fin.
- `kick` vérifie la visibilité pour l'appelant, puis expulse, en deux commandes du hub : une seule bloquerait le hub sur le relais vocal ou inverserait `voice_left` et `user_disconnected`. La course ne révèle rien que l'admin n'ait vu.
- Accepté : quand le hub coupe lui-même une session dont la file est pleine, `user_disconnected` part avant `voice_left` ; c'était déjà le cas avant la V1.7.
- `clear_tagline` sans accroche, `set_tagline` ou `set_links` avec la même valeur : `ack`, rien de diffusé.
- `remove_link` compare site et identifiant sans tenir compte de la casse ASCII, comme pour les doublons (`ProfileLink::same_as`).
- `profile_changed` part à tous ; `profile_moderated` le suit, vers la cible connectée seulement, jamais quand l'admin agit sur lui-même.
- Action `ModerateProfile`, réservée aux admins : un membre reçoit `forbidden` même sur sa propre fiche.
- Une partie désactivée refuse sa modification à tous, admin compris ; les retraits par un admin restent permis ; la donnée est gardée.
- `[profile]` : trois booléens, toujours écrits dans le fichier ; un changement est un seul `modify`, jamais une suppression.

### T107 — mentions qui suivent, côté client

- Texte affiché : une seule fonction pure, `state/shown.rs::shown`, appelée par `ServerState::shown` et `shown_text` (publique, pour le bot de T113). Pseudo d'une plage : dernier renommage reçu pendant la session, sinon celui joint par le serveur.
- Avant l'analyse de la mise en forme, chaque plage est remplacée par un caractère marqueur de son rang (U+F0000 et suivants), dans le fil comme dans les extraits ; le pseudo est remis au dessin. Un pseudo n'est donc jamais mis en forme et ne met pas en forme son voisinage, et un renommage ne relance aucune analyse. Un marqueur tapé dans un message s'affiche U+FFFD dans le fil ; la copie et la modification gardent le caractère d'origine.
- Une plage tombée dans du code ou un lien est du texte simple.
- Avec `@tous`, le serveur ne donne pas la liste des mentionnés : seul `@tous` est mis en évidence.
- Spoilers révélés oubliés à toute modification (texte, date de modification ou plages), pas à un renommage.
- Accepté : dans un résultat de recherche, les mots surlignés sont cherchés dans le texte affiché alors que le serveur cherche dans le texte écrit (N3) ; un message trouvé par un ancien pseudo n'a pas de mot surligné.
- Les plages des extraits ne sont pas cliquables ; celles du fil portent le `user_id` pour T112.

### T108 — photo de profil

- Photos désactivées : `GET /avatars` répond `404` à tous, admins compris ; les identifiants restent donnés dans `users`, `author_avatar` et `profile` (`rights::can_read_avatars`).
- PNG, JPEG ou WebP acceptés quel que soit le format annoncé : seuls les douze premiers octets comptent ; les dimensions annoncées ne sont pas vérifiées.
- Chaque photo posée reçoit un identifiant aléatoire neuf, même pour un contenu déjà vu : un ancien identifiant répond toujours `404`, et le client peut garder une photo par identifiant sans limite de durée.
- Références comptées par déclencheurs, comme pour les messages ; pas de clé étrangère de `users.avatar` vers `blobs`. Les utilisateurs ne sont jamais supprimés : pas de déclencheur à la suppression.
- Table `uploads` refaite avec `target` (`channel`, `gif_library`, `avatar`) et `file_signature` ; les envois en attente sont vidés par la migration.
- Quota par membre : une nouvelle photo est comptée sans celle qu'elle remplace ; le quota total compte la photo actuelle. La réservation se fait dans la transaction de `begin_upload`.
- La photo est bornée à 256 Kio, pas à la taille maximale de fichier réglée par les admins.
- `avatars_bytes` compte chaque contenu une fois ; un contenu partagé avec une pièce jointe compte aussi dans `files_bytes`.
- Un fichier qui n'est pas une image fait effacer l'envoi dans la même transaction.
- `remove_avatar` vérifie le droit, puis les photos désactivées (pour soi), puis l'utilisateur inconnu ou sans photo (`not_found`).
- `avatar_changed` part à toutes les sessions, Invisible compris : ce n'est pas une présence. Un changement en retard sur l'ordre de la base n'est pas diffusé, mais son `profile_moderated` part à la cible.
- `[profile] photos = false` dans le fichier ne s'applique qu'au premier démarrage, la base fait foi ensuite.
- Une photo téléchargée prend l'un des 4 transferts de la session, partagés avec les fichiers et les GIF ; au-delà, `503` (à respecter en T112 et T114).
- `TCP_NODELAY` posé sur chaque connexion acceptée (`net/listener.rs`) ; un échec est journalisé.

### T109 — statut côté client

- Le statut du moment passe par un `watch` du `ServerManager` ; chaque connexion l'envoie dans `auth` puis par `set_status` ; le moteur le pousse au gestionnaire avant chaque commande, comme l'état vocal.
- `set_status` est réservé au gestionnaire. Un `set_status` refusé est oublié et renvoyé une fois, au prochain changement ou à la prochaine connexion.
- `connection::connect` (bot, MCP, ligne de commande) s'annonce « En ligne ».
- Les lectures d'inactivité continuent pendant une connexion ou une reconnexion, pour qu'elle porte « Absent » dans `auth` ; à l'arrêt des lectures, la dernière est oubliée.
- Intervalle de lecture : `IDLE_PERIOD` (5 s), passé par `AppConfig.idle_period`.
- « Ne pas déranger » est lu sur le statut choisi. Ma pastille (liste des membres, barre du haut) montre mon statut du moment.
- Échap ferme le menu de statut, toute autre action aussi ; pas de fermeture par clic à côté, comme le menu du serveur.
- Empreintes de certificat : écrites par une tâche à part, dans l'ordre, pour que `next_event` ne perde aucun événement ; `record_visit` (fermeture) et `shutdown` attendent l'écriture ; un import d'identité repart des empreintes en mémoire, sans relire le fichier. L'erreur d'écriture reste un avertissement du journal, comme avant.
- Accepté : une lecture d'inactivité qui ne reviendrait jamais laisse un fil bloquant par arrêt et reprise.
- `tcp::connect` pose `TCP_NODELAY` sur la connexion WebSocket et sur les transferts.

### Latence sous Linux (étapes 62 et 63)

- Le test de la fiche à 100 000 messages répondait en 52 ms constants sur la CI Linux (0,04 ms d'écart sur cinq réponses) : l'algorithme de Nagle combiné à l'accusé retardé de Linux, invisible sur macOS. `TCP_NODELAY` est posé sur chaque connexion acceptée par le serveur et sur les deux connexions du client ; la CI de l'étape 63 est verte. Chaque requête d'un serveur Linux payait environ 40 ms.

### T110 — page de profil

- `SettingsTab::Identity` devient `SettingsTab::Profile` ; l'identité (export, import) en est la dernière partie.
- Tant que mon profil n'a pas été lu sur ce serveur, rien n'est modifiable ni enregistrable (« Lecture du profil… », ou l'erreur et « Réessayer ») ; une relecture en échec bloque aussi, même après une première lecture réussie. La garde est dans le modèle.
- Une saisie n'est tenue pour acceptée qu'à l'`ack` ; refusée, elle reste et une relecture ne l'écrase pas. Les champs non modifiés suivent la valeur relue.
- Le profil est relu à l'ouverture, au changement de serveur, à la reconnexion, sur `profile_changed` me concernant et sur `profile_moderated`.
- Les refus s'affichent dans la partie concernée ; onglet fermé ou partie désactivée entre-temps : bandeau « Non enregistré : … ».
- Lien saisi : table par site (hôtes exacts, préfixes de chemin), égalité stricte. Une adresse d'un autre site de la liste prend ce site (choix X7). Une saisie sans `/` est un identifiant, sauf un nom d'hôte de la liste saisi seul, refusé. Formes acceptées en plus : `m.youtube.com`, pages après l'identifiant YouTube, `old.` et `new.reddit.com`, `/u/`, `twitter.com`, hôtes mobiles, hôtes LinkedIn de onze pays, port `:443`.
- « 2 Mo » est lu 2 Mio ; le fichier est lu au plus jusqu'à 2 Mio + 1 octet.
- Préparation : refus si l'image décodée prendrait trop de mémoire (lu sur l'en-tête) ; recadrage carré au centre, réduction à 256 px, orientation ; réencodage depuis les pixels (PNG s'il y a de la transparence, sinon JPEG de qualité 90 à 40, puis côté réduit par pas de 32 px) ; première image d'un WebP animé. Elle tourne dans `spawn_blocking`, sous le sémaphore des fichiers joints, avec un ticket.
- Un seul envoi de photo à la fois, tous serveurs confondus ; il continue onglet fermé. Après un `set_avatar` refusé ou coupé, `cancel_upload` part (sauf `not_an_image` et `unknown_upload`).
- L'accroche est débarrassée de ses espaces avant l'envoi ; vide, elle est retirée.

### T111 — fiche d'un membre

- La fiche est un panneau du modèle (`Panel::MemberCard`), dessinée flottante : à droite du clic sinon à gauche, vers le bas sinon vers le haut, sinon repoussée dans la fenêtre ; largeur 320, hauteur au plus 560, marge 8.
- Un clic à côté ferme la fiche, quelle que soit l'étape, et n'atteint rien d'autre : il faut un second clic pour ouvrir la fiche d'un autre membre. Un pseudo en cours de saisie et modifié retient la fiche. Échap annule l'étape, puis ferme.
- Droits à un seul endroit (`card_actions`), revérifiés avant chaque envoi. « Expulser » demande un membre vu connecté ; déplacer et retirer du vocal demandent qu'il soit en vocal ; couper et rétablir le micro sont offerts pour tout membre vu connecté (la coupure survit à la sortie du vocal, F109).
- Expulsion et bannissement passent par une confirmation ; la fiche n'offre pas de durée libre (elle reste dans « Membres »). Une étape dont l'action n'est plus offerte est annulée.
- Le profil est redemandé sur `profile_changed`, `profile_features_changed`, à la reconnexion et après l'`ack` d'une action d'admin ; pseudo, photo et rôle reçus s'appliquent sans redemander. Accepté : une demande par événement, sans regroupement.
- Le lien à ouvrir ou à retirer est porté par l'intention (site et identifiant), retrouvé par `same_as` ; l'adresse ouverte est celle de l'avertissement.
- La fiche reste ouverte quand le membre se déconnecte (« Hors ligne », volume gardé) et se ferme à l'arrêt de son serveur.
- « Membre depuis » : `%d/%m/%Y` en français, `%B %-d, %Y` en anglais.
- Icônes de site : formes dessinées pour Disvoice, à la place de Simple Icons (choix X8).

### T112 — fiche de partout

- L'ouverture d'une fiche porte le serveur : `CardTarget { server, user }`, construit seulement par les vues de `client-core`. Le modèle n'ouvre que pour un serveur en ligne (connecté et synchronisé) qui est affiché, ou depuis l'accueil. Une fiche déjà ouverte suit T111 quand son serveur tombe.
- « Modifier mon profil » ouvre l'onglet « Profil » sur le serveur de la fiche, sinon sur le premier serveur connecté.
- Ouvrir une fiche ferme l'infobulle « qui a réagi » ; sa réponse est gardée.
- Avatar de l'auteur sur chaque message, en initiales, 36 px, par `widgets::avatar` (piste de T100, replis 1 et 2). Les initiales sont calculées une fois dans la vue.
- Dans un texte, seul le bouton gauche clique (liens, spoilers, mentions, « qui a réagi ») : le bouton du dernier relâchement est noté en capture, sans arrêter l'événement, et le clic est ignoré s'il n'est pas gauche. Le clic milieu n'ouvre donc plus un lien (choix X12). Cas résiduel, propre à GPUI : un appui sur une mention relâché hors du texte garde le point d'appui jusqu'au relâchement suivant dans ce texte.
- La place de chaque pseudo de « qui a réagi » est donnée par le catalogue avec le texte, jamais cherchée dans le texte.
- `ServerState::member_count` vient de `welcome`, puis de `member_count_changed`. « En ligne » compte la liste reçue ; je m'y compte même Invisible.
- Fonctionnalité `test-support` de `client-core`, activée par les seules dev-dependencies de `disvoice-client` (`CardTarget::for_interface_tests`) ; absente des binaires livrés (resolver 3).

### T113 — MCP, bot, ligne de commande

- `list_users` retire un connecté dont le profil revient sans statut (parti ou devenu Invisible entre la liste et sa fiche). Un profil non lu fait refuser toute la liste, et le message nomme le membre : pas de liste partielle présentée comme entière.
- La réponse de `fetch_profile` est appariée par `request_id` (`ServerManager::ask`), attente bornée à 15 s.
- `list_users` dit en tête quelles parties du profil sont désactivées et marque les champs concernés (un admin les lit quand même). Date d'arrivée en « jj/mm/aaaa (UTC) », photo « oui » ou « non », sans identifiant.
- Texte de membre lu par un modèle : accroche, pseudo et identifiant de lien passent par `quoted()` (caractères invisibles retirés, dont U+2060–206F, U+17B4–17B5, U+2800, U+1D173–1D17A et les caractères « tag » ; U+3000 devient une espace ; sosies des guillemets remplacés ; entre « »).
- Bot : la conversation garde les messages entiers et les relit à chaque tour. Auteur et pseudo de chaque mention sont lus entre « » (`ServerState::shown_text_marked`, qui ne change pas le texte affiché de T107). Chaque `nickname_changed` est appliqué aux messages gardés, pour survivre à une reconnexion.
- Limites connues du bot, écrites dans `docs/BOT.md` : un renommage survenu pendant une coupure lui reste inconnu ; un admin Invisible hors vocal n'est pas reconnu (le rôle se lit dans la liste des connectés).
- Un tour du bot sans état du serveur est sauté, avec un avertissement dans le journal. Le code de confirmation se lit dans le texte affiché ; une mention commence par `@`, absent de l'alphabet du code.
- Ligne de commande : pas de statut « Invisible » (choix X11) ; `chat history` et `chat listen` affichent le pseudo actuel et le texte affiché ; demandes bornées à 15 s.
- `civil_date.rs` (`UtcDateTime`) dans `client-core` remplace les copies de la conversion de date ; une seule table des mots du statut (`admin_tools::status_text`).

### T114 — photos partout

- Un seul composant d'avatar : les initiales sont toujours dessinées, la photo par-dessus quand elle est décodée ; jamais de rond vide.
- Une photo transparente est aplatie au décodage sur un gris moyen opaque (`#808080`), le même en clair et en sombre, pour couvrir les initiales (choix X14).
- Les photos sont gardées encodées en mémoire, une par serveur et par membre, dans un budget de 16 Mio tous serveurs confondus (512 au plus) ; une photo en vol compte 256 Kio. Décodées par le cache d'images existant, à deux fois le diamètre, une image par membre et par taille.
- Ordre des demandes, qui est aussi l'ordre de téléchargement : moi, la fiche ouverte, les participants vocaux, les auteurs des lignes dessinées du fil (10 lignes de marge ; avant le premier signalement, les 20 derniers messages), puis la colonne des membres dans son ordre d'affichage (`ServerState::column()`). Deux photos en vol au plus par serveur, sur ses quatre places de transfert.
- Au-delà du budget, les derniers de cet ordre gardent leurs initiales (choix X13). On ne libère de place qu'à l'arrivée d'une photo, à hauteur de son poids réel, en lâchant d'abord ce qui n'est plus montré ; une photo montrée n'est jamais lâchée.
- Une photo n'est montrée que si l'image en mémoire porte l'identifiant que l'état donne à cet endroit : liste en ligne, sinon `author_avatar` du message, sinon profil lu dans la session en cours. `avatar_changed` lâche tout de suite l'ancienne image, met à jour la liste et les messages chargés, et une page d'historique arrivée après suit la dernière photo connue.
- Rien n'est demandé tant que l'accès aux fichiers n'existe pas (serveur connecté et session de fichiers valide). Session perdue (`401` compris) : pause jusqu'au `welcome` ou au `Connected` suivant.
- Échec passager (5xx, 429, réseau) : deux nouvelles tentatives au plus, espacées d'au moins 30 s, le moteur vérifiant toutes les 5 s seulement tant qu'une tentative attend ; une arrivée efface l'échec. Échec définitif (404, autre 4xx, en-tête refusé, décodage) : initiales jusqu'à la session suivante.
- À l'arrivée, contrôle sur l'en-tête avant tout décodage : PNG, JPEG ou WebP, dans les bornes d'une vignette (1 024 px, 4 Mio décodés) ; corps borné à 256 Kio.
- « Masquer les photos de profil » vide la mémoire, arrête les demandes et retire l'aperçu de l'onglet « Profil », qui dit alors que les photos sont masquées sur cet appareil ; choisir, enregistrer et retirer restent possibles. Des photos désactivées par un serveur ne vident que ce serveur. Un serveur retiré perd ses photos ; un serveur en reconnexion les garde et les revalide au `welcome`.
- Les signalements du dessin (`Rows`, `Near`, défilement) ne ferment aucun menu et passent sous tout panneau ; `Rows` porte son canal.
- Ligne « Photos de profil : X (déjà comptées dans les fichiers) » dans l'onglet « Stockage ».
