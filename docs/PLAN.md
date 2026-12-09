# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées (V1, V1.1, V1.2, V1.3, puis V1.4), avec l'architecture de la V1.1 |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes |
| [ESSAIS.md](ESSAIS.md) | Tout ce que Bastien doit essayer à la main, avec les commandes et les chiffres à relever |
| [RECETTE.md](RECETTE.md) | Recettes V1 et V1.1, et ce qui ne se vérifie pas automatiquement |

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

Chat texte : mise en forme, liens, emojis et réactions, réponses, messages épinglés, recherche. Exigences F190 à F224 de [SPEC.md](SPEC.md), F30, F32, F33, F34, F35, F76, F112, F114, F115, F152, F153, F164, F168 à F171, F174, F177, F180 et F183 modifiées. Choix fonctionnels arrêtés : `SPEC-V1.5.md`. Protocole 5 prévu : section « V1.5 — prévu » de [PROTOCOL.md](PROTOCOL.md). Version visée à la fin : `0.5.0-beta.1`.

La V1.4 reste en attente des essais à la main de Bastien (section suivante) : la V1.5 ne les attend pas.

### Reprise — état au 09/12/2026

V1.5 préparée : spec, plan, protocole prévu et décisions écrits, relus trois fois par un sous-agent Opus (détail dans [DECISIONS.md](DECISIONS.md), « V1.5 — relecture de la spec et du plan »). Aucune tâche commencée, aucun code écrit. Première étape : 37 (T56 et T57, les deux prototypes). Tâches T56 à T70.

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

Code jetable, dans des `examples/` sur une branche `proto/v1.5` qui n'est pas fusionnée. Seules les mesures entrent dans [DECISIONS.md](DECISIONS.md). Relevé du 09/12/2026 dans les sources de GPUI 0.2.2 : `StyledText::with_runs` (une police par plage), `InteractiveText` (clic et infobulle par plage), `ScrollHandle::scroll_to_item` et `WrappedLineLayout::closest_index_for_position` existent ; aucun champ de saisie à plusieurs lignes n'est fourni. Les fichiers de Geist embarqués n'ont pas d'italique. SQLite embarqué : 3.54.1, FTS5 compilé (`libsqlite3-sys` 0.40.0).

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T56** — texte riche, saisie et emojis dans GPUI | (a) Fil de 300 messages de 500 caractères mêlant les 8 mises en forme, des liens, des emojis et des mentions, fenêtre de 1440×900. (b) Saisie à plusieurs lignes, brouillon de 2 000 caractères sur 40 lignes. (c) Sélecteur avec tous les emojis de la table et sa recherche. (d) Saut à un message du fil | (a) 8 mises en forme sur 8 distinctes sur une capture, en clair et en sombre ; défilement piloté : intervalle p95 entre deux dessins < 16,7 ms ; 0 dessin en 10 s fenêtre au repos ; moins de 30 Mo ajoutés ; 20 clics programmés sur 20 tombent sur le bon lien ou le bon spoiler. (b) Frappe → dessin p95 < 16,7 ms ; 50 clics programmés sur 50 placent le curseur au bon caractère, lignes repliées comprises ; flèches haut et bas, sélection sur plusieurs lignes. (c) Ouverture < 100 ms ; frappe → dessin p95 < 16,7 ms ; moins de 20 Mo ajoutés après avoir parcouru toute la grille. (d) 20 sauts sur 20 amènent le message visé dans la zone visible | Italique : fichiers italiques de Geist embarqués, sinon italique de la police du système. Code : fond seul, même police. Liens et spoilers dans la ligne : un lien par ligne sous le message, un bouton « Afficher les spoilers » par message. Défilement ou mémoire : liste virtualisée (`list` de GPUI), puis fil borné aux 100 derniers messages affichés. Dessin au repos : spoiler et survol sans état animé, sinon vue du message mise en cache. Saisie : repli des lignes calculé mot à mot par nous, puis pas de repli automatique (une ligne longue défile). Saut : défilement calculé par nous depuis les hauteurs mesurées des messages, puis fil rechargé centré sur le message visé. Emojis : une catégorie affichée à la fois, puis recherche seule, sans grille. Emojis sous Windows (essai à la main) : police d'emojis du système donnée en police de repli, sinon emojis en noir et blanc acceptés |
| **T57** — recherche dans SQLite | Base d'un million de messages (80 caractères en moyenne, vocabulaire français accentué, 20 canaux dont 5 « depuis l'arrivée » et 2 réservés), SQLite du workspace. Pistes : (A) table FTS5 des mots pliés, requêtes par préfixe ; (B) colonne du texte plié, `LIKE`, puis filtre par `text::matches` | Page de 25 résultats : p95 < 100 ms pour un mot fréquent, un mot rare et trois mots, sur « ce canal » et « tout le serveur », droits appliqués. Envoi d'un message alourdi de moins de 1 ms en médiane ; pendant 10 recherches par seconde, p95 de l'envoi < 50 ms. Base alourdie de moins de 50 %. Index construit en moins de 60 s. Mémoire du serveur < 256 Mo pendant la recherche. Sur 1 000 requêtes tirées au hasard, 0 écart avec `text::matches` | Piste B. Puis une connexion SQLite de lecture à part, si c'est l'envoi qui cède. Puis recherche bornée aux 200 000 messages les plus récents, écrite comme une limite connue et soumise à Bastien |

T56 est mesuré sous macOS par l'agent. Le rendu sous Windows (emojis en couleur, italique, police du code) et la composition au clavier (accent mort, `´` puis `e`) sont des essais à la main ([ESSAIS.md](ESSAIS.md), § 9) : la V1.5 ne les attend pas (règle du 29/11/2026), et le repli du tableau s'applique à la tâche concernée si un essai échoue.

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

Ceux de la V1.2, de la V1.3 et de la V1.4 s'appliquent, avec `SPEC-V1.5.md` comme périmètre. Deux sont levés : « un changement dans `crates/protocol`, `crates/server` » (V1.4 ; la chaîne audio et la chaîne vidéo de la même puce restent refusées) et « une dépendance ajoutée au serveur » (V1.3), remplacé ci-dessous. S'ajoutent :

- Le texte d'un message modifié par le serveur, ou par le client après la saisie (signes retirés, emoji remplacé par son nom, extrait gardé en base). Le nettoyage d'un collage à son insertion dans le brouillon (F197) n'en est pas un.
- Une règle de texte (mise en forme, plage de code, lien, extrait, pliage, correspondance) écrite ailleurs que dans `crates/text`, ou écrite deux fois.
- Un message cité, un épinglé, une réaction ou un résultat de recherche envoyé à quelqu'un qui ne peut pas lire le message, ou un droit de la V1.5 décidé ailleurs que dans `rights.rs`.
- Une limite tenue par le client seul : 5 emojis par message, 50 épinglés par canal, une réaction par personne et par emoji, taille d'une trame.
- Un lien dont le texte affiché n'est pas l'adresse ouverte, ou une adresse contactée par le client ou le serveur.
- Une mise en forme, un emoji ou une réaction hors de `SPEC-V1.5.md` : titres, tableaux, images, couleurs dans le code, souligné, emoji personnalisé, aperçu de lien.
- Une dépendance ajoutée, au serveur comme au client, sans ligne dans [DECISIONS.md](DECISIONS.md) ; une dépendance du serveur autre que `emojis` et `unicode-normalization`, ou l'image Docker au-dessus de 50 Mo.
- Une tâche construite sur un prototype sans ses chiffres, ou sur une piste que le prototype a écartée.
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été : essais dans [ESSAIS.md](ESSAIS.md) § 9, chiffres « non mesuré » sinon.

### Étape 37 — Prototypes (2 agents)

