# Disvoice V1.12 — Décisions et mesures

Partie V1.12 de [DECISIONS.md](../DECISIONS.md).

## V1.12 — relevé du code (24/12/2026)

Lecture seule, par la session principale, puis relu et complété par quatre sous-agents (serveur et protocole, système, moteur du client, interface). Aucun build ni test lancé. Le relevé d'origine est exact ; la section suivante dit ce qu'il ne voyait pas.

- **Session `screen`** : une seconde session str0m par participant, au plus 4 lignes `m=`, une par genre et par sens (`server/voice/sdp.rs`, `MAX_TRACKS` de `voice/screen/peer.rs`, `client-core/voice/screen_transport/tracks.rs`). Toutes les offres viennent du client. Un partage part donc en une seule version, et un spectateur n'en reçoit qu'un.
- **Serveur** : `voice/shares.rs` (règles pures, `watching` : un spectateur → un partageur), `voice/screen/relay.rs` (`Fanout` : qui reçoit quelle trame, images clés), `budget.rs` (plafond par partage, son compté), une tâche Tokio à part de la voix. Le partageur envoie même quand personne ne regarde.
- **Client, envoi** : `media/sender.rs` (`PreparedShare` : capture démarrée avant l'annonce, puis un fil vidéo et un fil son), `media/pacing.rs` (débit et rythme). Ni changement de source ni changement de qualité en cours de route.
- **Client, réception** : `media/viewer.rs`, un fil de décodage par partage regardé ; `audio/playback.rs`, un seul `ShareStream`.
- **Client, affichage** : `app/model/share_viewer.rs` (`ViewerPlace` : appel, fenêtre ou plein écran, un seul à la fois) ; `views/video.rs` : NV12 donné à Metal sous macOS (après une copie par image, sur le fil de l'interface), conversion BGRA puis atlas GPUI sous Windows.
- **Sources** : trait `SourcePicker` ; Windows liste les fenêtres (`share/windows/picker.rs`, déjà sans celles de Disvoice), macOS passe par `SCContentSharingPicker`. Aucune vignette. `screencapturekit` 12.0.0 offre la liste (`SCShareableContent`), une capture d'image unique et le changement de filtre en direct (`update_content_filter`) : signatures lues, rien d'essayé.
- **Caméra** : aucun code. `Info.plist` n'a que `NSMicrophoneUsageDescription`. `windows` a déjà `Win32_Media_MediaFoundation` ; macOS demande `objc2-av-foundation`, absent du cache.
- **Réglages** : `share_max_bitrate` a tout le chemin du fichier (type, `ServerSnapshot`, `settings`, `Change`, application à chaud) mais aucune requête d'admin. Modèle complet le plus proche : l'atténuation de la V1.10. Dernière migration : `0023`.
- **Boutons à faire défiler** : `channel_settings`, `bitrate` et « catégorie suivante » dans `views/admin_lists.rs`, `attenuation` dans `views/admin.rs`, définition et rythme dans `views/share_picker.rs`. Les autres `chip` montrent déjà tous les choix ou sont des actions.
- **Fichiers au bord de 400 lignes** : `protocol/messages/client.rs`, `messages/server.rs`, `server/view.rs`, `theme/metrics.rs`, `app/runtime/execute.rs` 400 ; `server/config/describe.rs` 396 ; `app/model/share.rs` 395 ; `server/rights.rs`, `config/render/blocks.rs` 392 ; `provisioning/mod.rs`, `app/view/types.rs`, `app/panels/settings.rs` 390 ; `config/parse.rs` 389 ; `platform/share/macos/encoder.rs` 386 ; `config/parse/fields.rs` 385 ; `provisioning/apply.rs` 384. `voice/screen_transport/transport.rs` est à 405. Aussi : `server/layout/plan.rs` 397 ; `media/fake.rs` 394 ; `server/hub/roster.rs`, `client-core/app/command.rs` 388 ; `app/runtime/share_events.rs` 378 ; `media/sender.rs`, `app/intent.rs` 377 ; `views/admin_lists.rs` 353 ; `views/channels.rs` 349.

## V1.12 — ce que l'analyse a trouvé (24/12/2026)

Tout ce qui suit a été lu dans le code ou dans la documentation, puis relu par la session principale. Rien n'a été exécuté ni mesuré. Ce qui est déduit est signalé.

**Serveur**

- **Une image refusée arrête la suite.** `relay.rs` remet déjà tous les spectateurs en attente d'une image clé dès qu'une image est refusée. « Jeter ce qui dépasse » à l'unité n'est donc pas possible : F474 borne une moyenne.
- **Aucune adaptation au spectateur.** Le serveur n'appelle pas `enable_bwe` : ni estimation, ni lissage des envois. Déduit : un spectateur lent redemande des images clés, envoyées à tous (une par 500 ms au plus et par partage).
- **Voix et vidéo sur la même socket UDP.** L'envoi est un `try_send_to` dont l'échec est ignoré (`voice/link.rs`), sans réglage de tampon. La mesure passée (0 perte à 180 Mbit/s) vient d'une boucle locale sur un Mac.
- **Lecteur de SPS** : il existe, avec recadrage, dans `platform/share/windows/h264/sps.rs`.
- **Fausses images des tests** : `client-cli/synthetic.rs` et `server/tests/screen_common` envoient un faux SPS, que F474 refusera.
- **`may_open`** n'accepte une session `screen` que si l'on partage ou regarde ; la webcam est à ajouter.
- **Quota de messages** : 40 d'un coup, puis 10 par seconde ; au-delà, toute la session attend, messages sortants compris.
- **Premier démarrage** : `mirror/startup.rs::empty_like` perd les réglages d'un fichier déjà rempli, sauf aperçus de liens et atténuation. Les nouveaux réglages tomberaient dans ce défaut.

**Client, envoi et réception**

- **Débit montant** : `rtc.bwe().set_bitrate` n'est jamais appelé, donc str0m ne sonde pas la ligne. Déduit : après une phase en version légère, la version pleine resterait bridée.
- **Changer de source** : `start` coupe l'ancienne capture avant d'ouvrir la nouvelle, sur les deux systèmes. Chaque capture compte le temps depuis sa première image, et `FrameGate` refuse une image plus ancienne que la précédente : une nouvelle source serait ignorée aussi longtemps qu'a duré l'ancienne.
- **Source immobile** : une image n'est encodée que lorsqu'une image arrive. macOS redonne la dernière une fois par seconde, Windows jamais : un nouveau spectateur d'une fenêtre immobile attendrait sans limite.
- **Changer de version** : `watch` coupe l'ancien flux avant l'image clé du nouveau, donc l'image se fige.
- **Quinze ou seize webcams** : celui qui ne filme pas en voit 16. Le premier jet n'avait que 15 emplacements.

**Système**

- **Sources Windows** : leurs clés changent à chaque lecture de la liste ; un rafraîchissement rendrait la source choisie invalide.
- **Décodage Windows** : décodeur de Microsoft sans carte graphique, un fil par vidéo. Jamais mesuré à plusieurs. La capture et l'encodage de Windows n'ont eux-mêmes jamais tourné sur un vrai poste à la date de leur livraison (T30).
- **Media Foundation** est chargée à l'exécution, et la CI refuse tout import direct : l'accès aux caméras passe par le même chargeur.
- **Fenêtre fermée sous macOS** : seul `on_error` est écouté ; macOS 15.2 prévient par `streamDidBecomeInactive`, que la crate expose (`on_inactive`).

**Interface (gpui 0.2.2)**

- **La vidéo est peinte par une couche à part** (`views/viewer.rs`), au-dessus de la racine : la vue ne pose qu'un repère. Ce qui se pose sur une vidéo doit être dessiné dans cette couche.
- **Ni miroir ni coins arrondis** sur une surface vidéo de macOS (`TODO` dans gpui), et un format d'image inattendu arrête le client (`assert_eq!` du rendu Metal) : l'image d'une caméra ne va jamais directement à l'écran.
- **Plein écran** : un espace à part sous macOS, une fenêtre sans bord sous Windows, qu'une autre peut recouvrir. « Sur le même écran » ne veut donc pas dire « caché ». gpui lit la visibilité d'une fenêtre sous macOS mais ne la donne pas.
- **Plein écran ouvert depuis l'appel** : il va sur l'écran principal, même si Disvoice est sur un autre.
- **Menus** : `floating_menu` et `menu_at` existent, et gpui garde déjà un menu dans la fenêtre.
- **F485** : la liste des boutons à faire défiler est complète.

## V1.12 — deux points extérieurs (recherche du 24/12/2026)

- **Autorisation macOS et signature provisoire** (raison du choix de garder le sélecteur du système). Un lanceur qui liste et capture les fenêtres sans ce sélecteur a besoin d'« Enregistrement de l'écran ». Disvoice est signé ad hoc : d'après Apple, une nouvelle version n'est alors pas reconnue, et l'autorisation est perdue ([forum Apple](https://developer.apple.com/forums/thread/795739)). Depuis macOS 15, le système la redemande aussi environ une fois par mois ([TidBITS](https://tidbits.com/2024/08/19/apple-reduces-excessive-sequoia-permission-requests-shifts-to-monthly)). Un rapport non confirmé dit que ScreenCaptureKit refuse tout programme signé ad hoc ([Cap](https://github.com/CapSoftware/Cap/issues/1722)). Que le sélecteur évite toute demande est écrit dans le code (`share/macos/picker.rs`) ; l'essai à la main T29.1 reste à faire, et la décision de Bastien repose dessus.
- **Autorisation de la caméra et signature provisoire.** Apple écrit que la signature ad hoc est liée à une version précise du programme et que macOS ne peut pas en suivre l'identité ([TN3127](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements), qui cite le micro). Déduit : l'accès à la caméra sera sans doute redemandé après chaque mise à jour. Un certificat auto-signé stable (`MACOS_SIGN_IDENTITY` existe dans `scripts/bundle-macos.sh`) devrait l'éviter ; à essayer sur deux versions.
- **Texte d'autorisation obligatoire.** Sans `NSCameraUsageDescription`, macOS ferme l'application dès qu'elle demande la caméra ([Apple](https://developer.apple.com/documentation/bundleresources/requesting-authorization-for-media-capture-on-macos)).
- **Caméra virtuelle d'OBS sous Windows.** C'est un filtre DirectShow, qu'une application Media Foundation ne voit pas ([question Microsoft](https://learn.microsoft.com/en-us/answers/questions/872883/which-api-to-use-for-creating-virtual-webcam) ; lu par un sous-agent, pas essayé). Il faut donc lire aussi les caméras DirectShow. L'interface habituelle pour en recevoir les images, `ISampleGrabber`, est marquée abandonnée par [Microsoft](https://learn.microsoft.com/en-us/windows/win32/directshow/isamplegrabber) et absente de la crate `windows` : elle se déclare à la main, avec du code `unsafe`. C'est l'objet de T185, à part pour ne pas retenir la version.
- **Vignettes Windows.** `PrintWindow` fait dessiner la fenêtre par son application et attend sa réponse ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow)) : une fenêtre figée la bloque, d'où un fil à part et un délai.
- **Bordure jaune de Windows** pendant l'aperçu et le partage : le réglage qui l'enlève peut réussir sans effet ([Microsoft](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired), lu par un sous-agent). À constater à la main, acceptée si elle reste.

## V1.12 — choix techniques

**Session et protocole**

- **Une seule session `screen`, plus de pistes**, plutôt qu'une session par vidéo : un seul port, une seule négociation. Au plus 5 pistes en envoi (partage plein, partage léger, son du partage, webcam pleine, webcam légère) et 22 en réception (3 images et 3 sons de partage, 16 webcams), soit 27 lignes `m=`.
- **Rôle annoncé avec l'offre** : chaque ligne `m=` a un rôle (`TrackRole`), au lieu d'être devinée par son genre et son sens. Le serveur vérifie que le rôle, le genre et le sens vont ensemble et qu'aucun rôle n'est en double.
- **Pistes ouvertes par groupe** : au premier partage, ses trois pistes d'un coup, son compris même s'il est coupé ; à la première webcam, ses deux pistes ; en réception, un emplacement de partage prend son image et son son. Changer de source, de son ou de version ne renégocie alors jamais. Repli : tout ouvrir au départ.
- **Pas de simulcast RTP** : deux pistes ordinaires suffisent, le contrôle du SDP reste strict, et chaque version a son plafond.
- **Liste complète des vues** (`set_video_views`) plutôt que des ordres « ajoute, retire » : le dernier message dit tout. Le client n'a qu'une demande en vol, la dernière liste gagne ; un clic part tout de suite, un redimensionnement est regroupé sur 250 ms. Il la renvoie quand la session `screen` se rouvre et chaque fois qu'une vidéo démarre ou s'arrête, même si elle n'a pas changé.
- **Vue sur une vidéo absente : ignorée, sans refus.** Le serveur ne peut pas distinguer « vient de s'arrêter » de « inconnue », et une vue périmée ne doit pas faire refuser les autres.
- **Images marquées.** Un paquet de l'ancienne source peut arriver après l'`ack`, qui passe par une autre connexion ; avec l'estimation de F487, str0m peut même le retenir 2 secondes et le renvoyer pendant 3. L'image d'une personne pourrait alors s'afficher sous le nom d'une autre. Chaque vue porte donc un numéro choisi par le client (`mark`), que le serveur écrit sur chaque image et chaque son relayés, par une extension d'en-tête RTP (`ExtensionSerializer` de str0m ; son passage par la négociation est à prouver par T164 (b)). Le client jette ce qui n'a pas le bon numéro. Un emplacement se reprend alors tout de suite. Repli : n'en reprendre un qu'après 5 secondes.
- **Changement de version sans trou** : le serveur garde l'ancienne version jusqu'à l'image clé de la nouvelle. Le son suit le partage, pas la version : il ne se coupe pas au passage.
- **Versions à la demande** : le serveur calcule les versions servies et les dit à celui qui envoie (`video_versions_wanted`). Une version qui n'est plus voulue s'arrête après 2 secondes, pour ne pas relancer l'encodeur à chaque clic.

**Serveur**

- **Lecteur de SPS partagé** : la partie pure de `platform/share/windows/h264/sps.rs` va dans `crates/protocol/src/h264.rs`, avec des tests hostiles, et sert aux deux. Un second lecteur serait une copie.
- **Plafond de rythme** : même seau que le débit et le son, avec une seconde d'avance et 10 % de marge (33, 66, et 17 images par seconde pour la version légère) : sans elle, les images clés demandées feraient couper un client honnête. Limite baissée : 2 secondes de grâce pour la taille et le rythme.
- **Images clés par spectateur** : en plus de la limite par flux, un même spectateur n'en obtient pas plus d'une toutes les 2 secondes par ses propres pertes. Un spectateur lent ne dégrade plus les autres, même sans F487.
- **Connexion lente (F487)** : `enable_bwe` côté serveur, une estimation par spectateur, `set_bitrate(minimum, désiré)` à chaque changement de vues (le désiré est la somme des versions demandées ; sans lui, str0m ne sonde pas et rien ne remonterait), et `voice/screen/fit.rs`, fonction pure : estimation et vues demandées donnent les versions servies, avec une marge et un délai avant de remonter. Le lissage des envois qui vient avec protège aussi la voix. L'estimation de départ est fixée par T164 (d). Si T164 (d) montre que l'estimation est instable : règle fixe d'après les pertes constatées.
- **Tampons de la socket** : agrandis seulement si T164 compte des envois refusés. `socket2`, déjà dans `Cargo.lock` par d'autres crates, devient alors une dépendance directe.

**Client**

- **Version légère** : partage 960×540, 15 images par seconde, 800 kbit/s visés, 1 200 au plus ; webcam 640×360, 15 images par seconde, 300 kbit/s visés, 500 au plus. Valeurs de départ, à ajuster par T164 et T165. Constantes du protocole, pas des réglages.
- **Débits visés d'une webcam pleine** : 800 kbit/s en 480p, 1 500 en 720p, 3 000 en 1080p, sous le plafond de l'admin.
- **Débits d'un partage en 720p** : 2 500 kbit/s visés et 4 000 au plus à 30 images par seconde, 4 000 et 6 000 à 60. Ceux de 1080p et « Source » ne changent pas.
- **Débit montant partagé** : l'estimation de la session est répartie dans cet ordre : son du partage, versions légères, webcam pleine, le reste au partage plein. `set_bitrate` reçoit la somme des débits visés à chaque changement de versions, pour que str0m sonde la ligne.
- **Un distributeur par source** (`media/sender/hub.rs`) : une seule capture, dont les images vont à l'aperçu, à l'encodeur plein et à l'encodeur léger. Il tient l'horloge commune, qui ne recule jamais, garde la dernière image, la réencode dès qu'une image clé ou une version est demandée, et la redonne une fois par seconde tant qu'une version est voulue, sur les deux systèmes (sinon une image clé perdue sur une source immobile ne serait jamais redemandée : ni le serveur ni le client ne relancent sans nouvelle image), et numérote les sources : une image ou une sortie d'encodeur d'une source passée est jetée. C'est le seul endroit qui garantit F486.
- **Changer de source** : un second objet source s'ouvre pour l'aperçu, la bascule se fait à « Partager », l'ancien se ferme ensuite. Sous macOS, un second `SCStream` plutôt que `update_content_filter`, qui ne dit pas où s'arrête l'ancienne image.
- **Aperçu de son partage** : l'image captée, à la taille envoyée, avant encodage. La relire après encodage demanderait un décodeur de plus pour une différence invisible.
- **Miroir** : les lignes sont retournées dans la copie faite pour l'affichage. L'image envoyée ne l'est jamais.
- **Règle du plein écran** : une fonction pure (`video_plan`) reçoit la liste des vidéos, leur fenêtre, la largeur affichée et un fait par fenêtre, « cachée par un plein écran », et rend l'état de chacune (pleine, légère, coupée) et son son. Une seule fonction décide, pour l'image et pour le son.
- **« Cachée par un plein écran »**, calculé pour chaque fenêtre. macOS : un plein écran de Disvoice existe, ce plein écran est lui-même visible, la fenêtre ne l'est pas (`occlusionState`), et elle est sur le même écran, ou les écrans n'ont pas d'espaces distincts. Sans la condition sur le plein écran, revenir au bureau et recouvrir Disvoice par une autre application couperait les vidéos, contre F465. Windows : même écran, et le plein écran a été activé après elle. Chaque changement attend 300 ms, le temps d'une animation. Repli sous macOS : l'ordre d'activation, comme sous Windows.
- **Une seule couche vidéo** : le repère unique devient une table « vidéo → rectangle et zone visible ». Mosaïque, webcams, bulle, aperçu du lanceur et mon propre partage y passent tous, noms et boutons posés sur l'image compris. Elle retire les images que recouvre un panneau, comme aujourd'hui ; seul l'aperçu du lanceur reste.
- **Coins droits** pour les webcams et la bulle : gpui n'arrondit pas une vidéo sous macOS.
- **Sons de partages** : une voie par partage dans `PlaybackPipeline` (tableau fixe de 3), rendue dès que le partage quitte le plan. Une rampe courte sur le volume évite un clic à la coupure ; la baisse de la parole prioritaire les touche toutes.

**Système**

- **Caméras** : trait `CameraSource` à côté de `ScreenSource`, défini avec sa fausse caméra dans T171. Une seule capture par caméra, même si le lanceur l'aperçoit pendant qu'elle filme.
- **Caméra Windows** : Media Foundation d'abord ; DirectShow seulement pour celles qu'elle ne liste pas, dans un module isolé, sur son propre fil, avec un délai.
- **Vignettes Windows** : `PrintWindow` pour les fenêtres, sur un fil à part avec un délai (vignette précédente, puis icône) ; copie réduite pour les écrans. La capture ordinaire d'une image est le repli : elle affiche une bordure.
- **Clé d'une source Windows** : identité de la fenêtre (poignée et processus) ou de l'écran, stable d'une liste à l'autre.
- **Sélecteur macOS** : ouvert directement sur les écrans ou sur les fenêtres selon l'onglet, sans les fenêtres de Disvoice.
- **Dépendances ajoutées** : `objc2-av-foundation` 0.3.2 (famille déjà utilisée), sans ses features par défaut ; des features de `windows` (`PrintWindow`, DirectShow) ; `socket2` si T164 le demande. Rien d'autre.

**Écarté** : simulcast RTP ; seconde socket ou second port pour la vidéo ; mode RTP de str0m ; copie modifiée de gpui (seulement si T165 montre que Windows ne tient pas, et sur décision de Bastien) ; tout lire par DirectShow.

## V1.12 — décision de Bastien (24/12/2026)

- **Sélecteur de macOS gardé pour les écrans et les fenêtres** (F448, F449), ouvert depuis le lanceur de Disvoice. Le lanceur entièrement dessiné par Disvoice demanderait « Enregistrement de l'écran », sans doute à redonner après chaque mise à jour faute de signature Apple payante. À revoir le jour où Disvoice en a une. Une première réponse dans l'autre sens venait d'une question mal posée ; celle-ci la remplace.

## V1.12 — choix de cadrage à valider

Faits en découpant ou après l'analyse, là où la spec ne disait rien. Ils n'arrêtent pas le développement. À regarder d'abord : C17, C18, C19.

- **C1** — Définitions d'un partage : 720p, 1080p, « Source ». Le 720p est nouveau : sans lui, un admin qui limite à 720p ne laisserait aucun choix (F121, F472).
- **C2** — Vignettes (Windows) rafraîchies toutes les 3 secondes (F452).
- **C3** — La dernière caméra est présélectionnée, donc allumée dès qu'on ouvre l'onglet « Caméras » (F453).
- **C4** — Si personne ne regarde, rien n'est encodé ni envoyé (F468).
- **C5** — À deux partages ou plus en grille, tous sont en version légère : un texte fin y est moins lisible tant qu'on ne met pas le partage en grand (F468).
- **C6** — Le premier partage regardé s'entend. S'il s'arrête, aucun autre ne prend sa place seul (F463).
- **C7** — Chat ou réglages ouverts pendant l'appel : partages en version légère avec leur son, webcams coupées (F467).
- **C8** — Un spectateur coupé par le plein écran compte toujours comme spectateur (F460).
- **C9** — Pas de liste de spectateurs pour les webcams, affichées d'office (F460).
- **C10** — Baisser le nombre de webcams n'en éteint aucune ; les suivantes sont refusées (F470).
- **C11** — La webcam ne se rallume pas après une reconnexion (F476).
- **C12** — Bornes du débit d'une webcam : 500 à 6 000 kbit/s, 3 000 par défaut (F473).
- **C13** — Le débit maximal d'un partage, réglable dans le fichier seulement, l'est aussi dans le client, à côté des nouvelles limites (F475).
- **C14** — Bulle déplacée : place gardée le temps du partage, pas d'un lancement à l'autre (F482).
- **C15** — Catégorie de sons « Partage d'écran » renommée « Partage et webcam » (F483).
- **C16** — Les boutons − / + du débit d'un canal et de la parole prioritaire deviennent aussi des menus déroulants (F485).
- **C17** — Connexion trop lente : Disvoice baisse la qualité pour cette personne seule, puis coupe des webcams, et le lui montre (F487, tâche T184). Sans cette adaptation, ses images se figent. C'est l'ajout le plus important ; il se retire sans toucher au reste.
- **C18** — Une limite baissée par l'admin est tenue par le serveur en 2 secondes au plus, et non à l'instant (F474).
- **C19** — OBS sous Windows est une tâche à part (T185), faite en dernier : si elle échoue, la version sort sans la caméra virtuelle d'OBS sous Windows, et c'est dit (F453).
- **C20** — « Caché par un plein écran » se juge sur ce qui est vraiment recouvert, pas sur l'écran : revenir à Disvoice sans quitter le plein écran relance ses vidéos (F465).
- **C21** — Fenêtre de Disvoice réduite ou cachée : comme le chat ouvert, partages en version légère avec leur son, webcams coupées (F467).
- **C22** — Ouvrir le lanceur ou une petite fenêtre par-dessus l'appel ne coupe rien (F467).
- **C23** — Une caméra qui n'a pas la définition choisie est lue au-dessus puis réduite, au lieu de descendre (F471).
- **C24** — Nouveau réglage de la même caméra : l'image peut se figer un instant (F456).
- **C25** — Webcams et bulle à coins droits (F478).
- **C26** — Webcams masquées : oublié en quittant le canal (F478).
- **C27** — Le dernier volume réglé sert de départ aux partages suivants ; pas de volume gardé par personne (F463).
- **C28** — La liste des spectateurs est sur l'en-tête du partage et sur sa ligne dans la liste des canaux (F460).
- **C29** — Effets de gestes de macOS coupés (F488).
- **C30** — Rien n'empêche l'écran de se mettre en veille pendant un partage ou un visionnage, comme aujourd'hui. Noté, non traité.
- **C31** — « Changer de source ou de qualité » ouvre le lanceur aux réglages, avec la source en cours (F458).
- **C32** — Mon propre partage est en petit quand j'en regarde d'autres, et ne compte pas dans la grille (F459).
- **C33** — Pour un écran ou une fenêtre, l'image vue dans l'aperçu au moment du clic peut être la première envoyée (F486).

**Question déjà ouverte, sans lien avec les choix ci-dessus** : au premier démarrage sur une base neuve, les anciens réglages d'un fichier déjà rempli sont perdus (`mirror/startup.rs::empty_like`). T172 le corrige pour les réglages de F475 ; proposition : le corriger pour tous dans la même tâche, si Bastien est d'accord.

## V1.12 — limites connues d'avance

- **Consommation.** Le tableau de la spec est juste (8 × 7 × 1,5 = 84 et 16 × 15 × 1,5 = 360), sans compter les en-têtes et les renvois, ceux qui regardent sans filmer (24 Mbit/s chacun à 16 webcams), ni les partages (jusqu'à 270 Mbit/s de plus pour 3 partages à 6 Mbit/s vus par 15 personnes). La version légère joue dans l'autre sens. T182 remplace ces calculs par des mesures.
- **16 webcams et 3 partages sous Windows** : non prouvé, le décodage et l'affichage passent par le processeur. Repli prévu : webcams en version légère au-delà d'un nombre mesuré.
- **Caméra sous macOS** : accès sans doute redemandé à chaque mise à jour, faute de signature stable.
- **Son et image d'un partage** ne sont pas synchronisés l'un sur l'autre, comme aujourd'hui.
