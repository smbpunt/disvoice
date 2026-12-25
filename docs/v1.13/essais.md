# Disvoice V1.13 — Essais à la main

Partie V1.13 de [ESSAIS.md](../ESSAIS.md).

- **T190.1** (macOS et Windows) — Comparer « Clair » et « Sombre » avec la `0.12.0-beta.1` sur l'accueil, un serveur, l'appel et les réglages : aucune différence, fond compris.
- **T190.2** (macOS et Windows) — Avec « Système », changer l'apparence du système, client ouvert : bascule immédiate, sans éclair.
- **T190.3** (deux écrans) — Passer la fenêtre sur un écran d'une autre échelle : grain net, sans couture.
- **T190.4** — Mettre `"theme": "violet"` dans `interface.json` : le client s'ouvre sur « Système ».

- **T193.1** (macOS, après T192) — Thème animé, activer « Réduire les animations » dans Accessibilité, revenir dans Disvoice : le fond ne bouge plus ; désactiver, revenir : il bouge.
- **T193.2** (Windows 11, après T192) — Même essai avec « Effets d'animation ».
- **T193.3** (macOS et Windows) — Lancer Disvoice réglage déjà actif : le fond ne bouge à aucun moment.
