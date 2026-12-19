# Disvoice V1.8 — Décisions et mesures

Partie V1.8 de [DECISIONS.md](../DECISIONS.md).

## V1.8 — relevé du code (19/12/2026)

Six analyses en lecture seule, vérifiées dans les fichiers cités avant d'écrire le plan.

- **Chat** : un message appartient à un canal (`messages.channel_id`, clé étrangère sur `channels`, `migrations/0001_initial.sql`) ; réactions, épinglés, mentions, fichiers, non-lus (`read_states`) et recherche pendent tous du `ChannelId`. `channels.kind` est contraint à `'text'` ou `'voice'`. Dernière migration : `0016`.
- **Disposition** : une seule lecture SQL de `channels` construit la disposition du serveur (`storage/sqlite/layout.rs`, vers la ligne 243). Le diff de configuration (`config/diff/layout.rs`) supprime tout canal absent du fichier ; le fichier miroir, la rétention (`cleanup/retention.rs`), la recherche « Tout le serveur », `heaviest_channels` et `largest_files` (`storage.rs`) partent tous de cette disposition ou de `channels`.
- **Droits** : `rights.rs` (395 lignes) décide par `ChannelPolicy` et `can_read_message` ; `hub/scope.rs` construit ses `Policies` à partir de la disposition seule. Il n'existe aucun droit « par participant ».
- **Présence** : `hub/roster.rs`, une session par identité ; la visibilité d'un membre est une fonction pure (`hub/roster/visibility.rs`). Une expulsion ne laisse aucune trace durable ; seul le bannissement en laisse une (`bans`, par clé publique). Les membres sont les lignes de `users` ; le rôle d'un membre hors ligne se lit par `admin_keys`.
- **Client, lieux** : `Slot.channel: Option<ChannelId>` ; `chat::view` cherche le canal dans `state.channels()`. `ChannelChat` ne suppose rien d'autre qu'un `ChannelId`. Il n'y a plus de barre des serveurs (F164) : les initiales d'un serveur sont dessinées par `monogram_tile` (`views/widgets.rs`).
- **Client, fenêtre** : fermer la fenêtre quitte (`client/src/main.rs`) ; `follow_links` sait déjà ramener la fenêtre devant. `client-core` ne sait pas si la fenêtre est active. Il n'y a pas d'`Intent` pour quitter.
- **Sons** : 19 `CueKind` (`audio/cue.rs`), une seule règle `cue_allowed` (`app/model/alerts.rs`), appelée par `cue_command`. `CuePlayer` garde une seconde copie de l'interrupteur général. `LoneCue` joue hors vocal. Le son de mention joue quel que soit le canal affiché. Aucun « Écouter », aucun réglage par canal.
- **Système** : `crates/platform` a `idle`, `input`, `share`, `url`, `window` ; rien pour l'icône de zone de notification, les notifications, la pastille ni le lancement au démarrage. GPUI 0.2.2 offre `on_window_should_close`, `is_window_active`, `observe_window_activation`, `on_reopen` et `set_dock_menu` ; il n'a ni pastille, ni icône de barre des menus, et ne cache pas une fenêtre sous Windows (`cx.hide()` y est vide). Paquet macOS : identifiant `io.github.smbpunt.disvoice`, signature ad hoc, macOS 11 au moins. Windows : un zip, sans identifiant d'application (AUMID).
- **Configuration** : réglages du serveur en tête du fichier, sections `[storage]` et `[profile]` ; table `settings` à une ligne, une colonne par réglage. Un changement de `[profile]` dans le fichier s'applique à chaud (`provisioning/apply.rs`, `Change::SetProfileFeatures`) : le doute noté en V1.7 (T108) est levé par le code, seul le chemin `apply_config` a un test.
- **Photo de profil** : `client-core/src/profile/photo.rs` (`read_photo`, `prepare_photo`), cible d'envoi `avatar`, `GET /avatars/<AvatarId>`, blobs et déclencheurs de `refs`. Le client ne garde aucune photo sur son disque.
- **Outils** : le MCP a `read_config`, `plan_config`, `apply_config`, `list_users`, `kick`, `ban`, `unban`, `read_storage`, `plan_cleanup`, `apply_cleanup` (`client-core/src/admin_tools/spec.rs`).

