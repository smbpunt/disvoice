# Disvoice V1.14 — Essais à la main

Partie V1.14 de [ESSAIS.md](../ESSAIS.md). Rangée le 26/12/2026 par T217 : la `0.14.0-beta.1` (vidéos) d'abord, la musique à part. Quand deux tâches demandaient la même chose, une seule ligne porte les deux numéros.

**Rien du lecteur n'a encore été vu dans le vrai client.** Seuls les prototypes ont joué une vidéo : sous macOS (T202) et sous Windows (T202.1).

Déjà fait : **T202.1** (Windows), le 26/12/2026, bon ; [mesures](decisions.md).

## Préparation

- Client et serveur en `0.14.0-beta.1`. Protocole 14 : un client ou un serveur plus ancien est refusé.
- Aucun programme de musique à installer.
- Une vidéo publique de plusieurs minutes, une privée, une interdite hors de YouTube, et si possible une bloquée dans un seul pays.
- Un casque : sans lui, le micro peut renvoyer le son de la vidéo.

## À faire en premier

- **T213.1, T216.1** — Premier « Regarder » : la fenêtre d'accord et ses trois liens. « Annuler » n'ouvre rien, « Accepter et regarder » lance la vidéo. Comparer à [CONFIDENTIALITE.md](../CONFIDENTIALITE.md) : chaque phrase est vraie.
- **T228.1** — Windows : partager VLC, puis le Bloc-notes, et fermer la fenêtre. Arrêt en 2 s au plus pour tous, message chez le partageur, son pour lui et le canal.
- **T228.2** — Windows : réduire, déplacer, agrandir, changer de bureau virtuel. Le partage continue, sans son.
- **T228.3** — Windows : fermer une application qui reste près de l'horloge. Arrêt en 2 s au plus.
- **T215.5** — Passer la fenêtre principale devant la fenêtre à part : pause. La dégager : reprise. Une autre application devant : elle continue.

## macOS, seul

À refaire sous Windows, sauf ce qui est marqué macOS.

### Lancer

- **T212.1** — Taper `!`, flèches, Entrée : liste lisible, commande complétée, rien de publié.
- **T211.1, T212.2, T214.1** — `!watch <lien>` en vocal, vidéo publique : vrai titre, place 0, tuile dans l'appel, ligne dans les canaux, bandeau, nombre de participants inchangé. Quand elle joue, la note paraît, un titre long reste lisible sur plusieurs lignes, et un clic sur le titre ouvre l'avertissement avec l'adresse YouTube.
- **T211.2, T214.2** — Une vidéo privée, puis une interdite hors de YouTube : « introuvable », puis « illisible hors de YouTube ». Si YouTube ne refuse qu'à la lecture, la note dit « Non lue : … ».
- **T214.3** — Poster un lien YouTube et cliquer sur « Regarder ensemble » : la vidéo se lance, sans avertissement.
- **T214.4** — Quitter le vocal et survoler le bouton : il est grisé, l'infobulle dit pourquoi, un clic ne fait rien.
- **T214.7** — Écouter « Vidéo lancée » dans les réglages des sons : il se distingue de ceux du partage et de la webcam.
- **T217.1** — Sans programme de musique : `!play <lien>` répond « Fonctionnalité non disponible sur ce serveur » et garde le texte ; l'onglet « Serveur » de l'administration dit « Non installé ».

### Le lecteur

