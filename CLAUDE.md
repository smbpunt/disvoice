# Disvoice

Serveur vocal self-hosted (Rust). Spec : `docs/SPEC.md`. Travail en cours et architecture : `docs/PLAN.md`. Boucle de travail et règles de relecture : `docs/WORKFLOW.md`. Le suivi est rangé par version dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `requirements.md` (exigences F numérotées), `decisions.md`, `history.md`, `manual-tests.md` (essais), `acceptance.md` (recette), `plan.md` (livraisons publiées) ; `docs/HISTORY.md`, `DECISIONS.md` et `ACCEPTANCE.md` n'en sont que l'index. `docs/MANUAL-TESTS.md` est la liste unique de ce qui reste à essayer à la main. Une tâche ne lit que le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

## Documents

- Un dossier par livraison, au lieu d'en empiler plusieurs dans le même.
- Noms de fichiers en anglais, textes en français.

## Commandes

Rust est installé par Homebrew (rustup keg-only). Préfixer chaque commande :

```bash
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Règles de code

- Rust stable, édition 2024. Pas de `unsafe` sauf FFI audio indispensable et appels système de `crates/platform` (capture, vidéo, saisie, icône, notifications, pastille, démarrage, moins d'animations, lecteur YouTube, position de la souris, réglage du rendu Windows), commenté.
- Pas de `unwrap()` / `expect()` hors tests et hors invariants prouvés ; erreurs typées avec `thiserror` dans les bibliothèques, `anyhow` dans les binaires.
- Aucun appel bloquant dans une tâche Tokio (SQLite passe par `spawn_blocking` ou un thread dédié).
- Aucune allocation ni verrou bloquant dans les callbacks audio temps réel.
- Toute entrée réseau est validée côté serveur (tailles, droits, état). Le client n'est jamais cru sur parole.
- Les droits (membre/admin) sont vérifiés à un seul endroit côté serveur, pas dispersés.
- Chaque exigence F implémentée a au moins un test ; les tests d'intégration démarrent un vrai serveur sur des ports libres.
- Le protocole ne change que dans `crates/protocol`, avec `docs/PROTOCOL.md` mis à jour dans le même changement.
- `crates/client` ne contient que de l'interface ; la logique vit dans `client-core`.
- Rien hors du périmètre V1 (voir la fin de `docs/SPEC.md`).
- Compatibilité, à partir de la `0.17.0` : un client, un bot ou un programme de musique de la version stable précédente marche avec un serveur plus récent, et l'inverse. On ajoute au protocole, sans retirer, renommer ni changer le sens de ce qu'une stable a publié ; un champ ajouté a une valeur par défaut, et l'inconnu est toléré à la lecture. Une rupture demande l'accord de Bastien et s'annonce une stable à l'avance. Une mise à jour garde la base et le fichier TOML, commentaires compris. Pour le protocole, rien n'est promis entre deux versions de développement, ni avec les bêtas d'avant la `0.17.0`.
- Anglais par défaut : identifiants, commentaires, journaux, messages d'erreur internes, noms de tests. Seules les docs de `docs/` (et ce fichier) restent en français. Les textes affichés à l'utilisateur passent par les catalogues `i18n` (français et anglais). Le code existant encore en français se traduit quand on le touche, sans passe dédiée.

## Conception

Les principes SOLID, traduits en Rust. La revue de code les vérifie.

- **Une responsabilité par module** : un module fait une chose (ex. `auth`, `chat`, `voice`), et un fichier dépasse rarement 400 lignes. Une fonction de plus de 50 lignes se découpe.
- **Séparer la logique des entrées/sorties** : les règles métier (droits, validation, état des canaux, tampon de gigue) sont des fonctions ou types purs, testables sans réseau, sans base et sans carte son. Le réseau, SQLite et l'audio sont des couches fines autour.
- **Dépendre de traits aux frontières** : stockage, horloge, périphériques audio et transport passent par un trait défini côté consommateur, pour pouvoir les remplacer en test. Pas de trait sans au moins deux implémentations (la vraie et celle de test).
- **Traits petits et ciblés** : plusieurs traits de 2–3 méthodes plutôt qu'un gros.
- **États invalides impossibles** : `enum` plutôt que booléens ou chaînes, types dédiés pour les identifiants (`UserId`, `ChannelId`) et les valeurs bornées (débit, longueur de message), validés à la construction.
- **Étendre sans modifier** : un nouveau message de protocole = une variante d'`enum` et un `match` exhaustif, sans `_ =>` qui masquerait un oubli.
- **Composition plutôt qu'état global** : pas de `static` mutable ni de singleton ; les dépendances sont passées explicitement. État partagé minimal, de préférence par messages (canaux Tokio) plutôt que par `Arc<Mutex<…>>`.
- **Pas de duplication, pas d'abstraction anticipée** : factoriser à la troisième occurrence, ne rien ajouter « pour plus tard ».
- **API publiques minimales** : `pub(crate)` par défaut, tout élément `pub` est documenté. Suivre les Rust API Guidelines pour le nommage.
- **Simplicité** : pas de macro maison, de généricité ou de durée de vie explicite quand une version simple suffit.

## Commits

Messages en anglais, courts et directs. Les agents ne commitent pas : c'est la session principale qui commite après vérification.