## V1.8 — choix du cadrage

Choix faits le 19/12/2026 en écrivant F315 à F378 et le protocole 9, là où `docs/v1.8/spec.md` ne dit rien ou ne colle plus au produit. **Tous sont à valider par Bastien** ; ils sont repris, avec leur lettre, dans [essais.md](essais.md#choix-à-valider-v18). Les choix de `docs/v1.8/spec.md` lui-même ne sont pas rouverts.

Conversations :

- **M1 — Expulsé (F332)** : la spec dit « expulsé ou banni ». Une expulsion ne fait que déconnecter et ne laisse aucune trace : le membre revient quand il veut. Seul le bannissement met un message privé en lecture seule.
- **M2 — Banni dans un groupe (F332)** : les autres continuent ; si le banni était le gestionnaire, le plus ancien des autres le devient. Banni, il reste participant et compte dans les 10. Débanni, il retrouve le groupe, sans redevenir gestionnaire.
- **M3 — Dernier participant (F319)** : quand le dernier participant quitte, le groupe est supprimé avec ses messages et ses fichiers.
- **M4 — Groupe réduit (F319)** : un groupe à un ou deux participants reste un groupe ; il ne se fond pas dans le message privé de la même paire.
- **M5 — Conversation vide (F322)** : un message privé à deux n'apparaît chez l'autre qu'au premier message. Un groupe apparaît chez tous dès sa création.
- **M6 — `@tous` (F316)** : du texte ordinaire dans une conversation.
- **M7 — Épingler (F316)** : tout participant épingle et désépingle, 50 au plus par conversation.
- **M8 — Admin (F316, F326)** : aucun droit en plus dans une conversation : il ne supprime pas le message d'un autre et ne retire pas la réaction d'un autre.
- **M9 — GIF (F317)** : un GIF envoyé dans une conversation n'entre pas dans la banque du serveur ; on envoie depuis la banque.
- **M10 — Recherche (F316)** : « Tout le serveur » ne parcourt aucune conversation.
- **M11 — Choix des membres (F321)** : le « + » montre les connectés ; les membres hors ligne se trouvent par une recherche par pseudo, 25 résultats au plus.
- **M12 — Limites (F318)** : 100 groupes au plus par membre, pour borner ce qu'un seul membre peut créer ; nom d'un groupe de 64 caractères au plus.
- **M13 — Lignes d'un groupe (F320)** : arrivée, départ, retrait et renommage s'affichent chez ceux qui ont le groupe ouvert et ne sont pas gardés dans l'historique.
- **M14 — Accusés (F328)** : pas de réglage pour ne pas envoyer d'accusé de lecture (la spec n'en demande pas) ; un Invisible hors vocal n'en publie pas, ni de « écrit… ».
- **M16 — Non-lus à la connexion (F324)** : le serveur envoie les non-lus des 100 conversations les plus récentes ; au-delà, ils arrivent avec les pages de la liste, et la pastille peut donc sous-compter chez un membre qui a plus de 100 conversations non lues.
- **M17 — Quota d'un participant parti (F317)** : ses fichiers restent comptés dans son quota tant que le groupe les garde, alors qu'il ne peut plus les supprimer.
- **M18 — Fichiers et mise en forme (F316, F317)** : dans une conversation, la mise en forme est toujours activée et tout participant envoie des fichiers, quel que soit le réglage des canaux.
- **M19 — Rajouté à un groupe (F320)** : il ne voit que depuis sa nouvelle arrivée, pas ce qu'il avait lu avant de partir.
- **M20 — Groupe masqué (F325)** : il ne revient qu'au message suivant d'un autre ; seul un message privé à deux se rouvre à la main (fiche, « + »).
- **M15 — Fin d'un bannissement temporaire (F332)** : rien ne l'annonce aux connectés ; la conversation redevient ouverte à la reconnexion ou en la rouvrant. Limite connue, écrite dans `docs/PROTOCOL.md`.

Blocage et refus :

