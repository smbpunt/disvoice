# Disvoice V1.13 — Plan d'implémentation

Partie V1.13 de [PLAN.md](../PLAN.md). Toutes les tâches sont faites : [historique.md](historique.md).

## V1.13

« Thèmes » : trois thèmes de plus, thèmes importés, thème de serveur. Exigences F490 à F513 de [v1.13/exigences.md](exigences.md) ; F80, F81, F90, F156, F157, F159 à F161, F171, F176, F181, F255, F259, F262 et F439 étendues. Choix fonctionnels arrêtés : `docs/v1.13/spec.md`, qui fait foi. Choix techniques, valeurs des thèmes et choix de cadrage à valider : [v1.13/decisions.md](decisions.md). Commence quand la V1.12 est finie. Deux livraisons, chacune avec sa version : `0.13.0-beta.1` (thèmes et import, sans toucher au protocole ni au serveur), puis `0.13.0-beta.2` (thème de serveur, protocole 13).

F493 (« Clair » et « Sombre » ne bougent pas) et F511 (sortir d'un thème illisible) sont exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : la maquette est une direction artistique ; aucune fonctionnalité n'est ajoutée ; ni « Cyberpunk » ni « Tron » dans le produit ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.13/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande.

**Polices** : Bastien a accepté le 24/12/2026 le téléchargement d'Instrument Serif 400 et de Geist Mono Medium, pour T191.

### Architecture V1.13

Un crate de plus, `crates/theme`, pur. Pas de nouveau binaire, pas de nouveau port.

- **`crates/theme`** : clés, types validés, lecture TOML, liste des problèmes, contraste, bornes de l'image, les cinq thèmes intégrés (`themes/*.toml`, en `include_str!`) et l'exemple de la documentation. Ni E/S, ni gpui, ni décodage d'image. Pris par `client`, `client-core` (en option, comme `crates/text`) et `server`.
- **Client, modèle** (`client-core/app`) : `themes/` (nouveau) : bibliothèque des thèmes importés, choix, repli sur « Système » ; `themes/shown.rs` (pur) : la seule règle qui dit quel thème s'applique, d'après l'écran, le panneau et « Ignorer » ; `themes/server.rs` : copies des thèmes de serveur, sur le modèle de `server_photos/` ; `backdrop/drift.rs` (pur) : position des taches et règle « le fond bouge-t-il ? ». `Appearance` ne désigne plus que le thème du système.
- **Client, interface** : `theme/` convertit un thème du crate en couleurs gpui, un seul thème appliqué à la fois ; `backdrop.rs` dessine taches, motifs et image du thème appliqué ; `views/appearance.rs` a le menu (`views/select.rs` de T167), l'aperçu et l'import ; `views/admin_theme.rs` (nouveau).
- **Système** (`crates/platform`) : `motion/` (nouveau) lit « moins d'animations », sur le modèle de `quiet/`.
- **Serveur** : `server_theme/` (nouveau), sur le modèle de `server_photo/` ; `rights/server_theme.rs`, seul point de contrôle, avec `Action::ManageServer` ; route `GET /themes/<ThemeId>` ; annonces dans le même tour que l'atténuation. Migration `0025` : table `server_theme` à une ligne, déclencheurs sur `blobs`, table `uploads` reconstruite avec la cible de plus.

### Protocole 13

- **Types** : `ThemeId` (32 hexa, neuf à chaque import) ; `ThemeValues` (texte de 1 à 16 384 octets, sans caractère de contrôle hors fins de ligne et tabulations) ; `ServerTheme` : `{ id, values, background: { size, format: "png" | "jpeg", width, height } | null }`.
- **Envoi de l'image** : `UploadTarget` gagne `theme_background` ; `UploadContent::Background { format, width, height }`, côtés de 1 à 2 560, 1 Mio au plus.
- **Instantané** : `theme: ThemeId | null`. **Stockage** : `server_theme_bytes`.
- **Client → serveur**, sous `ClientMessage::Theme(ThemeRequest)` : `set_server_theme { values, background: UploadId | null }` et `remove_server_theme` (admin) ; `fetch_server_theme`.
- **Serveur → client**, sous `ServerMessage::Theme(ThemeEvent)` : `server_theme { request_id, theme: ServerTheme | null }` au demandeur ; `server_theme_changed { theme: ThemeId | null }` à tous.
- **HTTP** : `GET /themes/<ThemeId>`, l'image de fond, avec le jeton de session ; `404` si le thème est inconnu, remplacé, retiré ou sans image.
- **Refus** : `forbidden`, `unknown_upload`, `upload_incomplete`, `not_an_image`, `not_found`, `storage_quota_reached`, et deux codes nouveaux : `invalid_theme` et `background_too_large`. `invalid_theme` aussi quand les valeurs nomment une image sans `background`, ou l'inverse. `fetch_server_theme` sans thème répond `null`. Un refus garde l'ancien thème.

### Prototype et replis

Code jetable, branche `proto/v1.13`, jamais fusionnée ; les mesures entrent dans [v1.13/decisions.md](decisions.md). La partie à faire à la main ne bloque aucune tâche (règle du 29/11/2026).

**T188 — fond animé.** Niveau : dev senior. Le fond de « Néon » en taches qui dérivent à 12 images par seconde, dans le vrai client, salon chargé. Sur ce Mac, machine libre ; sous Windows, un petit programme par Bastien.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| Processeur et carte graphique, fond animé contre fixe, fenêtre en grand | moins de 3 % d'un cœur et de 5 % de la carte en plus | 8 images par seconde ; fond figé pendant une vidéo ; fixe par défaut sous Windows, sur décision de Bastien |
| Fenêtre au second plan, réduite, couverte | aucune image dessinée par le fond | — |
| Vidéo 1080p60 regardée en même temps | aucune image perdue de plus | fond figé pendant une vidéo |
| 50 changements de thème, image de fond comprise | mémoire stable, client sous 150 Mo | image réduite à 1 920 pixels |
| Mouvement vu à l'œil | fluide, discret | dérive plus lente |

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 105 | T188 — prototype : fond animé | T189 — `crates/theme` |
| 106 | T190 — client : les thèmes actuels en fichiers | T193 — système : moins d'animations |
| 107 | T191 — client : trois thèmes, clés, polices | T192 — client : fond |
| 108 | T194 — client : import | T196 — documentation : créer un thème |
| 109 | T195 — client : menu, aperçu ; version `0.13.0-beta.1` | — |
| 110 | T197 — protocole 13 | — |
| 111 | T198 — serveur : thème du serveur | — |
| 112 | T199 — client : thème de serveur | — |
| 113 | T200 — client : import par l'admin | — |
| 114 | T201 — recette V1.13 et version `0.13.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.13/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 107 : `theme/mod.rs`. T191 a les couleurs, les ombres et les polices ; T192 n'y ajoute que le fond. T191 fusionne en premier.
- Étape 106 : `interface_prefs.rs` est à T190 seul ; T193 ne touche que `platform` et son trait.

**Niveaux** : T189, T197, T198 et T199 sont **sensibles** (vérification partagée avec le serveur, protocole, droits, base, contenu reçu d'un serveur). T190 à T195 et T200 sont **normales** ; pour T190, l'orchestrateur lit en plus les tests d'identité. T196 est **simple**. T188 et T201 vont à un dev senior.

**Windows** : T193 passe par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** : `theme/metrics.rs`, `app/runtime/execute.rs`, `app/model/events.rs`, `protocol/messages/client.rs`, `messages/server.rs`, `server/view.rs`, `app/view/types.rs`, `app/panels/settings.rs`, `main.rs`, `views/widgets.rs` (relevé avant la V1.12, à refaire) ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : thèmes et import**

**Seconde livraison : thème de serveur**

### Refus à la relecture

Ceux des versions précédentes s'appliquent, avec `docs/v1.13/spec.md` comme périmètre. S'ajoutent :

- « Clair » ou « Sombre » qui change ailleurs qu'à l'anneau d'un prioritaire ; un test d'identité avec une tolérance.
- Une couleur, une ombre ou une police écrite dans une vue ; un `if` sur le nom d'un thème.
- Une taille, un rayon ou une disposition qui dépend du thème.
- Une animation à la cadence de l'écran ; une minuterie qui tourne quand le fond ne bouge pas ; `refresh_windows` pour animer.
- Une image rendue deux fois à l'atlas, ou libérée ailleurs que par la vue qui la dessine.
- Une seconde vérification écrite à part de `crates/theme`, au client ou au serveur ; un import qui s'arrête au premier problème.
- Un second endroit qui décide du thème affiché, hors de `themes/shown.rs`.
- Un thème de serveur appliqué sans avoir été revérifié par le client ; les valeurs d'un thème dans l'instantané.
- Du CSS, du code, une adresse ou un chemin dans un thème ; une police importée.
- « Cyberpunk » ou « Tron » dans le client, le code ou `docs/THEMES.md`.
- Une clé absente acceptée dans un thème du format courant ; une clé ajoutée sans clé de reprise (F513) ; un champ ou un chemin gardé pour un ancien client.
- Hors périmètre : bibliothèque en ligne, éditeur, dossier de dépôt au serveur, couleur d'accent au choix, version claire des trois thèmes, clé de thème dans `disvoice.toml`.
