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

- **Version légère** : partage 960×540, 15 images par seconde, 800 kbit/s visés, 2 500 au plus (1 200 avant T165, 2 000 avant T171) ; webcam 640×360, 15 images par seconde, 300 kbit/s visés, 500 au plus. Valeurs de départ, à ajuster par T164 et T165. Constantes du protocole, pas des réglages.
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
- **Caméra Windows** : Media Foundation, et rien d'autre.
- **Vignettes Windows** : `PrintWindow` pour les fenêtres, sur un fil à part avec un délai (vignette précédente, puis icône) ; copie réduite pour les écrans. La capture ordinaire d'une image est le repli : elle affiche une bordure.
- **Clé d'une source Windows** : identité de la fenêtre (poignée et processus) ou de l'écran, stable d'une liste à l'autre.
- **Sélecteur macOS** : ouvert directement sur les écrans ou sur les fenêtres selon l'onglet, sans les fenêtres de Disvoice.
- **Dépendances ajoutées** : `objc2-av-foundation` 0.3.2 (famille déjà utilisée), sans ses features par défaut ; des features de `windows` (`PrintWindow`, mise en veille) ; `socket2` si T164 le demande. Rien d'autre.

**Écarté** : simulcast RTP ; seconde socket ou second port pour la vidéo ; mode RTP de str0m ; copie modifiée de gpui (seulement si T165 montre que Windows ne tient pas, et sur décision de Bastien).

## V1.12 — décision de Bastien (24/12/2026)

- **Sélecteur de macOS gardé pour les écrans et les fenêtres** (F448, F449), ouvert depuis le lanceur de Disvoice. Le lanceur entièrement dessiné par Disvoice demanderait « Enregistrement de l'écran », sans doute à redonner après chaque mise à jour faute de signature Apple payante. À revoir le jour où Disvoice en a une. Une première réponse dans l'autre sens venait d'une question mal posée ; celle-ci la remplace.

## V1.12 — réponses de Bastien sur le cadrage (24/12/2026)

- **Caméra au clic seulement** (F449, F453) : aucune caméra ne s'allume à l'ouverture de l'onglet, par confidentialité. Remplace l'ancien C3. Déduit par Claude : la dernière caméra n'est pas retenue, et l'autorisation du système n'est demandée qu'au clic.
- **Grille en version légère** (C5) : validé.
- **Connexion trop lente** (C17, F487) : validé.
- **Pas de veille** pendant qu'un partage regardé est visible (F489, T187). Remplace l'ancien C30.
- **Aucun réglage perdu au premier démarrage** : `mirror/startup.rs::empty_like` est corrigé pour tous les réglages du fichier, dans T172 (F475).
- Les autres choix ci-dessous lui ont été signalés comme techniques ou mineurs, et restent tels quels.

## V1.12 — choix de cadrage

Faits en découpant ou après l'analyse, là où la spec ne disait rien. Les numéros manquants ont été remplacés par les réponses ci-dessus ou retirés.

- **C1** — Définitions d'un partage : 720p, 1080p, « Source ». Le 720p est nouveau : sans lui, un admin qui limite à 720p ne laisserait aucun choix (F121, F472).
- **C2** — Vignettes (Windows) rafraîchies toutes les 3 secondes (F452).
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
- **C31** — « Changer de source ou de qualité » ouvre le lanceur aux réglages, avec la source en cours (F458).
- **C32** — Mon propre partage est en petit quand j'en regarde d'autres, et ne compte pas dans la grille (F459).
- **C33** — Pour un écran ou une fenêtre, l'image vue dans l'aperçu au moment du clic peut être la première envoyée (F486).

## V1.12 — limites connues d'avance