- **B1 — Page (F335)** : la liste « Membres bloqués » est dans la page de profil, par serveur ; 100 bloqués au plus.
- **B2 — Bloquer un admin (F335)** : permis.
- **B3 — Celui qui bloque (F336)** : il ne peut plus écrire non plus dans ce message privé ; sa saisie est remplacée par « Vous avez bloqué {pseudo}. » et « Débloquer ».
- **B4 — « écrit… » et « Vu » (F336)** : coupés dans les deux sens entre deux membres dont l'un a bloqué l'autre.
- **B5 — Groupe partagé (F337)** : les messages du membre bloqué s'y affichent, sans notification, sans son et sans non-lu ; ils ne font pas revenir un groupe que j'ai masqué.
- **B6 — « Refuser les messages privés » (F339)** : gardé par le serveur, par serveur ; vaut aussi pour l'ajout à un groupe ; un message privé ouvert mais resté vide ne permet pas de passer outre ; un admin passe outre, d'après son rôle au moment de la requête ; celui qui refuse peut toujours écrire le premier.
- **B7 — Désactivation (F340)** : messages privés ou groupes désactivés = cachés, refusés et gardés, comme les parties du profil en V1.7 (F312) ; la rétention continue de s'appliquer pendant ce temps.
- **B8 — Ce qui laisse deviner un blocage (F336)** : le bloqué reçoit « MP impossible. », le même refus que pour un membre qui refuse les messages privés ; mais la fiche qui propose encore « Envoyer un message privé », et les « Vu » qui s'arrêtent, peuvent le lui faire deviner.

Notifications :

- **N1 — Niveaux (F342)** : gardés par le client seul ; défaut « Mentions seulement » ; une conversation sans réglage vaut « Tout », sauf serveur réglé sur « Rien ».
- **N2 — Premier plan (F344)** : ni notification ni son quand la fenêtre est devant et que le lieu est affiché ; à l'inverse, un lieu n'est marqué lu que dans ce cas (F324), canaux compris. C'est un changement pour le son de mention (F115), qui jouait toujours.
- **N3 — `@tous` (F341, F349)** : case « Me notifier pour @tous », cochée par défaut.
- **N4 — Onglet (F349)** : un onglet « Notifications » dans les réglages ; la case de F216 y déménage.
- **N5 — Aperçu (F345)** : 100 caractères au plus.
- **N6 — Répondre (F346)** : pas de réponse depuis la notification ; un clic ouvre le lieu.
- **N7 — Historique (F341)** : seuls les messages reçus en direct préviennent ; rien pour ce qui est arrivé pendant que le client était fermé.
- **N8 — Case générale (F349)** : « Notifications système », cochée par défaut, coupe toutes les notifications du système sans toucher aux sons.

Arrière-plan :

- **A1 — Icône (F351)** : présente tant que le client tourne, que la croix réduise ou non.
- **A2 — Clics (F352)** : clic gauche = ouvrir, clic droit = menu. Repli du prototype : le menu au clic.
- **A3 — Pastille (F354)** : le nombre compte mentions personnelles, réponses et messages privés ; un point pour de simples non-lus.
- **A4 — Démarrage (F355)** : la case montre l'état du système, pas un réglage gardé par le client.
- **A5 — Pas d'icône (F350)** : là où le système n'offre pas l'icône, la croix quitte.

Sons :

- **S1 — « Écouter » (F359)** : joue quels que soient les interrupteurs et le statut.
- **S2 — Priorité (F360)** : un seul son par message : « Message privé », sinon « Mention », sinon « Message ».
- **S3 — « Message » (F360)** : à la moitié du volume des autres.
- **S4 — Rangement (F357)** : « déplacé dans mon salon » et « déplacé hors de mon salon » dans « Arrivées et départs » ; « partage arrêté par un admin » dans « Partage d'écran » ; « profil modifié par un admin » dans « Actions d'admin ».

Photo du serveur :

- **P1 — Forme (F363)** : la spec dit « ronde » et « barre des serveurs ». Il n'y a plus de barre des serveurs depuis la V1.4, et les initiales d'un serveur sont un carré aux coins arrondis : la photo garde cette forme, là où les initiales sont dessinées.
- **P2 — Serveur hors ligne (F363)** : le client garde sur son disque la dernière photo reçue de chaque serveur, pour l'accueil.
- **P3 — Quota (F365)** : dans le quota total seulement ; une ligne à elle dans la vue du stockage.
- **P4 — Réglage (F364)** : « Masquer les photos de profil » devient « Masquer les photos ».
- **P5 — Désactivation (F366)** : par le fichier de configuration seulement, comme `[profile]`.

