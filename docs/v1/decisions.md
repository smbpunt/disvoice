# Disvoice V1 — Décisions et mesures

Partie V1 de [DECISIONS.md](../DECISIONS.md).

## V1 — en cours de route

- **T1** — Nom et mot de passe du serveur : lus dans le TOML au premier démarrage seulement, ensuite la base fait foi (les admins les changent depuis le client). Ports, maximum d'utilisateurs, débit par défaut et admins sont relus à chaque démarrage.
- **T1** — Pseudo unique sans tenir compte de la casse. Une seule session par identité : une nouvelle connexion remplace l'ancienne.
- **T1** — Limite par IP : 5 échecs par minute. Pas de message de débannissement (absent de la spec).
- **T1** — Les admins listés dans le TOML restent admins, même après une rétrogradation depuis le client.
- **T2a** — Ses propres messages ne comptent pas comme non-lus. Un admin ne peut ni s'expulser ni se bannir lui-même. Expulser un utilisateur hors ligne répond `not_found`. Personne ne modifie le message d'un autre, admin compris.
- **T2b** — Taille maximale d'un SDP portée de 16 à 48 Kio : une piste par participant, un canal doit pouvoir tenir 50 personnes.
- **T2b** — Débit par canal (F26) : le client encode au débit du canal, le serveur ne l'impose pas (il ne décode pas l'Opus). Serveur en ICE-lite, Opus seul.
- **T2b** — L'adresse UDP annoncée est l'adresse d'écoute ; derrière un NAT ou dans Docker il faut une adresse publique dans la config (traité en T3b).
- **T3a** — Annulation d'écho : AEC3 de WebRTC (crate `webrtc-audio-processing`, build embarqué). Compiler le client demande donc `meson`, `ninja` et `cmake` (pour libopus) ; le serveur n'en dépend pas.
- **T3a** — Activation vocale : seuil de -50 dBFS par défaut, maintien de 300 ms ; seules les trames où l'on parle sont encodées et envoyées. Rééchantillonnage par interpolation linéaire.
- **T3b** — Nouveau champ `[network] public_audio_address` (ou variable `DISVOICE_PUBLIC_AUDIO_ADDRESS`) : adresse annoncée pour l'audio, obligatoire sous Docker.
- **T3b** — Le mot de passe serveur n'est jamais écrit sur le disque côté client. Pas de reconnexion automatique après expulsion, bannissement, session remplacée, mauvais mot de passe ou pseudo pris.
- **T3b** — Test de charge mesuré le 27/11/2026 (50 clients, 5 canaux, 5 locuteurs par canal, 30 s) : 0 perte, p95 du relais < 3 ms, mémoire serveur 43 Mio en natif et 28 Mio sous Docker. Image Docker : 15,9 Mo (arm64).
- **T4** — GPUI retenu (`gpui` 0.2.2 de crates.io, feature `runtime_shaders` pour ne pas dépendre de la toolchain Metal de Xcode), pas de bascule sur Iced. La logique d'écran vit dans `client-core/src/app/` ; `crates/client` ne fait que dessiner.
- **T4** — Saisie sur une ligne (Entrée envoie), historique plus ancien chargé par un lien, dates au format `jj/mm/aaaa hh:mm` en heure locale, retrait d'un serveur de la liste possible.
- **T5** — Le micro est ouvert en vocal, et aussi pendant que l'écran des réglages est affiché (pour l'indicateur de niveau, F20) ; hors vocal rien n'est envoyé. L'état micro/casque coupé est persisté avec les réglages.
- **T5** — Les utilisateurs qui parlaient déjà quand on se connecte ne sont marqués qu'à leur prochaine prise de parole (le protocole ne le transmet pas dans `welcome`). Suppression et expulsion passent par une confirmation.
- **Étapes 2 et 3** — Les deux agents en parallèle travaillent chacun dans un worktree git ; le chef d'orchestre fusionne leurs diffs avant vérification.
