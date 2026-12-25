# Disvoice V1.12 — Plan d'implémentation

Partie V1.12 de [PLAN.md](../PLAN.md). Toutes les tâches sont faites : [historique.md](historique.md).

## V1.12

« Partage d'écran et vidéo » : lanceur de partage, vue de son propre partage, mosaïque, webcam, menus déroulants. Exigences F448 à F489 de [v1.12/exigences.md](exigences.md) ; F65, F76, F90, F117, F118, F120 à F125, F129, F136, F154, F181, F185, F262 et F357 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.12/spec.md`, qui fait foi. Choix techniques et choix de cadrage, revus par Bastien le 24/12/2026 : [v1.12/decisions.md](decisions.md). Protocole 12, décrit ci-dessous et écrit dans [PROTOCOL.md](../PROTOCOL.md) par T166. Version visée à la fin : `0.12.0-beta.1` (la V1.11 n'existe pas).

Le premier jet a été comparé au code et à la documentation le 24/12/2026 : ce qui a changé et pourquoi est dans [v1.12/decisions.md](decisions.md). F487, F488, T184 et T186 viennent de là, F489 et T187 des réponses de Bastien ; les numéros de départ n'ont pas bougé, donc l'ordre des tâches est celui du tableau, pas celui des numéros.

F474 (le serveur ne croit pas le client) et F486 (rien ne part sans accord) sont exigées avec leurs tests : les tâches qui les portent ne sont finies que s'ils existent tous et passent.

**Consigne de Bastien (24/12/2026)** : un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.12/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. Aucune maquette à valider. Une mesure de consommation dépassée se note, sans rien bloquer.

### Architecture V1.12

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port. Une dépendance pour les caméras de macOS (`objc2-av-foundation`), et `socket2` seulement si T164 le demande. Le serveur ne décode toujours rien.

- **Ce qui existe déjà, et ce qui piège** : relevé et analyse du 24/12/2026 dans [v1.12/decisions.md](decisions.md).
- **Protocole** (`crates/protocol`) : `types/video.rs` (définitions, limites, vues, rôles de piste) et `messages/video.rs` (les deux sous-enums de la version) ; `types/share.rs` garde droits et sources ; `h264.rs` reçoit le lecteur de SPS, pur, aujourd'hui dans `platform/share/windows/h264/sps.rs`.
- **Serveur, règles** : `voice/shares.rs` garde les partages ; `voice/webcams.rs` (nouveau, pur) les webcams et leur nombre ; `voice/views.rs` (nouveau, pur) la liste des vues de chacun, les versions voulues et les spectateurs d'un partage. `Shares::watching` disparaît.
- **Serveur, relais** (`voice/screen/`) : `Fanout` raisonne par flux (personne, genre, version) au lieu de par partageur ; image clé, trou et plafond sont propres à chaque flux. `limits.rs` (nouveau, pur) juge taille, rythme et débit ; `fit.rs` (nouveau, pur) choisit ce qui baisse pour un spectateur trop lent. `peer.rs` tient les pistes par rôle.
- **Serveur, droits et réglages** : `rights/video.rs` (nouveau) ; migration `0024` (colonnes de `settings`, colonne `webcam` des canaux) ; chemin de la configuration sur le modèle de l'atténuation ; `voice/video_requests.rs` (nouveau). `hub/scope.rs` gagne « une personne et les admins ». Une seule fonction arrête toutes les vidéos de quelqu'un, partage et webcam.
- **Système** (`crates/platform`) : `share/` garde le sélecteur du système sous macOS, qui doit pouvoir se rouvrir pendant un partage, et rend les vignettes sous Windows, avec des clés de source stables ; `window/` dit si une fenêtre est visible (macOS) ; `camera/` (nouveau, `macos/`, `windows/`, `unavailable`) liste et ouvre les caméras.
- **Client, session** (`client-core/voice/screen_transport`) : pistes par rôle, emplacements de réception, une file par vidéo reçue.
- **Client, envoi** (`client-core/media`) : `sender/hub.rs` (nouveau), le distributeur : une source remplaçable, une horloge commune, la dernière image gardée, vers l'aperçu et une ou deux versions encodées ; `sender/light.rs` réduit l'image, `pacing/split.rs` (nouveau, pur) partage le débit montant ; `preview.rs` (nouveau) publie l'image captée, pour le lanceur et pour mon propre partage.
- **Client, réception** : un décodeur et un fil par vidéo, ouverts hors de la boucle du client ; la socket vidéo se lit par lots ; `audio/shares.rs` (nouveau) tient les 3 voies de son.
- **Client, modèle** (`client-core/app`) : `model/launcher.rs`, `model/webcam.rs`, `model/mosaic.rs`, `model/video_admin.rs` (nouveaux) ; `app/video_plan.rs` (nouveau, pur) : la seule règle qui dit, pour chaque vidéo, pleine, légère ou coupée, et si elle s'entend. Le modèle en tire `set_video_views` et le plan audio. Chaque action de l'interface nomme sa vidéo (personne, genre). La taille affichée remonte par une intention de dessin (`reports_drawing`), seulement quand un seuil est franchi.
- **Client, interface** (`crates/client`) : `views/viewer.rs` reste la seule couche qui peint des vidéos, à plusieurs rectangles, chacun avec sa zone visible ; `views/select.rs` (menu déroulant), `views/launcher.rs` et `views/launcher/`, `views/mosaic.rs`, `views/webcam.rs`, `views/bubble.rs`, `views/admin_video.rs` ; `share_picker.rs` disparaît.
- **Traduction** : `i18n/video.rs` (nouveau), et les catalogues existants (`share`, `cues`, `admin`).