Serveur, stockage, outils :

- **G1 — Rétention (F367, F368)** : mêmes durées que F258 ; les épinglés sont épargnés. Comme tout participant épingle, un membre peut ainsi soustraire jusqu'à 50 messages par conversation à la rétention et à la purge.
- **G2 — Sauvegarde** : pas de copie de la base avant une purge de messages privés.
- **G3 — Autres nettoyages (F370)** : « vider un canal » et « fichiers anciens » ne touchent à aucune conversation.
- **G5 — Ligne du stockage (F369)** : la spec dit « poids global » ; la ligne donne aussi le nombre de conversations, de messages et de fichiers, sans rien d'autre.
- **G4 — Outils (F371)** : le MCP, le bot et la ligne de commande n'ouvrent ni ne lisent aucune conversation.

Accueil et profil :

- **H1 — Tri (F373)** : le serveur donne, à la connexion, les 200 membres avec qui j'ai le plus échangé en message privé à deux ; les groupes ne comptent pas.
- **H2 — Deux serveurs (F372)** : une même personne présente sur deux serveurs apparaît deux fois.
- **H3 — Clic (F375)** : ouvre le message privé ; la fiche si les messages privés sont désactivés ou refusés.
- **H4 — Enregistrement (F376)** : à la sortie du champ ou sur Entrée ; la photo garde son aperçu et son « Enregistrer ».

## V1.8 — choix techniques

