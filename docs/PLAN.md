# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
| `crates/client-cli` | Binaire `disvoice-cli` : client sans interface pour les tests d'intégration, les bots et le test de charge. |
| `crates/client` | Binaire `disvoice` : interface GPUI, ne contient que de l'UI au-dessus de `client-core`. |

Décisions :

- **Signalisation** : WebSocket sur TLS (rustls), messages JSON typés par un champ `type`. JSON pour rester lisible et compatible avec le futur client web.
- **TLS** : certificat auto-signé généré au premier démarrage et gardé dans le dossier de données. Le client épingle l'empreinte (comme SSH).
- **Identité** : paire de clés Ed25519. Le serveur envoie un défi aléatoire, le client le signe. Pas de mot de passe utilisateur.
- **Stockage** : SQLite via `rusqlite` (feature `bundled`), migrations numérotées embarquées dans le binaire.
- **Vocal** : SFU str0m, un seul port UDP, offre/réponse SDP échangées sur le WebSocket. Le serveur ne décode jamais l'Opus, il relaie les paquets RTP aux autres membres du canal.
- **Audio client** : cpal → gain → annulation d'écho → réduction de bruit → détection de voix → Opus → RTP. En réception : tampon de gigue adaptatif (20–60 ms) par locuteur → Opus → volume par utilisateur → mixage → cpal.
- **Bannissement** : par identité seule. **Licence** : AGPL-3.0-or-later (choisie le 28/11/2026, fichier `LICENSE`).
- **Docker** : build multi-étapes, binaire statique (musl), image finale minimale, données dans un volume `/data`.

## V1.5

Chat texte : mise en forme, liens, emojis et réactions, réponses, messages épinglés, recherche. Exigences F190 à F224 de [SPEC.md](SPEC.md), F30, F32, F33, F34, F35, F76, F112, F114, F115, F152, F153, F164, F168 à F171, F174, F177, F180 et F183 modifiées. Choix fonctionnels arrêtés : `SPEC-V1.5.md`. Protocole 5 : [PROTOCOL.md](PROTOCOL.md). Version : `0.5.0-beta.1`, puis `0.5.0-beta.2` avec les corrections de la séance du 10/12/2026 (T71 à T73 : F220 modifiée, F225 à F227 ajoutées).

Les essais à la main de la V1.2 à la V1.5 sont regroupés dans une seule liste, [ESSAIS.md](ESSAIS.md) (triée le 10/12/2026).

### Reprise — état au 10/12/2026

**La V1.5 est codée : T56 à T70 sont faits et sur `main`**, version `0.5.0-beta.1` dans `Cargo.toml`. Recette : [v1.5/recette.md](v1.5/recette.md), « Recette V1.5 ». Aucune tâche en cours, aucune branche à fusionner (prototypes sur `proto/v1.5`, non fusionnée, à garder pour mémoire).

**Reste à Bastien** :

- la séance d'essais à la main : [ESSAIS.md](ESSAIS.md), dans l'ordre de la liste. Rien de la V1.5 n'a été vu à l'écran après T63, sauf les captures de T56, T61 et T63 ;
- la mémoire du client avec un fil de 300 messages et le sélecteur d'emojis ouvert : non mesurée (T70.2 ; le prototype T56 ne tenait pas le critère) ;
- les « Choix à valider (V1.5) », à la fin de [v1.5/essais.md](v1.5/essais.md) ;
- le tag `v0.5.0-beta.1`, qui publie les binaires ; puis la ligne d'image Docker du README à passer en `0.5.0-beta.1`.

**Retours de la séance du 10/12/2026** : [v1.5/essais.md](v1.5/essais.md), « Retours de la séance ». RS1, RS3 et RS4 sont corrigés par T71, T72 et T73, ci-dessous (« Retours de la séance — T71 à T73 »), pour la version `0.5.0-beta.2`. RS2 (bouton des épinglés) est reporté dans [PISTES.md](PISTES.md) ; l'écran d'administration reste de côté.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations : la CI est restée rouge de T63 à T68 sans être regardée ;
- `the_relaunch_tells_the_previous_visit` dépend de l'horloge murale et a échoué une fois sur la CI (T63) ; corrigé le 10/12/2026 (la relance attend la milliseconde suivante) ;
- les secondes passes de correction de T63 à T69 n'ont pas été relues par un agent indépendant ; celle de T70 non plus.

