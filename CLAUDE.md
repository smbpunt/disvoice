# Disvoice

Serveur vocal self-hosted (Rust). Spec : `docs/SPEC.md`. Architecture, tâches et boucle de travail : `docs/PLAN.md`.

## Commandes

Rust est installé par Homebrew (rustup keg-only). Préfixer chaque commande :

```bash
export PATH=/opt/homebrew/opt/rustup/bin:$PATH
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Règles de code

- Rust stable, édition 2024. Pas de `unsafe` sauf FFI audio indispensable, commenté.
- Pas de `unwrap()` / `expect()` hors tests et hors invariants prouvés ; erreurs typées avec `thiserror` dans les bibliothèques, `anyhow` dans les binaires.
- Aucun appel bloquant dans une tâche Tokio (SQLite passe par `spawn_blocking` ou un thread dédié).
- Aucune allocation ni verrou bloquant dans les callbacks audio temps réel.
- Toute entrée réseau est validée côté serveur (tailles, droits, état). Le client n'est jamais cru sur parole.
- Les droits (membre/admin) sont vérifiés à un seul endroit côté serveur, pas dispersés.
- Chaque exigence F implémentée a au moins un test ; les tests d'intégration démarrent un vrai serveur sur des ports libres.
- Le protocole ne change que dans `crates/protocol`, avec `docs/PROTOCOL.md` mis à jour dans le même changement.
- `crates/client` ne contient que de l'interface ; la logique vit dans `client-core`.
- Rien hors du périmètre V1 (voir la fin de `docs/SPEC.md`).
- Commentaires et docs en français, identifiants en anglais.

## Commits

Messages en français, courts et directs. Les agents ne commitent pas : c'est la session principale qui commite après vérification.