- **Une conversation est un lieu de chat, désigné par un `ChannelId`** : une ligne de `channels` marquée à part (colonne `place` : `layout`, `direct`, `group`), plus `conversations` et `conversation_members`. Tout le chat existant (une vingtaine de messages de protocole, cinq tables à clé étrangère) sert tel quel. Écarté : un `ConversationId` et des tables de messages à part, qui doubleraient chaque message de protocole et chaque requête.
- **Une seule lecture à filtrer** : la lecture de `channels` qui construit la disposition ne prend que `place = 'layout'`. Les conversations n'entrent donc ni dans `Layout`, ni dans le diff de configuration, ni dans le fichier miroir, ni dans la rétention par canal, ni dans la recherche du serveur. `heaviest_channels` et `largest_files` sont filtrées de même.
- **Droits** : sous-module `rights/direct.rs` (fonctions pures : participant, plancher d'arrivée, gestionnaire, blocage, refus, bannissement) ; `rights.rs` reste le seul point d'entrée.
- **Plancher d'arrivée** : `conversation_members.floor_message_id`, appliqué par la même fonction que « depuis l'arrivée » des canaux.
- **Niveaux de notification** : un fichier `notifications.json` du client, par serveur ; rien dans le protocole.
- **Une seule règle « ce message me prévient-il »** : fonction pure de `client-core` (`notify::decide`), qui rend la notification, le son et le comptage ; `cue_allowed` reste la seule règle d'un son.
- **Système** : quatre traits dans `client-core` (`TrayIcon`, `Notifier`, `AppBadge`, `Autostart`), chacun avec l'implémentation de `crates/platform` et celle des tests.
- **Photo du serveur** : cible d'envoi `server_photo`, servie par `GET /avatars/<AvatarId>` ; colonnes dans `settings`.
- **Migrations** : `0017` (T120), `0018` (T124), `0019` (T126), `0020` (T128).

## V1.8 — dépendances

Aucune n'est ajoutée par la préparation. Prévues, à confirmer par les prototypes T116 et T118 :

| Dépendance | Pour | Remarque |
| --- | --- | --- |
| `objc2-app-kit` 0.3.2 | `NSStatusItem`, menu, pastille du Dock | Même famille que `objc2` 0.6.5 déjà épinglé |
| `objc2-user-notifications` 0.3.2 | `UNUserNotificationCenter` | idem |
| `objc2-service-management` 0.3.2 | `SMAppService` (macOS 13 et plus) | Avant macOS 13 : réglage grisé |
| `windows` 0.62.2, features `UI_Notifications`, `Data_Xml_Dom`, `Win32_UI_Shell` | toasts, `Shell_NotifyIconW`, `ITaskbarList3` | Crate déjà épinglée ; features en plus |
| Repli : `tray-icon` et `muda` | icône et menu | Seulement si T116 échoue avec le code direct |

Côté serveur : aucune.

## V1.8 — mesures des prototypes

À remplir par T116, T117 et T118.

## V1.8 — relecture de la préparation

Relecture par un sous-agent qui ne voit que `docs/v1.8/spec.md`, `CLAUDE.md` et les fichiers modifiés.

**Tour 1 (19/12/2026)** : aucun constat bloquant, 12 importants, 20 mineurs. Corrigés : son et notification d'un membre bloqué limités aux conversations (F344) ; non-lus, mentions, réponses et masquage qui ignorent un bloqué dans un groupe ; `seen` à `null` entre bloqués ; photo désactivée rendue `null` ; étape 76 sans dépendance entre ses deux tâches ; vrais replis pour T117 ; borne de 100 conversations non lues écrite dans F324 et en M16 ; repli Windows livré avec le chemin principal par T123 et T130 ; `not_found` pour toute requête hors chat sur une conversation ; limites de 100 groupes et de 100 bloqués dans F318 et F335, avec leur texte ; gestionnaire d'un groupe de bannis, gestionnaire débanni ; accusé d'un Invisible publié à son retour ; recherche par début de pseudo dans F321 ; F65, F76, F129, F236, F249 et F317 citées par leurs tâches ; tests ajoutés (journal, chiffrement, réouverture, confirmation, renommage) ; purge par le bot ; choix M16 à M19, B8, N8 ajoutés.

**Tour 2 (19/12/2026)** : aucun constat bloquant, 4 importants, 17 mineurs. Corrigés : un lieu n'est marqué lu que fenêtre au premier plan et lieu affiché (F324) ; un message privé resté vide ne contourne pas « Refuser les messages privés » ; un groupe masqué ne revient qu'au message suivant (F325, M20) ; `/files/` fermé aux non-participants et sous le plancher ; rien n'est relayé vers celui chez qui un message privé n'est pas encore apparu ; `fetch_conversations` quand les messages privés sont désactivés ; texte du bouton pour un membre banni ; « Démarrer réduit » grisé sans icône ; accusé d'un Invisible à sa reconnexion ; replis Windows nommés dans T123 et T130 ; renvois F des tâches ; choix M20 et G5 ajoutés, M2, M12, M15, B5, B6, B7 et N2 complétés.

**Tour 3 (19/12/2026)** : aucun constat bloquant, 1 important, 6 mineurs, tous corrigés : suppression de son message refusée quand les messages privés sont désactivés ; « déjà ouverte » défini par un premier message envoyé un jour, pas par les messages présents ; rien n'est diffusé vers une conversation masquée ; `send_gif` lève aussi le masquage ; tests de T120, T122, T124 et T126 complétés. La relecture s'arrête là (trois tours).

Écartés (tours 1 et 2) :

- **`cleanup_plan` ne porterait pas « messages, fichiers, poids »** : `CleanupCount` porte déjà les trois (`docs/PROTOCOL.md`, « Types »).
- **Fondre `banned` de `DirectAvailability` dans une valeur neutre** : le bouton de la fiche doit dire pourquoi il est grisé (F378), et la conversation en lecture seule le dit déjà (F332).

- **Découper T120, T124 et T130** : T120 réemploie le chat existant derrière un seul changement de droits, et le séparer de la migration laisserait une tâche sans rien à tester ; T124 garde `[direct_messages]` parce que la désactivation se teste avec les refus ; la partie système de T130 est le code du prototype T118 rangé derrière un trait. Les trois restent sous la taille de T106 de la V1.7. À revoir si un agent déborde.
- **Refuser les messages privés écrits au bot ou au MCP** : F371 dit qu'ils restent sans réponse ; un refus propre à ces identités serait une règle de plus, hors spec.
- **La rétention « aussitôt après un changement » comme choix à valider** : c'est la mécanique de F258, déjà validée.

## V1.8 — en cours de route

Rien pour l'instant.