### Protocole 12

- **Types** : `VideoDefinition` = `p480` | `p720` | `p1080` | `p1440` ; `FrameRate` = 30 | 60 ; `WebcamBitrate` (500 à 6 000 kbit/s) ; `WebcamsPerChannel` (1 à 16) ; `VideoKind` = `share` | `webcam` ; `VideoVersion` = `full` | `light` ; `VideoSlot` (0 à 18 : 0 à 2 avec son, pour les partages ; 3 à 18 sans son, pour les webcams).
- **`VideoLimits`** : `{ share_definition, share_frame_rate, share_bitrate, webcam_definition, webcam_bitrate, webcams_per_channel }`. Il remplace `share_max_bitrate` dans `ServerSnapshot`.
- **`TrackRole`** : `share_full`, `share_light`, `share_audio`, `webcam_full`, `webcam_light`, `view { slot }`, `view_audio { slot }`. `sdp_offer` de la session `screen` porte `tracks: [{ mid, role }]`, une entrée par ligne active.
- **`VideoView`** : `{ slot, mark, user_id, kind, version: "full" | "light" | "paused", audio: "on" | "off" }`. `audio: "on"` n'est accepté que pour un partage non coupé. `mark` (0 à 255) change chaque fois que l'emplacement change de vidéo ; le serveur l'écrit sur les images et les sons relayés (extension d'en-tête RTP), et le client jette ce qui n'a pas le bon.
- **Instantané** : `video_limits`, `webcams: [{ user_id, channel_id }]` ; `ChannelKind` vocal gagne `webcam: SharePolicy` (avec T172, qui l'écrit en base : avant, la valeur serait acceptée puis perdue).
- **Client → serveur**, sous `ClientMessage::Video(VideoRequest)` :
  - `update_share { source, audio }` : mon partage change de source ; ne touche ni aux vues ni à la place parmi les 3 ;
  - `start_webcam` ; `stop_webcam { user_id }` (la mienne, ou celle d'un autre pour un admin) ;
  - `set_video_views { views }` : la liste complète, 19 au plus ; vide, on ne regarde plus rien. Elle remplace `watch_share` et `unwatch_share`, retirés ;
  - `set_channel_webcam { channel_id, policy }` (avec T172), `set_video_limits { limits }` (admin).
- **Serveur → client**, sous `ServerMessage::Video(VideoEvent)` :
  - `share_updated { share }`, `webcam_started { user_id, channel_id }`, `webcam_stopped { user_id, channel_id, reason: ShareStopReason }`, à ceux qui voient le canal ;
  - `video_versions_wanted { kind, versions }`, à celui qui envoie seulement ; une liste vide arrête aussi le son ;
  - `video_views_served { views }`, à un spectateur dont le serveur baisse ou remonte les vidéos (F487) : version réellement servie par emplacement ;
  - `share_watchers { user_id, watchers }`, au partageur et aux admins qui voient le canal ; envoyé aussi à un admin qui se connecte ou vient d'être nommé ;
  - `video_limits_changed { limits }`, à tous ; remplace `share_bitrate_changed`.
- **Refus** : `forbidden` (droit), `webcam_limit_reached` (nouveau code), `invalid_state` (hors vocal, vidéo déjà allumée, vue sur moi-même, emplacement ou vidéo en double, son sur une webcam, partage sur un emplacement de webcam ou l'inverse), `not_found` (`update_share` ou `stop_webcam` sans vidéo). Une liste de vues refusée ne change rien. Une vue sur une vidéo absente du canal est ignorée sans refus. Une vue sur un emplacement pas encore négocié est acceptée et servie dès que sa piste s'ouvre.
- **Règles d'usage** : une seule `set_video_views` en vol ; renvoyée quand la session `screen` se rouvre et à chaque vidéo qui démarre ou s'arrête ; un numéro de vue neuf à chaque changement de vidéo sur un emplacement.

### Prototypes et replis

Code jetable, branche `proto/v1.12`, jamais fusionnée ; seules les mesures entrent dans [v1.12/decisions.md](decisions.md). Le générateur de charge à plusieurs pistes de T164 est repris par T182. Les parties à faire à la main ne bloquent aucune tâche (règle du 29/11/2026) : le code part sur le choix principal, et l'essai est rangé dans `essais.md`.

Les seuils sans renvoi à une exigence sont des propositions : un dépassement se note et se discute, sauf pour la voix.

**T164 — relais du serveur.** Niveau : dev senior. Automatique, faux flux, sans fenêtre. Sur ce Mac et dans un conteneur Linux (le serveur livré tourne sous Linux ; une vraie carte réseau reste à essayer).

| | Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- | --- |
| (a) Charge | 16 webcams à 1,5 Mbit/s, chacun reçoit les 15 autres, plus un spectateur qui en voit 16 ; puis 3 partages à 6 Mbit/s en plus ; 50 clients audio en même temps ; images clés demandées toutes ensemble. Processeur, mémoire, délai de la voix, pertes, envois refusés par la socket. | Voix : 0 perte, moins de 5 ms au p95, aucun envoi refusé. Tâche `screen` sous 70 % d'un cœur. Débit : noté. | Dans l'ordre : tampons agrandis, envois lissés, tâche `screen` répartie par spectateur (par canal n'aide pas : tout le monde est dans le même). Si la voix souffre encore : s'arrêter et demander. |
| (b) Pistes | Offre à 27 lignes `m=`, pistes ajoutées par groupe, 100 changements de version, 100 changements de source sur un même emplacement, avec 100 ms de gigue, puis chez un spectateur bridé avec `enable_bwe` et des renvois ; images et sons marqués. | SDP sous 48 Kio et message sous 64 Kio ; aucune renégociation ; première image en moins de 500 ms au p95 ; aucune image de l'ancienne source montrée après l'échange. | Limite du SDP relevée ; sans marque possible, un emplacement n'est repris qu'après 5 secondes. |
| (c) Débit montant | Lien limité à 3, 6 puis 12 Mbit/s ; version légère seule 30 s, puis pleine, avec `set_bitrate`. | Plein débit en moins de 3 s, sans perte durable. | Montée par paliers. |
| (d) Spectateur lent | Un spectateur bridé à 5 Mbit/s parmi 15 ; `enable_bwe` et `set_bitrate(minimum, désiré)` côté serveur, lien baissé puis remonté ; estimation de départ à choisir. | Les autres : pas plus d'une image clé de plus toutes les 2 s. Estimation stable en 5 s, à la baisse comme à la remontée. | Règle fixe d'après les pertes, sans estimation. |

**T165 — système et affichage.** Niveau : dev senior. Deux parties, rendues séparément.

*Automatique, sur ce Mac, machine libre pour l'affichage :*

| | Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- | --- |
| (a) Affichage | 3 partages en 1080p et 15 webcams en 720p décodés et affichés 10 minutes par la vraie couche vidéo, puis en version légère. Processeur, mémoire, images perdues, temps du fil de l'interface. | Mémoire stable ; fil de l'interface sous 8 ms au p95. | Copie faite hors de ce fil ; webcams en version légère au-delà d'un nombre mesuré ; affichage à 15 images par seconde. |
| (b) Encodeurs | 4 encodages en même temps (partage 1440p60 et 540p15, webcam 1080p30 et 360p15), 5 minutes ; réduction de l'image par le processeur. | Les 4 tiennent leur rythme ; réduction sous 5 ms. | Version légère encodée par le processeur. |
| (c) Source immobile et bascule | Une source qui ne donne qu'une image, puis un spectateur ; deux captures ouvertes pendant un changement de source. | Première image en moins de 500 ms ; trou de moins de 500 ms à la bascule. | Encodeurs gardés au repos. |
| (d) Fil audio | 3 sons de partage et 16 voix mélangés. | Un pas sous 5 ms au p99. | Sons de partage décodés dans un autre fil. |

*À la main, par Bastien, un petit programme par essai, sans bloquer les tâches :*

| | Ce qu'on regarde | Attendu | Si ce n'est pas le cas |
| --- | --- | --- | --- |
| (e) Sélecteur de macOS | Depuis le `.app` signé : aperçu après le choix, sélecteur rouvert pendant un partage, puis annulé. | Aucune demande d'« Enregistrement de l'écran » ; l'ancien partage continue. | S'arrêter et demander : la décision de Bastien repose dessus. |
| (f) Décodage et affichage sous Windows | Les flux de (a) et les 4 encodages de (b). | Processeur sous 50 %, aucune image perdue en version légère. | Décodage par la carte graphique, puis webcams toujours légères. |
| (g) Plein écran | Mac et PC à deux écrans : ouverture, retour à Disvoice sans quitter, puis Disvoice recouvert par une autre application, bouton du système, changement d'écran ; essais T87.6 à T87.8 refaits. | Fenêtre cachée ou visible reconnue en moins de 500 ms. | macOS : ordre d'activation des fenêtres. Windows : s'arrêter et demander. |
| (h) Caméras | macOS : première image, voyant éteint à la fermeture. Windows : de même. | Image en moins de 2 s. | S'arrêter et demander. |

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 93 | T164 — prototype : relais | T165 — prototype : système et affichage |
| 94 | T166 — protocole 12 | T167 — client : menu déroulant |
| 95 | T168 — serveur : vues, versions, contrôle des images | T169 — système : sources et vignettes |
| 96 | T170 — serveur : webcams et spectateurs | T171 — client : session et envoi du partage |
| 97 | T172 — serveur : limites et configuration | T173 — client : réception de plusieurs vidéos |
| 98 | T184 — serveur : spectateur trop lent | T186 — client : envoi de la webcam |
| 99 | T174 — système : caméras | T175 — client : mosaïque |
| 100 | T176 — client : lanceur | T177 — client : fenêtres et plein écran |
| 101 | T178 — client : pendant le partage | T179 — client : webcams dans l'appel |
| 102 | T180 — client : réglages d'admin | T187 — client : pas de veille |
| 103 | T181 — client : menus déroulants ailleurs | T182 — outils, charge et documentation |
| 104 | T183 — recette V1.12 et version `0.12.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.12/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Une tâche en deux livraisons (a, b) donne deux fusions, chacune avec sa CI verte. T183 va à un dev senior, l'orchestrateur vérifiant la recette. Croisements connus :

- Étape 94 : catalogues `i18n/` seulement. T167 ne touche ni `share_picker.rs`, supprimé par T176, ni les écrans d'admin, laissés à T181.
- Étape 95 : T168 déplace le lecteur de SPS hors de `platform/share/windows/h264/` ; T169 ne touche pas à ce dossier.
- Étape 97 : T172 ajoute `webcam` à `ChannelKind`, donc retouche les endroits de `client-core` qui le construisent ; T173 n'y va pas.
- Étape 98 : `video_views_served` ajoute un `match` dans `client-core`, seul fichier du client touché par T184.
- Étape 100 : `views/call_bar.rs` à T176, `views/viewer.rs` et `app/viewer_window.rs` à T177. L'aperçu du lanceur passe par la table de rectangles écrite par T175.
- Étape 101 : `views/viewer.rs`, `views/mosaic.rs` et `app/model/webcam.rs` : T178 a l'envoi, T179 l'affichage. T179 fusionne en second.
- Étape 102 : T187 ne touche ni aux écrans d'administration ni au modèle de T180.
- Étape 103 : T182 ne touche pas à `crates/client`.

**Niveaux** : T166, T168, T170 à T176, T184 et T186 sont **sensibles** (protocole, serveur, droits, base, son ; T174 à T176 et T186 parce qu'elles portent F486 ou la règle qui décide de ce qui s'entend). T167, T169, T177 à T180, T182 et T187 sont **normales** ; pour T177, l'orchestrateur lit en plus le diff de `video_plan`. T181 est **simple**.

**Windows** ne se compile pas sur ce Mac : T169, T174 et T187 passent par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** (relevé des décisions) : chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

T164 et T165 (prototypes) sont faites : [v1.12/historique.md](historique.md).

Toutes les tâches sont faites : [historique.md](../historique.md).

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](../v1.2/plan.md) à [v1.10/plan.md](../v1.10/plan.md)), avec `docs/v1.12/spec.md` comme périmètre. S'ajoutent :

- Une image, un son ou un message qui part avant « Partager » ; une caméra encore ouverte après la fin de son usage ; une caméra ouverte pour faire une vignette ou sans clic sur elle.
- Une limite tenue par le client seul ; une taille d'image crue sur parole ; un lecteur de SPS qui panique ou lit hors bornes ; un second lecteur de SPS.
- Le serveur qui décode, réduit ou réencode une image ; du simulcast RTP ; une seconde session ou un port de plus.
- La liste des spectateurs envoyée à un autre que le partageur ou un admin, ou filtrée par le client.
- Un second endroit qui décide de ce qui est reçu, coupé ou entendu, hors de `video_plan` côté client et de `fit.rs` côté serveur ; une voix coupée par la règle du plein écran.
- Une vidéo peinte hors de la couche de `views/viewer.rs` ; l'image brute d'une caméra donnée à gpui (il s'arrête si le format n'est pas le sien).
- Un spectateur lent qui dégrade les autres ; une baisse de qualité que l'interface ne dit pas.
- Une version encodée que personne ne reçoit ; un décodeur gardé pour une vidéo fermée.
- Une renégociation pour changer de version, de source ou de qualité.
- Une webcam qui se rallume seule ; une image retournée en miroir avant l'envoi.
- Un appel qui demande « Enregistrement de l'écran » sous macOS (liste ou capture sans le sélecteur du système).
- Un historique des sources, en mémoire ou sur le disque ; un titre de fenêtre dans un journal ou un message.
- Une allocation ou un verrou bloquant dans le callback audio ; un second endroit qui décide si un son est joué (hors `cue_allowed`).
- Un champ, une migration ou un chemin gardé pour un ancien client ; une dépendance qui n'est pas dans les décisions.
- Hors périmètre : flou et image de fond, sons du partage choisis par application, débit choisi par un membre, limite de spectateurs, partage privé, P2P, webcam en message privé.
