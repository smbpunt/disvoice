# Disvoice V1.14 — Essais à la main

Partie V1.14 de [ESSAIS.md](../ESSAIS.md).

## Prototype du lecteur (T202)

- **T202.1** (Windows, **bloque T210 et T213**) — Télécharger [`proto-t202-windows`](https://github.com/smbpunt/disvoice/actions/runs/51854039039/artifacts/17875267781) (gardé jusqu'au 24/01/2027), le dézipper, fermer jeux et vidéos, son à un niveau normal, deux écrans si possible. Lancer `1-tout-mesurer.cmd` (environ 15 min, dont 5 à la souris), puis renvoyer `resultat.txt` et le dossier `journaux` à la session, pas sur GitHub. Attendu : gestes affichés égaux aux gestes faits, vidéo dans le cadre rouge, 10 lectures sur 10 avec le son. Facultatif, 8 min : `2-client-entier.cmd`, puis `client-sans.txt` et `client-avec.txt`.
- **T202.2** (Windows) — Échelles 150 et 200 % : changer celle d'un écran et relancer.
- **T202.3** (macOS) — Dans `proto-t202/` : `target/release/proto-t202 --guide --by-hand`. Mêmes gestes à la souris, clavier rendu, fenêtre réduite puis rouverte, second écran.
- **T202.4** (macOS) — Vidéo jouée pendant un partage d'écran avec le son : s'entend-elle deux fois ?
- **T202.5** (macOS et Windows, avec le vrai client) — Touche pour parler et Échap, clavier dans la vidéo.
- **T202.6** — À la première publicité, noter l'heure et garder le dossier `journaux`.