### Architecture V1.5

Un nouveau crate, pas de nouveau binaire :

| Crate | Rôle |
| --- | --- |
| `crates/text` | Texte d'un message, en fonctions pures, sans E/S : analyse de la mise en forme, plages de code, liens, extrait sur une ligne, pliage (casse et accents), correspondance de recherche. Utilisé par `crates/server` (mentions hors du code, index et recherche) et par `client-core` (affichage, extraits, mots en évidence). |

- **Le texte ne change pas** : le serveur garde et envoie le texte tel qu'écrit (`MessageBody`, 2 000 caractères). La mise en forme est un affichage, décidé par le client à partir du texte et du réglage du canal. Activer ou désactiver la mise en forme d'un canal ne touche donc aucun message.
- **Analyseur** : `text::parse(&str) -> Document`, une liste de blocs (paragraphe, bloc de code, citation, liste à puces, liste numérotée) faits de morceaux (texte avec ses styles, code, lien, spoiler). Il ne refuse jamais rien. `text::plain(&str)` rend le même type pour un canal sans mise en forme (texte brut et liens). `text::excerpt` rend l'extrait sur une ligne, spoilers masqués. `text::code_ranges` rend les plages de code, pour les mentions (serveur et client).
- **Recherche** : `text::fold` plie un texte (minuscules, sans accents) et `text::words` le découpe en mots ; `text::matches(query, body)` est la règle de F221, la seule référence. Le serveur indexe les mots pliés de chaque message dans une table FTS5 (piste retenue par T57), tenue à jour dans la transaction qui écrit, modifie ou supprime le message. Quels canaux et quels messages un demandeur peut chercher est une fonction pure de `rights.rs` ; la requête SQL ne fait que l'appliquer.
- **Protocole 5** : types et messages dans `crates/protocol`, dont le type `Emoji` validé contre la table de la crate `emojis`. Ce qui dépend du lecteur (ma réaction, le message cité que je peux lire ou non) ne voyage que dans les réponses faites à ce lecteur ou dans une variante choisie pour lui par le hub, jamais dans un état partagé.
- **Stockage** : quatre migrations, une par tâche du serveur. `0005` (T59) : colonne `formatting` des canaux. `0006` (T60) : colonne `reply_to` des messages. `0007` (T62) : tables `reactions` et `pins`. `0008` (T64) : index de recherche, construit pour les messages existants.
- **Droits** : `rights.rs` reste le seul endroit qui décide : qui réagit, qui retire la réaction d'un autre, qui épingle, qui règle la mise en forme, ce qu'un lecteur voit d'un message cité, ce qu'il peut chercher.
- **Fichier miroir** : un champ facultatif par canal, `formatting = "enabled"` ou `"disabled"` (`config_version` reste à 2).
- **Client, logique** (`client-core`) : le document analysé et les extraits sont préparés dans les vues du modèle (`MessageView`), pas dans `crates/client`. Sont des fonctions pures testées : l'effet d'un bouton de la barre d'outils sur un brouillon et sa sélection, la complétion `:nom:`, l'état des spoilers révélés, l'état des réactions d'un message, la fenêtre de messages chargée et le saut (fil « aux derniers messages » ou « détaché » autour d'un message), ce qui compte comme une réponse qui me prévient, le contenu des panneaux « épinglés » et « résultats ».
- **Client, interface** (`crates/client`) : le message est dessiné avec `StyledText::with_runs` et `InteractiveText` (liens, spoilers) ; la saisie sur une ligne (`text_input/`) gagne une variante à plusieurs lignes ; le sélecteur d'emojis est une vue à part, virtualisée ; la colonne de droite montre les membres, les épinglés ou les résultats. Le dessin, la saisie, le sélecteur et le saut sortent de T56.
- **Traduction** : un type de message par domaine nouveau (`i18n/formatting.rs`, `reactions.rs`, `replies.rs`, `pins.rs`, `search.rs`), pour que deux tâches parallèles ne se croisent que sur `i18n/mod.rs`.
- **Bot et MCP** : ils suivent le protocole 5 sans rien y ajouter. Les réponses du bot, écrites en Markdown par le modèle, s'affichent mises en forme.

### Prototypes et replis

Code jetable, dans des `examples/` sur une branche `proto/v1.5` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.5/decisions.md](v1.5/decisions.md). Relevé du 09/12/2026 dans les sources de GPUI 0.2.2 : `StyledText::with_runs` (une police par plage), `InteractiveText` (clic et infobulle par plage), `ScrollHandle::scroll_to_item` et `WrappedLineLayout::closest_index_for_position` existent ; aucun champ de saisie à plusieurs lignes n'est fourni. Les fichiers de Geist embarqués n'ont pas d'italique. SQLite embarqué : 3.54.1, FTS5 compilé (`libsqlite3-sys` 0.40.0).

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T56** — texte riche, saisie et emojis dans GPUI | (a) Fil de 300 messages de 500 caractères mêlant les 8 mises en forme, des liens, des emojis et des mentions, fenêtre de 1440×900. (b) Saisie à plusieurs lignes, brouillon de 2 000 caractères sur 40 lignes. (c) Sélecteur avec tous les emojis de la table et sa recherche. (d) Saut à un message du fil | (a) 8 mises en forme sur 8 distinctes sur une capture, en clair et en sombre ; défilement piloté : intervalle p95 entre deux dessins < 16,7 ms ; 0 dessin en 10 s fenêtre au repos ; moins de 30 Mo ajoutés ; 20 clics programmés sur 20 tombent sur le bon lien ou le bon spoiler. (b) Frappe → dessin p95 < 16,7 ms ; 50 clics programmés sur 50 placent le curseur au bon caractère, lignes repliées comprises ; flèches haut et bas, sélection sur plusieurs lignes. (c) Ouverture < 100 ms ; frappe → dessin p95 < 16,7 ms ; moins de 20 Mo ajoutés après avoir parcouru toute la grille. (d) 20 sauts sur 20 amènent le message visé dans la zone visible | Italique : fichiers italiques de Geist embarqués, sinon italique de la police du système. Code : fond seul, même police. Liens et spoilers dans la ligne : un lien par ligne sous le message, un bouton « Afficher les spoilers » par message. Défilement ou mémoire : liste virtualisée (`list` de GPUI), puis fil borné aux 100 derniers messages affichés. Dessin au repos : spoiler et survol sans état animé, sinon vue du message mise en cache. Saisie : repli des lignes calculé mot à mot par nous, puis pas de repli automatique (une ligne longue défile). Saut : défilement calculé par nous depuis les hauteurs mesurées des messages, puis fil rechargé centré sur le message visé. Emojis : une catégorie affichée à la fois, puis recherche seule, sans grille. Emojis sous Windows (essai à la main) : police d'emojis du système donnée en police de repli, sinon emojis en noir et blanc acceptés |
| **T57** — recherche dans SQLite | Base d'un million de messages (80 caractères en moyenne, vocabulaire français accentué, 20 canaux dont 5 « depuis l'arrivée » et 2 réservés), SQLite du workspace. Pistes : (A) table FTS5 des mots pliés, requêtes par préfixe ; (B) colonne du texte plié, `LIKE`, puis filtre par `text::matches` | Page de 25 résultats : p95 < 100 ms pour un mot fréquent, un mot rare et trois mots, sur « ce canal » et « tout le serveur », droits appliqués. Envoi d'un message alourdi de moins de 1 ms en médiane ; pendant 10 recherches par seconde, p95 de l'envoi < 50 ms. Base alourdie de moins de 50 %. Index construit en moins de 60 s. Mémoire du serveur < 256 Mo pendant la recherche. Sur 1 000 requêtes tirées au hasard, 0 écart avec `text::matches` | Piste B. Puis une connexion SQLite de lecture à part, si c'est l'envoi qui cède. Puis recherche bornée aux 200 000 messages les plus récents, écrite comme une limite connue et soumise à Bastien |

