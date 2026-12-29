# Disvoice V1.9 — Tâches terminées

Partie V1.9 de [HISTORY.md](../HISTORY.md).

## V1.9 — tâches terminées

La préparation du 21/12/2026 (exigences F381 à F428, protocole 10 décrit dans le plan, plan T140 à T152) n'est pas une tâche numérotée.

- [x] **T140** — Prototype : chargement sortant (dev senior, sans revue).
  - **Fait le 21/12/2026** : exemple `fetch_probe` sur la branche `proto/v1.9` (`c43fe5d`, non fusionnée) ; les sept mesures sont dans [decisions.md](decisions.md#v19--mesures-du-prototype-t140).
  - **Replis et choix** : plafond de décodage ramené à 8 millions de pixels (F412) ; 15 pages sur 20 au lieu de 16, F390 gardée (P1) ; P3 à P6.
  - **Trafic réel** : les 23 adresses et 14 miniatures, une fois chacune.
- [x] **T141** — Protocole 10 (dev senior, sensible).
  - **Fait le 21/12/2026** : version 10 ; types `LinkPreview`, `PreviewContent`, `PreviewPicture`, textes, hôte, adresse et domaines bornés, refusés à la désérialisation ; `ServerMessage::LinkPreview(LinkPreviewEvent)` et `ClientMessage::LinkPreview(LinkPreviewRequest)` ; `ChatMessage.link_preview` ; `ServerFeatures.link_previews`, `StorageReport.link_previews_bytes` ; `disvoice_text::first_link` ; `PROTOCOL.md`. Le serveur répond `invalid_state` aux trois requêtes et n'envoie aucun aperçu.
  - **Exigences** : F382, F415 à F418 (types), F424 (aucun message d'état, test sur la liste des variantes).
  - **Revues** : `code-review` et `security-review` par le dev ; la seconde a trouvé une adresse `https://bank.example:x@evil.test/` acceptée avec l'hôte `bank.example`, corrigée (tout `@` avant le chemin est refusé). Diff relu par l'orchestrateur.
  - **Vérification** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 786 réussis, 0 échec, 1 ignoré.
- [x] **T142** — Serveur : connexions sortantes (dev senior, sensible).
  - **Fait le 21/12/2026** : module `outbound/` (`target`, `address`, `resolve`, `connect`, `authorities`, `fetch`, `follow`, `body`, `deadline`, `error`), champ `outbound` de `ServerOptions` (résolveur, connecteur, autorités), pas encore branché au chat. Faux site, faux réseau et autorité de test dans `tests/common/` (`fake_site.rs`, `fake_net.rs`, `fake_tls.rs`).
  - **Exigences** : F402 à F409, F426, partie « aucune connexion » de F424 ; tests dans `outbound/tests/` et `tests/outbound_{targets,addresses,redirects,limits,tls,structure}.rs` (table de 61 adresses refusées, 25 publiques acceptées, propriété sur 66 000 adresses).
  - **Reste à T146** : passer l'adresse annoncée et les adresses d'écoute à `Rules` ; tests de bout en bout (`og:image` refusé, 1 Mo + 1 octet sans aperçu, requête identique quels que soient l'auteur et le lieu).
  - **Revues** : `code-review` et `security-review` par le dev (aucune faille trouvée) ; diff relu par l'orchestrateur.
- [x] **T143** — Serveur : page, YouTube, texte (dev senior, sensible).
  - **Fait le 21/12/2026** : `link_preview/link.rs` (lien normalisé, hôte), `text.rs` (nettoyage de F416), `page.rs` et `page/` (analyseur de l'en-tête, jeu de caractères, entités), `youtube.rs` (quatre hôtes, requête oEmbed fixe, lecture du JSON, miniature `ytimg.com`), `reading.rs`. Code pur, sans entrée ni sortie.
  - **Exigences** : F384, F385, F410, F415 à F417, F418 (hôte), F419 (analyse bornée : chaque entrée hostile de 1 Mio sous 5 ms en release).
  - **Reste à T146** : le branchement et le compteur de requêtes du faux site (F419).
  - **Revues** : `code-review` et `security-review` par le dev (aucune faille trouvée) ; code relu par l'orchestrateur.
- [x] **T144** — Serveur : images (dev senior, sensible).
  - **Fait le 21/12/2026** : `link_preview/picture.rs` et `picture/` (`signature`, `decode`, `encode`, `gif_frame`, `jpeg_end`, `webp_chunks`, `worker`) ; dépôt des GIF factorisé sur le code partagé, plafonds et tests inchangés ; `image` avec `webp`. Un fichier téléchargé en entrée, une miniature (carte) ou une miniature et une version d'affichage (lien direct) en sortie ; le fichier est effacé quoi qu'il arrive.
  - **Exigences** : F386 (formats, première image d'une image animée), F388 (tailles), F411 à F414 ; 40 fichiers corrompus ou tronqués = 40 erreurs, 10 000 mutations sans panique, décodeur qui panique, un décodage à la fois.
  - **Reste à T146** : test « WebSocket servi en moins de 50 ms pendant un décodage », test « coupure et redémarrage » de F413 (le ménage de `files/tmp/` au démarrage existe déjà), écriture dans les blobs, identifiants, `GET /previews`.
  - **Revues** : `code-review` (un JPEG était lu en mémoire avant le contrôle de ses côtés : corrigé, lecture en flux) et `security-review` (aucune faille) par le dev ; diff relu par l'orchestrateur.
- [x] **T145** — Client : carte, spoiler, avertissement, « Masquer » (dev senior, normale).
  - **Fait le 21/12/2026** : état de l'aperçu avec le message (`state/link_previews.rs`), décision « montré ou non » (`app/model/link_previews.rs`), vue `LinkPreviewView` (`app/view/link_preview.rs`), carte (`views/link_preview.rs`), boîte d'avertissement partagée avec la fiche de membre (`views/link_warning.rs`), case « Masquer les aperçus de liens », fonctionnalité désactivée, catalogue `i18n/link_previews.rs`.
  - **Exigences** : F383, F384, F385, F387, F391, F393, F396, F415, F418, F427 (tests de structure : seuls la boîte et les liens du texte ouvrent un lien, aucune image par adresse).
  - **Reste** : images (T147 : la carte est sans miniature, l'image directe n'est pas dessinée), croix et bandeau (T149), réglages (T150).
  - **Non vérifié** : rien n'a été vu à l'écran (essais T145.1 à T145.10).
  - **Revue** : `code-review` par le dev ; liste des fichiers et rapport lus par l'orchestrateur.
- [x] **T146** — Serveur : aperçus dans le chat (dev senior, sensible).
  - **Fait le 22/12/2026** : migration `0021` (`link_previews`, déclencheurs de `refs`, index) et magasin SQLite et mémoire ; `link_preview/` : `limits` (débit par membre, échecs, domaines fermés), `queue` (4 à la fois, 2 par domaine, 2 par adresse, 32 en attente, 30 s), `gate` (passage demandé avant chaque connexion), `pipeline` (page, image, oEmbed, miniature), `prepare`, `publish`, `service`, `serve`, `store`, `stored`, `frame`, `log`, `settings` ; `rights/previews.rs` (lire) ; demande déposée après la diffusion du message ; `link_preview` rempli partout où un message est rendu ; `GET /previews/<id>` ; ramassage des images avec le message ; `link_previews_bytes` ; fonctionnalité annoncée activée ; arrêt qui coupe les chargements. `outbound` gagne `Opened::send_once()` (`Step::Response` ou `Step::Redirect`).
  - **Exigences** : F381, F382, F389 à F392, F402, F404 à F406, F409, F410, F413, F414, F417, F419 à F425, F428 (lecture) ; tests dans `tests/link_preview_{chat,loading,limits,steps,storage,reading,failures,log}.rs`, `queue_tests.rs`, `limits_tests.rs`, `store_tests.rs`, `frame_tests.rs`.
  - **Renvoi (un)** : test `search_migration` en échec ; F421 et F422 ne valaient pas pour une redirection ni pour une miniature (corrigé : chaque saut demande le passage pour son domaine et ses adresses, un domaine fermé n'est contacté par aucun saut, un échec est compté contre le domaine contacté) ; trois fichiers au-dessus de 400 lignes (`server/options.rs`, `chat/read_state.rs`, `rights/voice.rs` sortis) ; test de temps de l'analyseur repris jusqu'à 5 séries.
  - **Reste à T148** : retrait, modification, réglages en base et dans le fichier (les réglages sont lus par `PreviewSettingsReader`, fixes pour l'instant) ; tests de retrait de F423 et F428.
  - **Revues** : `code-review` et `security-review` par le dev (aucune faille) ; migration, pipeline, préparation, publication, droits et écriture relus par l'orchestrateur.
- [x] **T147** — Client : images d'aperçu (dev senior, normale).
  - **Fait le 22/12/2026** : `PictureId { File, Preview }` remplace `FileId` dans toute la chaîne des images ; `Remote::Preview` demande `GET /previews/<id>` ; miniature de la carte à droite (boîte de 80 pt, place réservée) ; image directe dessinée comme une pièce jointe et ouverte dans la visionneuse sans les actions d'un fichier ; décodage par `decode_still` et ses plafonds ; aucune image demandée quand l'aperçu est masqué.
  - **Exigences** : F386, F388, F393, F396, F427.
  - **Non vérifié** : rien n'a été vu à l'écran ni essayé contre le vrai serveur (essais T147.1 à T147.9 ; le bout en bout est à T150).
  - **Revue** : `code-review` par le dev ; liste des fichiers et rapport lus par l'orchestrateur.
- [x] **T148** — Serveur : retrait, modification, réglages (dev senior, sensible).
  - **Fait le 22/12/2026** : `remove_link_preview` (`chat/previews.rs`, droit dans `rights/previews.rs`), `link_preview_moderated` à l'auteur seul ; modification du premier lien (`chat/store/edit.rs`) ; migration `0022` (`settings.link_previews`, `link_preview_domains`) ; `link_preview/domains.rs` et `admin.rs` ; `[link_previews]` dans tout le chemin de la configuration (`Change::SetLinkPreviews`, `Change::SetLinkPreviewDomains`), commentaire de F400 dans le fichier ; désactivation qui cache tout et n'efface rien ; `PROTOCOL.md` à jour.
  - **Exigences** : F394, F395, F397 à F399, F400 (fichier), F423 et F428 (retrait), F424 (retrait) ; tests dans `tests/link_preview_{removal,edit,settings,config}.rs`, `domains_tests.rs`, `config/engine_tests/previews.rs`, `storage/migrations/tests_0022.rs`.
  - **À voir hors V1.9** : `mirror/startup.rs::empty_like` copie les autres réglages du fichier (`max_users`, `gif_library`, `[direct_messages]`…), qui ne seraient donc pas appliqués à une base neuve au premier démarrage ; relevé par le dev, non vérifié, non corrigé.
  - **Revues** : `code-review` et `security-review` par le dev (aucune faille) ; droits, retrait et migration relus par l'orchestrateur.
- [x] **T149** — Client : croix de retrait, bandeau (dev junior, simple).
  - **Fait le 22/12/2026** : croix au survol de la carte et de l'image directe pour l'auteur et pour un admin (rôle sur le serveur) ; `LinkPreviewIntent::Remove`, requête sans confirmation, clic qui n'ouvre pas la boîte du lien ; bandeau « Un admin a retiré l'aperçu d'un de vos messages. » avec le son de « Profil modifié par un admin » ; bandeau de refus.
  - **Exigences** : F394, F395 ; tests dans `app/model/tests/link_previews/removal.rs`.
  - **Non vérifié** : rien n'a été vu à l'écran (essais T149.1 à T149.7).
  - **Revue** : `code-review` par un agent Opus, trois corrections (zone de survol de l'image directe, commentaire, texte du bandeau rangé dans les catalogues d'alertes).
- [x] **T150** — Client : onglet d'admin, stockage, bout en bout (dev senior, normale).
  - **Fait le 22/12/2026** : onglet « Aperçus de liens » des admins (interrupteur, deux listes de domaines avec ajout et retrait, « n sur 100 », texte de F400, « Domaine invalide. ») ; ligne « Aperçus de liens » du stockage (écran et outils d'admin) ; tests de bout en bout dans `client-core/tests/link_previews.rs` et `link_preview_admin.rs` (serveur réel, faux site branché par `ServerOptions.outbound`).
  - **Exigences** : F389, F398 à F400, F427.
  - **Limite** : le test de F427 ne détecte qu'un client qui contacterait le lien local cité ; `site.example` n'existe que dans le faux réseau du serveur.
  - **Non vérifié** : rien n'a été vu à l'écran (essais T150.1 à T150.8).
  - **Revue** : `code-review` par le dev ; liste des fichiers et rapport lus par l'orchestrateur.
- [x] **T151** — MCP, bot, ligne de commande, documentation (dev senior, normale).
  - **Fait le 22/12/2026** : outils du MCP qui décrivent `[link_previews]` et le poids des aperçus sans jamais rendre leur contenu ; ligne de commande qui n'affiche ni l'aperçu d'un message ni les événements d'aperçu ; bot inchangé, prouvé par des tests ; `README.md`, `docs/MCP.md`, `docs/BOT.md`.
  - **Exigences** : F383, F400, F401 ; test de fuite `client-core/tests/admin_tools_link_previews.rs` (dix outils, douze appels).
  - **Non vérifié** : rien n'a été essayé avec un vrai LLM ni avec le binaire du MCP contre un vrai serveur.
  - **Revue** : `code-review` par le dev ; liste des fichiers et rapport lus par l'orchestrateur.
- [x] **T152** — Recette V1.9 et version `0.9.0-beta.1` (dev senior, recette vérifiée par l'orchestrateur).
  - **Fait le 22/12/2026** : [acceptance.md](acceptance.md) (F381 à F428 rapprochées de leurs tests, § 8 test par test) ; version `0.9.0-beta.1` (`Cargo.toml`, `Cargo.lock`, `README.md`), sans tag ; image Docker de 24,1 Mo (arm64), résolution de noms vérifiée ; tests ajoutés ou renforcés pour F402, F420, F421, F423, F424 et la ligne de stockage des outils d'admin.
  - **Mesure** : tas au plafond de décodage +97,9 Mio (cible 128) ; mémoire résidente +145,2 Mio pour un JPEG progressif CMYK de 2 828 × 2 828, au-dessus de la cible (choix X20).
  - **Vérification de l'orchestrateur** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 094 réussis, 0 échec, 1 ignoré ; les 48 exigences sont dans la recette et les 282 tests cités existent dans le code.

## État gardé dans le plan jusqu'au 29/12/2026

Textes d'origine, sortis de [PLAN.md](../PLAN.md). Ils datent du moment où ils ont été écrits.

**La V1.9 « Aperçus de liens » est codée et recettée sur papier** : T140 à T152 faites (étapes 80 à 86, le 21 et le 22/12/2026), exigences F381 à F428, protocole 10. Version `0.9.0-beta.1` dans `Cargo.toml`, tag `v0.9.0-beta.1` posé. Recette : [v1.9/acceptance.md](../v1.9/acceptance.md) ; tâches : [v1.9/history.md](../v1.9/history.md) ; choix : [v1.9/decisions.md](../v1.9/decisions.md).

**Dernier état vérifié (V1.9)** : `main` à `7f57417` (recette T152) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 094 réussis, 0 échec, 1 ignoré ; **CI verte sur `7f57417`** (run 50954279414, les six jobs), et avant sur `202b2e4`, `a652c85`, `3862019`, `6629b24`, `df441e2`, `b353b6d`. Le run de `202b2e4` (50881189585) avait d'abord échoué faute de runner macOS, relancé vert. Image Docker de 24,1 Mo (arm64). Un seul renvoi au dev sur toute la version (T146 : plafonds par domaine et domaines fermés non appliqués aux redirections ni aux miniatures, test de migration en échec).

**Rien de la V1.9 n'a été vu à l'écran ni essayé contre un vrai site** : trente-sept essais dans [v1.9/manual-tests.md](../v1.9/manual-tests.md), rangés dans [MANUAL-TESTS.md](../MANUAL-TESTS.md) (section 11 quinquies). Seul le prototype T140 a contacté de vrais sites. Choix à valider : les 34 de cadrage, P1, P2, P4, P6 et X1 à X20 ; le plus lourd est X20 (mémoire résidente de +145,2 Mio pour un JPEG progressif CMYK au plafond de décodage, tas à +97,9 Mio pour une cible de 128).

**Limites connues de la V1.9** : le test de F427 ne prouve pas grand-chose pour le lien qui reçoit l'aperçu ; une échéance atteinte pendant la résolution du nom d'une redirection est comptée contre le domaine précédent ; F416 et le code divergent sur un titre vide (pas d'aperçu, comme F384) ; `mirror/startup.rs::empty_like` copierait les autres réglages du fichier au premier démarrage sur une base neuve (relevé par T148, non vérifié). Détail dans [v1.9/acceptance.md](../v1.9/acceptance.md).

**Branche `proto/v1.9`** (prototype T140, `c43fe5d`) : poussée, jamais fusionnée.