- **T213.2** — Réglages, Apparence, « Retirer mon accord » pendant une vidéo : elle se ferme, et l'accord est redemandé.
- **T213.3** — Pendant la lecture, ouvrir chaque menu, carte et fenêtre depuis l'appel : la vidéo disparaît et se tait, puis reprend où en sont les autres.
- **T213.4** — Chat, accueil, réglages, autre serveur, fenêtre réduite : pareil. Une autre application par-dessus : elle continue.
- **T202.3, T208.1, T210.3** — Cliquer dans la vidéo, puis dans la saisie du chat, et écrire : le texte va dans le chat. Mêmes gestes après avoir réduit puis rouvert la fenêtre, et sur un second écran.
- **T202.5, T208.2, T210.2, T210.4** — Cliquer dans la vidéo, puis touche pour parler et Échap : la touche pour parler marche, le client réagit une seule fois à Échap ; noter ce qu'il fait.
- **T208.3, T210.5** — Cliquer sur le titre ou le logo YouTube : un seul onglet s'ouvre dans le navigateur, le lecteur reste en place.
- **T208.4, T210.9** — Déposer un fichier sur la vidéo : rien ne s'ouvre dans le lecteur.
- **T208.5** — Redimensionner et changer d'écran pendant la lecture : la vidéo reste à sa place.
- **T208.6** — Couper le réseau, puis « Regarder » : panne chez soi seulement, en 30 s au plus.
- **T202.6, T208.7, T210.10** — Première publicité : elle s'affiche normalement, aucun onglet ne s'ouvre seul. Noter l'heure et garder le journal (niveau debug), y chercher `refused`.
- **T213.6** — Réduire la fenêtre jusqu'à 860 × 600 : la rangée disparaît, puis « agrandissez la fenêtre », sans clignotement.
- **T213.8** — Couper le micro au niveau du système pendant une vidéo : « On ne vous entend pas » reste lisible.

### Fenêtre à part et plein écran

- **T215.1** — Ouvrir à part, puis « Ramener » : la vidéo reprend en quelques secondes où en sont les autres.
- **T215.2** — Plein écran depuis l'appel, puis depuis la fenêtre à part : le bandeau est au-dessus de l'image, et le retour se fait au point de départ.
- **T215.3** — En plein écran, cliquer dans la vidéo puis Échap : un seul appui sort, rien d'autre ne se ferme. Refaire en gardant Échap enfoncé.
- **T215.4** — Deux écrans : vidéo à part sur le second, chat sur le premier, elle joue. Son plein écran s'ouvre sur le second.
- **T215.6** — Réduire la fenêtre à part : pause, puis reprise au retour. Réduire la principale : la vidéo continue.
- **T215.7** — Fermer la fenêtre à part : tout s'arrête chez moi. Fermer la principale : tout se ferme, et la vidéo revient dans l'appel à la réouverture.
- **T215.8** — macOS : quitter le plein écran par le bouton vert ramène au point de départ.
- **T215.9** — Fenêtre à part à sa taille minimale : la vidéo joue et tout se lit.
- **T215.10** — Fenêtre principale à 860 points de large : rappel et boutons lisibles.
- **T215.11** — Fermer puis rouvrir la fenêtre à part, et relancer Disvoice : elle garde sa place.

### Bandeau, file et réglages

- **T212.3** — Bandeau en fenêtre minimale puis large, thèmes clair et sombre : rien ne déborde, titre long coupé.
- **T212.5** — Double clic sur « Suivant » : un seul élément passé.
- **T212.6** — Admin, clic droit sur un vocal où il n'est pas, « File d'attente » : bandeau en haut de la file, « Retirer » actif.
- **T212.7** — Tout faire au clavier depuis la saisie (Tab, Entrée, flèches, Échap) : cadre de focus visible, retour à la saisie.
- **T214.6** — En admin, régler « Musique et vidéos » d'un canal sur « Personne », puis couper la fonction dans l'onglet « Serveur » : la lecture s'arrête chaque fois ; après la coupure, le bouton et les commandes disparaissent.
- **T205.1** — `[playback] enabled = false` dans le fichier d'un serveur lancé, puis `plan_config` : « désactive la musique et les vidéos sur tout le serveur (aucun réglage n'est effacé) ».

### Partage

