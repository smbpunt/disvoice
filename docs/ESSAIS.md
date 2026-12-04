# Disvoice — Essais à la main

Tout ce que Bastien doit essayer lui-même, en un seul endroit : mesures des prototypes sur ses machines, puis essais du produit. Rien de ce qui est ici n'est déclaré vérifié tant qu'il ne l'a pas fait. Les critères chiffrés et les replis sont dans le tableau « Prototypes et replis » de [PLAN.md](PLAN.md) ; les résultats entrent dans [DECISIONS.md](DECISIONS.md). La recette V1.2 (T32) complète ce fichier.

Les exécutables Windows des prototypes sont les artefacts du workflow « Prototypes » de la branche `proto/v1.2`, sur GitHub.

## T18 — affichage GPUI sous Windows

- **BLOQUÉE** — il manque la mesure Windows, à faire par Bastien. macOS est mesuré (voir « V1.2 — mesures des prototypes » de [DECISIONS.md](DECISIONS.md)).
  1. Télécharger l'artefact `video_view-windows` du workflow « Prototypes » (branche `proto/v1.2`, sur GitHub).
  2. Dans le Gestionnaire des tâches, onglet « Détails », afficher la colonne « Mémoire GPU dédiée » (et « partagée » sur une carte intégrée).
  3. Dans PowerShell, lancer les 4 passes de 10 min, fenêtre vidéo au premier plan, sans changer de bureau ni verrouiller l'écran :
     - `.\video_view.exe --fps 30 --mode window --out t18-windows.jsonl`
     - `.\video_view.exe --fps 60 --mode window --out t18-windows.jsonl`
     - `.\video_view.exe --fps 30 --mode fullscreen --out t18-windows.jsonl`
     - `.\video_view.exe --fps 60 --mode fullscreen --out t18-windows.jsonl`
  4. Pendant chaque passe, noter la mémoire GPU de `video_view.exe` vers 30 s puis juste avant la fin.
  5. Si le critère échoue à 30 images par seconde, relancer les deux passes à 30 avec `--resolution 720p`.
  6. Rendre `t18-windows.jsonl` en entier, les relevés de mémoire GPU, le processeur, la carte graphique et la fréquence de l'écran.
  - Chiffres lus dans le fichier : `fps_real`, `produced` et `displayed`, `interval_p95_ms` (< 40), `cpu_pct_one_core` (< 30), `rss_range_mib` (≤ 20), `memory_failures` (0). Un champ processeur à `null` : passe à refaire.

## T20 — macOS

- **BLOQUÉE** — il manque les essais à la main, à faire par Bastien sur le Mac. Le reste est mesuré (voir « V1.2 — mesures des prototypes » de [DECISIONS.md](DECISIONS.md)).
  - Préparation, dans un checkout de `proto/v1.2` : `cargo build --release -p disvoice-platform --examples` (binaires dans `target/release/examples/`). Le terminal doit avoir « Enregistrement de l'écran » et « Surveillance des saisies ».
  1. **Sélecteur et capture, 5 min** : `target/release/examples/macos_capture --duration 300 --interval-fps 31 --out t20_bastien.jsonl`, choisir l'écran dans le sélecteur, puis une vidéo ou un jeu en plein écran. Relever : images capturées, encodées, décodées, affichées ; attendues et rendues ; délai capture → affichage ; processeur total ; verdict du son.
  2. **Son d'une fenêtre, 1 min** : lancer de la musique dans Musique ou Safari, puis `target/release/examples/macos_capture --duration 60 --out t20_bastien.jsonl` et choisir la fenêtre de cette application. Attendu : tonalité du processus 0/60, tonalité d'`afplay` 0/60, du son presque 60 s, verdict « son de l'application seule ».
  3. **Touche dans un jeu en plein écran** : trouver le code avec `target/release/examples/macos_hotkey --probe --duration 30`, puis `target/release/examples/macos_hotkey --key <code> --presses 200 --out t20_bastien.jsonl` (ou `--mouse-button 3`). Dans le jeu, appuyer exactement 200 fois ; vérifier que la touche agit toujours dans le jeu. Relever : appuis vus sur 200, délai médian et maximum, nombre sous 20 ms, application au premier plan.
  4. **Clic sur un lien** : `crates/platform/examples/macos_link_bundle.sh --version 1 --register`, puis cliquer dans Notes ou Safari sur `disvoice://exemple.org:7777?fp=` suivi de 64 caractères hexadécimaux, application fermée puis ouverte. Attendu : fenêtre de confirmation en moins de 2 s.
  5. **Autorisations après une seconde version** (sans critère) : `open target/t20/DisvoiceT20.app`, accorder les deux autorisations, relancer ; puis `crates/platform/examples/macos_link_bundle.sh --version 2 --register` et rouvrir : noter si macOS redemande. À la fin : `crates/platform/examples/macos_link_bundle.sh --unregister`.
  - Rendre `t20_bastien.jsonl` et les constats des essais 4 et 5.