**Résultat de T57 (09/12/2026)** : piste A retenue (table FTS5 des mots pliés, `tokenize='ascii', detail=none, prefix='2'`, connexion unique), aucun repli. Tous les critères tenus sur un million de messages, juste après `optimize` comme sur un index qui a vécu sans. Chiffres, schéma, requête et consignes pour T58 et T64 dans [v1.5/decisions.md](v1.5/decisions.md), « V1.5 — mesures des prototypes ».

**Résultat de T56 (09/12/2026)** : fil en `list` virtualisée de GPUI (le conteneur défilant ordinaire échoue sur la mémoire et sur la frappe), saisie maison sans repli, saut par `ListState::scroll_to` (message visé en haut), italique par le fichier `Geist-Italic.ttf`, code en `GeistMono-Regular.ttf`. **Sélecteur d'emojis : critère de mémoire non tenu, et aucun repli du tableau ne le tient** (environ 70 Ko par emoji distinct dessiné, jamais rendus par GPUI 0.2.2 : +45 Mo pour la plus grosse catégorie, +134 Mo une fois tous les emojis vus). T66 applique « une catégorie à la fois, plus la recherche » et la limite est soumise à Bastien ([v1.5/essais.md](v1.5/essais.md)). Chiffres et consignes pour T61, T63, T65 et T66 dans [v1.5/decisions.md](v1.5/decisions.md), « V1.5 — mesures des prototypes ».