- **T228.6** — macOS 15.2 ou plus : fermer la fenêtre partagée, puis recommencer en quittant l'application, comme T228.1. Si le message est « La capture s'est arrêtée », noter la ligne « capture stopped by the system » du journal.
- **T228.7** — macOS : réduire la fenêtre, rien ne s'arrête ; puis « Arrêter le partage » du menu système, arrêt sans son.

## Windows, seul

D'abord les lignes de « macOS, seul » qui ne sont pas marquées macOS, puis :

- **T210.1** — « Regarder » 10 fois : image et son sans autre clic, « Chargement… » visible à la première ouverture.
- **T202.2, T210.6** — Déplacer et redimensionner la fenêtre, passer d'un écran à 100 % à un autre à 125 ou 150 % : la vidéo reste à sa place. Refaire à 150 et 200 % en changeant l'échelle d'un écran, puis en relançant.
- **T210.7** — Fermer le lecteur, attendre 15 s : `%TEMP%\disvoice-player` est vide. Tuer le client lecteur ouvert, relancer : vide aussi.
- **T210.8** — Clic droit, F5, Ctrl+P, F12 dans la vidéo : ni menu, ni outil, ni boîte du navigateur (le menu de YouTube peut paraître).
- **T213.9** — Windows sans WebView2 : « Regarder » est grisé, avec la raison et « Aide ».
- **T228.4** — Passer un jeu partagé en plein écran. Le partage continue si le jeu garde sa fenêtre, sinon il s'arrête avec le message.
- **T228.5** — Fermer une application du Store (Calculatrice), comme T228.1.

## À deux

- **T213.10** — Cliquer à deux endroits de la barre d'avancement de YouTube : tout le monde suit (étape non jouée pendant T202.1).
- **T212.4** — Tirer la barre du bandeau puis relâcher : l'autre ne bouge qu'au relâchement.
- **T214.5** — L'autre lance trois vidéos de suite : un seul son, à la première, et aucun chez qui lance.
- **T202.4, T213.7** — Partager un écran avec le son, puis regarder : les spectateurs n'entendent pas la vidéo, et le son revient environ 2 s après « Ne plus regarder ».
- **T212.8** — Partage d'écran regardé et lecture en cours : le bandeau ne passe jamais sur la vidéo.
- **T211.3** — Une vidéo bloquée chez un seul, ni demandeur ni admin : elle continue pour l'autre, même s'il ouvre ses réglages un moment.
- **T228.8** — Windows et macOS : « Changer de source ou de qualité ». La liste s'ouvre avec la source choisie, sans le sélecteur de macOS ; changer la seule qualité ne coupe pas l'image chez l'autre ; un clic sur l'onglet déjà ouvert ramène la liste.
- **T228.9** — En partageant : changer de canal, se faire déplacer, puis couper le réseau. Aucun « Arrêt du partage impossible ».

T215.1 se refait à deux : ouvrir à part et ramener ne met pas l'autre en pause.

## À trois

- **T213.5** — Vidéo avec un, puis trois partages et une webcam : rien ne passe sous le lecteur.

## Musique (`0.14.0-beta.2`)

Rien à faire pour la `0.14.0-beta.1`, sauf T203.1 qui tourne. T227 range cette partie.

### Prototype de `yt-dlp` (T203)

