# Disvoice V1.13 — Essais à la main

Partie V1.13 de [ESSAIS.md](../ESSAIS.md).

- **T190.1** (macOS et Windows) — Comparer « Clair » et « Sombre » avec la `0.12.0-beta.1` sur l'accueil, un serveur, l'appel et les réglages : aucune différence, fond compris.
- **T190.2** (macOS et Windows) — Avec « Système », changer l'apparence du système, client ouvert : bascule immédiate, sans éclair.
- **T190.3** (deux écrans) — Passer la fenêtre sur un écran d'une autre échelle : grain net, sans couture.
- **T190.4** — Mettre `"theme": "violet"` dans `interface.json` : le client s'ouvre sur « Système ».

- **T193.1** (macOS, après T192) — Thème animé, activer « Réduire les animations » dans Accessibilité, revenir dans Disvoice : le fond ne bouge plus ; désactiver, revenir : il bouge.
- **T193.2** (Windows 11, après T192) — Même essai avec « Effets d'animation ».
- **T193.3** (macOS et Windows) — Lancer Disvoice réglage déjà actif : le fond ne bouge à aucun moment.

- **T188.1** (Windows) — Coût : artefact `proto-t188-windows` du [run 51804310147](https://github.com/smbpunt/disvoice/actions/runs/51804310147), gardé jusqu'au 24/01/2027. Le dézipper, fermer les autres applications, lancer `1-mesurer.cmd`, ne toucher à rien 12 à 15 minutes, renvoyer `resultat.txt` avec le modèle de carte et la fréquence de l'écran. Attendu : moins de 3 points de processeur et 5 de carte en plus ; sinon, choisir si le fond est fixe par défaut sous Windows.
- **T188.2** (Windows) — À l'œil : `2-regarder.cmd`, en haut à droite entre les panneaux : fluide et discret à 12 images par seconde ; noter si 8 se distingue.
- **T188.3** (macOS) — À l'œil, dans le vrai client avec « Néon » : fluide et discret. Si le mouvement gêne : dérive plus lente.
- **T188.4** (Windows) — Dans `resultat.txt`, lignes « behind, in sight » et « minimised » : `draws=0`.