T56 est mesuré sous macOS par l'agent. Le rendu sous Windows (emojis en couleur, italique, police du code) et la composition au clavier (accent mort, `´` puis `e`) sont des essais à la main ([v1.5/essais.md](v1.5/essais.md)) : la V1.5 ne les attend pas (règle du 29/11/2026), et le repli du tableau s'applique à la tâche concernée si un essai échoue.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 37 | T56 — prototype : texte riche, saisie, emojis | T57 — prototype : recherche |
| 38 | T58 — crate `text` | T59 — protocole 5, historique ancré, mise en forme par canal |
| 39 | T60 — serveur : réponses, mentions hors du code | T61 — client : affichage de la mise en forme, liens, option du canal |
| 40 | T62 — serveur : réactions et épinglés | T63 — client : saisie à plusieurs lignes et barre d'outils |
| 41 | T64 — serveur : recherche | T65 — client : saut à un message |
| 42 | T66 — client : emojis et réactions | T67 — client : épinglés et colonne de droite |
| 43 | T68 — client : réponses | T69 — client : recherche |
| 44 | T70 — recette V1.5 et version 0.5.0-beta.1 | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.5/tNN`), les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T59), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Croisements connus, de quelques lignes chacun. Une tâche qui crée un module le déclare dans le fichier parent (`state/mod.rs`, `app/model/mod.rs`, `app/view/mod.rs`, `app/composer.rs`, `views/mod.rs`) et ajoute l'envoi de ses requêtes dans `servers/` : ces lignes font partie de ses fichiers, même quand sa liste ne les nomme pas, et se croisent aux étapes 42 et 43.

- Étapes 38 à 41 : aucun. À l'étape 38, T59 ne dépend pas de `crates/text` ; de l'étape 39 à l'étape 41, un agent est sur le serveur et l'autre sur le client.
- Étape 42 : `app/intent.rs`, `i18n/mod.rs` (un catalogue ajouté par tâche), `app/model/events.rs` (chacun y remplace ses bras ignorés), `state/chat.rs` (réactions de `history` pour T66, épingle des messages chargés pour T67), `app/view/chat.rs` et `views/message.rs` (pastilles et « Réagir » pour T66, marque et « Épingler » pour T67).
- Étape 43 : `app/intent.rs`, `i18n/mod.rs`, `app/model/events.rs`, `views/chat.rs` (bande de réponse pour T68, barre de recherche de l'en-tête pour T69).

### Refus à la relecture

Ceux de la V1.2, de la V1.3 et de la V1.4 s'appliquent ([v1.2/plan.md](v1.2/plan.md), [v1.3/plan.md](v1.3/plan.md), [v1.4/plan.md](v1.4/plan.md)), avec `SPEC-V1.5.md` comme périmètre. Deux sont levés : « un changement dans `crates/protocol`, `crates/server` » (V1.4 ; la chaîne audio et la chaîne vidéo de la même puce restent refusées) et « une dépendance ajoutée au serveur » (V1.3), remplacé ci-dessous. S'ajoutent :

- Le texte d'un message modifié par le serveur, ou par le client après la saisie (signes retirés, emoji remplacé par son nom, extrait gardé en base). Le nettoyage d'un collage à son insertion dans le brouillon (F197) n'en est pas un.
- Une règle de texte (mise en forme, plage de code, lien, extrait, pliage, correspondance) écrite ailleurs que dans `crates/text`, ou écrite deux fois.
- Un message cité, un épinglé, une réaction ou un résultat de recherche envoyé à quelqu'un qui ne peut pas lire le message, ou un droit de la V1.5 décidé ailleurs que dans `rights.rs`.
- Une limite tenue par le client seul : 5 emojis par message, 50 épinglés par canal, une réaction par personne et par emoji, taille d'une trame.
- Un lien dont le texte affiché n'est pas l'adresse ouverte, ou une adresse contactée par le client ou le serveur.
- Une mise en forme, un emoji ou une réaction hors de `SPEC-V1.5.md` : titres, tableaux, images, couleurs dans le code, souligné, emoji personnalisé, aperçu de lien.
- Une dépendance ajoutée, au serveur comme au client, sans ligne dans [v1.5/decisions.md](v1.5/decisions.md) ; une dépendance du serveur autre que `emojis` et `unicode-normalization`, ou l'image Docker au-dessus de 50 Mo.
- Une tâche construite sur un prototype sans ses chiffres, ou sur une piste que le prototype a écartée.
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été : essais dans [v1.5/essais.md](v1.5/essais.md), chiffres « non mesuré » sinon.

### Étape 37 — Prototypes (2 agents)

T56 et T57 sont faits : voir [v1.5/historique.md](v1.5/historique.md).

T62 à T70 sont faits : voir [v1.5/historique.md](v1.5/historique.md).

### Retours de la séance — T71 à T73

Corrections des retours RS1, RS3 et RS4 de [v1.5/essais.md](v1.5/essais.md). Client seul : ni `crates/protocol`, ni `crates/server`, ni `crates/text` ne changent. Version `0.5.0-beta.2` et tag `v0.5.0-beta.2` une fois les trois tâches fusionnées et la CI verte.

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 45 | T71 — barre de recherche dans la barre de titre (RS1) | T72 — raccourcis de saisie (RS3) |
| 46 | T73 — actions d'un message (RS4), lancée dès que T71 est fusionnée | — |

Un worktree par agent. T72 ne croise personne (`text_field`, `keys.rs`, `text_input/`). T71 et T73 se suivent parce qu'elles touchent toutes deux `icons.rs`, `app/intent.rs` et `i18n/mod.rs`.

Refus à la relecture, en plus de ceux de la V1.5 : un changement dans `crates/protocol`, `crates/server` ou `crates/text` ; une règle (droit à une action, portée, découpage en mots, historique d'annulation) écrite dans `crates/client` ; un texte affiché hors des catalogues `i18n` ; RS2 ou l'écran d'administration touchés.

- [ ] **T71** — Client : barre de titre dessinée par le client, avec la barre de recherche (RS1, revu par Bastien le 10/12/2026 sur une maquette). F220 modifiée, F228, F183, F222.
  - **Fichiers** : `client-core/src/app/model/search/`, `app/model/side.rs`, `app/view/side.rs`, `app/view/search.rs`, `app/intent/` (recherche), `app/focus.rs`, `i18n/search.rs` (et `fr/`, `en/`) ; `crates/client/src/views/top_bar.rs` (barre), `views/chat.rs` (en-tête, d'où la barre part), `views/search_results.rs`, `views/side_panel.rs`, `icons.rs`, `assets/icons/search.svg` (nouveau).
  - **Barre de titre (F228)** : la fenêtre principale perd la barre de titre native. Sa rangée du haut, dessinée par le client, sert de barre de titre partout (accueil, « Vos serveurs », serveur ouvert) : elle se glisse pour déplacer la fenêtre, un double-clic l'agrandit, et les boutons de la fenêtre s'y fondent (ceux du système sous macOS, avec la place qu'il leur faut à gauche ; réduire, agrandir, fermer dessinés par le client à droite sous Windows, par les zones de contrôle de GPUI). Les fenêtres du partage d'écran ne changent pas. Fichiers en plus : `crates/client/src/main.rs` (options de la fenêtre), `root.rs`, `shell.rs`.
  - **Contenu** : la barre de recherche quitte l'en-tête du chat pour la barre de titre de la fenêtre, centrée, assez large pour se lire, avec une loupe et l'invite « Rechercher dans {serveur} ». Elle n'existe que si un serveur est ouvert (cachée sur l'accueil). Entrée lance la recherche ; les résultats restent dans la colonne de droite. Les pastilles « Ce canal » / « Tout le serveur » sont en haut des résultats ; un clic sur l'une relance tout de suite la recherche affichée avec cette portée. Pas de loupe ni de pastilles dans l'en-tête du chat. Le reste de F222 et F224 ne change pas : résultats gardés au changement de canal, « Fermer » et Échap rendent la colonne aux membres, vident la barre et rendent le focus à la zone d'écriture.
  - **Tests** : barre présente avec un serveur ouvert, absente sur l'accueil ; invite au nom du serveur ; changement de portée qui relance la recherche affichée (première page, une seule demande en route) et qui ne lance rien sans recherche ; épinglés → résultats → épinglés ; changement de canal qui garde les résultats, changement de serveur qui les ferme et vide la barre ; Échap ; les tests de T69 passent toujours, adaptés.
  - **Refusé si** : il reste un champ de recherche ou des pastilles dans l'en-tête du chat ; la fenêtre ne se déplace plus par sa barre de titre autour du champ ; l'état de la recherche est tenu dans `crates/client`.
  - **Dépend de** : T69.

- [ ] **T72** — Client : raccourcis de saisie d'un champ texte ordinaire (RS3). F225.
  - **Fichiers** : `client-core/src/app/text_field.rs` et `app/text_field/`, `app/model/input.rs`, `app/intent/` (saisie) ; `crates/client/src/keys.rs`, `text_input/`.
  - **Contenu** : pour tous les champs (zone d'écriture, recherche, formulaires) : déplacement, sélection et effacement par mot ; par ligne et par texte ; Maj + Début / Fin ; annuler et rétablir, par champ ; double-clic sur un mot, triple-clic sur une ligne. Raccourcis de macOS et de Windows, chacun sur sa plateforme. Le découpage en mots et l'historique d'annulation sont des fonctions pures de `client-core`.
  - **Tests** : chaque mouvement, sélection et effacement, sur une et sur plusieurs lignes, avec accents, emojis et ponctuation ; champ masqué (mot de passe) ; annuler et rétablir (frappe groupée, collage, bouton de la barre d'outils, composition au clavier, limite de l'historique, rétablir perdu après une frappe) ; double et triple clic ; les raccourcis existants (⌘B, ⌘I, Maj+Entrée, complétions) marchent toujours.
  - **Refusé si** : un champ masqué laisse voir où sont ses mots ; un raccourci ne vaut que pour la zone d'écriture ; une allocation par frappe proportionnelle à tout l'historique.
  - **Dépend de** : T63.

- [ ] **T73** — Client : actions d'un message (RS4). F226, F227.
  - **Fichiers** : `client-core/src/app/model/` (menu ouvert, copie), `app/view/chat.rs` et types des actions, `app/intent/`, `app/dismiss.rs`, `i18n/` (catalogue `actions.rs` nouveau ou `chat.rs`) ; `crates/client/src/views/message.rs`, `views/message_actions.rs` (nouveau : barre et menu), `chat_list/`, `icons.rs`, `assets/icons/` (répondre, modifier, supprimer, copier, désépingler).
  - **Contenu** : les liens texte « Réagir », « Répondre », « Modifier », « Épingler », « Supprimer » disparaissent. Au survol, une barre d'icônes flotte en haut à droite du message : Réagir, Répondre, Modifier, « … », avec infobulles. Le clic droit sur le message, ou « … », ouvre un menu (icône et texte) : Réagir, Répondre, Modifier, Épingler ou Désépingler, Copier le texte, puis Supprimer à part, en rouge. « Copier le texte » met dans le presse-papiers le texte tel qu'écrit. Les droits ne changent pas : la liste des actions permises vient de `client-core`, la même pour la barre et le menu.
  - **Tests** : actions offertes selon le rôle et l'auteur (membre sur son message, sur celui d'un autre, admin), message épinglé ou non, hors ligne ; un seul menu ouvert à la fois ; fermeture par un choix, Échap (avant la liste des pseudos, le sélecteur, la modification et la bande), changement de canal, message supprimé ; « Copier le texte » rend le texte brut d'un message mis en forme, spoiler compris.
  - **Refusé si** : une action interdite paraît dans la barre ou le menu ; la barre déplace le texte du message quand elle apparaît ; un dessin au repos (fenêtre immobile) ajouté par le survol.
  - **Dépend de** : T66, T67, T68, T71.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite, pousse sur `main`, puis lance la tâche suivante.
