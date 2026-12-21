# Disvoice V1.9 — Tâches terminées

Partie V1.9 de [HISTORIQUE.md](../HISTORIQUE.md).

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

