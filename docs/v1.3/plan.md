# Disvoice V1.3 — Plan d'implémentation

Partie V1.3 de [PLAN.md](../PLAN.md).

## V1.3

Exigences F130 à F155 de [SPEC.md](../SPEC.md), F01, F21, F24, F61, F62, F64 et F109 modifiées. Choix fonctionnels, textes exacts de l'interface et tableau des sons : `docs/v1.3/spec.md`. Protocole 4 prévu : section « V1.3 — prévu » de [PROTOCOL.md](../PROTOCOL.md). Version visée à la fin : `0.3.0-beta.1`.

La V1.3 est une version d'interface : pas de prototype, pas de changement audio, vidéo ni d'hébergement. Le serveur ne change que dans T34. La V1.2 reste en attente des essais à la main de Bastien (section suivante) : la V1.3 ne les attend pas et n'y touche pas.

### Reprise — état au 05/12/2026

V1.3 terminée côté code : T34 à T42 sont cochées et sur `main`, version `0.3.0-beta.1` (détail dans [v1.3/history.md](history.md), recette dans [v1.3/acceptance.md](acceptance.md)). Aucune tâche en cours.

**Reste à Bastien** : la séance d'essais à la main ([v1.3/manual-tests.md](manual-tests.md), aucun essai fait) ; les « Choix à valider (V1.3) » à la fin de la même page ; le tag `v0.3.0-beta.1`, qui publie l'image et les binaires (changer alors l'image du README, encore en `0.2.0-beta.3`).

### Architecture V1.3

Pas de nouveau crate ni de nouveau binaire.

- **Mots de passe** : un fichier `passwords.json` du dossier du client, écrit par `files::write_atomic` en `Visibility::Private`, à côté de `servers.json` qui n'en contient toujours aucun. Un module de `client-core` le lit et l'écrit ; le gestionnaire de serveurs s'en sert. Le commentaire d'en-tête de `server_list.rs`, qui expliquait l'ancien choix, est mis à jour, et le changement de choix noté dans [v1.3/decisions.md](decisions.md).
- **Événements → sons** : une fonction pure de `client-core` dit, pour un message du serveur et l'état connu (mon canal vocal, moi ou un autre), quel son jouer et quel bandeau afficher. `CueKind` gagne une variante par son du tableau du § 3 de `docs/v1.3/spec.md`, générée comme les sons actuels (`audio/cue.rs`).
- **Raccourcis** : `InputListener` (`client-core/src/input.rs`) suit plusieurs raccourcis à la fois, chacun avec ses modificateurs, au lieu d'une seule touche. Un type `Shortcut` validé à la construction (touche ou bouton, 0 à 3 modificateurs, pas de clic gauche, pas de modificateur seul) ; le push-to-talk garde son type actuel. Les implémentations de `crates/platform` (macOS `CGEventTap`, Windows Raw Input) lisent l'état des modificateurs ; le faux de test suit.
- **Icônes** : fichiers SVG Lucide dans `crates/client/assets/icons/`, avec la licence ISC de Lucide dans le même dossier et une ligne dans le README ; une `AssetSource` du client les embarque (`include_bytes!`), rien n'est lu sur le disque au lancement.
- **Informations de construction** : `crates/client/build.rs` fournit le commit court (`git rev-parse --short=7 HEAD`, « inconnu » sans git) et la date UTC de construction. Système, version et architecture : par `crates/platform` ou une crate, au choix de T39, noté dans [v1.3/decisions.md](decisions.md).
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

Ceux de la V1.2 (section suivante) s'appliquent, avec `docs/v1.3/spec.md` comme périmètre, plus :

- Un texte de l'interface différent de `docs/v1.3/spec.md` ou de [SPEC.md](../SPEC.md), ou un texte ajouté qui n'y figure pas sans décision écrite.
- Un son joué alors que « Sons d'interface » est décoché ou le casque coupé (hors « Casque coupé »), ou deux événements qui partagent le même son.
- Un mot de passe écrit ailleurs que dans `passwords.json` : `servers.json`, journaux, export, message d'erreur.
- Un changement visuel hors des icônes prévues (couleurs, polices, espacements, logo) : c'est la V1.4.
- Une dépendance ajoutée au serveur, ou au client sans ligne dans [v1.3/decisions.md](decisions.md).
- Un comportement décidé dans `crates/client` (tri des serveurs actifs, choix du canal, son d'un événement, validité d'un raccourci) au lieu d'une fonction pure testée de `client-core`.
- Un essai à la main déclaré fait : il va dans [v1.3/manual-tests.md](manual-tests.md), section V1.3.
