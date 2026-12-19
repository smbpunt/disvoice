# Disvoice V1.8 — Tâches terminées

Partie V1.8 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.8 — tâches terminées

La préparation du 19/12/2026 (exigences F315 à F378, protocole 9 décrit, plan T116 à T134) n'est pas une tâche numérotée.

- [x] **T116** — Prototype : icône, fenêtre cachée, pastille, démarrage.
  - **Fait le 19/12/2026** : `crates/client/examples/tray_probe/` sur la branche `proto/v1.8` (non fusionnée) ; mesures dans [decisions.md](decisions.md).
  - **Mesuré** (macOS, machine libre) : changement d'image de l'icône 0,33 ms au p99 ; fenêtre rouverte en 97 ms au p99, même cadre 20 fois sur 20 ; 0,006 % d'un cœur fenêtre cachée ; pastille du Dock relue ; `SMAppService` inscrit, lu, retiré. Les cinq critères sont atteints, aucun repli sous macOS.
  - **Non vérifié** : rien sous Windows (essai T116.6), aucun clic (T116.1 à T116.5), un seul écran branché.
- [x] **T117** — Prototype : coût des messages privés.
  - **Fait le 19/12/2026** : `crates/server/examples/direct_probe/` sur la branche `proto/v1.8` ; schéma et index de `0017`, requêtes et plans dans [decisions.md](decisions.md).
  - **Mesuré** (base de 365 Mo, 1 000 000 de messages privés et autant de canaux) : liste 3,1 ms au p95 ; non-lus 18,5 ms ; lecture pendant la rétention 26,5 ms après repli (lots de 100, pause) ; 1,168 fois le poids d'un message de canal ; disposition 0,01 ms avec l'index partiel. Les cinq critères sont atteints, le plan n'est pas repris.
  - **Écart** : la requête actuelle des non-lus des canaux et la passe de rétention en un seul travail ne tiennent pas avec les conversations : corrections confiées à T120 et T126.
- [x] **T119** — Protocole 9.
  - **Fait le 19/12/2026** : version 9 ; types, constantes, 16 requêtes, 11 messages du serveur et 8 erreurs dans `crates/protocol` (`types/direct.rs`, `types/direct_members.rs`, `types/lists.rs`, `messages/direct_requests.rs`, `messages/direct_events.rs`) ; `welcome`, `ServerSnapshot`, `Profile`, cibles d'envoi et de nettoyage, stockage étendus. Le serveur répond `invalid_state` à toute requête de conversation et sert des valeurs neutres, marquées « Provisional (T119) ».
  - **Relecture** indépendante : aucun constat bloquant ; corrigés : `PROTOCOL.md` qui annonçait encore la version 8, `change` et mentions `@tous` non validés, défauts dérivés retirés, fichiers tenus à 400 lignes par compression (découpés).
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 248 réussis, 0 échec, 1 ignoré.
  - **Non vérifié** : rien sous Windows hors CI.