- [ ] **T56** — Prototype : texte riche, saisie à plusieurs lignes et emojis dans GPUI 0.2.2. Risque principal de F190 à F197, F203 et F214.
  - **Fichiers** : `crates/client/examples/chat_text/`, jetable, sur `proto/v1.5`.
  - **Contenu** : les quatre essais (a) à (d) du tableau, en clair et en sombre, avec un mode `--measure` qui écrit ses chiffres et se ferme seul. Italique sans fichier italique, puis avec ; code avec Geist Mono par `with_runs` ; emojis dans une phrase en Geist ; spoiler masqué par un fond de la couleur du texte ; saisie bâtie sur `TextField` de `client-core`.
  - **Sortie** : le tableau de mesures, la piste retenue pour chacun des quatre essais, la façon de l'intégrer (API de GPUI, fichiers de police à embarquer et leur poids) pour T61, T63, T65 et T66, une capture par thème.
  - **Refusé si** : un chiffre vient d'une estimation ; le repos n'est pas mesuré ; un clic programmé est compté bon sans comparer l'indice obtenu à l'indice attendu ; le thème sombre manque.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : rendu sous Windows et accent mort ([ESSAIS.md](ESSAIS.md), § 9).

- [ ] **T57** — Prototype : recherche dans SQLite. Risque principal de F221 à F223.
  - **Fichiers** : `crates/server/examples/search_bench.rs`, jetable, sur `proto/v1.5`.
  - **Contenu** : génération de la base du tableau ; pistes A et B ; pliage et découpage en mots écrits dans l'exemple (ils seront repris par T58) ; filtre des droits (canal réservé, plancher d'arrivée) dans la requête ; écritures et recherches en même temps sur la connexion unique du serveur, puis avec une connexion de lecture à part.
  - **Sortie** : le tableau de mesures par piste, la piste retenue, le schéma de l'index et la forme de la requête pour T64, la machine de l'essai.
  - **Refusé si** : un chiffre vient d'une estimation ; la base fait moins d'un million de messages ; les droits ne sont pas dans la requête mesurée ; l'écart avec la règle pure n'est pas compté.
  - **Dépend de** : rien.

### Étape 38 — Texte et protocole (2 agents)

- [ ] **T58** — Crate `text` : mise en forme, liens, extraits, pliage, correspondance. F190 à F194, F198 (plages de code), F201, F202, F221 (règle).
  - **Fichiers** : `crates/text/` (nouveau), `Cargo.toml` racine. Rien d'autre.
  - **Contenu** : `parse`, `plain`, `excerpt`, `code_ranges`, `fold`, `words`, `matches` et, pour un résultat de recherche, l'extrait qui commence peu avant le premier mot trouvé visible, avec les plages à mettre en évidence, dans ses deux variantes (canal avec et sans mise en forme). Les liens sont des morceaux du document rendu par `parse` et `plain`. Types publics documentés, aucun `unwrap`, aucune E/S. Dépendance : `unicode-normalization` (nouvelle pour le serveur et le client, voir [DECISIONS.md](DECISIONS.md)).
  - **Tests** : un test par mise en forme, par emboîtement et par cas de F190 à F194 (signe sans pendant, blancs, saut de ligne, bloc jamais refermé, mot de langage) ; adresse, ponctuation finale et signes de mise en forme collés (F201), avec et sans mise en forme ; `[texte](adresse)` (F202) ; extrait : signes retirés, sauts de ligne, bloc de code, liste, citation, spoiler masqué, canal sans mise en forme (F193, F200) ; propriété : `plain` puis remise bout à bout des morceaux rend le texte d'origine, pour toute chaîne ; `fold` et `matches` sur casse, accents, préfixe, plusieurs mots, mot d'un caractère ignoré, emoji, signes de mise en forme ; mot trouvé loin dans le texte (extrait décalé), dans un spoiler ou dans un mot de langage seulement (extrait du début, rien en évidence).
  - **Refusé si** : `parse` peut paniquer ou boucler sur une entrée (test sur des chaînes tirées au hasard) ; une fonction dépasse 50 lignes ou un fichier 400 ; une dépendance de plus.
  - **Dépend de** : T57 (pliage et découpage retenus).

- [ ] **T59** — Protocole 5, historique ancré, mise en forme par canal. F199, F214 (côté serveur), F32, F76, F205 (table).
  - **Fichiers** : `crates/protocol/` (tous les types et messages de la version 5, constantes, tests `tests_v5.rs`), `docs/PROTOCOL.md` ; `crates/server/` : migration `0005`, `layout/`, `config/` (champ `formatting`, plan, rendu commenté), `chat/` (historique ancré, taille des pages), `rights.rs`, `hub/` ; adaptation à la nouvelle forme de l'historique dans `client-core` (`state/chat.rs`, `servers/`), `crates/bot` (contexte de F96) et `crates/client-cli` ; corrections mécaniques des `match` dans `client-core` et `crates/mcp`.
  - **Contenu** : `PROTOCOL_VERSION = 5` ; type `Emoji` et sa forme exacte ; `set_channel_formatting` et `ChannelInfo.formatting`, fichier miroir compris ; `fetch_history` avec ancre et `history` avec `older` et `newer` ; pages bornées en octets. Côté client, l'historique garde son comportement de la V1.4 (ancres `latest` et `before` seulement) : le saut est T65. Ce que le serveur ne livre pas encore répond comme le dit « Ordre de livraison » de [PROTOCOL.md](PROTOCOL.md) ; `client-core` ignore explicitement les nouveaux messages du serveur, par des bras nommés (pas de `_ =>`) dans `app/model/events.rs`, que T66 à T69 remplacent. Les deux nouveaux codes d'erreur sont traduits ici (catalogue des erreurs, F188), avec les textes de F209 et F217 : les tâches suivantes n'y touchent pas. `emojis` épinglée exactement (`=0.9.1`) ; son poids dans le binaire du serveur relevé dans [DECISIONS.md](DECISIONS.md).
  - **Tests** (vrai serveur) : réglage par un admin, refus d'un membre, `layout_changed` reçu, fichier miroir dans les deux sens, plan qui le décrit ; historique `around`, `after`, `before`, `latest` et leurs deux états ; `after` rend les messages qui suivent immédiatement ; `around` sur un message inconnu, supprimé, d'un autre canal, sous le plancher ; `after` et `before` sur un message supprimé (la suite est rendue) ; page de 50 messages de 2 000 caractères de 4 octets sous 64 Kio, `around` qui garde le message visé ; `Emoji` : forme de la table acceptée, lettre, deux emojis, forme sans U+FE0F refusés ; le bot et le MCP se connectent en version 5.
  - **Refusé si** : une nouvelle requête sans validation de ses tailles ; un test de protocole 4 supprimé au lieu d'être adapté ; le poids de `emojis` non mesuré.
  - **Dépend de** : rien.

### Étape 39 — Réponses côté serveur, affichage côté client (2 agents)

