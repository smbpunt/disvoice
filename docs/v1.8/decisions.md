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

Choix faits le 19/12/2026 en écrivant F315 à F378 et le protocole 9, là où `docs/v1.8/spec.md` ne dit rien ou ne colle plus au produit. **Tous sont à valider par Bastien** ; ils sont repris, avec leur lettre, dans [manual-tests.md](manual-tests.md#choix-à-valider-v18). Les choix de `docs/v1.8/spec.md` lui-même ne sont pas rouverts.

Conversations :

- **M1 — Expulsé (F332)** : la spec dit « expulsé ou banni ». Une expulsion ne fait que déconnecter et ne laisse aucune trace : le membre revient quand il veut. Seul le bannissement met un message privé en lecture seule.
- **M2 — Banni dans un groupe (F332)** : les autres continuent ; si le banni était le gestionnaire, le plus ancien des autres le devient. Banni, il reste participant et compte dans les 10. Débanni, il retrouve le groupe, sans redevenir gestionnaire.
- **M3 — Dernier participant (F319)** : quand le dernier participant quitte, le groupe est supprimé avec ses messages et ses fichiers.
- **M4 — Groupe réduit (F319)** : un groupe à un ou deux participants reste un groupe ; il ne se fond pas dans le message privé de la même paire.
- **M5 — Conversation vide (F322)** : un message privé à deux n'apparaît chez l'autre qu'au premier message. Un groupe apparaît chez tous dès sa création. **Changé le 20/12/2026** (retour de Bastien) : un groupe n'apparaît chez les invités qu'au premier message du créateur.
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

**T116 — icône, fenêtre cachée, pastille, démarrage (19/12/2026, Apple M3 Pro, macOS 27.2.1, `crates/client/examples/tray_probe/`, build `dev`).** Machine libre pendant les mesures (inactivité lue par `ioreg` : 964 s avant le premier lancement, 1 135 s après le dernier). Deux lancements de `cargo run -p disvoice-client --example tray_probe` (15 h 39 et 15 h 41), environ 75 s chacun dont 60 s fenêtre cachée ; fenêtre de 480 × 240 au centre de l'écran principal. Aucun clic ni frappe simulés : la fermeture passe par le message que la croix envoie elle-même (`windowShouldClose:` au délégué de la fenêtre, celui de GPUI, qui appelle `on_window_should_close`), la réouverture par la fonction que le clic de l'icône et celui du Dock appelleront (`cx.activate(true)` puis `makeKeyAndOrderFront`).

- **(a)** `NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)`, image changée 100 fois (quatre symboles système en image modèle, une par tour de boucle, 10 ms entre deux) : création 23,4 et 24,0 ms (première image comprise), changement p50 0,21 et 0,18 ms, **p99 0,33 et 0,29 ms**, max 0,40 ms, 0 échec, `isVisible` vrai. Menu de 8 entrées et 2 séparateurs construit en 4,6 ms. Critère « moins de 50 ms au p99 » : **atteint**.
- **(b)** 20 cycles : croix (`on_window_should_close` rend `false` et cache par `orderOut` au tour suivant de la boucle, hors de l'emprunt de l'appli par GPUI), 150 ms cachée, réouverture. Cachée en p50 4,1 et 3,9 ms, p99 7,9 et 4,6 ms. Réouverture jusqu'à la première image dessinée par GPUI : p50 10,6 ms, **p99 97 et 70 ms** (le premier cycle). Cadre et écran relus identiques au point près **20 fois sur 20** aux deux lancements (cadre `(516, 339, 480, 272)` titre compris, écran `(0, 0, 1512, 982)`), fenêtre toujours ouverte 20 sur 20. Critère « moins de 500 ms, cadre identique, 20 sur 20, sans quitter » : **atteint**. Un seul écran branché : le second écran reste à l'essai T116.3 (et T116.2 sous macOS).
- **(c)** Processus vivant fenêtre cachée 60 s (`getrusage`, utilisateur et système, icône présente) : 2 et 3 ms de processeur, **0,004 et 0,006 % d'un cœur**, 0 image dessinée pendant ce temps (GPUI arrête son `CVDisplayLink` quand la fenêtre n'est plus visible). Critère « moins de 1 % » : **atteint**, sans le repli « le client cesse de dessiner ». Mesure de l'exemple seul (ni réseau ni audio) : le vrai client se mesure à la recette.
- **(d)** `NSApp.dockTile().setBadgeLabel(..)` puis `badgeLabel()` : « 3 », « 99+ », « • », rien, **relus tels qu'écrits aux deux lancements**, 0,17 à 0,23 ms par écriture. Critère : **atteint**. L'affichage dans le Dock reste à l'essai T116.4.
- **(e)** `crates/client/examples/tray_probe/bundle.sh` (paquet `TrayProbe.app`, identifiant `io.github.smbpunt.disvoice.trayprobe`, signature ad hoc vérifiée par `codesign --verify --strict`), puis `target/tray_probe/TrayProbe.app/Contents/MacOS/tray_probe --login-item` : état avant `NotFound`, `registerAndReturnError` **réussi en 70 ms, état `Enabled`**, `unregisterAndReturnError` **réussi en 30 ms, état `NotRegistered`**. Critère « les trois appels réussissent et l'état lu suit » : **atteint**. État final de la machine : non inscrit. Hors paquet (`cargo run … -- --login-item`) : `mainBundle` sans identifiant, état `NotFound`, inscription non tentée. Une éventuelle notification du système « élément de connexion ajouté » n'a été ni vue ni touchée (essai T116.7).
- **Windows** : `crates/client/examples/tray_probe/windows.rs` écrit (`Shell_NotifyIconW` version 4 avec une fenêtre cachée à soi, `ShowWindow(SW_HIDE)` ou `SW_MINIMIZE` avec `--minimize`, `ITaskbarList3::SetOverlayIcon`, valeur `DisvoiceTrayProbe` de la clé `HKCU\…\CurrentVersion\Run`, `GetProcessTimes`). Vérifié ici par `cargo clippy --target x86_64-pc-windows-msvc -- -D warnings` sur une copie du fichier avec une fausse crate `gpui` (types et signatures de `windows` 0.62.2, sans édition de liens). **Pas encore compilé par la CI** : le job `client-windows` ne construit que le binaire ; il faut y ajouter `cargo build -p disvoice-client --example tray_probe --locked`. Rien de mesuré sous Windows : tout passe par T116.6.

**Pas de repli sous macOS** : le code direct (`objc2-app-kit`, `objc2-service-management`) tient les cinq critères ; `tray-icon` et `muda` ne sont pas ajoutées. **Sous Windows, aucun choix n'est fait** : T123 livre la fenêtre cachée (principal) et la fenêtre réduite (repli), derrière le même trait ; le choix se fait à l'essai T116.6, **à valider par Bastien**.