- [x] **T118** — Prototype : notifications système.
  - **Fait le 19/12/2026** : `crates/client/examples/notify_probe/` sur la branche `proto/v1.8` ; mesures et consignes pour T130 dans [decisions.md](decisions.md).
  - **Mesuré** (macOS, machine libre) : hors paquet, « indisponible » sans plantage ; depuis le `.app` signé ad hoc ouvert par `open`, la demande d'autorisation est émise.
  - **Non mesuré** : autorisation accordée et 20 notifications (personne n'a répondu à la demande, l'agent n'y répond pas) : essais T118.5 et T118.6 ; ouverture d'une notification ; tout Windows (T118.7, T118.8).
- [x] **T121** — Client : réglage des sons.
  - **Fait le 19/12/2026** : sons « Message privé » et « Message » (à demi-amplitude), 21 sons en cinq catégories, un interrupteur par son et par catégorie gardés dans `audio.json`, « Écouter », fonction pure du son d'un message (branchée par T130). `cue_allowed` est la seule règle ; la copie de `CuePlayer` et la garde de `PlaybackPipeline` sont retirées.
  - **Relecture** indépendante : aucun constat bloquant ; corrigés : test de « Écouter » hors vocal, test de demi-amplitude contre une référence, son en attente abandonné si le casque se coupe avant le démarrage de la chaîne, champs morts du moteur audio.
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 260 réussis, 0 échec, 1 ignoré.
  - **Non vérifié** : rien n'a été entendu ni vu à l'écran (essais T121.1 et T121.2).
- [x] **T120** — Serveur : messages privés à deux.
  - **Fait le 19/12/2026** : migration `0017` (schéma de T117), module `direct/` (`open_direct`, `hide_conversation`, `fetch_conversations`, `conversation_opened`), droits dans `rights/direct.rs`, tout le chat dans une conversation par les messages existants, diffusion aux seuls participants par `chat/audience.rs`, non-lus des conversations dans `welcome`, filtre `place = 'layout'` (disposition, `heaviest_channels`, `largest_files`), non-lus des canaux par la requête de T117.
  - **Relecture** indépendante : un constat bloquant, corrigé : le nettoyage « fichiers anciens » balayait les conversations et pouvait rediffuser un message privé aux anciens lecteurs d'un canal supprimé dont l'identifiant avait été repris. Corrigés aussi : test de non-diffusion creux, `MessageId` d'une conversation dans une requête de canal, lieu introuvable, nombre de messages d'une fiche limité aux canaux.
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 282 réussis, 0 échec, 1 ignoré.
  - **Non fait** : aucun test de partage d'écran sur l'identifiant d'une conversation (`start_share` et `watch_share` ne nomment aucun `ChannelId`). Reste « Provisional » : groupes (T122), blocage, refus, état `read_only`, désactivation (T124), photo du serveur (T128).
  - **Non mesuré** : la liste des conversations dans sa forme livrée (1 requête par page et 4 par ligne) n'a pas été remesurée sur la base de T117 : à la recette.
- [x] **T122** — Serveur : groupes, « écrit… », accusés de lecture.
  - **Fait le 19/12/2026** : `create_group`, ajout, retrait, renommage, départ, `conversation_updated` ; gestionnaire et succession ; plancher d'arrivée par une seule fonction (`rights::readable_floor`) pour chaque lecture ; groupe et fichiers supprimés au dernier départ ; `typing` relayé, borné par le hub avant toute lecture en base, jamais gardé ; `read_receipt` et `seen` publiés par `mark_read`, retenus pour un Invisible hors vocal.
  - **Relecture** indépendante : aucun constat bloquant ; corrigés : `typing` qui distinguait un canal d'un identifiant inconnu (canaux réservés devinables), message cité d'avant l'arrivée vérifié dans l'historique, la recherche et la liste, `activity_at` d'un ajouté borné à son arrivée, journaux sans identifiants de participants, tests manquants (retrait, envois en cours, admin non gestionnaire).
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 329 réussis, 0 échec, 1 ignoré.
  - **Non fait** : fonction pure « nom affiché » côté serveur (c'est le client qui compose le nom, T127) ; gestionnaire banni, blocage, `groups_disabled` : T124.
- [x] **T123** — Client : icône, arrière-plan, pastille, démarrage.
  - **Fait le 19/12/2026** : traits `TrayIcon`, `AppBadge`, `Autostart` (`client-core/src/desktop/`) et leurs implémentations de `crates/platform` (`tray/`, `badge/`, `autostart/`, `window/`) ; fonctions pures de l'image, du menu et de la pastille ; `Intent::Quit` ; croix qui cache ou quitte ; un seul chemin de réouverture (`crates/client/src/desktop.rs`) ; fenêtre au premier plan connue du modèle et `mark_read` gardé par elle (F324) ; « Lancer au démarrage » et « Démarrer réduit » ; sous Windows, fenêtre cachée et repli « réduite » par la constante `HIDING`.
  - **Relecture** indépendante : aucun constat bloquant ; corrigés : icône fantôme après « Quitter » sous Windows, icône perdue pour la session si l'Explorateur n'est pas prêt (nouvel essai toutes les 2 s et à `TaskbarCreated`, disponibilité apprise par le modèle), premier plan supposé au lancement, découpages (`dispatch`, `launch_full`, `tray/windows/`), échec du démarrage automatique dit à côté de la case.
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 302 réussis, 0 échec, 1 ignoré.
  - **Non vérifié** : aucun vrai système n'a été touché (ni icône, ni pastille, ni élément de connexion, ni fenêtre) : essais T123.1 à T123.12. Le code Windows n'est compilé que par la CI.
  - **Non fait** : fenêtre principale cachée et fenêtre de partage visible, le clic du Dock ne ramène pas la fenêtre (GPUI 0.2.2 n'appelle `on_reopen` que sans fenêtre visible) : essai T123.11.
- [x] **T125** — Client : messages privés à deux.
  - **Fait le 19/12/2026** : état `Conversations` et fonction unique du lieu affiché (`state/places.rs`) ; section « Messages privés » (lignes, extrait, pastille, « Voir plus », vide), fil d'une conversation par `ChannelChat`, participants à droite, « Masquer », bouton de la fiche ; non-lus de conversation dans la carte, les tris, l'accueil, « On parle de vous » et la pastille de l'application ; autorité d'un lieu par une fonction pure (`state::Authority`) ; `@tous` écarté hors des canaux ; une seule garde de lecture (`reads_now`, F324).
  - **Relecture** indépendante : un constat bloquant, corrigé : `fetch_conversations` redemandé sans fin quand une page ne portait que des groupes (le curseur est maintenant la plus ancienne conversation reçue, groupes compris). Corrigés aussi : non-lu resté après la suppression du message qui avait fait apparaître la conversation, droits du menu d'un message dans une conversation (chacun épingle, personne ne supprime le message ni ne retire la réaction d'un autre, admin compris), réponse lue après un événement plus récent, groupes hors du total des non-lus, tests manquants ou creux.
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 3 428 réussis, 0 échec, 1 ignoré.
  - **Non vérifié** : rien n'a été vu à l'écran (essais T125.1 à T125.7).
  - **Non fait** : groupes (laissés de côté jusqu'à T127), blocage, lecture seule et désactivation (T129), notifications (T130).