- [ ] **T60** — Serveur : réponses et mentions hors du code. F198, F211 à F213, F215 (côté serveur).
  - **Fichiers** : `crates/server/` : migration `0006`, `chat/` (dont `chat/mentions.rs` et un module `chat/replies/`), `rights.rs`, `hub/` ; `docs/PROTOCOL.md` (état d'implémentation).
  - **Contenu** : `send_message.reply_to` ; `ChatMessage.reply` avec la variante choisie pour chaque lecteur, dans les diffusions et dans `history` ; `UnreadCount.replies` ; mentions résolues hors des plages de `text::code_ranges`. Poids de `unicode-normalization` dans le binaire du serveur et taille de l'image Docker (avec `emojis`) relevés dans [DECISIONS.md](DECISIONS.md).
  - **Tests** (vrai serveur) : réponse à un message d'un autre canal, supprimé, sous le plancher (`not_found`) ; message cité supprimé puis rechargé (`unavailable`) ; lecteur arrivé après le message cité en « depuis l'arrivée » (`unavailable`, en direct et à l'historique, alors qu'un autre lecteur le reçoit `available`) ; `replies` compté, pas pour soi, pas en double avec une mention, retrouvé hors ligne, pas pour un auteur qui ne peut plus lire le canal, remis à zéro quand le message cité est supprimé ; réponse modifiée ; `@pseudo` et `@tous` dans du code, en ligne et en bloc, à l'envoi et à la modification, dans un canal avec et sans mise en forme.
  - **Refusé si** : le texte ou l'auteur d'un message cité atteint un lecteur qui ne peut pas le lire ; la variante est choisie ailleurs que par une fonction pure de `rights.rs` ; l'image Docker non mesurée.
  - **Dépend de** : T58, T59.

- [ ] **T61** — Client : affichage de la mise en forme, liens, spoilers, option du canal. F190 à F194, F198 à F202 (côté client).
  - **Fichiers** : `client-core/src/app/view/` (morceaux d'un message), `app/model/chat.rs`, `app/model/mentions.rs`, `app/panels/admin.rs` (réglage du canal), `app/intent/admin.rs`, `i18n/mod.rs`, `i18n/formatting.rs` et ses catalogues ; `crates/client/src/views/message.rs`, `views/rich_text.rs` (nouveau), `views/admin_lists.rs`, `fonts.rs`, `assets/fonts/` (Geist Mono et sa licence), thème (fond du code, fond du spoiler, couleur du lien).
  - **Contenu** : `MessageView` porte le document analysé (ou le texte brut si le canal est sans mise en forme) ; dessin des blocs et des morceaux selon la piste de T56 ; lien ouvert dans le navigateur ; spoilers révélés gardés dans le modèle, oubliés au changement de canal, à la modification et au changement de réglage ; mentions non mises en évidence dans le code ; « Mise en forme : activée / désactivée » dans l'administration du canal ; bascule à chaud à la réception de `layout_changed`.
  - **Tests** : vues du modèle pour chaque mise en forme ; canal désactivé puis réactivé sans recharger ; spoiler révélé (un seul sur deux), changement de canal, modification ; lien dans un spoiler masqué ; lien = adresse affichée ; mention dans du code ; test de style F156 et test des textes F187 toujours verts.
  - **Refusé si** : l'analyse est refaite à chaque dessin au lieu d'être gardée avec le message ; une couleur hors du thème ; l'adresse ouverte vient d'ailleurs que du morceau affiché.
  - **Dépend de** : T56, T58, T59.

### Étape 40 — Réactions et épinglés côté serveur, saisie côté client (2 agents)

- [ ] **T62** — Serveur : réactions et épinglés. F207 à F210, F217 à F219 (côté serveur).
  - **Fichiers** : `crates/server/` : migration `0007`, `chat/reactions/`, `chat/pins/`, `chat/store.rs` (réactions et épingle jointes aux pages), `rights.rs`, `hub/` ; `docs/PROTOCOL.md` (état d'implémentation).
  - **Contenu** : `add_reaction`, `remove_reaction`, `clear_reaction`, `fetch_reactors`, leurs diffusions et `reaction_limit_reached` ; réactions jointes à `history` ; `pin_message`, `unpin_message`, `fetch_pins`, leurs diffusions et `pin_limit_reached` ; `ChatMessage.pin` ; suppression en cascade.
  - **Tests** (vrai serveur) : ajouter, retirer, ajouter deux fois ; sixième emoji refusé, cinquième accepté, pastille existante acceptée à 5, place rendue quand un emoji n'a plus personne (`count` à 0) ; deux teintes du même emoji comptées pour deux ; deux sixièmes en même temps : un seul passe ; `clear_reaction` par un admin (tous retirés, `reaction_cleared` reçu) et par un membre (refusé) ; `fetch_reactors` : 3 personnes, 51 personnes (50 rendues, `total` à 51), emoji absent ; ordre des emojis dans `history` ; réaction sur un message illisible (`not_found`) et par un invité (`forbidden`) ; diffusion filtrée par le plancher ; 50ᵉ épinglé accepté, 51ᵉ refusé ; épingler deux fois ; `unpin_message` ; épinglé supprimé ; liste filtrée par le plancher et paginée ; épingler par un membre.
  - **Refusé si** : une limite vérifiée hors de la transaction qui écrit ; un test de limite qui ne tente pas le cas juste au-dessus et juste en dessous.
  - **Dépend de** : T59, T60 (mêmes fichiers du hub).

- [ ] **T63** — Client : saisie à plusieurs lignes, barre d'outils, raccourcis. F195 à F197, F200 (barre absente).
  - **Fichiers** : `client-core/src/app/text_field.rs` et ses tests, `app/composer.rs`, `app/composer/format.rs` (nouveau), `app/intent.rs`, `i18n/formatting.rs` ; `crates/client/src/text_input/`, `views/composer.rs`, `keys.rs`, icônes Lucide de la barre.
  - **Contenu** : champ à plusieurs lignes selon la piste de T56 (Maj+Entrée, flèches haut et bas, sélection sur plusieurs lignes, collage nettoyé, hauteur jusqu'à 8 lignes) ; fonction pure « appliquer une mise en forme au brouillon » pour les sept boutons, avec et sans sélection, et son inverse ; ⌘B / Ctrl+B et ⌘I / Ctrl+I ; barre et raccourcis absents si le canal est sans mise en forme ; la liste des pseudos (F113) marche encore.
  - **Tests** : chaque bouton sur une sélection, sans sélection, puis une seconde fois ; sélection sur plusieurs lignes pour les sept boutons ; sélection bordée de blancs ; sélection en partie mise en forme ; bouton qui ferait dépasser 2 000 caractères ; curseur après chaque opération ; curseur entre une paire vide, second clic ; ⌘B / Ctrl+B et ⌘I / Ctrl+I font ce que font les boutons ; barre et raccourcis sans effet dans un canal sans mise en forme ; barre pendant la modification d'un message ; collage avec `\r\n` et caractères de contrôle ; Entrée envoie, Maj+Entrée non.
  - **Refusé si** : l'effet d'un bouton est calculé dans `crates/client` ; les champs sur une ligne existants changent de comportement.
  - **Dépend de** : T56, T61.

### Étape 41 — Recherche côté serveur, saut côté client (2 agents)

- [ ] **T64** — Serveur : recherche. F221, F223, F224 (côté serveur).
  - **Fichiers** : `crates/server/` : migration `0008`, `chat/search/`, `rights.rs`, `hub/`, `storage/` si T57 retient une connexion de lecture ; `docs/PROTOCOL.md` (état d'implémentation).
  - **Contenu** : index tenu à jour à l'envoi, à la modification, à la suppression d'un message et d'un canal, dans la même transaction ; `search_messages` et `search_results`, pages de 25 bornées en octets ; droits appliqués à chaque page ; résultat final vérifié par `text::matches`.
  - **Tests** (vrai serveur) : casse, accents, préfixe, plusieurs mots, mot d'un caractère, signes de mise en forme ; « ce canal » et « tout le serveur » ; canal réservé pour un membre (absent, `not_found` s'il est visé), pour un invité au vocal (`forbidden`, absent de « tout le serveur ») ; message sous le plancher en « depuis l'arrivée » (absent) et en « complet » (présent) ; membre rétrogradé entre deux pages ; message supprimé absent ; message modifié trouvé par le nouveau texte et plus par l'ancien ; pagination ; requête sans mot utilisable ; base migrée depuis `0007` avec des messages existants.
  - **Refusé si** : la recherche tourne dans une tâche Tokio ; le filtre des droits est appliqué après la limite de 25 (pages creuses) ; les chiffres de T57 ne sont pas remesurés sur le vrai serveur.
  - **Dépend de** : T57, T58, T62.

- [ ] **T65** — Client : saut à un message et retour aux derniers messages. F214, F32, F35.
  - **Fichiers** : `client-core/src/state/chat.rs`, `app/model/chat.rs`, `app/view/chat.rs`, `app/intent.rs`, `servers/` (requête ancrée), `i18n/chat.rs` ; `crates/client/src/views/chat.rs`, `views/message.rs` (message mis en évidence).
  - **Contenu** : la fenêtre de messages chargée devient un état : « aux derniers messages » ou « détachée » autour d'un message ; intent « sauter au message » (déjà chargé : défilement ; sinon `fetch_history` `around`) ; chargement vers le haut et vers le bas ; message visé mis en évidence jusqu'au saut suivant ou au retour ; bouton « Revenir aux derniers messages », après un saut comme après un défilement à la main ; tant que le fil n'est pas en bas, un message qui arrive reste non lu et ne déplace pas le fil ; un saut refusé (`not_found`) laisse le fil où il est.
  - **Tests** : saut vers un message chargé, non chargé, supprimé ; fil détaché puis message reçu ; retour ; marquage lu seulement au bas du fil ; page plus courte que 50 ; message envoyé pendant que le fil est détaché ; canal quitté détaché puis rouvert ; suite demandée après un message supprimé.
  - **Refusé si** : deux fenêtres de messages gardées pour un même canal ; le fil saute tout seul à la réception d'un message.
  - **Dépend de** : T59, T61.

### Étape 42 — Emojis et réactions, épinglés (2 agents)

- [ ] **T66** — Client : emojis et réactions. F203 à F210.
  - **Fichiers** : `client-core/src/state/reactions.rs` (nouveau), `state/chat.rs` (réactions de `history`), `app/composer.rs`, `app/composer/emoji.rs` (nouveau), `app/model/reactions.rs` (nouveau), `app/view/chat.rs`, `app/view/reactions.rs` (nouveau), `app/intent.rs`, `app/model/events.rs`, `i18n/mod.rs`, `i18n/reactions.rs` ; `crates/client/src/views/emoji_picker.rs` (nouveau), `views/composer.rs`, `views/message.rs`.
  - **Contenu** : sélecteur (grille, recherche) selon la piste de T56 ; complétion `:nom:` ; pastilles, la mienne en avant, la nouvelle à la fin ; clic qui ajoute ou retire ; infobulle « qui a réagi » par `fetch_reactors` ; sélecteur qui annonce la limite à 5, en direct ; « Retirer » pour un admin ; `reaction_limit_reached` affiché avec le texte de F209.
  - **Tests** : état des réactions sous `reaction_changed` (dont `count` à 0), `reaction_cleared`, `message_deleted`, `message_edited`, `history` ; ordre des pastilles ; emoji inséré à la place du curseur ; complétion (deux caractères, flèches, validation, Échap ; pas après « 10 » dans « 10:10 », pas dans du code) ; sélecteur à 4 puis à 5 emojis, ouvert pendant que le cinquième arrive, puis qu'une pastille disparaît ; refus du serveur ; infobulle à 3 et à 51 personnes (« et 1 autres » au pluriel juste) ; action « Retirer » absente pour un membre.
  - **Refusé si** : le client refuse lui-même un clic sur une pastille existante à 5 ; un emoji inséré sous forme de nom.
  - **Dépend de** : T56, T62, T63.

- [ ] **T67** — Client : épinglés et colonne de droite. F183, F217 à F219.
  - **Fichiers** : `client-core/src/state/pins.rs` (nouveau), `state/chat.rs` (épingle des messages chargés), `app/model/events.rs`, `app/model/pins.rs` (nouveau), `app/view/chat.rs`, `app/view/side.rs` (nouveau), `app/intent.rs`, `i18n/mod.rs`, `i18n/pins.rs` ; `crates/client/src/views/chat.rs` (bouton de l'en-tête), `views/side_panel.rs` (nouveau : membres ou épinglés), `views/members.rs`, `views/main_area.rs`, `views/message.rs`.
  - **Contenu** : ce que montre la colonne de droite est un état du modèle (membres, épinglés ; T69 y ajoute les résultats) ; actions « Épingler » et « Désépingler » pour un admin, marque dans le fil, ligne « Un message a été épinglé. » ; bouton et liste des épinglés, extraits de `crates/text`, clic qui saute (T65) ; `pin_limit_reached` affiché avec le texte de F217 ; liste redemandée quand le réglage d'historique du canal change.
  - **Tests** : liste sous `message_pinned`, `message_unpinned`, `message_deleted`, `message_edited` ; liste vide ; limite refusée par le serveur ; actions absentes pour un membre ; la ligne d'épinglage ne compte pas comme non-lu et disparaît au rechargement ; pagination de la liste ; colonne qui passe des membres aux épinglés et retour, par le bouton et par un changement de canal.
  - **Refusé si** : la ligne d'épinglage est rangée parmi les messages du canal ; le client filtre lui-même ce qu'il a le droit de lire.
  - **Dépend de** : T62, T65.

### Étape 43 — Réponses, recherche (2 agents)

- [ ] **T68** — Client : réponses. F211 à F213, F215, F216, et F153, F168 à F171, F174, F177, F180 (réponses comptées).
  - **Fichiers** : `client-core/src/app/composer.rs`, `state/chat.rs` (compteur de réponses), `app/model/mentions.rs`, `app/model/chat.rs`, `app/view/chat.rs` (ligne du message cité), `app/home/`, `app/library/` (tri « Activité »), `app/model/events.rs`, `app/interface_prefs.rs`, `app/panels/settings.rs`, `app/intent.rs`, `i18n/mod.rs`, `i18n/replies.rs` ; `crates/client/src/views/chat.rs`, `views/composer.rs`, `views/message.rs`, `views/appearance.rs`.
  - **Contenu** : action « Répondre », bande « Réponse à {pseudo} » propre au canal, et son annulation ; ligne du message cité, son extrait, son clic (saut de T65) ; « Message supprimé » en direct et au rechargement ; ligne mise à jour quand le message cité est modifié ; envoi refusé (`not_found`) : texte rendu à la saisie sans la bande ; réponse à moi : surlignage, pastilles, son, accueil (calme ou non, F171), cartes et tri ; texte de « On parle de vous » rendu par l'extrait de `crates/text` ; case « Me prévenir quand on répond à mes messages » dans `interface.json`.
  - **Tests** : bande posée, annulée, changement de canal, cible supprimée pendant la saisie, envoi refusé ; message cité supprimé, modifié, `unavailable` (pas de surlignage) ; réponse à soi-même ; case décochée (ni surlignage, ni compteur, ni son), réponse qui mentionne aussi ; compteurs de l'accueil, des cartes et du panneau des salons, tri « Activité » ; une réponse non lue empêche l'accueil calme, sauf case décochée ; spoiler masqué dans « On parle de vous ».
  - **Refusé si** : « Message supprimé » se clique ; un compteur de réponses tenu dans `crates/client`.
  - **Dépend de** : T60, T65, T66.

- [ ] **T69** — Client : recherche. F220, F222, F224.
  - **Fichiers** : `client-core/src/state/search.rs` (nouveau), `app/model/events.rs`, `app/model/search.rs` (nouveau), `app/view/side.rs`, `app/intent.rs`, `i18n/mod.rs`, `i18n/search.rs` ; `crates/client/src/views/chat.rs` (barre de l'en-tête), `views/side_panel.rs`, `views/search_results.rs` (nouveau).
  - **Contenu** : barre de recherche et choix de la portée ; résultats dans la colonne de droite, avec extrait et mots en évidence (`crates/text`), « Voir plus de résultats », clic qui saute (T65) en changeant de canal ; résultat modifié, supprimé, devenu illisible ; résultats d'un canal perdu ou dont le réglage d'historique change, retirés à `layout_changed` et `view_refreshed`.
  - **Tests** : recherche vide, d'un seul caractère, paginée ; résultat supprimé pendant l'affichage ; résultat modifié qui correspond encore, qui ne correspond plus ; clic sur un résultat refusé par le serveur ; canal devenu réservé ; mot dans un spoiler ; « Ce canal » par défaut ; résultats gardés au changement de canal ; fermeture qui rend la colonne aux membres, depuis les résultats et depuis les épinglés.
  - **Refusé si** : la mise en évidence utilise une autre règle que `text::matches` ; le client filtre lui-même ce qu'il a le droit de lire.
  - **Dépend de** : T64, T65, T67.

### Étape 44 — Recette

- [ ] **T70** — Recette V1.5 et version `0.5.0-beta.1`.
  - **Fichiers** : `docs/RECETTE.md` (recette V1.5 : une ligne par exigence F190 à F224 et par message du protocole 5, avec son test), `docs/ESSAIS.md` (§ 9 complété, avec la liste « Choix à valider (V1.5) »), `docs/PROTOCOL.md` (section « prévu » fondue dans le corps), `Cargo.toml` (version), README.
  - **Contenu** : test de charge de la V1.1 relancé ; chiffres de T57 remesurés sur le serveur final ; mémoire du client avec un fil de 300 messages et le sélecteur ouvert ; taille de l'image Docker ; `SPEC-V1.5.md` relu ligne à ligne contre le client.
  - **Refusé si** : une exigence sans test nommé ; une mesure reprise d'un prototype au lieu d'être refaite ; le tag posé (il reste à Bastien).
  - **Dépend de** : toutes.

## V1.4

Identité visuelle, navigation et traduction. Choix fonctionnels arrêtés : `SPEC-V1.4.md`. Maquette : `docs/design/v1.4/`. Version visée à la fin : `0.4.0-beta.1`.

### Reprise — état au 09/12/2026

V1.4 terminée côté code : T43 à T55 sont cochées et sur `main`, version `0.4.0-beta.1` (détail dans [HISTORIQUE.md](HISTORIQUE.md), recette dans [RECETTE.md](RECETTE.md)). T54 a corrigé les six écarts relevés par Bastien ([ESSAIS.md](ESSAIS.md) § 8, « Retours de la séance », R1 à R6), T55 le septième (R7 : retour à l'appel depuis le chat d'un salon vocal). Aucune tâche en cours, aucune tâche bloquée.

**Reste à Bastien** : revoir R1 à R7 à l'écran (« Revu après T54 » et « Revu après T55 » dans [ESSAIS.md](ESSAIS.md) § 8, avec les points non vérifiés à l'écran listés juste dessous) ; le reste de la séance d'essais à la main (déroulé en tête du § 8, mesures du client « non mesuré ») ; les « Choix à valider (V1.4) » à la fin du même § 8 ; le tag `v0.4.0-beta.1`, qui publie les binaires (la version ne change pas).

### Architecture V1.4

Pas de nouveau crate ni de nouveau binaire. `crates/protocol` et `crates/server` ne changent pas.

- **Thème** : `crates/client/src/theme.rs` devient un type `Theme` (couleurs, tailles de texte, graisses, rayons, espacements, ombres, polices), avec deux valeurs, claire et sombre, relevées sur la maquette. Il est tenu par GPUI comme valeur globale et passé aux vues ; une vue ne contient plus ni `rgb(`, ni `px(` avec un littéral, ni raccourci de taille (`p_2`, `text_sm`, `rounded_md`…). Quel thème s'applique (choix « Système », « Clair », « Sombre » et apparence du système) est une fonction pure de `client-core` ; `crates/client` lit `Window::appearance`, s'abonne à ses changements et les envoie au modèle.
- **Fond** : une entité à part dessine le fond (taches et grain) sous le reste, avec la technique retenue par T43. Elle ne se redessine que si la taille de la fenêtre ou le thème change.
- **Police et logo** : fichiers Geist et SVG du logo dans `crates/client/assets/`, embarqués par l'`AssetSource` existante (`include_bytes!`), polices chargées par `TextSystem::add_fonts` au lancement.
- **Teintes** : une fonction pure de `client-core` rend, pour un nom, ses initiales et une teinte (`enum` à cinq valeurs) ; le thème en fait deux couleurs (fond et encre).
- **Réglages d'interface** : un fichier `interface.json` du dossier du client (thème, langue, date de la dernière visite), lu avec tolérance et écrit par `files::write_atomic`, sur le modèle de `audio_prefs.rs`. Le volume des voix (F182) va dans `audio.json`.
- **Traduction** : un module `client-core/src/i18n/`. `Lang` (`Fr`, `En`) et `LanguageChoice` (`System`, `Fr`, `En`) ; un type de message par domaine (accueil, serveurs, appel, chat, réglages, administration, partage, erreurs…), variantes avec leurs paramètres typés ; une fonction par langue, dans son fichier, avec un `match` exhaustif sans `_ =>`. Le modèle tient la langue et fabrique ses textes avec ; les vues de `crates/client` demandent les leurs au même module. `describe.rs` et les erreurs affichées (`thiserror`, `ValidationError`) passent par là. `admin_tools` (bot, MCP) demande toujours le français. La langue du système est lue dans `crates/client` (crate `sys-locale`) et donnée au modèle ; le choix de la langue est une fonction pure.
- **Navigation** : `selected: Option<ServerId>` devient un écran, `Screen::{Home, Servers, Server(ServerId)}`. `MainView` suit. La barre du haut, les onglets et la barre d'appel sont des vues de `crates/client` sans logique.
- **Rangement des serveurs** : un fichier `library.json` à côté de `servers.json` (favoris, dossiers, tri, ordre manuel), les serveurs désignés par leur adresse. Un module de `client-core` le lit et l'écrit ; ranger, trier et déplacer sont des fonctions pures sur un type `Library`, testées sans disque. `FolderName` et `FolderColor` sont validés à la construction. Le glisser-déposer GPUI (`on_drag`, `on_drop`) ne fait qu'envoyer un intent.
- **Accueil** : `app/home.rs` gagne les fonctions pures de F168 à F171 (calme ou non, salons en direct, entrées de « On parle de vous », phrase de la dernière visite). L'horloge passe par le trait existant.
- **Vue d'appel** : ce qu'on regarde dans un serveur (chat d'un salon, vue d'appel, partage) est un état du modèle. La vidéo reste dans sa propre entité (`VideoSurface`), placée au centre au lieu du panneau de droite.
- **Icône** : un SVG source dans `crates/client/assets/app-icon/`, d'où un script tire `disvoice.icns` et `disvoice.ico`, commités. `Info.plist` et `scripts/bundle-macos.sh` pour macOS ; ressource embarquée par `crates/client/build.rs` pour Windows. La CI construit le client sous Windows pour le prouver.

### Prototype et replis

Code jetable, dans `crates/client/examples/` sur une branche `proto/v1.4` qui n'est pas fusionnée. Seules ses mesures entrent dans [DECISIONS.md](DECISIONS.md). Relevé du 08/12/2026 : GPUI 0.2.2 n'a ni dégradé radial (linéaire à deux arrêts seulement), ni flou d'élément, ni image répétée, ni mode de fusion.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T43** — fond dans GPUI | Fond clair et sombre (deux taches, grain 0,22), un panneau translucide et un titre par-dessus, fenêtre de 1440×900 et de 2560×1440. Pistes : (A) une image entière calculée hors du fil de l'interface ; (B) taches calculées en basse résolution puis étirées, et une tuile de grain répétée dans un `canvas` ; (C) dégradés linéaires de GPUI superposés, sans grain | Calcul du fond à 2560×1440 en moins de 100 ms, hors du fil de l'interface ; mémoire ajoutée de moins de 20 Mo ; aucune image redessinée fenêtre au repos ; pendant un redimensionnement continu, intervalle p95 entre deux images sous 33 ms | Dans l'ordre : fond sans grain ; piste D (taches en ombres floues, ajoutée par T43 et préférée à C, qui donne des bandes) ; fond uni `#F6F5F2` / `#101115` |

**Résultat (08/12/2026)** : piste B retenue (taches calculées en basse résolution et étirées, tuile de grain de 256 pixels répétée). Elle tient les quatre critères sur le Mac de l'essai ; la piste A échoue sur la mémoire. Chiffres, réserves et consignes d'intégration pour T47 dans [DECISIONS.md](DECISIONS.md).

Les mesures sont prises sous macOS par l'agent. La ressemblance avec la maquette et le rendu sous Windows sont des essais à la main ([ESSAIS.md](ESSAIS.md), § 8) : la V1.4 ne les attend pas, et changer de piste après coup reste un changement de la seule entité du fond.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 27 | T43 — prototype du fond | T44 — traduction : cœur et réglages d'interface |
| 28 | T45 — traduction : vues du client | T46 — icône de l'application |
| 29 | T47 — thème, police, fond, composants | — |
| 30 | T48 — navigation et barre d'appel | — |
| 31 | T49 — accueil | T50 — Vos serveurs |
| 32 | T51 — dans un serveur : salons, appel, membres | — |
| 33 | T52 — partage dans la vue d'appel | — |
| 34 | T53 — recette V1.4 et version 0.4.0-beta.1 | — |
| 35 | T54 — corrections après les essais (R1 à R6) | — |
| 36 | T55 — retour à l'appel depuis le chat d'un salon vocal (R7) | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.4/tNN`), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Étape 31 : T49 et T50 ajoutent chacun des intents et un écran ; `intent.rs`, `model/mod.rs` et `views/main_area.rs` se croisent sur quelques lignes.

### Refus à la relecture

Ceux de la V1.2 et de la V1.3 s'appliquent (sauf « un changement visuel hors des icônes », levé), avec `SPEC-V1.4.md` et la maquette comme périmètre, plus :

- Un changement dans `crates/protocol`, `crates/server`, la chaîne audio ou la chaîne vidéo.
- Une couleur, une taille, un rayon, un espacement ou une police écrits dans une vue au lieu du thème (à partir de T47).
- Un texte d'interface écrit hors des catalogues, un `match` de catalogue avec `_ =>`, ou un texte français qui change sans décision écrite (à partir de T44).
- Un élément de la maquette que le protocole ne donne pas (liste dans [DECISIONS.md](DECISIONS.md)), ou un réglage d'accent ou de grain.
- Une fonction de la V1.3 qui disparaît de l'interface (menu du serveur, administration, fiche utilisateur, volumes, raccourcis, partage, journaux) sans décision écrite.
- Un comportement décidé dans `crates/client` (thème appliqué, langue choisie, accueil calme ou non, tri et rangement des serveurs, état affiché sous un avatar) au lieu d'une fonction pure testée de `client-core`.
- Quelque chose qui se redessine en continu fenêtre au repos (fond, animation).
- Une dépendance ajoutée sans ligne dans [DECISIONS.md](DECISIONS.md).
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été : essais dans [ESSAIS.md](ESSAIS.md) § 8, chiffres « non mesuré » sinon.

## V1.3

Exigences F130 à F155 de [SPEC.md](SPEC.md), F01, F21, F24, F61, F62, F64 et F109 modifiées. Choix fonctionnels, textes exacts de l'interface et tableau des sons : `SPEC-V1.3.md`. Protocole 4 prévu : section « V1.3 — prévu » de [PROTOCOL.md](PROTOCOL.md). Version visée à la fin : `0.3.0-beta.1`.

La V1.3 est une version d'interface : pas de prototype, pas de changement audio, vidéo ni d'hébergement. Le serveur ne change que dans T34. La V1.2 reste en attente des essais à la main de Bastien (section suivante) : la V1.3 ne les attend pas et n'y touche pas.

### Reprise — état au 05/12/2026

V1.3 terminée côté code : T34 à T42 sont cochées et sur `main`, version `0.3.0-beta.1` (détail dans [HISTORIQUE.md](HISTORIQUE.md), recette dans [RECETTE.md](RECETTE.md)). Aucune tâche en cours.

**Reste à Bastien** : la séance d'essais à la main ([ESSAIS.md](ESSAIS.md) § 7, aucun essai fait) ; les « Choix à valider (V1.3) » à la fin du même § 7 ; le tag `v0.3.0-beta.1`, qui publie l'image et les binaires (changer alors l'image du README, encore en `0.2.0-beta.3`).

### Architecture V1.3

Pas de nouveau crate ni de nouveau binaire.

- **Mots de passe** : un fichier `passwords.json` du dossier du client, écrit par `files::write_atomic` en `Visibility::Private`, à côté de `servers.json` qui n'en contient toujours aucun. Un module de `client-core` le lit et l'écrit ; le gestionnaire de serveurs s'en sert. Le commentaire d'en-tête de `server_list.rs`, qui expliquait l'ancien choix, est mis à jour, et le changement de choix noté dans [DECISIONS.md](DECISIONS.md).
- **Événements → sons** : une fonction pure de `client-core` dit, pour un message du serveur et l'état connu (mon canal vocal, moi ou un autre), quel son jouer et quel bandeau afficher. `CueKind` gagne une variante par son du tableau du § 3 de `SPEC-V1.3.md`, générée comme les sons actuels (`audio/cue.rs`).
- **Raccourcis** : `InputListener` (`client-core/src/input.rs`) suit plusieurs raccourcis à la fois, chacun avec ses modificateurs, au lieu d'une seule touche. Un type `Shortcut` validé à la construction (touche ou bouton, 0 à 3 modificateurs, pas de clic gauche, pas de modificateur seul) ; le push-to-talk garde son type actuel. Les implémentations de `crates/platform` (macOS `CGEventTap`, Windows Raw Input) lisent l'état des modificateurs ; le faux de test suit.
- **Icônes** : fichiers SVG Lucide dans `crates/client/assets/icons/`, avec la licence ISC de Lucide dans le même dossier et une ligne dans le README ; une `AssetSource` du client les embarque (`include_bytes!`), rien n'est lu sur le disque au lancement.
- **Informations de construction** : `crates/client/build.rs` fournit le commit court (`git rev-parse --short=7 HEAD`, « inconnu » sans git) et la date UTC de construction. Système, version et architecture : par `crates/platform` ou une crate, au choix de T39, noté dans [DECISIONS.md](DECISIONS.md).
- **Export de débogage** : contenu du `resume.txt` construit par une fonction pure de `client-core` (testée sans disque, sans secret dedans) ; l'écriture du `.zip` se fait hors d'une tâche Tokio. Nouvelle dépendance du client seulement (`zip`, sans feature de chiffrement) ; le serveur n'en ajoute aucune.
- **Fenêtre du partage** : la fenêtre à part réutilise `VideoSurface` (`views/video.rs`) comme le plein écran de `viewer_window.rs`. Où est regardé le partage (panneau, fenêtre, plein écran) est un état du modèle de `client-core`, pas de l'interface.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 22 | T34 — protocole 4 et serveur | T35 — mot de passe gardé |
| 23 | T36 — raccourcis globaux (cœur et systèmes) | T37 — bandeau et sons des événements |
| 24 | T38 — icônes et état micro/casque | T41 — partage dans une fenêtre, curseurs |
| 25 | T39 — réglages : Raccourcis, Audio, À propos | T40 — accueil |
| 26 | T42 — recette V1.3 et version 0.3.0-beta.1 | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent, les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T34), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser. Deux agents qui ajoutent chacun un champ à un même type de vue de `client-core` : le chef d'orchestre fusionne le second après le premier.

### Refus à la relecture

Ceux de la V1.2 (section suivante) s'appliquent, avec `SPEC-V1.3.md` comme périmètre, plus :

- Un texte de l'interface différent de `SPEC-V1.3.md` ou de [SPEC.md](SPEC.md), ou un texte ajouté qui n'y figure pas sans décision écrite.
- Un son joué alors que « Sons d'interface » est décoché ou le casque coupé (hors « Casque coupé »), ou deux événements qui partagent le même son.
- Un mot de passe écrit ailleurs que dans `passwords.json` : `servers.json`, journaux, export, message d'erreur.
- Un changement visuel hors des icônes prévues (couleurs, polices, espacements, logo) : c'est la V1.4.
- Une dépendance ajoutée au serveur, ou au client sans ligne dans [DECISIONS.md](DECISIONS.md).
- Un comportement décidé dans `crates/client` (tri des serveurs actifs, choix du canal, son d'un événement, validité d'un raccourci) au lieu d'une fonction pure testée de `client-core`.
- Un essai à la main déclaré fait : il va dans [ESSAIS.md](ESSAIS.md), section V1.3.

## V1.2

Exigences F99 à F129 de [SPEC.md](SPEC.md), F01, F20 et F23 modifiées. Choix fonctionnels : `SPEC-V1.2.md`. Changements de protocole prévus : section « V1.2 » de [PROTOCOL.md](PROTOCOL.md).

Les choix techniques viennent de deux études indépendantes (un agent Fable, un agent Opus, même consigne, le 29/11/2026), réconciliées par le chef d'orchestre. Ce qu'aucune ne garantit sans essai est un prototype (T18 à T22), avec un critère chiffré et un repli.

### Reprise — état au 05/12/2026

**Arrêt sur essais.** Toutes les tâches de code de la V1.2 (T19, T22 à T33) sont cochées et sur `main`. Il ne reste que les essais à la main de Bastien, tous dans [ESSAIS.md](ESSAIS.md) (une séance : un Mac, un PC Windows 11, si possible Windows 10). T18, T20 et T21 restent non cochées jusqu'à ces essais ; les choix à valider sont au §6 du même document.

| Tâche | État | Où |
| --- | --- | --- |
| T19, T22 à T33 | cochées | `main`, détail dans [HISTORIQUE.md](HISTORIQUE.md) |
| T21 | relu, corrigé, compilé et lancé (`--help`) par la CI ; **mesures à faire par Bastien** | `proto/v1.2` (poussée), consignes dans [ESSAIS.md](ESSAIS.md) |
| T18 | macOS mesuré ; mesure Windows à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |
| T20 | mesuré sans geste humain ; 5 essais à la main à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |

Ordre de reprise :

1. Essais à la main de Bastien ([ESSAIS.md](ESSAIS.md)).
2. Selon leurs résultats : cocher T18, T20, T21, ou rouvrir la tâche concernée (replis dans « Prototypes et replis »).
3. Trancher les points « à décider » de la recette V1.2 ([RECETTE.md](RECETTE.md), « Écarts et limites connus »).

**Règle levée par Bastien le 29/11/2026** : une tâche peut démarrer sans attendre les mesures à la main du prototype dont elle dépend. On construit sur le choix principal ; Bastien fait tous les essais à la main (Windows T18 et T21, Mac T20, recette) en une seule séance à la fin. Les prototypes T18, T20 et T21 restent non cochés jusqu'à ses mesures, et rien de ce qui se vérifie à la main n'est déclaré vérifié. Si un essai échoue alors, le repli du tableau s'applique à la tâche concernée.

**Ce que T27 laisse aux tâches suivantes** :

- Pour T29 et T30 : traits de `disvoice_client_core::media`, tous `Send`. `ScreenSource::start(CaptureRequest, FrameSink)` pousse depuis son fil (file de 2, jamais bloquant) ; `ShareAudioSource::start(ShareAudioSink)` écrit du stéréo entrelacé à 48 kHz en `f32`, sans allocation ni verrou ; `VideoEncoder::encode` rend de l'Annex B avec SPS et PPS avant chaque IDR (VideoToolbox sort de l'AVCC : à convertir), sans image B, profil `42e01f`, débit jamais demandé sous 250 kbit/s ; `VideoDecoder::decode`. Images en NV12 (`VideoFrame`) ; `VideoFrame::from_planes` exige `lignes × pas` octets par plan.
- Pour T31, côté `crates/platform` (T29) : activer la feature `share` de `disvoice-platform` dans le client ; poser sur le binaire du client le chemin `-rpath /usr/lib/swift` (comme `crates/platform/build.rs`), sans quoi il ne se charge pas ; `share::support()`, `share::pick(done)` sous macOS (sélecteur du système), `share::video_encoder()`, `share::video_decoder()` ; `PreparedShare::start` et la libération d'une source bloquent : hors d'une tâche Tokio.
- Pour T31, sous Windows (T30) : `share::pick` rend « non pris en charge » ; le client dessine sa liste avec `share::sources()` (`SourceEntry { kind, title, process, minimized, choice }`) et ouvre avec `share::open(&choice)` ; `support()` peut rendre `UnavailableReason::MissingComponent` (Media Foundation absente d'une édition N) ; une fenêtre fermée ou un écran débranché arrête la capture sans que la chaîne le sache (il faudrait un rappel « source terminée » dans le trait : à décider en T31).
- Pour T31 : `PreparedShare::start`, puis `start_share`, puis `ScreenShare::start_sharing` après l'`ack` ; `ScreenShare::request_watch` rend le `watch_share`, puis `ScreenShare::watch` après l'`ack` (ou `watch(ancien)` / `unwatch()` si le serveur refuse) ; **`ScreenShare::offer_sent(RequestId)` après chaque offre envoyée**, sinon une offre refusée bloque la session ; chaque message du serveur passe par `handle_server_message` ; `frames()` rend les images ; `send_state()` dit si le partage ne peut pas partir au plafond du serveur ; `AudioEngine::set_share_volume`. Restent à faire en T31 : routage de `sdp_answer` avec `session: "screen"` dans `ServerManager`, réouverture de la session après une perte d'ICE ou une réponse SDP inacceptable, volume du partage conservé dans les réglages.

### Architecture V1.2

Un nouveau crate, pas de nouveau binaire :

| Crate | Rôle |
| --- | --- |
| `crates/platform` | Code propre à chaque système : capture d'écran, son d'une application, encodeur et décodeur vidéo, touche globale, schéma d'URL et instance unique. Un dossier par système (`macos/`, `windows/`), et une implémentation « indisponible » pour les autres. |

- **Traits côté consommateur** : `client-core/src/media/` définit `ScreenSource`, `ShareAudioSource`, `VideoEncoder` et `VideoDecoder`, et `client-core/src/audio/input.rs` définit `InputListener` (la touche de push-to-talk), chacun de 1 à 3 méthodes, chacun avec un faux de test. `crates/platform` les implémente, `crates/client` assemble. `client-core` reste testable sans écran, sans carte graphique et sans système particulier.
- **Images** : elles traversent les traits en mémoire, au format NV12 (`VideoFrame`). Pas de texture partagée entre crates en V1.2.
- **Relais d'écran** : `crates/server/src/voice/screen/`, dans sa propre tâche Tokio, pour que la vidéo ne retarde jamais la voix. Une seule boucle de réception UDP ; `voice/demux.rs` route par (utilisateur, session).
- **Deux sessions WebRTC par participant** : la session vocale ne change pas ; la session « écran » porte les partages émis et regardés, et ne s'ouvre qu'à la demande.
- **Droits** : `rights.rs` reste le seul endroit qui décide : qui partage, qui modère le vocal, qui est mentionnable, et ce que voit un membre invité dans un canal réservé.
- **Features Cargo de `client-core`** : `share` (module `media/`, active par défaut) et `deepfilter` (réduction de bruit « Avancée »). Le MCP et le bot désactivent les deux.
- **`unsafe`** : autorisé dans `crates/platform` pour les appels système, commenté (`CLAUDE.md` mis à jour).

Fichier miroir, champs ajoutés (facultatifs, `config_version` reste à 2) :

```toml
share_max_bitrate_kbps = 8000   # débit maximal d'un partage d'écran

[[categories.channels]]
id = 2
name = "Salon vocal"
type = "voice"
share = "everyone"              # ou "admins", "nobody"
```

### Prototypes et replis

Les prototypes sont du code jetable, dans des `examples/` sur une branche `proto/v1.2` qui n'est pas fusionnée. Seules leurs mesures entrent dans [DECISIONS.md](DECISIONS.md). Les mesures Windows sont faites par Bastien sur sa machine.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T18** — affichage GPUI | Images 1080p générées, affichées 10 min à 30 puis 60 images par seconde, fenêtre et plein écran | macOS : 60 images par seconde, moins de 15 % d'un cœur. Windows : 30 images par seconde avec un intervalle p95 < 40 ms, moins de 30 % d'un cœur, mémoire stable à 20 Mo près | Dans l'ordre : image réduite à la taille de la vue avant l'envoi au GPU ; affichage limité à 720p sous Windows ; surfaces NV12 ajoutées au moteur DirectX dans une copie épinglée de GPUI |
| **T19** — relais str0m | 3 partages synthétiques à 6 Mbit/s, 10 spectateurs chacun, en plus des 50 clients audio du test de charge | 0 perte audio ; p95 du relais audio < 5 ms ; mémoire serveur < 200 Mio ; première image < 1 s après `watch_share` ; SDP de la session écran < 10 Kio | Mode RTP dans la session écran ; tampon de renvoi vidéo réduit ; pistes ajoutées par le serveur (`share_track`) ; plafond de spectateurs par partage |
| **T20** — macOS | Sélecteur du système → ScreenCaptureKit → VideoToolbox → boucle locale → décodage → `surface` ; son d'une fenêtre ; touche globale dans un jeu plein écran ; ouverture d'un lien | 1080p à 30 images par seconde pendant 5 min sans image perdue ; moins de 15 % d'un cœur (M1) ; capture → affichage < 150 ms ; aucune voix de Disvoice dans le son capturé ; son de la seule application pour une fenêtre ; 200 appuis sur 200 vus en moins de 20 ms ; fenêtre de confirmation du lien en moins de 2 s | Sélecteur construit dans le client, avec l'autorisation « Enregistrement de l'écran » ; « process taps » Core Audio, sinon partage de fenêtre sans son ; ajout par lien collé seulement |
| **T21** — Windows | Capture → Media Foundation (encodage et décodage H.264) → affichage ; son par processus dans les deux modes ; touche globale dans un jeu plein écran, dont un lancé en administrateur ; registre et instance unique | Encodage 1080p à 30 images par seconde avec moins de 10 % de processeur ; le jeu partagé ne perd pas plus de 10 % de ses images par seconde ; son de la seule application ; 200 appuis sur 200 vus en moins de 20 ms ; lien ouvert dans l'instance déjà lancée en moins de 2 s | OpenH264 (binaire Cisco téléchargé avec l'accord de l'utilisateur), et 720p par défaut s'il prend plus de 30 % d'un cœur ; partage sans son ; scrutation du clavier (`GetAsyncKeyState`) à la place de Raw Input ; ajout par lien collé seulement |
| **T22** — DeepFilterNet | Compilation macOS et Windows (MSVC) ; temps par bloc de 10 ms ; latence ajoutée ; 5 min de silence numérique ; taille du binaire | Médiane < 2 ms et p99 < 4 ms par bloc ; latence ajoutée ≤ 40 ms ; aucun échantillon invalide (NaN) ; binaire alourdi de 30 Mo au plus (15 Mo à l'origine, relevé par Bastien le 04/12/2026) | « Avancée » n'est pas livrée : feature `deepfilter` désactivée, F128 s'applique, T24 ne garde que deux niveaux et « Tester mon micro » |

Mesure sans critère, en T20 : installer deux versions du client à la suite et noter si macOS redemande ses autorisations (signature ad hoc). Le résultat est documenté dans le README, pas corrigé en V1.2.

Si le partage reste sous ses critères sur un système après tous les replis, il n'y est pas livré en V1.2 : le bouton « Partager » y est signalé indisponible (F129), et regarder reste possible si l'affichage tient.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 13 | T18 — prototype d'affichage | T19 — prototype de relais |
| 14 | T20 — prototype macOS | T22 — prototype DeepFilterNet |
| 15 | T21 — prototype Windows (avec Bastien) | — |
| 16 | T23 — protocole 3 et serveur | T24 — push-to-talk et réduction de bruit (audio) |
| 17 | T25 — relais d'écran | T26 — touche globale et lien d'invitation |
| 18 | T27 — chaîne de partage du client | T28 — interface : mentions et modération vocale |
| 19 | T29 — capture et vidéo macOS | T30 — capture et vidéo Windows |
| 20 | T31 — interface du partage | — |
| 20 bis | T33 — réduction de bruit « Avancée » | — |
| 21 | T32 — recette V1.2 | — |

Les règles des étapes à deux agents de la V1.1 s'appliquent : un worktree par agent, les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol`, seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser.

### Refus à la relecture

Le chef d'orchestre renvoie une tâche, sans la cocher, dans chacun de ces cas. Chaque tâche ajoute les siens.

- `cargo fmt`, `cargo clippy -- -D warnings` ou `cargo test --workspace` échoue, ou un test est ignoré sans raison écrite.
- Une exigence F de la tâche n'a pas de test, ou son test d'intégration ne démarre pas un vrai serveur.
- Un appel propre à un système, ou un `unsafe`, hors de `crates/platform` ; un `unsafe` sans commentaire.
- Une règle métier (droits, limites, résolution des mentions, état d'un partage) écrite dans une couche d'entrées/sorties au lieu d'une fonction pure testée.
- Un droit décidé ailleurs que dans `rights.rs`, ou une valeur du client crue sans validation (tailles, débit, nombre de pistes, état).
- Le protocole modifié hors de `crates/protocol`, ou sans `docs/PROTOCOL.md` dans le même changement ; un `match` sur un message avec `_ =>`.
- Une allocation ou un verrou dans un rappel audio ; un appel bloquant dans une tâche Tokio.
- De la logique dans `crates/client` ; un trait sans son faux de test.
- Une mesure de la V1.1 qui régresse (test de charge, mémoire du serveur, image Docker) sans décision écrite.
- Un prototype rendu sans ses chiffres, ou une tâche commencée alors que le prototype dont elle dépend a échoué sans que son repli soit choisi.
- Quelque chose hors du périmètre de `SPEC-V1.2.md`.

### Étape 13 — Prototypes d'affichage et de relais (2 agents)

- [ ] **T18** — Prototype d'affichage vidéo dans GPUI 0.2.2. Risque principal de F123.
  - **Fichiers** : `crates/client/examples/video_view.rs`, jetable.
  - **Contenu** : images NV12 générées (mire animée, compteur d'images incrusté). macOS : `surface()` avec un `CVPixelBuffer`. Windows : conversion en BGRA, `RenderImage`, `img()`, et `drop_image` de l'image précédente à chaque trame. Vue vidéo dans sa propre entité, plein écran dans une fenêtre à part.
  - **Sortie** : le tableau de mesures de T18 rempli pour les deux systèmes, et le repli retenu s'il y en a un.
  - **Refusé si** : la mesure Windows manque ; la mémoire n'est pas relevée sur 10 min ; le compteur d'images affichées n'est pas comparé au compteur d'images produites.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [ ] **T20** — Prototype macOS : capture, son, encodeur, touche, lien.
  - **Fichiers** : squelette de `crates/platform` et ses `examples/macos_*.rs`, jetables.
  - **Contenu** : `SCContentSharingPicker`, ScreenCaptureKit en NV12 avec curseur, VideoToolbox en encodage et décodage sans images B, son d'un écran et d'une fenêtre avec exclusion du processus, `CGEventTap` en écoute seule (touches et boutons de souris), `CFBundleURLTypes` et `on_open_urls` dans un bundle signé ad hoc.
  - **Sortie** : mesures de T20, versions exactes des crates à épingler (`screencapturekit`, liaisons VideoToolbox), autorisations demandées par macOS et leur tenue après une seconde version.
  - **Refusé si** : le son d'une fenêtre n'est pas vérifié avec une autre application qui joue du son en même temps ; l'essai de la touche n'est pas fait dans un jeu en plein écran.
  - **Dépend de** : T18 (affichage par `surface`).
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T20.

### Étape 15 — Prototype Windows (1 agent, mesures par Bastien)

- [ ] **T21** — Prototype Windows : capture, son, encodeur, touche, lien.
  - **Fichiers** : `crates/platform/examples/windows_*.rs`, jetables. L'agent écrit et fait compiler par la CI ; Bastien lance et relève les chiffres.
  - **Contenu** : Windows.Graphics.Capture avec une liste d'écrans et de fenêtres construite à la main (pour garder la fenêtre choisie, donc son processus), conversion en NV12, Media Foundation en encodage et décodage H.264, bouclage WASAPI par processus (« inclure » pour une fenêtre, « exclure Disvoice » pour un écran), Raw Input et scrutation du clavier côte à côte, clé `HKCU\Software\Classes\disvoice` et instance unique.
  - **Sortie** : mesures de T21, système et carte graphique de l'essai, choix entre Raw Input et scrutation, repli retenu pour l'encodeur s'il y en a un.
  - **Refusé si** : un chiffre vient d'une estimation et pas de la machine ; le jeu lancé en administrateur n'est pas essayé.
  - **Dépend de** : T18, T20 (squelette du crate).
  - **État au 04/12/2026** — relu par un agent indépendant, corrigé (double libération dans le bouclage audio par processus, chiffres qui pouvaient être flatteurs), fusionné dans `proto/v1.2` (commit `75ce2ec`) et poussé. Prouvé par la CI : compilation, édition de liens et lancement `--help` des quatre exemples sous Windows. **Rien n'est mesuré.**
    - Écart avec le plan : l'API `windows` 0.62.2 est utilisée directement, pas `windows-capture` 2.0.1 (qui rend des images BGRA en mémoire et ne partage pas le périphérique D3D11 avec Media Foundation). La chaîne reste sur le GPU : texture capturée → conversion NV12 par le processeur vidéo D3D11 → encodeur.
    - OpenH264 (repli de l'encodeur) n'est pas prototypé.
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T21.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans [HISTORIQUE.md](HISTORIQUE.md), note les décisions dans [DECISIONS.md](DECISIONS.md) et les essais à la main dans [ESSAIS.md](ESSAIS.md), commite, pousse sur `main`, puis lance la tâche suivante.