Dépendances réellement nécessaires (dépendances de développement de `disvoice-client` pour l'exemple ; T123 les reportera dans `crates/platform`) :

| Dépendance | Système | Features | Pour |
| --- | --- | --- | --- |
| `objc2-app-kit` `=0.3.2` (nouvelle) | macOS | sans `default` : `std`, `NSApplication`, `NSButton`, `NSControl`, `NSDockTile`, `NSImage`, `NSMenu`, `NSMenuItem`, `NSResponder`, `NSScreen`, `NSStatusBar`, `NSStatusBarButton`, `NSStatusItem`, `NSView`, `NSWindow`, `objc2-core-foundation` | icône, menu, fenêtre, pastille du Dock. Les features par défaut tirent tout AppKit : à éviter. `objc2-core-foundation` est indispensable pour `statusItemWithLength` et `NSVariableStatusItemLength` (`CGFloat`). |
| `objc2-service-management` `=0.3.2` (nouvelle, ajoute `objc2-security` au `Cargo.lock` sans le compiler) | macOS | sans `default` : `std`, `SMAppService`, `objc2`, `objc2-foundation` | `SMAppService.mainApp` (macOS 13 et plus) |
| `objc2-foundation` `=0.3.2` (déjà dans le `Cargo.lock`) | macOS | `std`, `NSBundle`, `NSError`, `NSGeometry`, `NSString`, `objc2-core-foundation` | chaînes, cadre, erreurs, identifiant du paquet |
| `objc2` `=0.6.5`, `libc` `=0.2.191` (déjà épinglées par `crates/platform`) | macOS | — | `msg_send!` ; `getrusage` (mesure seulement) |
| `raw-window-handle` `=0.6.2` (déjà tirée par GPUI) | les deux | — | `NSView` ou `HWND` d'une fenêtre GPUI |
| `windows` `=0.62.2` (déjà épinglée) | Windows | `Win32_Foundation`, `Win32_Graphics_Gdi`, `Win32_System_Com`, `Win32_System_LibraryLoader`, `Win32_System_Registry`, `Win32_System_Threading`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging` | toutes déjà dans `crates/platform` ; aucune feature en plus |

Consignes pour T123 (relevées dans GPUI 0.2.2) :

- **Accès à `NSWindow` / `HWND`** : `raw_window_handle::HasWindowHandle::window_handle(window)` (à appeler sous cette forme : `Window` a aussi une méthode `window_handle()` qui rend un `AnyWindowHandle`), puis `RawWindowHandle::AppKit(h)` → `h.ns_view` → `NSView::window()` ; sous Windows `RawWindowHandle::Win32(h)` → `HWND(h.hwnd.get() as _)`.
- **`on_window_should_close`** n'est appelé que par `windowShouldClose:` (la croix, `performClose:`) ou `WM_CLOSE` ; `cx.quit()` n'y passe pas. Il tourne pendant que GPUI emprunte l'appli : cacher dans un `cx.spawn(..)` (fait ici, 4 ms) plutôt que dans le rappel lui-même.
- **`on_reopen`** est une méthode d'`Application` (à poser avant `run`), pas d'`App`. Sous macOS, GPUI ne l'appelle que si aucune fenêtre n'est visible (`applicationShouldHandleReopen:hasVisibleWindows:`), ce qui est le cas fenêtre cachée. **Sous Windows, GPUI garde le rappel sans jamais l'appeler** : le second lancement (instance unique de `crates/platform`) doit appeler la même fonction de réouverture que le clic de l'icône.
- **Rien n'est dessiné fenêtre cachée** : GPUI arrête son `CVDisplayLink` sur `windowDidChangeOcclusionState` ; il faut `window.refresh()` après la réouverture pour la première image.
- **`cx.activate(true)`** appelle en interne `activateIgnoringOtherApps:` (dépréciée en macOS 14) : passer par GPUI évite de l'appeler soi-même ; `NSApplication::activate` exige macOS 14 alors que le client vise 11.0.
- **Clic et menu de l'icône (macOS)** : un `NSMenu` posé sur l'`NSStatusItem` prend le clic gauche, qui doit rouvrir la fenêtre (spec § 4). Il faut une action sur le bouton (`sendActionOn:` clic gauche et clic droit, classe Objective-C à soi par `define_class!`) et, au clic droit, `popUpMenuPositioningItem:atLocation:inView:` ; `popUpStatusItemMenu:` est dépréciée. Non mesuré : essai T116.1.
- **Images de l'icône** : modèles (`setTemplate(true)`) pour suivre la barre des menus claire ou sombre ; les symboles système de l'exemple (macOS 11) tiennent la place des images du client.
- **Windows** : la fenêtre de l'icône doit être une fenêtre de premier niveau cachée, pas `HWND_MESSAGE`, pour recevoir `TaskbarCreated` et rajouter l'icône après un redémarrage de l'Explorateur. Fenêtre cachée par `SW_HIDE`, **le bouton de la barre des tâches disparaît, et la pastille avec** : fenêtre cachée, seule l'icône de la zone de notification peut porter la pastille (icône dessinée, il n'y a pas d'API de texte). `SetOverlayIcon` ne prend qu'une icône (nombre à dessiner, `CreateIconIndirect`) et rien ne la relit ; elle n'agit qu'une fois le bouton créé (message `TaskbarButtonCreated`, que GPUI ne transmet pas).

Le code Windows de l'exemple est compilé par la CI par la demande de fusion en brouillon [smbpunt/disvoice#5](https://github.com/smbpunt/disvoice/pull/5) (branche `proto/v1.8`, à ne pas fusionner), dont le job Windows construit aussi les exemples.

**T117 — coût des messages privés (19/12/2026, Apple M3 Pro, 18 Go, macOS, SQLite 3.54.1 embarqué par `rusqlite` 0.43 `bundled`, `crates/server/examples/direct_probe/`, base de travail au commit `bc3d290`).**

Commande : `cargo run --release -p disvoice-server --example direct_probe` (base dans un dossier temporaire, effacée à la fin ; `--dir <dossier>` la garde et la réutilise, `--only abcde` choisit les mesures). Une passe complète prend environ 6 minutes.

**Charge** : machine partagée. Moyenne de charge de 12,3 au début de la passe complète (d'autres compilations tournaient), 2,9 lors de la reprise de (a) et (b). (a) et (b) ont été faussées par la charge dans la passe complète (b : p95 99 ms, max 820 ms) : les chiffres retenus sont ceux de la reprise (`--only ab`, moyenne de charge 2,9), cohérents avec deux autres passes (b : p95 17,3 ms et 35,8 ms sous charge 11).

**Base** : schéma réel (migrations 0001 à 0016 lues dans `crates/server/migrations/`, mêmes pragmas que le serveur : WAL, `synchronous = NORMAL`, clés étrangères, `temp_store = MEMORY`) plus le schéma prévu pour 0017 ci-dessous. 2 000 membres ; 4 catégories, 20 canaux texte et 5 vocaux ; 100 000 conversations (dont 1 000 pour le membre mesuré : 900 à deux et 100 groupes de 3 à 10 ; les autres : 90 % à deux, 10 % de groupes), 245 266 participations ; 1 000 000 de messages privés et 1 000 000 de messages de canaux, mêlés dans le temps sur deux ans (30 % des messages privés dans les conversations du membre mesuré, concentrées sur les plus actives) ; index de recherche FTS5 rempli comme le serveur (`index_text`), mentions (3 % des messages de canaux, 1 % des privés), réponses (5 %), épinglés (0,02 %) ; 284 949 états de lecture. Le membre mesuré a 113 conversations masquées, 392 conversations avec des non-lus (35 % lues en partie, 5 % jamais lues) et 100 non-lus par canal. Base complète : **365,4 Mo** après `VACUUM` ; base « canaux seuls » (mêmes membres, canaux et 1 000 000 de messages de canaux, sans conversation) : **168,5 Mo**. Statistiques `ANALYZE` prises.

| Mesure | Chiffre | Critère | Atteint |
| --- | --- | --- | --- |
| (a) Première page de la liste (50 lignes, dernier message, non-lus de chaque ligne, puis participants de chacune) | p50 3,03 ms, p95 3,06 ms, max 3,14 ms (200 répétitions) | < 50 ms au p95 | Oui |
| (b) Non-lus des conversations à la connexion, 100 plus récentes | p50 15,6 ms, p95 18,5 ms, max 19,5 ms (200 répétitions) | < 50 ms au p95 | Oui |
| (b′) Non-lus des canaux à la connexion, requête d'aujourd'hui | p50 2 499 ms, p95 2 627 ms (20 répétitions) ; 591 ms sur la base sans conversation | (même cible) | **Non**, voir « Écarts » |
| (b″) Non-lus des canaux, requête menée par la disposition | p50 1,25 ms, p95 1,29 ms (200 répétitions) | | Oui |
| (c) Lecture d'historique pendant une passe qui retire 199 959 messages privés, repli « lots de 100, pause de 5 ms » | p95 26,5 ms, p50 8,6 ms, max 190 ms (2 304 lectures) ; passe de 44,1 s | < 50 ms au p95 pendant toute la passe | Oui, après repli |
| (d) Octets par message | canal 168 o, privé 197 o, rapport **1,168** | < 1,2 | Oui |
| (e) Lecture de la disposition, 100 000 conversations | sans index partiel : p95 4,44 ms ; avec : p95 0,01 ms ; sans conversation : p95 0,01 ms | < 10 ms, comme sans conversation | Oui (index partiel retenu) |

**(a) Liste des conversations.** Le tri des 887 conversations non masquées se fait dans un arbre temporaire (`USE TEMP B-TREE FOR ORDER BY`) : 3 ms, le repli (dernière activité recopiée par participant, index couvrant) est inutile.

```
CO-ROUTINE page
  SEARCH cm USING PRIMARY KEY (user_id=?)
  SEARCH c USING INTEGER PRIMARY KEY (rowid=?)
  SEARCH r USING PRIMARY KEY (user_id=? AND channel_id=?) LEFT-JOIN
  USE TEMP B-TREE FOR ORDER BY
SCAN p
SEARCH l USING INTEGER PRIMARY KEY (rowid=?) LEFT-JOIN
CORRELATED SCALAR SUBQUERY 3
  SEARCH messages USING COVERING INDEX messages_by_channel (channel_id=? AND id>?)
SEARCH u USING INTEGER PRIMARY KEY (rowid=?) LEFT-JOIN
CORRELATED SCALAR SUBQUERY 2
  SEARCH m USING INDEX messages_by_channel (channel_id=? AND id>?)
```

Participants d'une ligne :

```
SEARCH cm USING INDEX conversation_members_by_conversation (channel_id=?)
SEARCH u USING INTEGER PRIMARY KEY (rowid=?)
USE TEMP B-TREE FOR ORDER BY
```

**(b) Non-lus à la connexion.** Avec la borne de 100 conversations et la dernière activité dans `conversations`, le repli (compteur tenu par participant) est inutile. Le coût vient surtout du compte des conversations jamais lues (plusieurs milliers de messages pour les plus actives).

```
CO-ROUTINE unread
  SEARCH cm USING PRIMARY KEY (user_id=?)
  SEARCH c USING INTEGER PRIMARY KEY (rowid=?)
  SEARCH r USING PRIMARY KEY (user_id=? AND channel_id=?) LEFT-JOIN
  SEARCH m EXISTS USING INDEX messages_by_channel (channel_id=? AND id>?)
  USE TEMP B-TREE FOR ORDER BY
SCAN u
SEARCH m USING INDEX messages_by_channel (channel_id=? AND id>?)
USE TEMP B-TREE FOR GROUP BY
```

Requête d'aujourd'hui pour les canaux (`ReadStateStore::unread_counts`) : elle parcourt tous les messages après le plancher du membre, conversations comprises, et rend 99 314 lignes (les non-lus de toutes les conversations du serveur, filtrées ensuite en Rust) :

```
SCAN m USING INDEX messages_by_channel_date
BLOOM FILTER ON r (user_id=? AND channel_id=?)
SEARCH r USING PRIMARY KEY (user_id=? AND channel_id=?) LEFT-JOIN
CORRELATED SCALAR SUBQUERY 1
  SEARCH mm USING PRIMARY KEY (message_id=? AND user_id=?)
CORRELATED SCALAR SUBQUERY 2
  SEARCH mm USING PRIMARY KEY (message_id=? AND user_id=?)
CORRELATED SCALAR SUBQUERY 3
  SEARCH q USING INTEGER PRIMARY KEY (rowid=?)
```

Même calcul mené par les canaux de la disposition (retenu) :

```
SCAN c USING COVERING INDEX channels_in_layout
SEARCH r USING PRIMARY KEY (user_id=? AND channel_id=?) LEFT-JOIN
SEARCH m USING INDEX messages_by_channel (channel_id=? AND id>?)
USE TEMP B-TREE FOR GROUP BY
CORRELATED SCALAR SUBQUERY 1
  SEARCH mm USING PRIMARY KEY (message_id=? AND user_id=?)
CORRELATED SCALAR SUBQUERY 2
  SEARCH mm USING PRIMARY KEY (message_id=? AND user_id=?)
CORRELATED SCALAR SUBQUERY 3
  SEARCH q USING INTEGER PRIMARY KEY (rowid=?)
```

**(c) Rétention.** Le serveur n'a qu'une connexion, sur un seul fil (`storage/database.rs`) : une lecture d'historique attend la fin du travail en cours. L'exemple reproduit ce fil (une file de travaux) ; une session lit une page de 50 messages (`MESSAGE_COLUMNS` tel quel) d'un canal ou d'une conversation toutes les 5 ms, et chaque lot fait ce que fait `cleanup::store::batch` : une page de candidats (`candidates_sql` avec la portée « conversations »), puis `DELETE FROM messages WHERE id = ?` message par message (cascades et déclencheur FTS compris), épinglés épargnés, une transaction par lot. 199 959 messages partent (41 épinglés restent).

| Variante | Passe | Lots p95 / max | Lectures p50 / p95 / max |
| --- | --- | --- | --- |
| Aujourd'hui : toute la passe dans un seul `Database::call`, lots de 1 000 | 17,0 s | 95,6 / 873 ms | 17 010 ms (la lecture attend toute la passe) |
| Un travail par lot, 1 000 | 17,1 s | 98,8 / 808 ms | 70,1 / 91,6 / 818 ms |
| Seconde connexion (WAL), 1 000 (cas littéral du tableau, pas celui du serveur) | 17,2 s | 107,6 / 1 118 ms | 0,27 / 0,55 / 27,7 ms |
| Repli : un travail par lot, 500, pause 5 ms | 23,8 s | 63,3 / 534 ms | 46,6 / 60,8 / 528 ms |
| **Repli retenu : un travail par lot, 100, pause 5 ms** | **44,1 s** | 26,9 / 190 ms | 8,6 / **26,5** / 190 ms |
| Essai : portée lue dans l'ordre des identifiants, 500 | 18,4 s | 51,8 / 508 ms | 34,7 / 46,5 / 502 ms |
| Essai : portée dans l'ordre des identifiants, 100, sans pause | 21,7 s | 25,9 / 182 ms | 12,7 / 25,5 / 175 ms |

Le maximum vient des premiers lots, sur des pages froides (la copie de la base n'est pas en cache) ; il décroît avec la taille du lot (≈ 0,8 ms par message froid, 0,08 ms chaud). La portée « dans l'ordre des identifiants » (bornes lues une fois, 80 ms, puis parcours par `rowid`) passe deux fois plus vite mais ajoute une requête de 80 ms d'un seul tenant et une seconde forme de `candidates_sql` : non retenue. Plan de la portée retenue (elle trie à chaque lot les vieux messages privés restants ; c'est le coût des lots de 100) :

```
CO-ROUTINE chosen
  SCAN ch
  SEARCH m USING COVERING INDEX messages_by_channel_date (channel_id=? AND created_at<?)
  USE TEMP B-TREE FOR ORDER BY
SCAN c
SEARCH m USING INTEGER PRIMARY KEY (rowid=?)
SEARCH p USING INTEGER PRIMARY KEY (rowid=?) LEFT-JOIN
SEARCH a USING COVERING INDEX sqlite_autoindex_attachments_1 (message_id=?) LEFT-JOIN
USE TEMP B-TREE FOR ORDER BY
```

Aucun index de rétention n'est nécessaire : `messages_by_channel_date` suffit, `0019` n'en ajoute pas. Les tables de messages à part (repli ultime) ne sont pas nécessaires.

**(d) Poids.** Rapport 1,168 sous le seuil de 1,2, sans retirer d'index. Le surcoût (29 o par message privé) vient des lignes par conversation : `channels` 8,7 Mo (≈ 87 o par conversation, les colonnes de réglage du canal y sont écrites en entier), `conversation_members` 5,1 Mo, `read_states` 4,1 Mo, `conversations` 3,7 Mo, `conversation_members_by_conversation` 2,6 Mo, `conversations_by_pair` 1,2 Mo. Répartition de la base complète (`dbstat`) : `messages` 192,3 Mo, `messages_by_channel_date` 35,6, `message_words_data` 34,4, `messages_by_channel` 29,5, `message_words_docsize` 24,1, `messages_by_author` 21,7.

**(e) Disposition.** Sans index, la lecture parcourt les 100 025 lignes de `channels` (`SCAN c`) : 4,4 ms, sous le critère mais 400 fois la lecture sans conversation. L'index partiel coûte une page et ramène la lecture à 0,01 ms ; il sert aussi aux non-lus des canaux (b″). **Retenu dans 0017.**

```
SCAN c USING INDEX channels_in_layout
SEARCH k USING INTEGER PRIMARY KEY (rowid=?) LEFT-JOIN
USE TEMP B-TREE FOR ORDER BY
```

**Schéma et index retenus pour `0017`** (T120 le reprend tel quel) :

```sql
ALTER TABLE channels ADD COLUMN place TEXT NOT NULL DEFAULT 'layout'
    CHECK (place IN ('layout', 'direct', 'group'));

CREATE TABLE conversations (
    channel_id     INTEGER PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('direct', 'group')),
    name           TEXT CHECK (name IS NULL OR length(name) BETWEEN 1 AND 64),
    manager_id     INTEGER REFERENCES users(id),
    created_at     INTEGER NOT NULL,
    last_activity  INTEGER NOT NULL,
    low_user_id    INTEGER REFERENCES users(id),
    high_user_id   INTEGER REFERENCES users(id),
    CHECK ((kind = 'direct') = (low_user_id IS NOT NULL)
       AND (kind = 'direct') = (high_user_id IS NOT NULL)),
    CHECK (low_user_id < high_user_id),
    CHECK (kind = 'group' OR (name IS NULL AND manager_id IS NULL)),
    CHECK (kind = 'direct' OR manager_id IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX conversations_by_pair ON conversations (low_user_id, high_user_id)
    WHERE low_user_id IS NOT NULL;

CREATE TABLE conversation_members (
    user_id                 INTEGER NOT NULL REFERENCES users(id),
    channel_id              INTEGER NOT NULL REFERENCES conversations(channel_id) ON DELETE CASCADE,
    joined_at               INTEGER NOT NULL,
    floor_message_id        INTEGER NOT NULL DEFAULT 0 CHECK (floor_message_id >= 0),
    hidden                  INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    published_read_message_id INTEGER NOT NULL DEFAULT 0
        CHECK (published_read_message_id >= 0),
    PRIMARY KEY (user_id, channel_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX conversation_members_by_conversation ON conversation_members (channel_id);

CREATE INDEX channels_in_layout ON channels (category_id, position) WHERE place = 'layout';
```

Une conversation a sa ligne dans `channels` : `category_id` nul, `name` vide, `kind = 'text'`, `position` 0, `place` `direct` ou `group`. La paire d'un message privé à deux est rangée dans l'ordre (`low_user_id < high_user_id`). `last_activity` vaut `created_at` à la création et l'heure de chaque nouveau message ensuite. Le genre est écrit deux fois (`channels.place`, `conversations.kind`), par la même fonction et dans la même transaction.

**Requête retenue pour la liste** (première page ; les suivantes ajoutent `AND (c.last_activity, c.channel_id) < (?2, ?3)` dans `page`) :

```sql
WITH page AS (
    SELECT c.channel_id, c.kind, c.name, c.last_activity,
           cm.floor_message_id AS floor,
           MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0)) AS seen
    FROM conversation_members cm
    JOIN conversations c ON c.channel_id = cm.channel_id
    LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id
    WHERE cm.user_id = ?1 AND cm.hidden = 0
    ORDER BY c.last_activity DESC, c.channel_id DESC LIMIT 50)
SELECT p.channel_id, p.kind, p.name, p.last_activity, l.id, l.author_id, u.nickname,
       substr(l.body, 1, 120),
       (SELECT COUNT(*) FROM messages m
        WHERE m.channel_id = p.channel_id AND m.id > p.seen AND m.author_id <> ?1)
FROM page p
LEFT JOIN messages l ON l.id = (SELECT MAX(id) FROM messages
                                WHERE channel_id = p.channel_id AND id > p.floor)
LEFT JOIN users u ON u.id = l.author_id
ORDER BY p.last_activity DESC, p.channel_id DESC
```

puis, pour chaque ligne : `SELECT cm.user_id, u.nickname, u.avatar_id FROM conversation_members cm JOIN users u ON u.id = cm.user_id WHERE cm.channel_id = ?1 ORDER BY cm.joined_at, cm.user_id`.

**Requête retenue pour les non-lus des conversations à la connexion** (`?2` = `MAX_UNREAD_CONVERSATIONS` = 100 ; un message privé non lu est toujours personnel : le compte suffit) :

```sql
WITH mine AS (
    SELECT cm.channel_id, c.last_activity,
           MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0)) AS seen
    FROM conversation_members cm
    JOIN conversations c ON c.channel_id = cm.channel_id
    LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id
    WHERE cm.user_id = ?1),