## T21 — Windows

- **BLOQUÉE ensuite** — mesures à faire par Bastien sous Windows, PowerShell non élevé, dans `C:\t21\` avec les artefacts `windows_codec-windows`, `windows_capture-windows`, `windows_hotkey-windows` et `windows_link-windows` du workflow « Prototypes ». Tout s'ajoute à `t21.jsonl`, à rendre en entier avec le processeur, la build de Windows et la carte graphique.
  - **A. Media Foundation seul** : `.\windows_codec.exe --duration 300 --out t21.jsonl`, puis la même avec `--encode-only`, puis `--fps 60 --duration 120`. Relever : « encodeur PRIS » (matériel ou logiciel), `slices.b_frames` (attendu `absent` ; `not_proven` ne prouve rien), images perdues, délais, processeur (`cpu_pct_one_core`, `cpu_pct_machine`, `cores`, `cpu_gcycles_per_s`).
  - **B. Partageur seul** (critère : 1080p à 30 images par seconde, moins de 10 % de processeur) : `.\windows_capture.exe --list`, lancer une vidéo 1080p en plein écran, puis `.\windows_capture.exe --monitor 1 --sender-only --duration 300 --out t21.jsonl`. La vidéo doit bouger sur tout l'écran, à 30 images par seconde au moins (60 de préférence) : la capture ne livre une image que si l'écran change. Relever : `accepted_fps`, `encoded_fps`, `criterion_measured`, images jetées, processeur, `slices.b_frames`. Si la sortie dit « CRITÈRE NON MESURÉ », la passe ne compte pas : la refaire avec une source qui bouge plus.
  - **C. Boucle avec affichage et son d'un écran** : `.\windows_capture.exe --monitor 1 --duration 300 --out t21.jsonl`. Relever : images affichées, `capture_to_render` (délai jusqu'à l'appel de dessin, pas jusqu'à l'écran), mémoire, « 1234 Hz présente 0 s », « verdict son ». Si le témoin échoue : `--witness manual`.
  - **D. Contrôle positif du son** : `.\windows_capture.exe --monitor 1 --no-exclude --duration 60 --out t21.jsonl`. Attendu : « contrôle positif réussi ». Sans lui, C ne prouve rien.
  - **E. Son d'une fenêtre** : une application qui joue du son, puis `.\windows_capture.exe --window-title "<partie du titre>" --duration 120 --out t21.jsonl` (ou `--window-pid <pid>`, lu dans `--list`). Attendu : « son de l'application seule ». Relever `source` et `source_pid`.
  - **F. Coût pour le jeu** (critère : au plus 10 % d'images par seconde perdues) : noter les images par seconde du jeu pendant 60 s sans partage, puis pendant `.\windows_capture.exe --monitor 1 --sender-only --duration 120 --out t21.jsonl`.
  - **G. Touche** (critère : 200 sur 200, moins de 20 ms) : `.\windows_hotkey.exe --probe` pour le code ; `.\windows_hotkey.exe --key 0x56 --inject 200 --out t21.jsonl` pour le délai ; `.\windows_hotkey.exe --key 0x56 --presses 200 --out t21.jsonl` avec 200 appuis dans un jeu en plein écran ; **la même dans un jeu lancé en administrateur**, sans `--inject`. Relever les appuis vus par Raw Input et par la scrutation. Ctrl+C finit l'essai avec son récapitulatif (ne pas fermer la console) ; sans aucun appui vu, l'essai s'arrête après 120 s. Dans le jeu en administrateur, seuls les comptes sont mesurables, pas le délai.
  - **H. Lien** (critère : moins de 2 s dans l'instance déjà lancée) : `.\windows_link.exe --out t21.jsonl` dans une console, puis 5 fois `.\windows_link.exe click "disvoice://example.org:7777?fp=<64 caractères hexadécimaux>" --out t21.jsonl` dans une autre (relever `click_to_window_ms` des lignes `"test":"link"` ; la ligne `link_instance` n'est pas le critère) ; puis `.\windows_link.exe page` pour un vrai clic dans un navigateur ; à la fin `.\windows_link.exe --unregister`.
  - **I. Windows 10**, si une machine existe : refaire A, B, C et G ; C doit annoncer un partage sans son et la vidéo doit tourner.
  - Replis à essayer si un critère échoue : `--encoder software`, `--width 1280 --height 720`, `--cpu-input` ; `--no-audio` ; la scrutation du clavier si Raw Input rate des appuis.

## T22 et T33 — DeepFilterNet (réduction de bruit « Avancée »)

- Temps par bloc de 10 ms sous Windows : **non mesuré**. Critère : médiane < 2 ms et p99 < 4 ms en appel direct. S'il est dépassé, « Avancée » est retirée du client Windows (F128).
  1. Sur GitHub, lancer le workflow « Release » à la main (`workflow_dispatch` : il construit tout et ne publie rien), puis télécharger l'artefact `deepfilter_bench-windows`.
  2. Machine au repos, dans PowerShell : `.\deepfilter_bench.exe --out t33-windows.jsonl` (1,5 à 2,5 min).
  3. Relever dans la ligne `T33_JSON` : `timing_60s_voice_noise` (`median_ms` < 2, `p99_ms` < 4, `max_ms`) ; `hosted.timing` (`median_ms`, `p99_ms`, `max_ms` : chemin réel du client, 4,3 ms de p99 sur le Mac) et `hosted.abandoned` (doit valoir `null`) ; `latency.reported_ms` et `latency.measured_ms` (≤ 40) ; `invalid_samples_total` (0) ; `model_load_ms`.
  4. Rendre `t33-windows.jsonl` avec le processeur.
- Essais à la main (macOS et Windows), client en vocal avec un second client à l'écoute :
  1. Réglages → Audio : trois niveaux, la mention de latence sous les choix.
  2. Passer de « Standard » à « Avancée » en parlant : ni coupure ni claquement chez l'autre ; un ventilateur ou un clavier disparaît.
  3. Revenir à « Standard » puis à « Désactivée » en parlant : pas de claquement.
  4. « Tester mon micro » avec chacun des trois niveaux : la relecture suit le niveau.
  5. Relancer le client réglé sur « Avancée » : le réglage est gardé.
  6. Micro saturé (parler très fort, gain au maximum) avec « Avancée » : `disvoice.log` ne se remplit pas d'avertissements.

## T26 — touche globale et lien d'invitation (produit)

Liste de l'agent, non vérifiée. macOS, app de `scripts/bundle-macos.sh` : refus puis accord de « Surveillance des saisies » ; F13, « a », Maj seule et bouton latéral dans un jeu en plein écran (le jeu reçoit la touche) ; touche tenue puis écran verrouillé (micro fermé en moins d'une seconde) ; lien cliqué dans Safari, app fermée puis ouverte ; lien alors qu'un pseudo est saisi ; lien collé avec une mauvaise empreinte. Windows : valeur de `HKCU\Software\Classes\disvoice\shell\open\command` (`"<exe>" -- "%1"`) ; lien cliqué client fermé puis ouvert (un seul processus) ; deux clients avec deux `--data-dir` ; client lancé en administrateur puis lien cliqué ; push-to-talk dans un jeu ordinaire puis lancé en administrateur ; Ctrl+Alt+Suppr pendant l'appui ; Maj gauche et droite tenues, une relâchée ; « a » et « é » en AZERTY.

## T28 — mentions et modération vocale (produit)

Liste de l'agent, non vérifiée. macOS et Windows, deux clients sur le même serveur, dont un admin.

1. Taper `@` dans la zone d'écriture : la liste s'affiche au-dessus. Flèches haut et bas (le choix fait le tour), Entrée et Tab complètent sans envoyer, Échap ferme sans toucher au brouillon, un clic choisit. Avec un pseudo à espaces : le curseur se place après le pseudo et le champ garde le focus après un clic dans la liste.
2. Remonter le curseur au milieu du texte, taper `@` et choisir : la suite du texte est gardée.
3. Recevoir une mention : fond et bord du message, mention en gras, pastille « @1 » à côté du compteur rouge, sur le canal et sur l'icône du serveur ; elle disparaît à la lecture.
4. Son de mention à l'oreille : hors du vocal (aucune demande d'accès au micro, pas d'indicateur de micro sous macOS), puis en vocal. Silence si « Sons d'interface » est décoché ou le casque coupé.
5. Coupé par un admin, en vocal : bouton micro rouge et inactif, avis affiché, plus aucune voix ne part, y compris en push-to-talk touche enfoncée. Après rétablissement, la voix repart.
6. Être déplacé vers un canal réservé aux admins : la barre vocale et l'audio suivent. Être sorti du vocal : on reste connecté.
7. Membre simple : aucune action de modération dans la fiche d'un participant.
8. Menu d'administration d'un canal vocal : « Partage d'écran » fait le tour des trois réglages.

## T29 — partage d'écran macOS (produit)

Liste de l'agent, non vérifiée. macOS 14 ou plus, app de `scripts/bundle-macos.sh`, un second client qui regarde.

1. « Partager » : le sélecteur du système s'ouvre ; choisir un écran, puis recommencer avec une fenêtre. Annuler le sélecteur : rien ne part, aucune erreur.
2. Écran partagé : 1080p, 30 images par seconde, curseur visible chez le spectateur. Sur un écran 4K ou 5K : image réduite sans bandes noires.
3. Écran immobile, puis un nouveau spectateur arrive : il reçoit une image en moins d'une seconde.
4. Son d'un écran : la musique passe, la voix des participants Disvoice n'y est pas.
5. Son d'une fenêtre pendant qu'une autre application joue du son : seul le son de la fenêtre passe.
6. Redimensionner la fenêtre partagée, puis la fermer : rien ne plante, le journal le dit.
7. Couleurs justes chez un spectateur Windows (niveau H.264 4.0 annoncé 3.1 : l'image doit se décoder).
8. Sous macOS 13, si une machine existe : le client démarre et le partage est indiqué indisponible.

## T30 — partage d'écran Windows (produit)

Liste de l'agent, non vérifiée. Rien de ce code n'a tourné hors des tests de la CI. Windows 11 puis Windows 10, un second client qui regarde.

1. « Partager » : la liste montre les écrans (le principal en premier) puis les fenêtres ; ni Disvoice, ni fenêtre cachée, ni le bureau ; une fenêtre réduite est marquée.
2. Partager un écran : curseur visible, 1080p à 30 images par seconde, pas de bordure jaune. Sur un écran 4K ou 5K, l'image est réduite sans déformation.
3. Partager une fenêtre : la redimensionner à la souris (l'image suit après une demi-seconde, sans saccade chez le spectateur), la réduire, puis la fermer : le partage s'arrête proprement.
4. Dans `disvoice.log`, ligne « encodeur H.264 ouvert » : relever `hardware=true` ou `false`, le processeur et la carte graphique.
5. Charge du processeur de `disvoice.exe` pendant un partage 1080p (Gestionnaire des tâches, 1 min) : à relever, critère de T21 : moins de 10 % ; images par seconde d'un jeu avec et sans partage (au plus 10 % perdues).
6. Son d'une fenêtre : seul le son de cette application passe. Son d'un écran : tout passe sauf la voix des participants Disvoice.
7. Fenêtre d'une application du Store (Calculatrice, Films et TV) : noter si le son passe.
8. Windows 10 : le partage part sans son, l'interface le dit.
9. Réseau dégradé (limiter le débit montant) : la cadence baisse sans image figée.
10. Couleurs justes chez un spectateur macOS, et image d'un partageur macOS bien décodée ici.
11. Si une édition N de Windows sans pack multimédia existe : le client démarre et le partage est indiqué indisponible.

## T31 — interface du partage d'écran (produit)

Liste de l'agent, non vérifiée : le partage n'a jamais tourné pour de vrai. Deux postes dans le même canal vocal, un troisième compte admin pour l'essai 8. À faire sous macOS, puis sous Windows (là, l'image passe par un autre chemin d'affichage et la liste des sources est dessinée par Disvoice).

1. « Partager » : choisir la définition et le rythme, puis la source. Annuler à chaque étape (bouton et Échap) : rien ne part, le bouton « Partager » revient.
2. Pendant le partage : indicateur permanent avec « Arrêter » ; dans la liste des canaux, le partage apparaît chez les autres avec « Regarder ».
3. Regarder : image nette, couleurs justes ; plein écran dans une fenêtre à part, Échap pour en sortir ; fermer cette fenêtre ne quitte pas l'application.
4. Deux partages dans le canal : regarder l'un puis l'autre, un seul s'affiche à la fois.
5. Volume du partage : le curseur agit, et la valeur est retrouvée après relance du client.
6. Source sans son (Windows 10, ou source muette) : « sans son » affiché chez le partageur et chez les spectateurs.
7. Fermer la fenêtre partagée : le partage s'arrête avec un avis, et disparaît chez les spectateurs.
8. Arrêt par un admin : le partageur en est averti. Canal passé à « partage réservé aux admins » : un membre voit le refus en clair. Quatrième partage dans un canal : refus en clair.
9. Couper le réseau du spectateur dix secondes : l'image revient seule. Couper celui du partageur : le partage s'arrête avec un avis.
10. **Mémoire** (critère : moins de 300 Mo) : regarder un partage 1440p pendant 10 min, relever la mémoire de Disvoice au début et à la fin (Moniteur d'activité, Gestionnaire des tâches).
11. **Redessin** : pendant qu'un partage est regardé, faire défiler le chat et écrire : tout reste fluide ; relever la charge du processeur de Disvoice en regardant (1 min).
12. Système sans capture (macOS 13, Windows sans Media Foundation), si une machine existe : « Partager » est grisé avec la raison en infobulle, « Regarder » marche encore.