- **Consommation.** Le tableau de la spec est juste (8 × 7 × 1,5 = 84 et 16 × 15 × 1,5 = 360), sans compter les en-têtes et les renvois, ceux qui regardent sans filmer (24 Mbit/s chacun à 16 webcams), ni les partages (jusqu'à 270 Mbit/s de plus pour 3 partages à 6 Mbit/s vus par 15 personnes). La version légère joue dans l'autre sens. T182 remplace ces calculs par des mesures.
- **16 webcams et 3 partages sous Windows** : non prouvé, le décodage et l'affichage passent par le processeur. Repli prévu : webcams en version légère au-delà d'un nombre mesuré.
- **Caméra sous macOS** : accès sans doute redemandé à chaque mise à jour, faute de signature stable.
- **Son et image d'un partage** ne sont pas synchronisés l'un sur l'autre, comme aujourd'hui.

## V1.12 — mesures du prototype T165 (24/12/2026)

Mac M3 Pro, images et sons synthétiques, sans réseau, machine partagée avec T164. Windows, sélecteur, plein écran et caméras : pas encore mesurés (essais T165.1 à T165.11). « Affichée » veut dire dessinée par gpui : personne n'a regardé l'écran. Branche `proto/v1.12-t165`, jamais fusionnée.

- **Encodeurs** : `RealTime` passe à faux. Avec le réglage actuel, un partage 1440p60 seul ne fait que 48 images par seconde, et 38 avec les trois autres encodages. Sans lui, les quatre tiennent leur cadence pendant 5 minutes. Encodage synchrone, un fil par encodeur, pas d'encodeur logiciel.
- **Réduction d'image** : par le processeur, dans le fil de la version légère. Calcul de 2 ms, jusqu'à 13 ms (p95) quand le processeur ralentit : au-dessus des 5 ms visées, sans gêne à 15 images par seconde.
- **Source immobile** : encodeur ouvert à la demande, première image en 71 ms (p95), 212 ms au pire, hors réseau. Image répétée à 100 ms, 300 ms, puis chaque seconde : une première image perdue se rattrape en 0,2 s au lieu de 1,1 s.
- **Bascule de source** : trou de 65 ms au plus, dans les mêmes encodeurs. Deux vraies captures ouvertes ensemble : pas mesuré (T165.3).
- **Affichage sur Mac** : 3 partages 1080p et 15 webcams 720p tiennent 10 minutes sans perte avant le décodage (fil d'interface : 3,7 ms au p95). Pas de seuil de webcams légères sur Mac.
- **Tampons d'affichage** : copie dans le fil de décodage, quatre tampons par vidéo réutilisés à tour de rôle. Mémoire de 1 250 à 361 Mio, fil d'interface de 49 à 20 % d'un cœur. Déplacer la copie sans réutiliser les tampons ne suffit pas. Absence de déchirure à vérifier (T165.12).
- **Fenêtre cachée** : gpui cesse de dessiner, mais les images sont encore copiées (37 % d'un cœur) ; le client doit l'arrêter.
- **Fil audio** : 3 sons de partage et 16 voix y restent (4,7 ms au p99 au pire, tous pas confondus). Avec la réduction de bruit avancée, les pas qui mixent vont de 5,1 à 7,4 ms au p99, contre 5,5 à 7,2 ms sans aucun partage : le dépassement ne vient pas des partages.
- **Plafond de la version légère d'un partage : 2 500 kbit/s** au lieu de 1 200 (2 000 après T165) (800 visés, inchangé). Une image clé de texte dense pèse jusqu'à 196 ko, plus que 1 200 kbit/s sur une seconde. Choix de l'orchestrateur, porté à 2 500 après les mesures de T171 : 245 à 254 Ko pour la première image clé d'un texte dense, soit une seconde entière à 2 000.

Pièges relevés, à lire par T169, T174, T175 et T177 : une caméra annonce aussi des formats en hauteur et en 4:3 ; la caméra virtuelle d'OBS ne donne que du BGRA ; `cx.activate(false)` laisse la fenêtre derrière. Lus sans être essayés : créer l'entrée d'une caméra macOS déclenche la demande d'accès ; garder son verrou jusqu'à `startRunning`, sinon le format est remis à zéro ; une cadence hors plage lève une exception ; un client signé « hardened » aura besoin de `com.apple.security.device.camera` ; sous Windows, le refus d'accès n'arrive qu'à l'ouverture ; `toggle_fullscreen` de gpui est asynchrone, et un plein écran s'ouvre sur l'écran principal sans `display_id`.

## V1.12 — mesures du prototype T164 (24/12/2026)

str0m 0.26.0, Mac M3 Pro et conteneur Linux, faux flux, cartes réseau et liens simulés. (b), (c) et (d) surtout mesurés sur Mac. Branche `proto/v1.12-t164`, jamais fusionnée ; le générateur à reprendre par T182 est `crates/proto-t164/src/generator.rs`.

- **Voix protégée** (a) : la tâche `screen` tourne dans son propre runtime Tokio ; les datagrammes refusés par le système sont gardés dans une file par tâche, vidée quand la socket redevient libre ; tampon de réception agrandi (`socket2`, 212 992 octets suffisent). À pleine charge (16 webcams, 3 partages, 17 spectateurs, 50 clients audio, 711 Mbit/s) : 0 perte de voix, 1,14 ms au p95 au pire. Sans cela, Linux perd 0,2 % de la voix, 3,5 % avec une carte à 1 Gbit/s simulée.
- **`screen` répartie par spectateur**, en 2 à 4 tâches (35 à 56 % d'un cœur chacune) : l'estimation de débit prend 98 % d'un cœur à une tâche seule.
- **Cache de renvoi limité à 1 s** par piste (`set_rtx_cache(1000, 1 s, None)`), pour la mémoire : 220 à 280 Mio au lieu de 340 à 460.
- **Marque de vue** (b) sur chaque paquet, extension RTP n° 5 (`set_extension(5, Extension::with_serializer(…))` des deux côtés, lue dans `ext_vals.user_values`) : aucune image de l'ancienne source sous la nouvelle marque, alors qu'elle arrive encore 1,4 s après l'accord. Le repli des 5 secondes est inutile.
- **SDP** : 27 lignes `m=` font 34,9 Ko, le message 37,1 Ko. Les limites ne changent pas ; aucune renégociation.
- **Images clés** : str0m refuse un paquet en retard de plus de 100 sur le plus récent, même renvoyé (`MAX_MISORDER`, non réglable). Une image clé de plus de 100 paquets (environ 115 Ko) envoyée d'un bloc peut donc ne jamais se réparer. L'envoi lissé (`enable_bwe`) supprime ces échecs : il est actif des deux côtés. **Choix de l'orchestrateur** : rester sous 100 paquets est une cible de l'encodeur, pas une limite qui ferait refuser ou jeter une image, car un écran de texte dense dépasse (T165 : jusqu'à 196 Ko).
- **Débit montant** (c) : `set_bitrate(0, 1000)` en version légère, le désiré de la version pleine au passage, puis la sonde de str0m relancée toutes les 500 ms jusqu'au plein débit. Mesuré : 2 à 5,5 s, sans perte ; les paliers prévus en repli font moins bien. L'objectif de 3 s n'est pas tenu à chaque fois. **Accepté par l'orchestrateur** : l'image pleine s'affiche en moins de 100 ms, seule sa netteté monte ensuite.
- **Spectateur lent** (d) : estimation de str0m, départ à 6 000 kbit/s, `set_bwe_smoothing(false)`, `set_bitrate(0, somme des versions pleines × 1,1)`, sonde relancée toutes les 2 s sous le désiré, marge de 90 %, remontée après 2 s tenables, une image clé au plus toutes les 2 s par spectateur en perte. Baisse en 1 à 4 s, retour complet en 3 à 8 s, rien de perdu chez les autres. Le spectateur bridé perd 0,5 à 1 s de son de partage pendant la baisse.
- **Connu** : avec 100 ms de gigue et l'estimation active, un changement de version ou de source prend jusqu'à 1,5 s au p95 (0,24 s sans estimation).

Pièges de str0m, à lire par T168, T171, T173 et T184 : avec `enable_bwe`, rappeler `handle_input(Input::Timeout(now))` tant que `Output::Timeout(t)` donne `t <= now` (le `Link::poll` actuel s'arrête au premier : 78 % d'images perdues) ; une sonde ne part que si le désiré augmente, donc le baisser, faire un tour, puis le remettre ; `minimum` est un bourrage ; identifiants d'extension 1 à 4, 10, 11 et 13 déjà pris ; `user_values` donne la valeur du dernier paquet de l'image. Pas rejoué : la pleine charge de (a) avec l'adaptation et les sondes de (d), à faire par T182.

## V1.12 — choix pris en route

À valider par Bastien à la fin de la version.

- **X1** (T166) — Une limite hors plage est refusée comme message mal formé, une liste de vues incohérente par `invalid_state`. `video_views_served` porte aussi la marque de la vue, pour ne pas donner l'état d'une ancienne vidéo à la nouvelle.
- **X2** (T166) — Cliquer sur un partage au moment exact où il s'arrête peut laisser sans partage regardé, sans message : une vue absente est ignorée sans refus. À traiter par T175.
- **X3** (T167) — Menu déroulant : rechoisir la valeur en cours ferme sans rien envoyer ; une liste vide est grisée ; si les valeurs changent pendant que la liste est ouverte, elle se ferme ; dix lignes et demie au plus, puis défilement.

- **X4** (T169) — Un écran partagé continue même si toutes ses fenêtres sont fermées ; seule la fermeture d'une fenêtre partagée arrête le partage. Une fenêtre réduite entre la liste et le clic est refusée avec un message.
- **X5** (T169) — Compiler le client pour macOS demande maintenant le SDK 15.2 ; il tourne toujours sur les versions plus anciennes.

## V1.12 — blocage du son trouvé par la CI (24/12/2026)

La CI Linux de l'étape 94 a échoué deux fois sur deux tests différents. Aucune des deux causes ne vient de la V1.12.

- **Défaut du client, présent depuis la V1** : si la sortie son demandait d'un coup plus de 190 ms, le fil audio remplissait sans fin un tampon plein ; plus rien n'était envoyé ni joué. L'avance est maintenant plafonnée à ce que le tampon contient (`audio/worker/paths.rs`, test `a_speaker_call_longer_than_its_buffer_does_not_stop_the_voice`). C'est la cause la plus probable de l'échec de `a_mute_while_the_settings_are_being_written_stops_the_voice`, déjà vu en V1.10 : reproduit à l'identique en retardant le test, la pause elle-même n'est pas visible dans les journaux de la CI.
- **Défaut de test** : le témoin de `closed_mic` prenait un son d'interface pour la voix d'Alice ; il est plus strict.
- **Limite connue, à trancher par Bastien** : après un gros à-coup, le son reçu garde jusqu'à 200 ms de retard tant que la sortie n'est pas rouverte, car le plus gros appel n'est jamais oublié. Antérieur à la V1.12.

- **X6** (T168) — Limite baissée : l'ancienne taille et l'ancien rythme sont tolérés 2 secondes, le nouveau débit s'applique tout de suite. Une version que plus personne ne regarde est retirée par le serveur après 2 secondes.
- **X7** (T168) — Une image de plus de 64 unités H.264, ou qui contient un type qu'un encodeur de notre profil n'envoie pas, est refusée. Limite connue : un client modifié peut cacher des images partielles dans une trame, dans la limite de ces 64 unités et du plafond de débit.
- **X8** (T171) — Une coupure de la seule liaison vidéo du partageur n'arrête plus son partage : l'envoi reprend avec elle (F476 dit « comme pour un partage », alors que le partage s'arrêtait). Fait par T171 (b).
- **Envoi lissé** : présent des deux côtés depuis T184. Une image clé de plus de 100 paquets dont un paquet se perd est réparée quand elle part à moins de 20 Mbit/s environ, le cas d'un partage regardé seul. Au-delà (connexion rapide et plusieurs vidéos regardées), plus de 100 paquets peuvent passer avant que le client redemande celui qui manque, et l'image peut encore figer jusqu'à 2 secondes.
- **Bourrage** : un partage ouvert sans spectateur envoie environ 85 kbit/s de bourrage de str0m, sans image ni son (T171).
- **X9** (T171) — Au clic sur « Partager » pour une nouvelle source, l'ancienne s'arrête aussitôt, même si la nouvelle tarde : les spectateurs gardent la dernière image.
- **X10** (T171) — Première image clé de la version légère au-dessus de la cible de 115 Ko sur un texte dense (219 à 254 Ko), les suivantes en dessous (59 à 88 Ko). VideoToolbox ignore une limite plus serrée.

- **X11** (T170) — Un canal devenu invisible ou supprimé n'envoie pas `webcam_stopped` à celui qui ne le voit plus : le client oublie la webcam avec le canal, comme un partage.
- **X12** (T170) — La liste des spectateurs part entière à chaque changement, et rien ne part quand un partage démarre sans personne ou s'arrête.

- **X13** (T173) — « Aucune allocation dans le callback audio » est prouvé par l'adresse et la capacité des tampons, qui ne changent pas, et par une relecture à la main : compter les vraies allocations demande de l'`unsafe` dans un test ou une dépendance, ce que `CLAUDE.md` ne permet pas. À trancher par Bastien s'il veut la preuve complète. Connu : sous macOS, `coreaudio-rs` agrandit son propre tampon du micro quand le système change la taille des blocs ; en cas d'erreur du périphérique, notre journal peut allouer.
- **X14** (T173) — La réception suit la liste voulue dès le clic, sans attendre la réponse du serveur : les numéros de vue suffisent à trier. À un refus, la liste précédente reprend.

- **X15** (T172) — `set_video_limits` remplace les six limites d'un coup : si deux admins en changent deux différentes au même moment, le dernier l'emporte.

- **X16** (T186) — La caméra s'ouvre à la définition choisie, et les limites du serveur réduisent à l'encodage : une limite qui change s'applique à l'image suivante, sans rouvrir la caméra. Son propre aperçu reste donc à la taille captée.
- **X17** (T186) — Débits visés d'une webcam : 800, 1 500 et 3 000 kbit/s en 480p, 720p et 1080p, toujours sous le plafond de l'admin. Quand la liaison montante est étroite, passent d'abord le son du partage, puis sa version légère, puis la webcam, puis le partage plein.
- **À voir avec l'interface (T178, T179)** : une webcam dont les images clés dépassent le plafond de l'admin n'est signalée que dans le journal.

- **X18** (T184) — Un spectateur n'est baissé qu'après 2 secondes sans meilleure mesure de sa connexion, puis une demi-seconde de dépassement. La remontée attend 4 secondes où elle tiendrait, et jusqu'à 32 secondes si les précédentes n'ont pas tenu.
- **X19** (T184) — Sur une connexion déjà jugée lente, une vidéo qu'on ouvre commence en version légère.
- **X20** (T184) — Quand l'image d'un partage est coupée mais pas son son, le partageur envoie quand même la version légère : le son ne part qu'avec une version.
- **Limites connues** (T184) : une machine à court de processeur peut être prise pour une connexion lente ; un spectateur baissé reste sur la version pleine si le partageur n'envoie jamais la légère ; `screen_changes::a_slot_that_changes_line_restarts_from_a_keyframe` a échoué une fois sur une machine très chargée.

- **X21** (T175) — « Tout regarder » s'affiche à partir de deux partages, et donne le son au plus ancien, même s'il n'en a pas ; à aucun si j'en regardais déjà un.
- **X22** (T175) — La page des réglages compte comme « vue d'appel non affichée » ; les autres panneaux et petites fenêtres, non.
- **X23** (T175) — Un clic sur une autre petite vignette l'échange avec la grande ; un clic sur la grande revient à la grille. Un partage en grand resté seul n'est plus « en grand » : le suivant arrive en grille.
- **X24** (T175) — Le nom d'un partage reste affiché quand il y en a plusieurs ; ses boutons apparaissent au survol ou au clavier. Sous 120 pixels de haut, le volume disparaît, le bouton de son reste.
- **X25** (T175) — Une vidéo cachée est encore décodée, car les images suivantes en dépendent, mais plus copiée pour l'écran.

- **X26** (T174) — Une image de caméra est datée 100 ms plus tôt que ce que dit le système : le doute ne peut que la retarder, jamais laisser passer une image d'avant le clic. Une image sans date est écartée.
- **X27** (T174) — Une caméra est lue dans son plus petit format qui montre autant d'image une fois réduit ; un format sous 20 images par seconde est évité s'il en existe un plus rapide. La réduction reste faite par notre chaîne, pas par le système.
- **X28** (T174) — Une caméra interrompue par le système ou une autre application pendant l'envoi est traitée comme débranchée : elle s'éteint et ne se rallume pas seule.
- **Limites connues** (T174) : la caméra virtuelle d'OBS n'apparaîtra sans doute pas sous Windows ; une caméra USB changée de port peut être vue comme une autre ; avec une signature ad hoc, macOS redemandera sans doute l'accès après chaque mise à jour ; une signature Developer ID demandera `com.apple.security.device.camera`.

- **X29** (T176) — Quitter un onglet du lanceur relâche ce qu'il montrait. Une nouvelle source ne remplace la précédente dans l'aperçu qu'une fois ouverte : annuler le sélecteur de macOS ne change rien.
- **X30** (T176) — Un clic hors du lanceur le ferme ; cacher la fenêtre dans la zone de notification aussi.
- **X31** (T176) — Le bouton de la barre d'appel s'appelle « Gérer » dès que quelque chose est partagé.
- **X32** (T176) — Un partage en 720p vise 2 500 kbit/s à 30 images par seconde et 4 000 à 60.

- **X33** (T177) — L'état des fenêtres est lu toutes les 100 ms, seulement quand une vidéo est regardée, et suivi après 300 ms de stabilité : avec l'animation de macOS, la coupure arrive environ une seconde après le clic.
- **X34** (T177) — Fermer un plein écran rend les vidéos aussitôt, sauf si un autre est ouvert (0,4 s environ).
- **X35** (T177) — Masquer Disvoice (Cmd+H) vaut fenêtre réduite : partages en version légère, son gardé.
- **X36** (T177) — Une fenêtre à part agrandie par le bouton vert reste une fenêtre à part, mais elle couvre ce qui est derrière comme un plein écran.
- **X37** (T177) — Sous Windows, l'ordre d'empilement donné par le système remplace un ordre d'activation tenu par Disvoice.

- **X38** (T178) — « Changer » est proposé aussi quand seule la webcam est partagée. « Partager » sans rien avoir changé ferme le lanceur.
- **X39** (T178) — Un seul changement à la fois. Si la nouvelle source échoue après l'accord du serveur, l'ancienne est réannoncée.
- **X40** (T178) — Mon partage se masque et se remet depuis sa ligne dans la liste des canaux, le menu de F458 étant une liste fermée. Chaque nouveau partage démarre affiché.

- **X41** (T179) — Une webcam en échec n'est pas redemandée toute seule : par un clic, si elle est rallumée, ou au retour de la liaison quand c'était la seule cause.
- **X42** (T179) — « Masquer les webcams » vaut aussi pour celles allumées ensuite, pas pour la mienne. Le choix survit à une coupure de la liaison.
- **X43** (T179) — Si le serveur refuse la liste alors qu'un partage vient d'être demandé, c'est le partage qui est abandonné et signalé.
- **X44** (T179) — Un clic sur une webcam la met en grand ; la carte de membre s'ouvre par le nom ou l'état dessous. Ma webcam ne se met pas en grand.
- **X45** (T179) — La bulle est toujours en version légère. Masquée, elle se réaffiche depuis la place de la photo. Mon propre partage ne porte pas ma webcam.
- **X46** (T179) — L'extinction par un admin est une ligne sous le canal, à côté des partages, visible des admins seulement.
- **X47** (T179) — Les spectateurs sont en haut à gauche en plein écran, et dans le bandeau sous l'image dans une fenêtre à part.

- **X48** (T180) — Une seule demande de limites à la fois par serveur : un changement fait avant la réponse part ensuite avec le précédent ; un changement refusé n'est pas renvoyé.
- **X49** (T180) — Valeurs proposées, en kbit/s : partage 1 000, 2 000, 3 000, 4 000, 6 000, 8 000, 10 000, 12 000, 15 000, 20 000 ; webcam 500, 800, 1 000, 1 500, 2 000, 3 000, 4 000, 5 000, 6 000.

- **X50** (T187) — Un partage derrière une autre application compte comme visible, un panneau ou le lanceur par-dessus l'appel aussi : même réponse que `video_plan`. La page des réglages vaut chat ouvert : la veille redevient normale.

- **X51** (T181) — Les menus ne mettent plus en couleur un réglage différent de celui par défaut, comme le faisaient les anciens boutons : un canal « Admins seulement » se lit dans son menu.
- **X52** (T181) — Le bouton de rétention reste : il ouvre une rangée où tous les choix sont visibles. Les bascules « GIF » et « Aperçus de liens » aussi, ce sont des interrupteurs.

- **X53** (T182) — Charge du serveur, conteneur Linux (6 cœurs virtuels d'un M3 Pro), 50 clients, 60 s, webcams à 1,5 Mbit/s et partages à 6, vidéos synthétiques, boucle locale ; le pourcentage est celui d'un cœur. Aucune voix ni image perdue chez les bonnes connexions.

  | Cas | Processeur | Mémoire max | Voix p95 | 1re image p95 | Envoyé en tout | Max par personne |
  | --- | --- | --- | --- | --- | --- | --- |
  | 8 webcams + 1 spectateur | 54 % | 70 Mio | 1,25 ms | 83 ms | 104 Mbit/s | 13,0 |
  | 16 webcams + 1 spectateur | 77 % | 144 Mio | 1,28 ms | 112 ms | 414 Mbit/s | 25,9 |
  | 16 webcams + 3 partages | 109 % | 219 Mio | 0,99 ms | 157 ms | 732 Mbit/s | 45,7 |
  | 1 partage, 48 spectateurs | 71 % | 145 Mio | 2,62 ms | 137 ms | 318 Mbit/s | 6,7 |

  Version légère vers pleine : 538 ms au p95, 607 au plus. Un spectateur lent parmi quinze : une image clé de plus chez les autres en 60 s. Sous macOS, le processus affiche plus de 1 Gio, mais la mémoire utilisée reste à 210 Mio.
- **X54** (T182) — Trois partages 1440p à 60 images par seconde décodés ensemble (macOS, image facile à compresser, sans dessin à l'écran) : 6,5 ms au p95 par image, aucune en retard, 49 % d'un cœur pour le client et 30 % pour le service de décodage.