unread AS (
    SELECT channel_id, seen FROM mine
    WHERE EXISTS (SELECT 1 FROM messages m WHERE m.channel_id = mine.channel_id
                  AND m.id > mine.seen AND m.author_id <> ?1)
    ORDER BY last_activity DESC, channel_id DESC LIMIT ?2)
SELECT u.channel_id, COUNT(*) FROM unread u
JOIN messages m ON m.channel_id = u.channel_id AND m.id > u.seen
WHERE m.author_id <> ?1
GROUP BY u.channel_id
```

Le filtre des membres bloqués (0018) s'ajoute aux deux `m.author_id <> ?1`.

**Requête retenue pour les non-lus des canaux** (remplace celle de `ReadStateStore::unread_counts`) : la même, menée par les canaux de la disposition :

```sql
SELECT m.channel_id, COUNT(*),
       SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
           WHERE mm.message_id = m.id AND mm.user_id = ?1)),
       SUM(m.mentions_everyone),
       SUM(NOT m.mentions_everyone AND NOT EXISTS (SELECT 1 FROM message_mentions mm
           WHERE mm.message_id = m.id AND mm.user_id = ?1)
           AND EXISTS (SELECT 1 FROM messages q
           WHERE q.id = m.reply_to AND q.channel_id = m.channel_id
           AND q.author_id = ?1))