- **T203.1** (NAS, 48 h, **en cours depuis le 26/12/2026, attendu avant T218**) — Attendu : 95 % de réussites, recherche sous 4 s et premier son sous 8 s (p95).
  1. En bas de [cette page](https://github.com/smbpunt/disvoice/actions/runs/51865951225) (gardée jusqu'au 25/03/2027), télécharger `disvoice-essai-ytdlp-amd64` (Intel, AMD) ou `disvoice-essai-ytdlp-arm64`. Décompresser, copier le dossier sur le NAS, s'y placer en SSH.
  2. `docker load -i image.tar.gz`, puis `docker compose up -d`.
  3. Suivre : `docker logs --tail 5 disvoice-essai-ytdlp`.
  4. Après 48 h (« ESSAI TERMINÉ ») : `docker cp disvoice-essai-ytdlp:/data/resultat.txt .`, et l'envoyer à la session.
  5. Tout enlever : `docker compose down -v`, puis `docker rmi disvoice-essai-ytdlp:1`.

### Configuration (T205)

- **T205.2** — Une `companion_key` tronquée : modification refusée avec la ligne et la raison, le serveur garde ses réglages.

### Programme de musique (T219)

- **T219.1** — Sous Linux, avec le vrai `yt-dlp` autonome, lancer le programme : la ligne `yt-dlp <version>` paraît au démarrage. Bon sous macOS (T223) ; sous Linux arm64, `yt-dlp` marche (T226), reste à voir la ligne en redémarrant avec une version déjà installée.
- **T219.2** — Après T220 : une recherche, une vidéo, une playlist et une vidéo privée. Résultats ou raison juste, et ni titre cherché ni lien dans le journal.
- **T219.3** — La même chose avec Deno, puis QuickJS : pas d'arrêt pour mémoire.

### Programme de musique et serveur (T220)

- **T220.1** — Vrai programme avec `yt-dlp` et vrai serveur : une recherche, un lien de musique, une playlist avec des vidéos privées.
- **T220.2** — Retirer puis remettre `companion_key` dans le fichier pendant que le programme tourne : il est déconnecté, puis revient.

### Son et cache du programme (T221)

- **T221.1** — Avec le vrai `yt-dlp`, jouer un morceau court, puis un de plus de 10 minutes, et sauter en avant et en arrière : son complet, sauts justes, aucun « format non pris en charge ». Trames bonnes sous macOS le 26/12/2026 (T223) ; reste l'écoute, après T224.
- **T221.2** — Sur le NAS, enchaîner des morceaux dans plusieurs canaux, puis redémarrer : `/data/sounds` reste sous 2 Go, la mémoire est stable, le dossier est vidé au redémarrage.

### `!play`, résultats et états (T225)

- **T225.1** — Avec le programme de musique, `!play daft punk` : « Recherche… », cinq résultats, choix aux flèches et à Entrée, puis « Lancement en cours… » et la place obtenue.
- **T225.2** — La même chose à la souris, puis avec Échap : un clic lance une seule fois ; Échap ferme sans rendre le texte.
- **T225.3** — Résultats ouverts pendant qu'une vidéo joue, fenêtre petite : la liste ne couvre jamais le lecteur, un titre long est coupé proprement.
- **T225.4** — Admin, onglet « Serveur », programme absent, connecté, puis en panne : l'état et les versions sont justes.
- **T225.5** — Après T222, arrêter le programme en plein morceau pendant plus d'une minute : « Interrompue… », puis un seul avis dans l'appel, qui se ferme.

### Mises à jour de `yt-dlp` (T223)

- **T223.1** — Sous Linux, dossier neuf, sans `DISVOICE_MUSIC_YT_DLP` : l'admin voit que `yt-dlp` n'est pas là, puis sa version. Bon sous Linux arm64 le 26/12/2026 (T226), lu avec un client de test ; reste l'affichage dans le client.
- **T223.2** — Laisser tourner plus d'un jour avec une musique en cours : nouvelle version en place, aucune coupure, deux versions au plus dans `/data/yt-dlp`.

### Image et installation (T226)

- **T226.1** — Après la `0.14.0-beta.2`, suivre [MUSIQUE.md](../MUSIQUE.md) à la lettre à côté d'un serveur : « Connecté » et la version de `yt-dlp` dans Administration › Serveur.
- **T226.2** — La même chose depuis une autre machine, sans port ouvert.
- **T226.3** — Sur une machine x86_64, premier démarrage avec le vrai `yt-dlp` : le journal dit `in service`.
- **T226.4** — Avant le tag de la `0.14.0-beta.2`, lancer `release.yml` à la main : quatre archives d'images, rien de publié.