FROM channels c
LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = c.id
JOIN messages m ON m.channel_id = c.id
               AND m.id > MAX(?2, COALESCE(r.last_read_message_id, 0))
WHERE c.place = 'layout' AND m.author_id != ?1
GROUP BY m.channel_id ORDER BY m.channel_id
```

**Portée retenue pour la rétention des conversations** (le `{reach}` de `candidates_sql`, inchangé par ailleurs) : `m.channel_id IN (SELECT id FROM channels WHERE place <> 'layout') AND m.created_at < :before`, écrite dans l'exemple sous la forme d'une jointure `JOIN channels ch ON ch.id = m.channel_id WHERE ch.place <> 'layout'` ; lots de 100 messages, un `Database::call` par lot, pause de 5 ms entre deux lots.

**Écarts avec le plan** (à reprendre par T120 et T126) :

- **Non-lus des canaux** : la requête d'aujourd'hui coûte déjà 591 ms sur 1 000 000 de messages de canaux, et 2,5 s une fois les messages privés dans la même table (elle compte aussi toutes les conversations du serveur). Elle est à remplacer, dans T120, par la requête menée par la disposition (1,3 ms). Sans ce changement, la cible de (b) n'est pas tenue à la connexion.
- **Une passe = un travail par lot** : aujourd'hui `apply::run` appelle `store::clean` dans un seul `Database::call` ; la base est tenue pendant toute la passe (17 s pour 200 000 messages). T126 doit rendre la main au fil de la base entre deux lots, avec des lots de 100 et une pause de 5 ms. `RETENTION_BATCH` passe de 1 000 à 100 pour les canaux aussi (même fonction ; à 1 000, un lot dure 76 ms au p50).
- **Non-lus des observateurs dans chaque lot** : `cleanup::store::batch` relit `unread_counts` de chaque membre connecté à chaque lot qui supprime (2,6 s par membre avec la requête d'aujourd'hui ; ≈ 17 ms avec les deux requêtes retenues). T126 ne lit l'état « avant » qu'une fois, au premier lot qui supprime, et la relecture « après » se fait par membre, chacune dans son propre travail.
- **(c) mesurée sur le fil unique du serveur**, pas sur une seconde connexion : le tableau parle d'« une autre connexion », mais la cible de SPEC (« le WebSocket répond ») est celle du fil unique. Sur une seconde connexion, WAL ne bloque jamais la lecture (p95 0,55 ms).
- **Index partiel `channels_in_layout`** retenu alors que (e) tient sans lui (4,4 ms) : une page de plus, et la lecture de la disposition comme les non-lus des canaux redeviennent indépendants du nombre de conversations.
- **Aucun index de rétention dans 0019** : `messages_by_channel_date` suffit.

**T118 — notifications système (19/12/2026, Apple M3 Pro, macOS 27.2.1, `crates/client/examples/notify_probe/`, build `dev`, branche `proto/v1.8`).** Machine libre pendant les mesures (inactivité lue par `ioreg` : 3 578 s avant le premier lancement, 3 689 s après le dernier). Aucun clic ni frappe simulés, aucune boîte du système touchée : la demande d'autorisation est envoyée, sa réponse attendue au plus 60 s, l'état relu par `getNotificationSettingsWithCompletionHandler`. Paquet : `crates/client/examples/notify_probe/bundle.sh` (`NotifyProbe.app`, identifiant `io.github.smbpunt.disvoice.notifyprobe`, signature ad hoc vérifiée par `codesign --verify --strict`). Options demandées : `Alert | Badge` (une seule boîte), aucun son.

| Mesure | Commande | Chiffre | Critère | Atteint |
| --- | --- | --- | --- | --- |
| (a) lancé depuis le terminal, paquet jamais ouvert par LaunchServices | `target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe` | état avant `notDetermined` ; réponse **refusée en 2,1 ms**, erreur `UNErrorDomain 1` « Notifications are not allowed for this application », sans boîte ; état après `notDetermined` | réponse < 5 s, état relu identique | Réponse reçue sans plantage ; pas d'autorisation possible ainsi (voir plus bas) |
| (a) lancé par LaunchServices | `open -W -n --stdout … target/notify_probe/NotifyProbe.app` | état avant `notDetermined` ; le système envoie la demande (journal de `usernoted` : « Sending request for permission », notification système `com.apple.notificationcenter.askpermissions`) ; **sans réponse en 60 s** ; état après `denied` (alertes `enabled`, pastille `enabled`) | réponse < 5 s après le choix | **Non mesuré : sans réponse à la boîte** (T118.5) |
| (a) relancé, demande restée sans réponse | même commande `open …` | état avant `denied` ; réponse refusée en 2,4 ms, `UNErrorDomain 1`, aucune nouvelle boîte ; état après `denied` | état relu identique | Oui (identique) |
| (b) 20 notifications muettes | `target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe` | — | < 1 s au p95, 20 sur 20 | **Non mesuré : autorisation non accordée** (T118.5) |
| (c) hors paquet | `cargo run -p disvoice-client --example notify_probe` | `mainBundle` sans identifiant, « (c) outside a bundle: notifications unavailable », code de sortie 0 | aucun plantage | **Atteint** |
| (d) clic reçu par le délégué | `… notify_probe --click 120` | — | non mesuré par l'agent | Essai T118.6 |

- **(c), contre-épreuve** : la même commande sans le test de l'identifiant (modification jetable, retirée) appelle `currentNotificationCenter` et **le processus est tué** : `NSInternalInconsistencyException`, « bundleProxyForCurrentProcess is nil », levée dans un `dispatch_once` du framework. Le test de `NSBundle.mainBundle.bundleIdentifier` avant tout appel est donc obligatoire.
- **Signature ad hoc** : elle **n'empêche pas** la demande. `usernotificationsd` accepte le client (« Entitlement check success: matching bundle identifiers ») et `usernoted` envoie la demande au système. L'erreur du premier lancement vient de LaunchServices, pas de la signature : `usernoted` ne trouvait pas le paquet (`LSCopyApplicationURLsForBundleIdentifier` → `kLSApplicationNotFoundErr`, « Failed to find or validate client »). Une fois le paquet inscrit (premier `open`), la demande part. Que l'autorisation soit accordée avec la signature ad hoc reste à voir à l'essai T118.5.
- **Demande sans réponse = `denied`** : dès l'envoi de la demande, l'état lu passe à `denied` (alertes et pastille `enabled`, ce qui ne veut rien dire tant que l'état est `denied`). Une nouvelle demande ne rouvre pas de boîte et rend `UNErrorDomain 1` en 2 ms. La demande reste dans le centre de notifications : la réponse de Bastien, plus tard, fera passer l'état à `authorized`.
- **Ménage** : à chaque sortie, `removeAllPendingNotificationRequests` et `removeAllDeliveredNotifications`, puis relecture : 0 notification de l'exemple restante aux trois lancements. La demande d'autorisation, elle, est une notification du système (`askpermissions`) que l'exemple ne peut pas retirer sans y répondre : elle attend Bastien dans le centre de notifications.

**Repli macOS** : aucun choisi par l'agent. Le repli du tableau (« pas de notification sur macOS sans Developer ID ; l'onglet affiche « Indisponible sur ce système. », la pastille et le son restent ») ne se prend que si l'essai T118.5 montre que l'autorisation, une fois accordée à la main, ne permet pas d'afficher une notification avec la signature ad hoc. **À valider par Bastien** à l'essai T118.5.

- **Windows** : `crates/client/examples/notify_probe/windows.rs` écrit d'après les sources de `windows` 0.62.2 : valeur `DisplayName` de `HKCU\Software\Classes\AppUserModelId\Disvoice.NotifyProbe` (`RegSetKeyValueW`, qui crée la clé), `SetCurrentProcessExplicitAppUserModelID`, `ToastNotificationManager::CreateToastNotifierWithId`, état lu par `ToastNotifier::Setting()` (l'équivalent de l'autorisation : `Enabled`, `DisabledForUser`, …), 20 toasts muets (`<audio silent="true"/>`, gabarit `ToastGeneric`) avec le temps de `Show`, gestionnaires `Activated` et `Failed`, puis `History().ClearWithId` et `RegDeleteTreeW` à la fin. Repli `--balloon` : icône `Shell_NotifyIconW` version 4 sur une fenêtre cachée à soi, bulles `NIF_INFO` avec `NIIF_INFO | NIIF_NOSOUND`, clic reçu comme `NIN_BALLOONUSERCLICK`. Vérifié ici par `cargo clippy --offline --target x86_64-pc-windows-msvc --example notify_probe -- -D warnings` sur une copie de l'exemple dans une crate à part (l'exemple n'utilise pas GPUI ; types et signatures, sans édition de liens) : **sans erreur ni avertissement**. Compilé par la CI au prochain push de `proto/v1.8` (demande de fusion en brouillon #5). Rien de mesuré sous Windows : tout passe par T118.7 et T118.8. **Choix entre toast (principal) et bulle (repli) à l'essai T118.7, à valider par Bastien.**

Dépendances réellement nécessaires (dépendances de développement de `disvoice-client` pour l'exemple ; T130 les reportera dans `crates/platform`) :

| Dépendance | Système | Features | Pour |
| --- | --- | --- | --- |
| `objc2-user-notifications` `=0.3.2` (nouvelle) | macOS | sans `default` : `std`, `block2`, `UNNotification`, `UNNotificationContent`, `UNNotificationRequest`, `UNNotificationResponse`, `UNNotificationSettings`, `UNNotificationTrigger`, `UNUserNotificationCenter` | centre de notifications, délégué, contenu, réglages. Les features par défaut tirent `objc2-core-location` : à éviter. Ajoute une ligne au `Cargo.lock` (dépend de `bitflags`, `block2`, `objc2`, `objc2-foundation`, tous déjà là). |
| `block2` `=0.6.2` (déjà dans le `Cargo.lock`, tirée par GPUI et `objc2-*`) | macOS | — | `RcBlock` des rappels de fin |
| `objc2-foundation` `=0.3.2` | macOS | en plus de T116 : `NSArray`, `NSDate`, `NSRunLoop` | liste des notifications livrées ; boucle du fil principal de l'exemple (le client a celle de GPUI : `NSDate` et `NSRunLoop` ne servent qu'à l'exemple) |
| `objc2` `=0.6.5` | macOS | — | `define_class!` du délégué, `msg_send!` |
| `windows` `=0.62.2` (déjà épinglée) | Windows | en plus de T116 : `Data_Xml_Dom`, `Foundation`, `UI_Notifications` | XML du toast, `TypedEventHandler`, toasts. La bulle n'ajoute rien (`Win32_UI_Shell`, `Win32_Graphics_Gdi` pour `RegisterClassW` déjà là). `Win32_Security` évitée : `RegSetKeyValueW` au lieu de `RegCreateKeyExW`. |

Consignes pour T130 :

- **Identifiant du paquet d'abord** : sans `NSBundle.mainBundle.bundleIdentifier`, ne jamais appeler `currentNotificationCenter` (le processus meurt) ; le `Notifier` de `crates/platform` rend « indisponible », comme `cargo run`.
- **Paquet inscrit dans LaunchServices** : le client lancé depuis le terminal par le chemin de son exécutable, paquet jamais ouvert, reçoit `UNErrorDomain 1` sans boîte. Ouvert une fois par le Finder ou `open`, la demande part. À dire dans la doc de lancement sous macOS ; l'onglet traite `UNErrorDomain 1` comme un refus.
- **Une seule demande** : sans réponse, l'état devient `denied` et une seconde demande ne rouvre rien. L'onglet « Notifications » lit l'état à chaque ouverture (`getNotificationSettings`, 0,6 à 16 ms) et, `denied`, affiche le refus et le lien vers les réglages du système (F347). Ne pas redemander à chaque lancement : demander une fois au premier lancement (état `notDetermined`), sinon seulement relire.
- **Fil** : les rappels de fin (`requestAuthorization`, `add`, `getNotificationSettings`, `getDeliveredNotifications`) arrivent sur une file du framework, pas sur le fil principal (journal : fils distincts du fil principal). Ils n'envoient qu'un message (canal) ; aucun travail d'interface dedans. Le délégué affiche s'il est appelé sur le fil principal : à lire à l'essai T118.6, et dans tous les cas faire suivre le clic par un canal vers la boucle de l'interface.
- **Délégué** : classe à soi par `define_class!` (`NSObject`, `UNUserNotificationCenterDelegate`), gardée vivante tant que le centre la référence (`setDelegate` est une référence faible). À poser **avant la fin du lancement** de l'application (avant `run` de GPUI ou dans son premier rappel) pour recevoir un clic qui relance le client. `willPresentNotification` doit rendre `Banner | List` sans `Sound` : sinon rien ne s'affiche client au premier plan (cas du message d'un autre canal pendant que la fenêtre est devant, que la spec veut notifier). `didReceiveNotificationResponse` lit l'identifiant de la demande (y mettre serveur et canal ou conversation) et appelle toujours son `completion_handler`.
- **Muette** : ne pas poser `sound` (nil). `threadIdentifier` regroupe par canal ou conversation ; `subtitle` porte le lieu.
- **Client caché** : la fenêtre cachée ne change rien pour le centre de notifications (le processus vit) ; le clic doit appeler la fonction de réouverture unique de T123 (`cx.activate(true)` puis la fenêtre), puis ouvrir le lieu.
- **Windows** : sans activateur COM inscrit, le clic sur un toast n'atteint `Activated` que **tant que le processus vit** (fenêtre cachée comprise) ; client fermé, le toast resté dans le centre de notifications ne fait rien (« notifications poussées client fermé » est hors périmètre : suffisant). `Activated` est appelé sur un fil de WinRT : le faire suivre par un canal. `CreateToastNotifierWithId` exige l'identifiant inscrit sous `HKCU\Software\Classes\AppUserModelId\<id>` (`DisplayName`, et `IconUri` vers un `.png` ou `.ico` pour l'icône, T118.4) ; le même identifiant doit être posé par `SetCurrentProcessExplicitAppUserModelID` avant la première fenêtre. `CoInitializeEx` est fait par GPUI sur le fil principal (STA) : créer le notificateur depuis ce fil, ou depuis un fil à soi en MTA. Au départ du client, `History().ClearWithId` retire ses toasts.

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

- **T116, fermeture par programme (19/12/2026)** : la mesure (b) envoie `windowShouldClose:` au délégué de la fenêtre, le message que la croix envoie. Ce n'est pas un événement de souris ou de clavier fabriqué : tenu pour conforme à « aucun clic simulé ». Le vrai clic reste à l'essai T116.2.
- **T116, dépendances** : `objc2-app-kit` 0.3.2 et `objc2-service-management` 0.3.2 sont confirmées, sans leurs features par défaut (liste dans les mesures) ; `tray-icon` et `muda` ne sont pas ajoutées ; aucune feature de `windows` en plus pour l'icône.
- **T117, deux corrections reportées dans les tâches** : T120 remplace la requête de `ReadStateStore::unread_counts` par celle qui part des canaux de la disposition (sinon 2,5 s à la connexion) ; T126 passe la rétention à des lots de 100 avec pause, un `Database::call` par lot, et lit les non-lus des membres connectés une fois à la fin au lieu d'une fois par lot. Cela vaut aussi pour la rétention des canaux, qui passe par la même fonction. Aucun index de rétention dans `0019`. L'index partiel `channels_in_layout` est gardé.
- **T118, autorisation non mesurée (19/12/2026)** : personne n'a répondu à la demande du système en 60 s, et l'agent n'y répond pas : les mesures (a) « accordée » et (b) passent aux essais T118.5 et T118.6. La demande a bien été émise avec la signature ad hoc, le repli « pas de notification sans Developer ID » n'est donc pas retenu. T130 construit sur `UNUserNotificationCenter` et sur le toast WinRT, avec la bulle de l'icône en repli sous Windows. L'exemple `NotifyProbe` reste à l'état « refusé » sur la machine de Bastien, avec sa demande en attente dans le centre de notifications ; cela ne touche pas l'identifiant du vrai client.
- **T118, dépendances** : `objc2-user-notifications` 0.3.2 confirmée sans ses features par défaut ; features `Data_Xml_Dom`, `Foundation` et `UI_Notifications` de `windows` en plus.
- **T119 lancée avec l'étape 68** : elle ne dépend de rien et ne croise aucun fichier des prototypes.
- **T119, bornes ajoutées au protocole** : `DirectPeer.messages` va de 1 à 2³²−1 ; une liste trop longue, avec un doublon ou hors de l'ordre donné rend la trame invalide ; `change` d'un `conversation_updated` doit aller avec la forme (groupe ou message privé à deux) ; dans une conversation, `mentions` ne vaut jamais `everyone` et `everyone_mentions` vaut 0, sinon trame invalide.
- **T119, découpage** : `get_config`, `plan_config` et `apply_config` passent dans `ConfigRequest` (`messages/config_requests.rs`), portées par `ClientMessage::Config`, pour que `messages/client.rs` reste sous 400 lignes ; le JSON ne change pas. Les accesseurs de lecture de `client-core/src/state/mod.rs` passent dans `state/lookup.rs` pour la même raison.
- **T121, « Écouter » casque coupé** : le bouton joue aussi casque coupé (F359 : « quels que soient les interrupteurs et le statut » ; c'est un clic explicite). F138 vaut pour les sons des événements.
- **T121, son en cours** : décocher « Sons d'interface », une catégorie ou un son ne coupe plus un son déjà en cours (155 ms au plus) ; couper le casque le coupe toujours.
- **T121, rangement** : la case générale et les interrupteurs vivent dans `CueSwitches` (`AudioPrefs::cues`, `audio.json`), hors des réglages lus par le moteur audio. La règle du casque est `CueKind::heard_with`, appelée par `cue_allowed`, par `CuePlayer::deafen` et pour le son en attente au démarrage de la chaîne.
- **T121 poussée avant T120** : pour lancer T123, qui touche les mêmes fichiers de réglages du client ; T120 est sur le serveur seul.
- **T120, diffusion sans portée en mémoire** : `hub/scope.rs` n'est pas touché. Les participants d'une conversation sont lus en base à chaque événement du chat (`chat/audience.rs`), sur le fil unique de la base, après l'écriture : pas de portée périmée à tenir. Coût : une lecture par clé primaire de plus par événement, canaux compris.
- **T120, règle pour T122, T124 et T126** : `channels.id` est réutilisé après la suppression d'un canal, et le hub garde la politique d'un canal supprimé. Rien d'une conversation ne passe donc par `Scope::Message` ou `Scope::Chat` : toute diffusion du chat, nettoyage et rétention compris, passe par `chat::broadcast` et `chat::broadcast_chat`. Un lieu introuvable ne diffuse à personne.
- **T120, « fichiers anciens »** : le filtre des conversations est posé dès T120 (prévu en T126), parce que c'était une fuite.
- **T120, compteur de messages** : le nombre de messages d'une fiche, de `list_users` et du plan de configuration ne compte que les canaux, pour qu'un compteur qui monte ne trahisse pas une activité privée.
- **T120, réapparition** : une conversation masquée revient à tout message qui y arrive, celui de son auteur compris (F325) ; `PROTOCOL.md` disait « d'un autre participant », corrigé. `conversation_opened` porte déjà le message déclencheur : le client ne compte pas deux fois le `message_created` qui suit.
- **T120, pas de trait pour les conversations** : `SqliteStore` porte les lectures et écritures des conversations en méthodes propres (un trait n'aurait qu'une implémentation).
- **T122, téléchargement commencé** : un téléchargement déjà commencé n'est pas coupé quand un participant est retiré ou part ; le droit est relu à chaque requête, comme pour un canal. `PROTOCOL.md` disait « coupés » : corrigé, et écrit dans ses limites connues.
- **T122, limites connues acceptées** : un accusé peut sortir si un tiers fait quitter le vocal à un Invisible entre la lecture de sa visibilité et l'écriture ; `conversation_updated` n'a pas de numéro de révision (deux changements de deux sessions peuvent arriver dans le désordre) ; les destinataires sont lus juste avant l'envoi.
- **T122, `typing` hors conversation** : tout identifiant qui n'est pas une conversation dont le demandeur est participant répond `not_found`, canal visible compris, pour ne rien dire des canaux réservés. Un `typing` ignoré par la limite de fréquence reçoit `ack` sans lecture en base.
- **T122, 100 groupes** : la limite est comptée pour le créateur, pour chaque invité et pour la cible d'un ajout.
- **T122, activité d'un groupe** : un ajout pousse `last_activity` à l'instant de l'arrivée, pour que la date ne trahisse pas un message d'avant.
- **T123, fenêtre sans trait** : `MainWindow` (`crates/platform/src/window/`) est un type concret, appelé par `crates/client` sur le fil principal ; un trait n'aurait qu'une implémentation. Sous Windows, fenêtre cachée (principal) ou réduite (repli) par la constante `HIDING`, à valider par Bastien (T116.6, T123.6).
- **T123, dépendances** : `crates/platform` gagne `objc2-app-kit` 0.3.2 (features de T116 moins `NSScreen`, plus `NSCell` pour les coches du menu et `NSEvent` pour distinguer clic gauche et clic droit), `objc2-service-management` 0.3.2, `objc2-foundation` 0.3.2 et `raw-window-handle` 0.6.2 (déjà tirée par GPUI). Aucune feature de `windows` en plus.
- **T123, « Quitter » du Dock** : il passe par la fin d'AppKit ; seule la visite est enregistrée, les connexions tombent avec le processus. « Quitter » du menu de l'icône et la commande de l'application quittent le vocal et déconnectent avant de sortir, avec un délai de 3 s si le moteur ne répond pas.
- **T123, Dock avec un partage visible** : non corrigé, il faudrait un second chemin de réouverture ; essai T123.11.
- **T123, premier plan** : le modèle part « en arrière-plan » et l'interface dit l'état réel à l'ouverture ; cacher la fenêtre le dit explicitement.
- **T123 poussée après T122** : les deux tâches de l'étape 71 ont été poussées séparément, pour lancer T124 sans attendre.
- **T124, colonne `conversations.written`** : ajoutée par la migration `0018` ; une conversation à deux déjà écrite reste ouverte à l'écriture malgré « Refuser les messages privés », une conversation restée vide ne le contourne pas.
- **T124, gestionnaire au débannissement** : si le gestionnaire d'un groupe est banni quand un participant est débanni, le plus ancien participant non banni devient gestionnaire ; un gestionnaire débanni ne le redevient pas.
- **T124, `typing` désactivé** : il répond `direct_messages_disabled` ou `groups_disabled`, comme toute autre requête de conversation.
- **T124, coût de `search_members`** : laissé tel quel (recherche par début de pseudo, bornée), non mesuré.
- **T124, limites connues** (écrites dans `PROTOCOL.md`) : un admin bloqué peut déduire le blocage ; les messages envoyés pendant un blocage redeviennent non lus au déblocage.
- **T124 poussée après T125** : les deux tâches de l'étape 72 ont été poussées séparément.
- **T133, compteurs des amis** : pris dans `direct_peers` à la connexion et à `view_refreshed`, puis tenus par les messages créés ou supprimés des conversations à deux déjà listées ; un message d'une conversation hors de la page chargée et un `history_reset` ne les corrigent pas avant la reconnexion (limite connue). Un membre que j'ai bloqué reste listé : la spec n'en dit rien.
- **T133, quitter le champ** : fermer l'onglet, changer de serveur ou fermer les réglages avec une saisie en cours l'envoie, et un refus part alors dans le bandeau. La perte de focus de la fenêtre n'envoie rien. « Quitter » l'application avec une saisie en cours la perd (limite connue).
- **T133, une requête en vol par partie du profil** : un enregistrement fait pendant le vol part à la réponse ; un refus ne remet l'ancienne valeur que si le champ affiche encore la valeur envoyée.
- **T133, ouverture refusée** : `direct_unavailable` et `direct_messages_disabled` ouvrent la fiche, seulement si l'accueil est toujours affiché sans panneau ; toute autre erreur garde son message habituel.
- **T133, « Enregistré ✓ »** : la durée de 2 s vaut aussi pour la photo et pour « Refuser les messages privés », qui partagent le texte.
- **T133, textes hors spec** (à valider par Bastien) : anglais « Friends online », « in voice in {room} », « See all ({n}) », « Saved ✓ », « Remove the picture? », « Remove » ; le bouton « Retirer ma photo » devient « Retirer la photo » (F377).
- **Compte de messages d'une fiche (régression de T120, corrigée le 20/12/2026)** : le compte limité aux canaux lisait chaque message et son canal (51 ms pour 100 000 messages sur la CI Linux, cible 50 ms ; échecs des pushs de T129 et T130). L'index `messages_by_author` de la migration `0013` couvre maintenant `(author_id, channel_id)` et la requête compte par l'index seul. Mesuré par l'agent sur 100 000 messages : médiane d'environ 21 ms avant, 5,8 ms après. Le seuil du test n'a pas bougé.
- **T132, fenêtre** : « Photo du serveur » est une fenêtre modale, pas un panneau.
- **T132, copie sur disque** : un fichier par serveur dans `server-photos/`, nommé par le SHA-256 de l'adresse, l'adresse en première ligne ; un fichier abîmé, temporaire ou d'un serveur retiré est effacé au lancement. Un serveur qui désactive sa photo fait effacer la copie.
- **T132, téléchargement** : par `GET /avatars/<id>` comme une photo de profil, hors du budget de F300.
- **T132, un envoi ou un retrait à la fois** : tant qu'il est en cours, même fenêtre fermée, « Choisir » et « Retirer » sont grisés.
- **T132, aperçu de purge** : un épinglage ou un désépinglage reçu le périme ; un désépinglage dans une conversation que l'admin ne voit pas ne le périme pas (le serveur ne recompte pas à l'application) : limite connue.
- **T132, textes hors spec** (à valider par Bastien) : « Messages privés de plus de » / « jours » (365 par défaut), « {n} conversations · {n} messages · {n} fichiers · poids (déjà comptés dans les fichiers) », « aucune », « Les photos sont masquées sur cet appareil. », « La photo du serveur est désactivée sur ce serveur. », « Ce serveur n'a pas de photo. », « Seul un admin change la photo du serveur. », « Photo du serveur non enregistrée : {raison} », bouton « Fermer ».
- **T132 lancée avec T130** : pour gagner du temps ; les conflits (menu du serveur, modèle, accueil) ont été résolus par l'agent de T132 après le push de T130.
- **T130, dépendances** : `crates/platform` gagne `block2` 0.6.2 et `objc2-user-notifications` 0.3.2 (macOS), et les features `Data_Xml_Dom` et `UI_Notifications` de `windows` 0.62.2.
- **T130, Windows** : toast (principal) et bulle de l'icône (repli) derrière la constante `DELIVERY`, à valider par Bastien (T130.2, T130.3) ; identifiant d'application `Disvoice.Client` inscrit sous HKCU.
- **T130, `@tous` décoché** : seule la notification s'arrête ; le son « Mention » garde son déclencheur (F358).
- **T130, menu des niveaux** : trois niveaux explicites, sans « hériter » (F342 ne le demande pas) ; un lieu réglé une fois ne suit plus son serveur. À valider par Bastien.
- **T130, conversation et serveur sur « Rien »** : une conversation vaut « Rien » dès que son serveur résout à « Rien », même par le niveau par défaut. À valider par Bastien.
- **T130, niveaux et identifiants repris** : les niveaux sont rangés à part pour les canaux et les conversations ; ceux des canaux disparus sont retirés à chaque disposition reçue, celui d'une conversation à sa fermeture seulement.
- **T130, lieu affiché** : la page de réglages couvre le fil : un message reçu derrière elle est notifié et reste non lu ; les autres panneaux (cartes sur un voile) ne le couvrent pas.
- **T130, limites connues** : une conversation hors de la page chargée (au-delà des 50 premières, ou avant la première page) ne donne ni notification ni son, seulement son non-lu ; la règle « auteur bloqué » existe dans `decide` et dans `ServerState::counts`, cohérentes.
- **T130, textes hors spec** (à valider par Bastien) : « Autorisées par le système. », « Pas encore autorisées par le système. », « Réglages des notifications non enregistrés ».
- **T130, lancement macOS** : les notifications demandent le paquet `.app` (identifiant de paquet) ; hors paquet, l'onglet dit « Indisponible ».
- **T131, `chat edit` et `chat delete`** : la ligne de commande peut modifier ou supprimer un message privé de son auteur par son identifiant ; rien n'en est lu ni affiché, et le protocole ne porte que `message_id`. Gardé tel quel, écrit dans les limites du `README.md`.
- **T131, tests de groupes** : bob s'inscrit avant carl dans `tests/groups.rs` et `tests/direct_switches.rs` ; l'ordre des comptes fixe le nom du groupe, et la CI Linux a vu « carl, bob » une fois (push de T129).
- **T129, état d'une conversation** : il vient toujours de la dernière réponse ou page du serveur, jamais gardé contre elle ; une page antérieure à un bannissement peut le dire « ouvert » un instant, et le serveur refuse alors l'envoi. Participants, nom et gestionnaire restent protégés d'une page tardive (T127).
- **T129, banni et bloqué à la fois** : la saisie dit « Vous ne pouvez plus écrire à {pseudo}. », sans « Débloquer », qui reste dans la fiche.
- **T129, saisie remplacée** : restent possibles copier, supprimer son message, retirer sa réaction, désépingler ; le reste est retiré du menu et refusé par le modèle.
- **T129, onglet Profil quand les messages privés sont désactivés** : la case et la liste des bloqués restent, le serveur les servant encore.
- **T129, envoi refusé après un changement de lieu** : le texte retourne dans le brouillon de son lieu, jamais dans la saisie d'un autre.
- **T129, limites connues** : un blocage ou un refus changé depuis un autre poste, les non-lus rendus par un déblocage et les non-lus annoncés au-delà de la première page après une réactivation ne se voient qu'à la reconnexion (aucun événement du protocole).
- **T129, textes hors spec** (à valider par Bastien) : « Aucun membre bloqué. » ; `conversation_read_only`, `direct_messages_disabled` et `groups_disabled` gardent le texte générique « Requête refusée par le serveur ».
- **T128, photo dans `settings`** : colonnes `photo`, `photo_id`, `photo_size`, sans table à part ni `REFERENCES` (comme `users.avatar`) ; un déclencheur tient le compte des références du blob.
- **T128, quota au remplacement** : l'ancienne photo compte encore pendant l'envoi de la nouvelle, comme pour une photo de profil ; au plafond, il faut retirer avant de remplacer.
- **T128, migration `0020`** : `uploads` est reconstruite et vidée ; les envois en cours à la mise à jour sont perdus, leurs contenus ramassés au démarrage.
- **T128, deux diffusions concurrentes** de la photo ne sont pas ordonnées (pas de numéro de révision) ; chaque diffusion relit la photo affichée en base.
- **T128, provisioning** : les réglages à deux états sont déplacés dans `provisioning/apply/features.rs` pour tenir les 50 lignes par fonction.
- **T127, nom à 12 participants** : le test de la fiche est fait à 2, 3 et 10, un groupe comptant 10 participants au plus.
- **T127, « et 1 autre »** : singulier quand une seule personne reste, la spec ne donnant que « et {n} autres ».
- **T127, textes hors spec** (à valider par Bastien) : « Nouvelle conversation », « Ajouter au groupe », « Rechercher un membre », « Aucun membre trouvé. », « Recherche… », « Personne d'autre n'est en ligne : cherchez un pseudo. », « Écrire », « Créer le groupe », « Ajouter », « Retirer », « Renommer », « Nom du groupe », « Sans nom », « Le nom tient sur une ligne, sans caractère spécial. », « Quitter le groupe », « Quitter », « Action réservée à la personne qui gère le groupe. » (refus `forbidden` d'une action de groupe).
- **T127, nom retiré** : aucune ligne discrète quand le nom d'un groupe est retiré, la spec ne donnant pas ce texte.
- **T127, lignes discrètes** : elles gardent le pseudo du moment où elles arrivent, même après un renommage (F333 ne les cite pas).
- **T127, ordre des participants** : arrivés au même instant à la création, ils sont rangés par identifiant par le serveur ; le nom affiché suit cet ordre.
- **T127, cochés hors liste** : un membre coché qui n'est plus dans la liste affichée passe en tête, pour rester visible et décochable.
- **T127, mise à jour puis page tardive** : une conversation qui a reçu un `conversation_updated` dans la session garde participants, nom, gestionnaire et état connus face à une page lue ensuite ; le protocole n'a pas de numéro de révision.
- **T127, « écrit… » dans le modèle** : gardé dans le modèle et non dans l'état, parce qu'il dépend de l'horloge. L'écran est rafraîchi toutes les 500 ms tant que quelqu'un écrit.
- **T127, photos du choix des membres** : celles des résultats hors ligne ne sont pas demandées, leurs initiales s'affichent.
- **T126, purge longue** : la passe tourne dans la session de l'admin qui la demande ; sur une très grosse purge (≈ 6 s pour 20 000 messages), sa boîte d'envoi n'est plus vidée et il peut être déconnecté avant `cleanup_applied`, la purge allant au bout. La sortir de la session demanderait un message d'échec différé, donc un changement de protocole : non fait, limite connue.
- **T126, rien n'est diffusé pendant la désactivation** : la rétention continue quand les messages privés (ou les groupes) sont désactivés, mais `chat/audience.rs` ne rend alors personne ; les clients retrouvent l'état à la réactivation ou à la reconnexion.
- **T126, non-lus des canaux** : la comparaison avant/après est retirée ; à la fin d'une passe, toute session connectée qui lit un canal touché reçoit `view_refreshed`. Vaut aussi pour la rétention des canaux, désormais par lots de 100 avec pause.
- **T126, `history_reset` dans un groupe** : envoyé aux seuls participants dont le plancher d'arrivée admet le message le plus récent retiré.
- **T126, limites connues** : `direct_peers` et les non-lus de conversation ne sont pas rafraîchis après une rétention (pas de `view_refreshed` aux participants), ils le sont à la reconnexion ; l'aperçu `plan_cleanup` lit tous les candidats en un seul travail ; `direct_storage` parcourt l'index des messages à chaque `fetch_storage` (52 ms pour un million, mesure de la relecture).
- **T126, `Effects`** : déplacé de `provisioning/apply.rs` vers `provisioning/effects.rs` pour tenir les 400 lignes.
- **T125, pages demandées d'office** : tant qu'une conversation non lue annoncée par `welcome` manque à la liste, le client demande la page suivante de lui-même ; il s'arrête à la dernière page.
- **T125, groupes laissés de côté** : un groupe reçu est gardé dans l'état mais ni affiché ni compté dans les non-lus, jusqu'à T127.
- **T125, participant hors ligne** : affiché comme un Invisible, le client ne sachant pas les distinguer.
- **T125, bande de chiffres de l'accueil** : un message privé non lu compte dans « messages non lus » et « messages privés », pas dans « mentions de votre nom », sauf s'il porte une vraie mention.
- **T125, `@tous` dans une conversation** : écarté à l'entrée de l'état (`ServerState::admit`) pour tout message hors des canaux : ni mis en évidence ni compté.
- **T125, extrait après une suppression** : l'extrait d'une ligne ne change que si le message précédent est connu ; sinon l'ancien reste jusqu'au message ou à la page suivante.
- **T125, réponse lue en retard** : une réponse du serveur lue après un événement plus récent ne défait rien (non-lu reçu en direct gardé, conversation masquée entre-temps non ramenée par une page).

## V1.8 — passe de fixes (20/12/2026)

Choix pris par l'orchestrateur et les devs, à valider par Bastien.

- **T135, protocole** : la version reste 9 ; l'état `refused` d'une conversation s'ajoute sans changer de version (aucune compatibilité à garder). Un client `0.8.0-beta.1` n'est pas refusé à la connexion.
- **T135, groupe vide** : les invités comptent dans les 10 participants, et le groupe dans leurs 100 groupes, avant même de le voir. Un groupe vide que son créateur quitte est supprimé ; il ne change jamais de gestionnaire, même si son créateur est banni. Un invité retiré d'un groupe vide n'en apprend rien.
- **T135, invité qui bloque le créateur avant le premier message** : il ne voit le groupe qu'au message suivant d'un autre participant (règle F337).
- **T135, refus des messages privés** : les groupes déjà partagés restent actifs (comme pour un blocage, F337) ; celui qui refuse peut toujours écrire, et l'autre ne peut pas répondre. L'état montré suit le rôle au moment de l'envoi : un changement de rôle ne le met pas à jour avant la reconnexion ou la réouverture (limite écrite dans `PROTOCOL.md`).
- **T137, source de « je parle »** : l'écho du serveur, comme l'anneau du salon, plutôt que la détection locale : l'icône et l'anneau vont du même pas.
- **T138, lecture du mode sous Windows** : état WNF `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED` par `NtQueryWnfStateData`, API non documentée : `SHQueryUserNotificationState` ne voit pas Focus assist, et aucune API publique ne suit ce mode. La fonction est cherchée à l'exécution : absente, la case est grisée. Un échec de lecture vaut « inactif ».
- **T138, macOS** : la case est grisée (« Indisponible sur ce système. ») : l'état de « Concentration » demande un entitlement et l'accord de l'utilisateur.
- **T138, délai** : le mode est relu toutes les 2 s ; un son peut encore jouer jusqu'à 2 s après son activation.
- **T138, case** : cochée par défaut, dans l'onglet « Notifications ».
- **T136, emplacement d'origine** : les boutons étaient en bas de la colonne de droite, pas en bas du fil ; ils en sont retirés.
- **T136, hors ligne** : les actions de l'en-tête, « Quitter le groupe » compris, sont masquées quand le serveur est hors ligne, comme avant.
- **T136, textes hors spec** : « Retirer du groupe », « Retirer {pseudo} du groupe ? », bulle « Renommer » du crayon.

