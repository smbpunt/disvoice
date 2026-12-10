# Disvoice — Essais à la main

Tout ce que Bastien doit essayer lui-même, dans l'ordre, en une séance : mesures des prototypes sur ses machines, puis essais du produit. Rien de ce qui est ici n'est déclaré vérifié tant qu'il ne l'a pas fait. Les critères et les replis des prototypes sont dans le tableau « Prototypes et replis » de [PLAN.md](PLAN.md) ; les résultats entrent dans [DECISIONS.md](DECISIONS.md) et dans la recette V1.2 de [RECETTE.md](RECETTE.md), qui renvoie ici pour chaque essai.

Chaque essai donne la commande, ce qu'il faut relever (chiffre et unité), le critère quand il y en a un, et une case « Résultat » à remplir. Un essai sans critère se juge à l'œil ou à l'oreille : noter ce qui est vu.

## Préparation

**Matériel** : le Mac (macOS 14 ou plus), un PC sous Windows 11, si possible un PC sous Windows 10 (1903 ou plus) ; un jeu en plein écran sur chaque système, dont un qu'on peut lancer en administrateur sous Windows ; un micro, un casque et des haut-parleurs ; une souris à boutons latéraux. Les essais à deux postes demandent les deux machines dans le même canal vocal, et un troisième compte admin pour quelques essais (un second client sur l'une des machines, avec `--data-dir`).

**Binaires du produit** (commit de `main` à essayer) :

- macOS : `scripts/bundle-macos.sh` (Xcode, `cmake`, `meson`, `ninja` et `jq` installés) : `dist/Disvoice.app` et `dist/Disvoice-<version>-macos-arm64.dmg`, signés ad hoc. Ouvrir l'app depuis `dist/` ou la copier dans `/Applications`.
- Windows : sur GitHub, lancer le workflow « Release » à la main (`workflow_dispatch` : il construit tout et ne publie rien), puis télécharger les artefacts `client-windows` (`Disvoice-<version>-windows-x86_64.zip` : `disvoice.exe` et `LICENSE`) et `deepfilter_bench-windows` (`deepfilter_bench.exe`).
- Serveur, sur le Mac : `cargo build --release -p disvoice-server -p disvoice-client-cli`, puis `./target/release/disvoice-server --config essais.toml --data-dir essais-data`. Au premier démarrage le fichier est écrit : y mettre `public_audio_address` à l'IP du Mac sur le réseau local, garder `bind_address = "0.0.0.0"`, relancer, ouvrir les ports 7443/tcp et 7444/udp dans le pare-feu du Mac. Le jeton admin et l'empreinte sont dans les logs.

**Prototypes** (code jetable de la branche `proto/v1.2`, commit `75ce2ec`, jamais fusionnée) :

- macOS : dans un checkout de `proto/v1.2`, `cargo build --release -p disvoice-platform --examples` (binaires dans `target/release/examples/`).
- Windows : sur GitHub, workflow « Prototypes » de la branche `proto/v1.2` (lancé à chaque push, ou à la main), artefacts `video_view-windows`, `windows_codec-windows`, `windows_capture-windows`, `windows_hotkey-windows` et `windows_link-windows`. Les copier dans `C:\t21\`.

**Ordre de la séance** : 1. prototypes sur le Mac (T20) ; 2. prototypes et banc sous Windows (T18, T21, T22) ; 3. produit à deux postes (T26 à T33) ; 4. mesures du produit (M) ; 5. restes de la recette (R) ; 6. choix à valider.

## 1. Prototypes sur le Mac — T20

**BLOQUÉE** : il manque ces essais à la main, à faire par Bastien sur le Mac. Le reste de T20 est mesuré (voir « V1.2 — mesures des prototypes » de [DECISIONS.md](DECISIONS.md)). Le terminal doit avoir « Enregistrement de l'écran » et « Surveillance des saisies » (Réglages système › Confidentialité et sécurité). Tout s'ajoute à `t20_bastien.jsonl`, à rendre en entier avec les constats des essais 4 et 5.

**T20.1 — Sélecteur et capture, 5 min**
- Commande : `target/release/examples/macos_capture --duration 300 --interval-fps 31 --out t20_bastien.jsonl`, choisir l'écran dans le sélecteur, puis une vidéo ou un jeu en plein écran.
- Relever : images capturées, encodées, décodées, affichées ; attendues et rendues ; délai capture → affichage (ms) ; processeur total (% d'un cœur) ; verdict du son.
- Critère (repris du tableau de PLAN.md) : 1080p à 30 images par seconde pendant 5 min sans image perdue ; moins de 15 % d'un cœur ; capture → affichage < 150 ms ; aucune voix de Disvoice dans le son capturé.
- Résultat :

**T20.2 — Son d'une fenêtre, 1 min**
- Commande : lancer de la musique dans Musique ou Safari, puis `target/release/examples/macos_capture --duration 60 --out t20_bastien.jsonl` et choisir la fenêtre de cette application.
- Relever : tonalité du processus (s sur 60), tonalité d'`afplay` (s sur 60), durée de son présent (s), verdict.
- Critère : tonalité du processus 0/60, tonalité d'`afplay` 0/60, du son presque 60 s, verdict « son de l'application seule ».
- Résultat :

**T20.3 — Touche dans un jeu en plein écran**
- Commande : trouver le code avec `target/release/examples/macos_hotkey --probe --duration 30`, puis `target/release/examples/macos_hotkey --key <code> --presses 200 --out t20_bastien.jsonl` (ou `--mouse-button 3`). Dans le jeu, appuyer exactement 200 fois ; vérifier que la touche agit toujours dans le jeu.
- Relever : appuis vus sur 200, délai médian et maximum (ms), nombre sous 20 ms, application au premier plan.
- Critère (repris du tableau de PLAN.md) : 200 appuis sur 200 vus en moins de 20 ms ; le jeu reçoit la touche.
- Résultat :

**T20.4 — Clic sur un lien**
- Commande : `crates/platform/examples/macos_link_bundle.sh --version 1 --register`, puis cliquer dans Notes ou Safari sur `disvoice://exemple.org:7777?fp=` suivi de 64 caractères hexadécimaux, application fermée puis ouverte.
- Relever : délai jusqu'à la fenêtre de confirmation (s), application fermée puis ouverte.
- Critère : fenêtre de confirmation en moins de 2 s.
- Résultat :

**T20.5 — Autorisations après une seconde version** (sans critère)
- Commande : `open target/t20/DisvoiceT20.app`, accorder les deux autorisations, relancer ; puis `crates/platform/examples/macos_link_bundle.sh --version 2 --register` et rouvrir. À la fin : `crates/platform/examples/macos_link_bundle.sh --unregister`.
- Relever : macOS redemande-t-il les autorisations (oui ou non, pour chacune) ?
- Résultat :

## 2. Prototypes et banc sous Windows — T18, T21, T22

### T18 — affichage GPUI sous Windows

**BLOQUÉE** : il manque la mesure Windows, à faire par Bastien. macOS est mesuré (voir [DECISIONS.md](DECISIONS.md)). Artefact `video_view-windows`.

**T18.1 — Quatre passes de 10 min**
- Préparation : dans le Gestionnaire des tâches, onglet « Détails », afficher la colonne « Mémoire GPU dédiée » (et « partagée » sur une carte intégrée).
- Commandes, dans PowerShell, fenêtre vidéo au premier plan, sans changer de bureau ni verrouiller l'écran :
  - `.\video_view.exe --fps 30 --mode window --out t18-windows.jsonl`
  - `.\video_view.exe --fps 60 --mode window --out t18-windows.jsonl`
  - `.\video_view.exe --fps 30 --mode fullscreen --out t18-windows.jsonl`
  - `.\video_view.exe --fps 60 --mode fullscreen --out t18-windows.jsonl`
- Pendant chaque passe, noter la mémoire GPU de `video_view.exe` vers 30 s puis juste avant la fin.
- Relever, dans le fichier : `fps_real`, `produced` et `displayed`, `interval_p95_ms`, `cpu_pct_one_core`, `rss_range_mib`, `memory_failures`. Un champ processeur à `null` : passe à refaire.
- Critère : 30 images par seconde avec un intervalle p95 < 40 ms, moins de 30 % d'un cœur, mémoire stable à 20 Mo près (`rss_range_mib` ≤ 20), `memory_failures` à 0.
- Rendre : `t18-windows.jsonl` en entier, les relevés de mémoire GPU, le processeur, la carte graphique et la fréquence de l'écran.
- Résultat :

**T18.2 — Repli 720p** (seulement si T18.1 échoue à 30 images par seconde)
- Commande : relancer les deux passes à 30 avec `--resolution 720p`.
- Relever et critère : comme T18.1.
- Résultat :

### T21 — Windows

**BLOQUÉE ensuite** : mesures à faire par Bastien sous Windows. PowerShell non élevé, dans `C:\t21\`. Tout s'ajoute à `t21.jsonl`, à rendre en entier avec le processeur, la build de Windows et la carte graphique.

**T21.A — Media Foundation seul**
- Commandes : `.\windows_codec.exe --duration 300 --out t21.jsonl`, puis la même avec `--encode-only`, puis `--fps 60 --duration 120`.
- Relever : « encodeur PRIS » (matériel ou logiciel), `slices.b_frames` (attendu `absent` ; `not_proven` ne prouve rien), images perdues, délais (ms), processeur (`cpu_pct_one_core`, `cpu_pct_machine`, `cores`, `cpu_gcycles_per_s`).
- Résultat :

**T21.B — Partageur seul**
- Commandes : `.\windows_capture.exe --list`, lancer une vidéo 1080p en plein écran, puis `.\windows_capture.exe --monitor 1 --sender-only --duration 300 --out t21.jsonl`. La vidéo doit bouger sur tout l'écran, à 30 images par seconde au moins (60 de préférence) : la capture ne livre une image que si l'écran change.
- Relever : `accepted_fps`, `encoded_fps`, `criterion_measured`, images jetées, processeur (%), `slices.b_frames`. Si la sortie dit « CRITÈRE NON MESURÉ », la passe ne compte pas : la refaire avec une source qui bouge plus.
- Critère : 1080p à 30 images par seconde, moins de 10 % de processeur.
- Résultat :

**T21.C — Boucle avec affichage et son d'un écran**
- Commande : `.\windows_capture.exe --monitor 1 --duration 300 --out t21.jsonl`. Si le témoin échoue : `--witness manual`.
- Relever : images affichées, `capture_to_render` (ms, délai jusqu'à l'appel de dessin, pas jusqu'à l'écran), mémoire (Mo), « 1234 Hz présente 0 s », « verdict son ».
- Résultat :

**T21.D — Contrôle positif du son**
- Commande : `.\windows_capture.exe --monitor 1 --no-exclude --duration 60 --out t21.jsonl`.
- Critère : « contrôle positif réussi ». Sans lui, C ne prouve rien.
- Résultat :

**T21.E — Son d'une fenêtre**
- Commande : une application qui joue du son, puis `.\windows_capture.exe --window-title "<partie du titre>" --duration 120 --out t21.jsonl` (ou `--window-pid <pid>`, lu dans `--list`).
- Relever : `source`, `source_pid`, verdict.
- Critère : « son de l'application seule ».
- Résultat :

**T21.F — Coût pour le jeu**
- Commande : noter les images par seconde du jeu pendant 60 s sans partage, puis pendant `.\windows_capture.exe --monitor 1 --sender-only --duration 120 --out t21.jsonl`.
- Relever : images par seconde du jeu sans et avec partage.
- Critère : au plus 10 % d'images par seconde perdues.
- Résultat :

**T21.G — Touche**
- Commandes : `.\windows_hotkey.exe --probe` pour le code ; `.\windows_hotkey.exe --key 0x56 --inject 200 --out t21.jsonl` pour le délai ; `.\windows_hotkey.exe --key 0x56 --presses 200 --out t21.jsonl` avec 200 appuis dans un jeu en plein écran ; **la même dans un jeu lancé en administrateur**, sans `--inject`. Ctrl+C finit l'essai avec son récapitulatif (ne pas fermer la console) ; sans aucun appui vu, l'essai s'arrête après 120 s.
- Relever : appuis vus par Raw Input et par la scrutation (sur 200), délai (ms). Dans le jeu en administrateur, seuls les comptes sont mesurables, pas le délai.
- Critère : 200 sur 200, moins de 20 ms.
- Résultat :

**T21.H — Lien**
- Commandes : `.\windows_link.exe --out t21.jsonl` dans une console, puis 5 fois `.\windows_link.exe click "disvoice://example.org:7777?fp=<64 caractères hexadécimaux>" --out t21.jsonl` dans une autre ; puis `.\windows_link.exe page` pour un vrai clic dans un navigateur ; à la fin `.\windows_link.exe --unregister`.
- Relever : `click_to_window_ms` des lignes `"test":"link"` (la ligne `link_instance` n'est pas le critère).
- Critère : moins de 2 s dans l'instance déjà lancée.
- Résultat :

**T21.I — Windows 10**, si une machine existe
- Commandes : refaire A, B, C et G.
- Critère : C annonce un partage sans son et la vidéo tourne.
- Résultat :

**Replis** à essayer si un critère échoue : `--encoder software`, `--width 1280 --height 720`, `--cpu-input` ; `--no-audio` ; la scrutation du clavier si Raw Input rate des appuis. Résultat :

### T22 et T33 — banc DeepFilterNet sous Windows

**T22.1 — Temps par bloc de 10 ms** (non mesuré sous Windows ; s'il dépasse le critère, « Avancée » est retirée du client Windows, F128)
- Commande : artefact `deepfilter_bench-windows`, machine au repos, dans PowerShell : `.\deepfilter_bench.exe --out t33-windows.jsonl` (1,5 à 2,5 min).
- Relever, dans la ligne `T33_JSON` : `timing_60s_voice_noise` (`median_ms`, `p99_ms`, `max_ms`) ; `hosted.timing` (`median_ms`, `p99_ms`, `max_ms` : chemin réel du client, 4,3 ms de p99 sur le Mac) et `hosted.abandoned` ; `latency.reported_ms` et `latency.measured_ms` ; `invalid_samples_total` ; `model_load_ms`.
- Critère : médiane < 2 ms et p99 < 4 ms en appel direct ; `hosted.abandoned` à `null` ; latence ≤ 40 ms ; 0 échantillon invalide.
- Rendre : `t33-windows.jsonl` avec le processeur.
- Résultat :

## 3. Produit à deux postes

Les listes ci-dessous viennent des agents qui ont écrit le code : rien n'y est vérifié. Sauf mention, chaque essai se fait sous macOS (app de `scripts/bundle-macos.sh`) puis sous Windows (artefact `client-windows`), avec un second client qui regarde ou écoute.

### T26 — touche globale et lien d'invitation

macOS, app de `scripts/bundle-macos.sh` :

- **T26.1** — Refus puis accord de « Surveillance des saisies ». Résultat :
- **T26.2** — F13, « a », Maj seule et bouton latéral dans un jeu en plein écran (le jeu reçoit la touche). Résultat :
- **T26.3** — Touche tenue puis écran verrouillé : relever le délai de fermeture du micro (critère : moins d'une seconde). Résultat :
- **T26.4** — Lien cliqué dans Safari, app fermée puis ouverte. Résultat :
- **T26.5** — Lien cliqué alors qu'un pseudo est saisi. Résultat :
- **T26.6** — Lien collé avec une mauvaise empreinte. Résultat :

Windows :

- **T26.7** — Valeur de `HKCU\Software\Classes\disvoice\shell\open\command` (attendu : `"<exe>" -- "%1"`). Résultat :
- **T26.8** — Lien cliqué client fermé puis ouvert : un seul processus `disvoice.exe`. Résultat :
- **T26.9** — Deux clients avec deux `--data-dir`. Résultat :
- **T26.10** — Client lancé en administrateur, puis lien cliqué. Résultat :
- **T26.11** — Push-to-talk dans un jeu ordinaire, puis dans un jeu lancé en administrateur. Résultat :
- **T26.12** — Ctrl+Alt+Suppr pendant l'appui. Résultat :
- **T26.13** — Maj gauche et droite tenues, une relâchée. Résultat :
- **T26.14** — « a » et « é » en AZERTY comme touche. Résultat :

### T28 — mentions et modération vocale

macOS et Windows, deux clients sur le même serveur, dont un admin.

- **T28.1** — Taper `@` dans la zone d'écriture : la liste s'affiche au-dessus. Flèches haut et bas (le choix fait le tour), Entrée et Tab complètent sans envoyer, Échap ferme sans toucher au brouillon, un clic choisit. Avec un pseudo à espaces : le curseur se place après le pseudo et le champ garde le focus après un clic dans la liste. Résultat :
- **T28.2** — Remonter le curseur au milieu du texte, taper `@` et choisir : la suite du texte est gardée. Résultat :
- **T28.3** — Recevoir une mention : fond et bord du message, mention en gras, pastille « @1 » à côté du compteur rouge, sur le canal et sur l'icône du serveur ; elle disparaît à la lecture. Résultat :
- **T28.4** — Son de mention à l'oreille : hors du vocal (aucune demande d'accès au micro, pas d'indicateur de micro sous macOS), puis en vocal. Silence si « Sons d'interface » est décoché ou le casque coupé. Résultat :
- **T28.5** — Coupé par un admin, en vocal : bouton micro rouge et inactif, avis affiché, plus aucune voix ne part, y compris en push-to-talk touche enfoncée. Après rétablissement, la voix repart. Résultat :
- **T28.6** — Être déplacé vers un canal réservé aux admins : la barre vocale et l'audio suivent. Être sorti du vocal : on reste connecté. Résultat :
- **T28.7** — Membre simple : aucune action de modération dans la fiche d'un participant. Résultat :
- **T28.8** — Menu d'administration d'un canal vocal : « Partage d'écran » fait le tour des trois réglages. Résultat :

### T29 — partage d'écran macOS

macOS 14 ou plus, app de `scripts/bundle-macos.sh`, un second client qui regarde.

- **T29.1** — « Partager » : le sélecteur du système s'ouvre ; choisir un écran, puis recommencer avec une fenêtre. Annuler le sélecteur : rien ne part, aucune erreur. Noter si macOS demande « Enregistrement de l'écran ». Résultat :
- **T29.2** — Écran partagé : 1080p, 30 images par seconde, curseur visible chez le spectateur. Sur un écran 4K ou 5K : image réduite sans bandes noires. Résultat :
- **T29.3** — Écran immobile, puis un nouveau spectateur arrive : il reçoit une image en moins d'une seconde. Résultat :
- **T29.4** — Son d'un écran : la musique passe, la voix des participants Disvoice n'y est pas. Résultat :
- **T29.5** — Son d'une fenêtre pendant qu'une autre application joue du son : seul le son de la fenêtre passe. Résultat :
- **T29.6** — Redimensionner la fenêtre partagée, puis la fermer : rien ne plante, le journal le dit. Résultat :
- **T29.7** — Couleurs justes chez un spectateur Windows (niveau H.264 4.0 annoncé 3.1 : l'image doit se décoder). Résultat :
- **T29.8** — Sous macOS 13, si une machine existe : le client démarre et le partage est indiqué indisponible. Résultat :

### T30 — partage d'écran Windows

Rien de ce code n'a tourné hors des tests de la CI. Windows 11 puis Windows 10, un second client qui regarde.

- **T30.1** — « Partager » : la liste montre les écrans (le principal en premier) puis les fenêtres ; ni Disvoice, ni fenêtre cachée, ni le bureau ; une fenêtre réduite est marquée. Résultat :
- **T30.2** — Partager un écran : curseur visible, 1080p à 30 images par seconde, pas de bordure jaune. Sur un écran 4K ou 5K, l'image est réduite sans déformation. Résultat :
- **T30.3** — Partager une fenêtre : la redimensionner à la souris (l'image suit après une demi-seconde, sans saccade chez le spectateur), la réduire, puis la fermer : le partage s'arrête proprement. Résultat :
- **T30.4** — Dans `disvoice.log`, ligne « encodeur H.264 ouvert » : relever `hardware=true` ou `false`, le processeur et la carte graphique. Résultat :
- **T30.5** — Charge du processeur de `disvoice.exe` pendant un partage 1080p (Gestionnaire des tâches, 1 min, en %) ; images par seconde d'un jeu avec et sans partage. Critère de T21 : moins de 10 % de processeur, au plus 10 % d'images par seconde perdues. Résultat :
- **T30.6** — Son d'une fenêtre : seul le son de cette application passe. Son d'un écran : tout passe sauf la voix des participants Disvoice. Résultat :
- **T30.7** — Fenêtre d'une application du Store (Calculatrice, Films et TV) : noter si le son passe. Résultat :
- **T30.8** — Windows 10 : le partage part sans son, l'interface le dit. Résultat :
- **T30.9** — Réseau dégradé (limiter le débit montant) : la cadence baisse sans image figée. Résultat :
- **T30.10** — Couleurs justes chez un spectateur macOS, et image d'un partageur macOS bien décodée ici. Résultat :
- **T30.11** — Si une édition N de Windows sans pack multimédia existe : le client démarre et le partage est indiqué indisponible. Résultat :

### T31 — interface du partage d'écran

Le partage n'a jamais tourné pour de vrai. Deux postes dans le même canal vocal, un troisième compte admin pour l'essai 8. Sous macOS, puis sous Windows (là, l'image passe par un autre chemin d'affichage et la liste des sources est dessinée par Disvoice).

- **T31.1** — « Partager » : choisir la définition et le rythme, puis la source. Annuler à chaque étape (bouton et Échap) : rien ne part, le bouton « Partager » revient. Résultat :
- **T31.2** — Pendant le partage : indicateur permanent avec « Arrêter » ; dans la liste des canaux, le partage apparaît chez les autres avec « Regarder ». Résultat :
- **T31.3** — Regarder : image nette, couleurs justes ; plein écran dans une fenêtre à part, Échap pour en sortir ; fermer cette fenêtre ne quitte pas l'application. Résultat :
- **T31.4** — Deux partages dans le canal : regarder l'un puis l'autre, un seul s'affiche à la fois. Noter toute image de l'ancien partage vue après la bascule (limite connue de T27). Résultat :
- **T31.5** — Volume du partage : le curseur agit, et la valeur est retrouvée après relance du client. Résultat :
- **T31.6** — Source sans son (Windows 10, ou source muette) : « sans son » affiché chez le partageur et chez les spectateurs. Résultat :
- **T31.7** — Fermer la fenêtre partagée : le partage s'arrête avec un avis, et disparaît chez les spectateurs. Résultat :
- **T31.8** — Arrêt par un admin : le partageur en est averti. Canal passé à « partage réservé aux admins » : un membre voit le refus en clair. Quatrième partage dans un canal : refus en clair. Résultat :
- **T31.9** — Couper le réseau du spectateur dix secondes : l'image revient seule. Couper celui du partageur : le partage s'arrête avec un avis. Résultat :
- **T31.10 — Mémoire en regardant** : regarder un partage 1440p pendant 10 min ; relever la mémoire de Disvoice au début et à la fin (Mo, Moniteur d'activité, Gestionnaire des tâches). Critère : moins de 300 Mo. Résultat :
- **T31.11 — Redessin** : pendant qu'un partage est regardé, faire défiler le chat et écrire : tout reste fluide ; relever la charge du processeur de Disvoice en regardant (%, 1 min). Résultat :
- **T31.12** — Système sans capture (macOS 13, Windows sans Media Foundation), si une machine existe : « Partager » est grisé avec la raison en infobulle, « Regarder » marche encore. Résultat :

### T33 — réduction de bruit « Avancée »

macOS et Windows, client en vocal avec un second client à l'écoute.

- **T33.1** — Réglages › Audio : trois niveaux, la mention de latence sous les choix. Résultat :
- **T33.2** — Passer de « Standard » à « Avancée » en parlant : ni coupure ni claquement chez l'autre ; un ventilateur ou un clavier disparaît. Résultat :
- **T33.3** — Revenir à « Standard » puis à « Désactivée » en parlant : pas de claquement. Résultat :
- **T33.4** — « Tester mon micro » avec chacun des trois niveaux : la relecture suit le niveau. Résultat :
- **T33.5** — Relancer le client réglé sur « Avancée » : le réglage est gardé. Résultat :
- **T33.6** — Micro saturé (parler très fort, gain au maximum) avec « Avancée » : `disvoice.log` ne se remplit pas d'avertissements. Résultat :
- **T33.7** — Si « Avancée indisponible sur cette machine » s'affiche (thread du réducteur trop lent, voir le choix T33 plus bas) : le noter, avec le processeur. Résultat :

## 4. Mesures du produit

Critères des prototypes refaits sur le produit (T32). Ce qui ne figure pas ici est mesuré sans geste humain, ou reste « non mesuré » dans la recette.

- **M1 — Mémoire en partageant** (macOS et Windows) : partager un écran 1080p à 30 images par seconde pendant 10 min ; relever la mémoire de Disvoice au début et à la fin (Mo). Critère : moins de 300 Mo. Résultat :
- **M2 — Processeur du partageur** (macOS) : pendant M1, charge de Disvoice dans le Moniteur d'activité (% d'un cœur, sur 1 min), et de `VTEncoderXPCService` et `replayd`. Critère de T20 : moins de 15 % d'un cœur (M1 d'Apple ; le Mac de Bastien est un M3 Pro). Résultat :
- **M3 — Affichage à 60 images par seconde** (macOS) : regarder un partage en « Fluide » (60 images par seconde) en fenêtre puis en plein écran, 1 min chacun ; relever la charge de Disvoice (% d'un cœur) et noter si l'image est fluide à l'œil. Le rythme d'affichage n'est pas mesurable sur le produit (pas d'instrument, contrairement au prototype). Critère de T18 sous macOS : 60 images par seconde et moins de 15 % d'un cœur (17,5 % mesurés sur le prototype en plein écran). Résultat :
- **M4 — Délai capture → affichage** (réseau local) : afficher un chronomètre au centième sur l'écran partagé, photographier côte à côte l'écran du partageur et celui du spectateur, trois fois ; relever l'écart (ms). Critère : moins de 150 ms. Résultat :
- **M5 — Première image après « Regarder »** : chronométrer à la main, cinq fois, du clic à l'image (s). Critère : moins de 1 s. Résultat :
- **M6 — Mémoire du client en vocal** : client connecté, dans un canal vocal avec deux autres participants, 5 min ; relever la mémoire (Mo). Critère : moins de 150 Mo hors partage. Résultat :
- **M7 — Débit sortant du serveur** : un partage regardé par deux spectateurs sur le réseau local ; relever le débit sortant du Mac qui fait tourner le serveur (Moniteur d'activité › Réseau, Mbit/s), puis le débit d'un spectateur. Attendu : environ deux fois celui d'un spectateur, sous le plafond de 8 Mbit/s par spectateur. Résultat :

## 5. Restes de la recette

Points de [RECETTE.md](RECETTE.md) qui ne se vérifient qu'à la main et qui n'ont pas d'essai plus haut.

- **R1** — Push-to-talk avec un jeu sous anti-triche (Vanguard, EAC ou BattlEye), si l'un est installé : la touche est-elle vue ? Résultat :
- **R2** — Boutons latéraux d'une seconde souris (autre marque), comme touche de push-to-talk. Résultat :
- **R3** — Lien d'invitation cliqué depuis une messagerie (Signal, Discord, courriel), sur les deux systèmes. Résultat :
- **R4** — Écho du son d'un partage chez un spectateur sur haut-parleurs : les autres participants ne doivent pas l'entendre revenir. Résultat :
- **R5** — Partage regardé depuis Internet (un spectateur hors du réseau local, connexion domestique) : image et son, débit sortant du serveur. Résultat :
- **R6** — Seconde marque de carte graphique sous Windows (Intel, AMD ou NVIDIA, autre que celle de T21) : partage et affichage. Résultat :
- **R7** — Restes de la V1.1 (facultatif) : le MCP installé dans un vrai Claude Code ([MCP.md](MCP.md)) ; le bot avec un vrai fournisseur ([BOT.md](BOT.md)). Résultat :

## 6. Choix à valider

Décisions marquées « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md). Répondre « gardé » ou « à changer » pour chacune.

- **T25** — La session `screen` reste ouverte jusqu'au départ du vocal ou à la perte d'ICE, même quand on ne partage ni ne regarde plus. Réponse :
- **T25** — Plafond de débit : image et son du partage comptés ensemble avec une seconde de rafale, le son jamais refusé, une image de plus d'une seconde de plafond jamais relayée. Réponse :
- **T27** — Le son du partage regardé est ajouté à la référence de l'annulation d'écho, sans être traité lui-même. Réponse :
- **T31** — Session vidéo perdue côté partageur : le partage s'arrête avec un avis, sans reprise (seul le spectateur réessaie, 3 fois au plus). Réponse :
- **T31** — Liaison vocale tombée : le partage s'arrête. Réponse :
- **T31** — Sous macOS, la qualité se choisit d'abord, puis « Choisir l'écran ou la fenêtre… » ouvre le sélecteur du système. Réponse :
- **T31** — Panneau du spectateur fixé à 520 px à droite. Réponse :
- **T31** — Le module `app` de `client-core` dépend de la feature `share` ; `audio` sans `share` n'est plus une combinaison vérifiée. Réponse :
- **T33** — Le p99 de l'aller-retour par le thread du réducteur (4,3 ms) dépasse les 4 ms du critère, qui ne porte que sur l'appel direct ; au-delà de 30 ms d'attente, « Standard » prend le relais. Réponse :

## 7. V1.3

Une séance, à faire après la V1.3 complète. Rien ici n'est vérifié.

### Déroulé de la séance (T42)

Les essais T35 à T41 ci-dessous, enchaînés dans un ordre pratique. Chaque étape renvoie aux essais par leur numéro ; T35 et T37 n'ont pas de numéros, leurs points sont cités « point n » dans l'ordre de leur liste. Rien n'est fait.

**Matériel** : le Mac (macOS 14 ou plus, deux écrans pour T41) et un PC sous Windows 11 ; un jeu en plein écran sur chacun, dont un lancé en administrateur sous Windows ; un clavier QWERTY et un AZERTY (ou les deux dispositions du système) ; une souris à boutons latéraux ; un casque.

**Comptes et serveurs** : un serveur sur le Mac, protégé par mot de passe, préparé comme au début de ce fichier (« Préparation », binaires du produit en version `0.3.0-beta.1`) ; deux comptes, Alice (admin) sur le Mac et Bob (membre) sur le PC ; un troisième client sur le Mac (`--data-dir`, membre) pour T37 et le troisième partage de T41.6, qui reste hors du vocal quand on essaie les raccourcis (deux clients du même Mac en vocal basculeraient ensemble) ; deux serveurs de plus pour T40 (un second lancé sur le Mac avec un autre `--data-dir` et d'autres ports, un troisième arrêté).

1. **Mac, premier lancement, sans serveur** : T40.2 (accueil sans serveur), T40.1, puis les réglages : T39.1, T39.2, T39.5, T39.6, T39.8. T39 demande par ailleurs un client relié à deux serveurs : refaire T39.5 à T39.8 à l'étape 6, serveurs ajoutés.
2. **Mac, mot de passe** : T35 points 1 et 2 (serveur protégé ajouté, relance sans demande, droits de `passwords.json`).
3. **Mac, autorisation et raccourcis** (Alice seule en vocal) : T36.12 avant toute autorisation, puis T36.1 (accorder) ; T36.13 ensuite, en retirant l'autorisation dans Réglages système › Confidentialité et sécurité › Surveillance des saisies (après un refus, macOS ne redemande pas), puis la rendre ; T39.3, T39.4 ; T36.3, T36.4, T36.5, T36.14, T36.15, T36.16.
4. **Deux postes** (Bob rejoint sur le PC, avec son mot de passe) : T36.2 et T36.7 (Bob écoute) ; T38.1 à T38.6 ; T36.6 (Alice nomme Bob admin, Bob coupe le micro d'Alice et le rétablit, Alice lui retire le rôle) ; T41.10 sur les curseurs hors partage (volume d'un utilisateur, volume des sons, gain, seuil).
5. **Trois clients** (le troisième sur le Mac) : T37 points 1 à 5 (Alice agit sur Bob, puis sur le troisième client vu de Bob).
6. **Accueil** : T40.3, T40.4, T40.5 (Alice écrit, Bob regarde l'accueil ; les serveurs de plus servent aux cartes et à « injoignable »), T40.7. Pour les six serveurs de T40.5, lancer trois serveurs de plus sur le Mac, chacun avec son `--config`, son `--data-dir` et d'autres ports dans `[network]` ; sinon la limite de cinq cartes reste couverte par les seuls tests `home_shows_five_cards_at_most` et `cards_need_an_unread_message_and_stop_at_five`.
7. **Partage** (Alice partage, Bob regarde, puis l'inverse ; le troisième client partage pour T41.6) : T41.1 à T41.4, T41.6, T41.6b, T41.7, T41.9, T41.10 pour le volume du partage (panneau et fenêtre), T40.6, T40.8 ; puis T41.5 et T41.5b (relances).
8. **Export** : T39.7 (après la séance, les journaux sont pleins).
9. **Windows** (Bob) : T35 point 5 ; T36.8 à T36.11, T36.17, T36.18, T36.19 ; refaire sous Windows les étapes 1, 4, 6 et 7 pour T38, T39, T40 et T41 (chacun se fait « sous macOS, puis sous Windows »).
10. **Fin** : T41.8 (écran débranché, relance) ; puis T35 point 3 (Alice change le mot de passe, Bob relance son client) et T35 point 4 (Bob retire le serveur, en dernier).

Les résultats vont dans la case « Résultat » de chaque essai (T35 et T37 n'en ont pas : noter à la suite du point). Les choix « à valider par Bastien » de la V1.3 sont listés à la fin de ce §, avec leur détail dans [DECISIONS.md](DECISIONS.md), section « V1.3 — en cours de route ».

### T35 — mot de passe gardé

- Ajouter un serveur protégé, quitter le client, le relancer : aucune demande de mot de passe.
- Dans le dossier du client : `ls -l passwords.json` montre `-rw-------` (macOS) ; `servers.json` ne contient pas le mot de passe.
- Un admin change le mot de passe ; relancer le client : « Mot de passe du serveur incorrect », saisie, connexion ; à la relance suivante, aucune demande.
- Retirer le serveur : `passwords.json` n'a plus d'entrée pour lui.
- Sous Windows : même parcours (les droits du fichier n'y sont pas restreints, comme pour la clé d'identité).

### T36 — raccourcis globaux

Avec les valeurs par défaut (« ⌘⇧M » et « ⌘⇧D » sous macOS, « Ctrl+Maj+M » et « Ctrl+Maj+D » sous Windows), dans un canal vocal, un second client qui écoute. Changer un raccourci demande l'onglet « Raccourcis » (T39).

macOS, app de `scripts/bundle-macos.sh` :

- **T36.1** — Sans « Surveillance des saisies » : rejoindre le vocal ouvre la demande du système ; l'accorder, puis quitter et rejoindre le vocal : les raccourcis marchent. Résultat :
- **T36.2** — Dans un jeu en plein écran : « ⌘⇧M » coupe puis rétablit le micro (le second client n'entend plus, puis entend), « ⌘⇧D » coupe puis rétablit le son ; le jeu reçoit aussi la touche. Résultat :
- **T36.3** — « ⌘⇧M » tenu deux secondes : une seule bascule. Résultat :
- **T36.4** — « M » seul, « ⌘M » et « ⌃⇧M » : aucune bascule. Résultat :
- **T36.5** — Un raccourci avec Ctrl ou Option sur une lettre (par exemple « ⌃⌥K », après T39) : il marche dès le premier appui après l'entrée dans le vocal, sans avoir tapé la lettre seule. Résultat :
- **T36.6** — Micro coupé par un admin : « ⌘⇧M » ne fait rien ; « ⌘⇧D » coupe toujours le son. Résultat :
- **T36.7** — Push-to-talk (F13, puis bouton latéral) dans le même jeu, raccourcis actifs : comme T26.2. Résultat :
- **T36.12** — Première entrée dans le vocal, « Surveillance des saisies » jamais demandée, en activation vocale (pas de push-to-talk) : la demande du système apparaît-elle pour les raccourcis ? Noter ce qui s'affiche dans Disvoice. Résultat :
- **T36.13** — « Surveillance des saisies » refusée, en activation vocale : les raccourcis ne marchent pas, la voix part toujours ; noter ce que Disvoice affiche (aucun texte prévu avant T39). Résultat :
- **T36.14** — Raccourci « Ctrl+Maj+1 » (après T39), clavier QWERTY puis AZERTY (sur AZERTY : Ctrl+Maj+&, qui s'affiche « ⌃1 ») : Ctrl+Maj sur la touche 1 bascule ; Ctrl seul sur la même touche ne fait rien. Résultat :
- **T36.15** — Raccourci sur un bouton de souris avec un modificateur (après T39, par exemple Maj tenue avant de cliquer sur « Modifier », puis bouton latéral) : enregistré avec Maj ; Maj + bouton bascule, le bouton seul ne fait rien. Résultat :
- **T36.16** — Hors du vocal, « ⌘⇧M » : rien ne bascule (les raccourcis ne sont écoutés que dans le vocal, à valider par Bastien). Résultat :

Windows :

- **T36.8** — Dans un jeu en plein écran : « Ctrl+Maj+M » et « Ctrl+Maj+D », comme T36.2, puis tenu (T36.3) et sans l'un des modificateurs (T36.4). Résultat :
- **T36.9** — Même essai dans un jeu lancé en administrateur (comme T26.11) : noter ce qui marche. Résultat :
- **T36.10** — Ctrl droite et Maj droite au lieu de gauche : la bascule a lieu. Résultat :
- **T36.11** — Push-to-talk, raccourcis actifs : comme T26.11 à T26.13. Résultat :
- **T36.17** — Raccourci « Ctrl+Maj+1 » (après T39), clavier QWERTY puis AZERTY (sur AZERTY : Ctrl+Maj+&, qui s'affiche « Ctrl+1 ») : Ctrl+Maj sur la touche 1 bascule ; Ctrl seul sur la même touche ne fait rien. Résultat :
- **T36.18** — Raccourci sur un bouton de souris avec Ctrl (après T39, Ctrl tenu avant le clic sur « Modifier ») : comme T36.15. Résultat :
- **T36.19** — Hors du vocal, « Ctrl+Maj+M » : rien ne bascule. Résultat :

### T37 — bandeau et sons

Trois clients (un admin, deux membres), « Sons d'interface » coché, volume par défaut. Non fait.

- À l'oreille : chaque son se distingue de tous les autres. Témoin dans le salon : arrivée, départ, déplacé (arrivée), déplacé (départ), micro coupé et rétabli par un admin, sorti du vocal, expulsé, banni, partage démarré, partage arrêté par un admin ; hors du vocal : nommé admin, rôle admin retiré ; mes bascules : micro coupé, micro rétabli, casque coupé, casque rétabli (au clic, et au raccourci une fois T36 livré). Noter les paires qui se confondent.
- Cible : chaque action d'un admin sur moi affiche son bandeau rouge (texte du § 2 de `SPEC-V1.3.md`) même si un autre serveur est affiché ; expulsé ou banni, la page « hors ligne » reste et le bandeau s'y ajoute.
- « Casque coupé » s'entend en entier, puis plus rien ; casque coupé, aucun autre son.
- « Sons d'interface » décoché : aucun son, les bandeaux restent.
- Hors du vocal, le son d'une action qui me vise sort sur la sortie choisie, sans ouvrir le micro.

### T38 — icônes et état micro/casque

Deux clients sur le même serveur (Alice, admin, et Bob), sous macOS puis sous Windows. Non fait.

- **T38.1** — Panneau du bas : micro et casque sont des icônes sans texte, nettes (Retina et écran 100 %), de la taille des autres boutons du panneau ; le survol montre l'infobulle d'avant (« Couper le micro », « Couper le casque »…). Résultat :
- **T38.2** — Micro coupé : icône barrée sur fond rouge. Casque coupé : les deux icônes barrées, les deux fonds rouges. Rouvert : icônes normales, fond d'origine. Résultat :
- **T38.3** — Alice coupe le micro de Bob : chez Bob, icône barrée, bouton grisé et sans effet, infobulle « Micro coupé par un admin ». Résultat :
- **T38.4** — Chez Alice, à droite du nom de Bob : micro barré gris quand Bob coupe son micro ; casque barré gris (sans micro gris) quand il coupe son casque ; micro barré rouge quand Alice le coupe, à côté du casque gris si son casque est coupé. Plus de texte « micro coupé ». Résultat :
- **T38.5** — Bob coupe son micro avant de rejoindre le salon : Alice voit le micro gris dès son arrivée. Bob bascule au raccourci : même mise à jour qu'au clic. Résultat :
- **T38.6** — Volume de Bob réglé à 60 % dans sa fiche : le pourcentage ne s'affiche plus à côté de son nom ; la fiche le montre toujours. Résultat :

### T41 — partage dans une fenêtre, curseurs

Deux postes dans le même canal vocal, l'un partage, l'autre regarde ; un troisième partage pour l'essai 6. Le poste qui regarde a deux écrans. Sous macOS, puis sous Windows. Non fait.

- **T41.1** — Plein écran depuis le panneau : « Ouvrir dans une fenêtre » est inactif. « Ouvrir dans une fenêtre » : une fenêtre normale « {pseudo} — partage d'écran » s'ouvre avec la vidéo, le volume, « Plein écran », « Ramener » et « Arrêter de regarder » ; elle se redimensionne, se déplace sur le second écran et passe derrière la fenêtre principale quand on clique dans celle-ci. La fenêtre principale n'a plus de panneau de partage, le chat prend la place, et « Partage de {pseudo} ouvert dans une fenêtre » avec « Ramener » est au-dessus du chat. Résultat :
- **T41.2** — « Plein écran » depuis la fenêtre (le bouton de la fenêtre devient « Quitter le plein écran »), puis Échap : retour dans la fenêtre, à sa place sur le second écran, l'image continue. Même chose en fermant le plein écran par le système. Résultat :
- **T41.3** — « Ramener » (dans la fenêtre, puis dans le rappel) : la fenêtre se ferme, le partage revient dans le panneau sans coupure de regard. Résultat :
- **T41.4** — Fermer la fenêtre par sa croix (et par Alt+F4 sous Windows), aussi avec une popup ouverte dans la fenêtre principale : le partage revient dans le panneau, toujours regardé. Résultat :
- **T41.5** — Redimensionner la fenêtre à une taille repérable (noter largeur et hauteur du contenu, sous la barre de titre), « Ramener », rouvrir ; refaire trois fois : même taille au point près, même place, la hauteur ne grandit pas d'une barre de titre à chaque fois (macOS surtout). Puis « Ramener », quitter le client, le relancer, regarder, rouvrir : même taille, même place. Résultat :
- **T41.5b** — Déplacer la fenêtre puis quitter le client fenêtre ouverte (⌘Q, ou fin forcée) : à la relance, la fenêtre reprend la place de sa dernière fermeture, pas celle d'avant l'arrêt (perte attendue). Pendant un long glisser de la fenêtre, basculer le micro au raccourci : aucune latence perceptible. Résultat :
- **T41.6** — Fenêtre ouverte, regarder l'autre partage : la vidéo change dans la même fenêtre, le titre et le rappel suivent. Résultat :
- **T41.6b** — Fenêtre ouverte, afficher un serveur hors ligne puis aucun serveur : le rappel reste avec « Ramener ». Résultat :
- **T41.7** — Fenêtre ouverte (puis en plein écran depuis la fenêtre) : arrêt du partage regardé, sortie du vocal, coupure du réseau, « Arrêter de regarder » : la fenêtre se ferme chaque fois. Résultat :
- **T41.8** — Fenêtre laissée sur le second écran, client quitté, écran débranché, client relancé : la fenêtre s'ouvre au centre de l'écran principal. Résultat :
- **T41.9** — Mémoire et processeur, fenêtre ouverte, comparés au panneau (comme T31.10 et T31.11) : pas de hausse notable (une seule image décodée). Résultat :
- **T41.10** — Un clic sur chaque case de chaque curseur : volume du partage (panneau et fenêtre), volume d'un utilisateur (sa fiche), volume des sons, gain, seuil. Chaque fois, la case cliquée est la dernière allumée et la valeur affichée est la sienne (10e case du volume du partage : 100 %). Résultat :

### T40 — accueil

Trois serveurs dans la barre (dont un arrêté), deux postes : Bob regarde l'accueil, Alice (admin) écrit. Sous macOS, puis sous Windows. Non fait.

- **T40.1** — Lancer le client : il s'ouvre sur l'accueil, l'icône « Accueil » (maison) en haut de la barre, mise en avant, séparée des serveurs par un trait, nette (Retina et écran 100 %). Le survol dit « Accueil ». Résultat :
- **T40.2** — Retirer tous les serveurs : l'accueil montre « Aucun serveur » et « Ajoutez un serveur… », comme avant. Résultat :
- **T40.3** — Alice écrit « @tous », puis « @bob », puis un message sans mention : chez Bob, sans rien toucher, « Serveurs actifs » 1, « Messages non lus » 3, « Mentions @tous » 1, « Mentions personnelles » 1, et une carte avec les mêmes chiffres. Un serveur arrêté ou en reconnexion : « 1 serveur(s) injoignable(s) » sous le récap, ses non-lus ne comptent pas. Résultat :
- **T40.4** — Clic sur la carte : le serveur s'ouvre sur le canal de la mention personnelle (pas le premier canal) ; retour à l'accueil par l'icône : les chiffres ont baissé. Tout lu : « Tout est lu », sans carte. Résultat :
- **T40.5** — Alice rejoint un canal vocal : la carte de Bob affiche « 1 en vocal ». Six serveurs avec des non-lus : 5 cartes au plus, la plus mentionnée en premier. Résultat :
- **T40.6** — Partage regardé dans sa fenêtre à part, puis clic sur l'icône « Accueil » : le rappel « Partage de {pseudo} ouvert dans une fenêtre » reste au-dessus de l'accueil, avec « Ramener ». Résultat :
- **T40.8** — En vocal sur un serveur, en partageant son écran et en regardant un autre partage dans le panneau : clic sur « Accueil ». À gauche de l'accueil, le panneau du bas reste (canal vocal et « Raccrocher », partage émis et « Arrêter », micro, casque, engrenage), sans pseudo ni rôle ; le partage regardé reste dans son panneau à droite. Micro, casque, « Raccrocher » et « Arrêter » marchent depuis l'accueil. Relancer le client avec des serveurs enregistrés : l'engrenage de l'accueil ouvre les réglages. Résultat :
- **T40.7** — Les libellés des chiffres d'une carte (ceux du récap) et la mise en page de l'accueil conviennent (à valider par Bastien). Résultat :

### T39 — réglages et À propos

Un client relié à deux serveurs, sous macOS puis sous Windows. Non fait.

- **T39.1** — Réglages : onglets « Audio et micro », « Raccourcis », « Identité », « À propos », dans cet ordre. Résultat :
- **T39.2** — « Audio et micro » au premier lancement : périphériques, mode d'activation, seuil et niveau, puis « Afficher les réglages avancés » ; rien d'autre. Un clic déplie gain, réduction de bruit (et son avertissement), annulation d'écho, « Tester mon micro », « Sons d'interface » et son volume, et le lien devient « Masquer les réglages avancés ». Quitter et relancer : l'état est gardé. Noter l'aspect, replié et déplié. Résultat :
- **T39.3** — Push-to-talk : la touche s'affiche avec « Changer la touche », qui ouvre « Raccourcis ». Résultat :
- **T39.4** — « Raccourcis » : pour chaque ligne, « Modifier », appuyer sur une touche, puis sur un bouton de souris : le raccourci s'affiche. Donner à une ligne le raccourci d'une autre : « Déjà utilisé par « {ligne} » ». « Effacer » vide la ligne. Le raccourci marche hors de la fenêtre. Résultat :
- **T39.5** — « À propos » : version, commit et date (comparer avec `git log -1` et l'heure de la construction), licence, système, version et architecture justes. Un client construit hors d'un dépôt git (depuis une archive des sources) affiche « inconnu » pour le commit. Résultat :
- **T39.6** — Le lien du dépôt s'ouvre dans le navigateur ; « Ouvrir le dossier » ouvre le dossier des données dans le Finder (l'Explorateur sous Windows). Résultat :
- **T39.7** — « Exporter les journaux » : le sélecteur de dossier du système s'ouvre ; après choix, le chemin du zip s'affiche sous le bouton. Ouvrir le zip : `disvoice.log` (et `disvoice.log.1` s'il existe) et `resume.txt` (version, commit, date, système, architecture, périphériques, réglages audio, serveurs avec adresse, pseudo et état) ; ni clé d'identité ni mot de passe. Exporter vers un dossier en lecture seule : l'erreur s'affiche sous le bouton. Annuler le sélecteur : rien ne change. Résultat :
- **T39.8** — Triple clic sur la version : la vue des journaux s'ouvre sous la page, rien ne l'annonçait ; le filtre et le suivi du fichier marchent comme avant. Fermer les réglages et les rouvrir : la vue est cachée. Résultat :

### Choix à valider (V1.3)

Décisions marquées « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md), section « V1.3 — en cours de route ». Répondre « gardé » ou « à changer » pour chacune. Rien n'est validé.

- **T34** — Celui qui sort d'un canal devenu réservé reçoit son propre `voice_left` (`restricted`), admin rétrogradé compris. Réponse :
- **T34** — `set_self_voice` vers l'état déjà connu est accepté sans rien diffuser ; un déplacement par un admin garde l'état micro/casque. Réponse :
- **T34** — Tous les rôles peuvent envoyer `set_self_voice`, depuis la seule session qui a rejoint le vocal, sans passer par les droits. Réponse :
- **T34** — Un message d'admin qui porte `@pseudo` et `@tous` ne compte qu'en `@tous`. Réponse :
- **T34** — Les raisons d'entrée et de sortie ne sont pas gardées dans l'état du client, seulement lues sur le message. Réponse :
- **T34** — Un `join_voice` perdu dans une course (canal supprimé ou réservé entre-temps) ressort avec `deleted` ou `restricted`. Réponse :
- **T35** — Seul le client graphique garde les mots de passe ; `disvoice-cli`, le MCP et le bot ne lisent ni n'écrivent `passwords.json`. Réponse :
- **T35** — Un `passwords.json` illisible est remplacé à la prochaine écriture : ses autres entrées sont perdues. Réponse :
- **T35** — Une entrée dont le serveur n'est plus dans `servers.json` n'est pas nettoyée, et resert si l'adresse est rajoutée. Réponse :
- **T35** — `server_access_changed` vers « public », reçu en direct, efface le mot de passe gardé. Réponse :
- **T35** — Un mot de passe gardé puis refusé est redemandé avec « Mot de passe du serveur incorrect ». Réponse :
- **T35** — Mot de passe changé par un autre admin : rien ne bouge tant que la session vit ; l'ancien est refusé puis effacé à la reconnexion. Réponse :
- **T36** — Les raccourcis ne sont écoutés qu'en vocal (ou onglet audio ouvert) : hors vocal, le raccourci ne fait rien alors que le bouton bascule. Réponse :
- **T36** — Un raccourci bascule même sous une fenêtre modale du client, et ne fait rien pendant une saisie de touche. Réponse :
- **T36** — Sous macOS, avec les raccourcis par défaut, « Surveillance des saisies » est demandée à la première entrée en vocal, même en activation vocale. Réponse :
- **T36** — La touche de push-to-talk est prise pour tout raccourci sur la même touche ; un push-to-talk sur Ctrl ou Maj reste permis. Réponse :
- **T36** — Libellés : « ⌃⌥⌘⇧ » sans séparateur sous macOS ; « Ctrl », « Alt », « Maj », « Win » séparés par « + » ailleurs. Réponse :
- **T36** — Saisie invalide : la saisie attend toujours, sans texte ; Échap annule et ne peut pas être choisi. Réponse :
- **T36** — Un raccourci invalide dans `audio.json` fait rejeter tout le fichier (réglages audio par défaut). Réponse :
- **T37** — « Casque coupé » coupe les voix dès la bascule, et le son joue seul, en entier. Réponse :
- **T37** — Hors du vocal, deux sons presque simultanés : le premier gagne, le second est perdu. Réponse :
- **T37** — Textes retirés : « Un admin a arrêté le partage de {pseudo} », « Vous n'êtes plus admin de ce serveur », et le repli « un autre canal vocal ». Réponse :
- **T37** — Déplacé dans un canal au nom encore inconnu : le son tout de suite, le bandeau à la vue rafraîchie. Réponse :
- **T37** — Canal supprimé : « Départ » pour les témoins, rien pour celui qui y était. Réponse :
- **T37** — Bannissement lu à la connexion : ni bandeau ni son, la page hors ligne le dit. Réponse :
- **T37** — Clic sur le micro casque coupé : tout se rouvre avec « Micro rétabli ». Réponse :
- **T37** — Un admin qui se retire lui-même le rôle lit « Un admin … vous a retiré le rôle admin ». Réponse :
- **T37** — Admin rétrogradé qui partageait là où seuls les admins partagent : message « non autorisé » du partage, puis bandeau du rôle. Réponse :
- **T38** — Micro coupé à la fois par l'utilisateur et par un admin : seul le micro barré rouge s'affiche. Réponse :
- **T38** — Ma propre ligne de participant montre l'état renvoyé par le serveur, pas mes réglages locaux. Réponse :
- **T38** — Icônes de 16 px dans les boutons du bas, 14 px à côté des noms. Réponse :
- **T38** — `mute_button` recopie le style de `chip`, à factoriser plus tard. Réponse :
- **T39** — Raccourci effacé : « Aucune » ; erreur d'export : « Export impossible : … », détail du système en anglais. Réponse :
- **T39** — Intitulés de `resume.txt` ; raccourcis et touche de push-to-talk rangés dans les réglages audio. Réponse :
- **T39** — « À propos » : commit et date sur une ligne, « inconnu » sans git, Windows sous la forme « 11 (26100) ». Réponse :
- **T39** — Le nom du fichier exporté porte l'heure locale. Réponse :
- **T39** — Journaux ouverts par le triple clic : ouverts d'un onglet à l'autre jusqu'à la sortie des réglages, repartis de la fin à chaque retour. Réponse :
- **T39** — Refus d'écoute : l'onglet « Raccourcis » reprend le texte F103 même quand seuls les raccourcis micro et casque sont refusés. Réponse :
- **T39** — Replier les réglages avancés arrête « Tester mon micro ». Réponse :
- **T40** — Chiffres d'une carte avec les libellés du récap (« 3 Messages non lus »…) ; infobulle « Accueil ». Réponse :
- **T40** — « {n} en vocal » me compte si je suis en vocal sur ce serveur. Réponse :
- **T40** — Connecté = connexion établie et état reçu ; le reste est « injoignable ». Réponse :
- **T40** — Retirer le serveur affiché ou importer une identité ramène à l'accueil ; un serveur ajouté s'ouvre directement. Réponse :
- **T40** — Une carte dont tout a été lu entre-temps ouvre le serveur comme depuis la barre. Réponse :
- **T40** — Une carte peut ouvrir le chat d'un canal vocal, sans rejoindre le vocal. Réponse :
- **T40** — Sur l'accueil, une colonne de gauche garde la barre vocale, le partage émis, micro, casque et « Réglages », sans pseudo ni rôle. Réponse :
- **T40** — Serveur arrêté au lancement : son motif se lit en cliquant dessus ; la fenêtre du mot de passe s'ouvre par-dessus l'accueil. Réponse :
- **T41** — Curseurs : le minimum n'est plus sur aucune case ; « Volume des sons » passe à 10 cases ; cases du seuil de 4 dB. Réponse :
- **T41** — Fenêtre du partage : 960 × 540 au centre à la première ouverture ; place reprise si 64 points restent sur son écran. Réponse :
- **T41** — Place écrite à la fermeture de la fenêtre, pas pendant le glisser. Réponse :
- **T41** — Fenêtre fermée par le système pendant le plein écran : le plein écran reste, Échap mène au panneau. Réponse :
- **T41** — Les actions des fenêtres du partage passent même sous une fenêtre modale de la fenêtre principale. Réponse :
- **T41** — Le panneau garde « Ne plus regarder » ; « Arrêter de regarder » seulement dans la fenêtre ; « Ouvrir dans une fenêtre » grisé en plein écran. Réponse :

## 8. V1.4

Une séance, à faire sur la V1.4 complète (`0.4.0-beta.1`). Rien ici n'est vérifié.

### Déroulé de la séance (T53)

Les essais T43 à T52 ci-dessous, enchaînés dans un ordre pratique, sans revenir en arrière. Chaque étape renvoie aux essais par leur numéro. Rien n'est fait.

**Matériel** : le Mac (macOS 14 ou plus), avec un écran externe pour T43.3 et T47.7 ; un PC sous Windows 11, réglable à 100 %, 125 % et 150 % ; un navigateur sur chacun pour ouvrir les maquettes de `docs/design/v1.4/` (`Main`, `Calme`, `Serveurs`, `Appel` et leurs versions `Sombre`).

**Comptes et serveurs** : deux comptes, Alice (admin) sur le Mac et Bob (membre) sur le PC. Trois serveurs sur le Mac, préparés comme au début de ce fichier (« Préparation », binaires du produit en version `0.4.0-beta.1`), chacun avec son `--data-dir` et ses ports :

- **Principal** : au moins quatre salons textuels et deux salons vocaux, une catégorie vide et des salons hors catégorie (T51.9).
- **Second** : quelques salons ; il sert aux cartes et aux tris (T49, T50), puis, arrêté, aux serveurs hors ligne (T48.3, T49.8, T50.7).
- **Troisième** : ajouté par Alice puis arrêté avec le second, pour avoir deux serveurs injoignables (T44.5).

1. **Prototype du fond, Mac** (branche `proto/v1.4` ; l'exemple n'écrit rien dans le dossier du client) : T43.1, T43.2, T43.3, puis T43.5 si la piste B ne convient pas.
2. **Premier lancement, Mac, sans serveur**, avant tout autre lancement du client (sinon, vider d'abord son dossier : la dernière visite s'écrit dès le premier lancement), depuis le `.app` construit par `scripts/bundle-macos.sh` ou le `.dmg`, système en français et en clair : relever C1 et C2 (tableau plus bas) ; la seconde phrase de T49.1 (pas de ligne de dernière visite) ; T46.1, T46.2, T47.4, T48.1, T48.11, T49.10. Garder les journaux pour C3.
3. **Langue, Mac** : T44.1 (système en français, puis en anglais, relance), T44.2, puis revenir sur « Système » en français.
4. **Serveurs, Mac** (les trois serveurs tournent) : Alice ajoute les trois. T48.2 ; T50.1 à T50.6, T50.8, T50.9, T50.11.
5. **Accueil, deux postes** (Bob se connecte sur le PC au principal et au second ; Alice hors vocal) : Bob mentionne Alice dans quatre salons du principal, avec `@alice` et `@tous`, et écrit sur le second ; T49.5, T49.6, T49.2 (comparer à `Main` et `MainSombre`) ; T50.7 avec ces non-lus et mentions (tris « Activité », « Nom », « Ordre manuel ») ; Bob entre en vocal : T49.4, première moitié (« Rejoindre » sur la carte, puis Alice quitte le vocal) ; Alice lit tout sur les deux serveurs : T49.3 (comparer à `Calme`, pastilles des autres serveurs) ; T49.4, seconde moitié (« Rejoindre l'appel » : accueil calme, Alice hors vocal, Bob en vocal ; Alice quitte ensuite) ; T49.7.
6. **Serveurs hors ligne, Mac** : arrêter le second et le troisième serveur ; T48.3, T49.8, partie hors ligne de T50.7 (serveur hors ligne en dernier). Ils restent arrêtés jusqu'à la fin.
7. **Appel, deux postes** (principal) : avant de rejoindre, T51.11 ; puis Alice et Bob dans le même salon vocal : T48.4, T48.5, T48.6 (sans la relance), T48.9 ; T51.1 (comparer à `Appel`), T51.2, T51.3, T51.4, T51.5, T51.6 (Alice nomme Bob admin, Bob la déplace ; Bob garde le rôle pour la suite), T48.7 (Bob coupe le micro d'Alice, puis le rétablit), T51.8, T51.9, T51.10 ; T47.11.
8. **Partage, deux postes** (Bob partage, Alice regarde ; puis l'inverse pour Windows) : T52.1, T52.2, T52.3 avec C4, T52.5, T52.6, T52.7, T52.8, T52.11, T51.7 (la colonne des membres), T48.8 (partage en erreur, fenêtre étroite) ; T47.2 (changer de thème, partage ouvert dans une fenêtre, puis en plein écran) ; T52.9 en dernier, en relançant le partage et en le regardant de nouveau entre chaque fin (Bob arrête son partage ; Bob quitte le vocal ; Bob, admin, déplace Alice ; Alice quitte le vocal).
9. **Thème et fond, Mac** : T47.1 (tous les écrans, clair puis sombre), T47.3 et T44.4 (apparence de macOS changée client ouvert), T47.5, T47.6, T47.7 (écran externe), T47.8 avec C5, T47.10, et T47.9 (relever C3 dans les journaux).
10. **Anglais, Mac** : passer en « English ». T45.1, T45.2, T45.3 (partie macOS), T45.4 (avec un partage de Bob), T44.5 (les deux serveurs arrêtés donnent « 2 servers unreachable »), T48.10, T49.9 ; T44.6 (MCP ou bot préparés comme dans [MCP.md](MCP.md) et [BOT.md](BOT.md), export des journaux) ; revenir en « Système ».
11. **Windows** (Bob) : relever C1 au premier lancement du client sous Windows, puis C2 et C3 ; T46.3, T46.4, T46.5 ; T43.4 (prototype construit sous Windows) ; T45.3, partie Windows (« Screen 1 (primary) — 2560 × 1440 » en anglais) ; T47.3 et T44.4 pour Windows, T47.5 pour Windows, T52.4 (macOS et Windows), T52.10 ; refaire T47.1 sous Windows en clair et en sombre.
12. **Relectures, sans le client** (à tout moment) : T44.7, T45.5.
13. **Fin, Mac** (essais qui relancent ou abîment les fichiers) : choisir « Sombre » et « English », quitter le client, le relancer : T49.1 (heure de la fermeture), T44.3 (thème et langue gardés), fin de T48.6 (volume gardé) ; puis T44.3, partie `interface.json` abîmé, et T50.10 (abîmer `library.json`), en dernier.

Les résultats vont dans la case « Résultat » de chaque essai, et les chiffres dans le tableau ci-dessous. Les choix « à valider par Bastien » de la V1.4 sont listés à la fin de ce §, avec leur détail dans [DECISIONS.md](DECISIONS.md), sections « V1.4 — choix du cadrage » et « V1.4 — en cours de route ».

### Mesures du client (T53)

Critères de la V1.4 : mémoire du client sous 150 Mo et démarrage sous 2 s, fond et police compris ; fond calculé en moins de 100 ms hors du fil de l'interface (T43). Aucune n'est mesurée : le client n'a pas été lancé pendant la V1.4.

| N° | Mesure | Comment | Critère | macOS | Windows |
| --- | --- | --- | --- | --- | --- |
| C1 | Délai de démarrage | Journal du client : « fenêtre ouverte N ms après le lancement », au premier lancement (étape 2) puis à un lancement ordinaire (étape 13) | < 2 s | non mesuré | non mesuré |
| C2 | Mémoire avec le fond | Moniteur d'activité (macOS) ou Gestionnaire des tâches (Windows), client ouvert sur l'accueil depuis 1 min, en clair puis en sombre | < 150 Mo | non mesuré | non mesuré |
| C3 | Calcul des taches et du grain | Journaux : « taches du fond calculées en N ms » et « grain du fond (×s) calculé en N ms », au lancement et après un passage sur l'écran externe | < 100 ms chacun | non mesuré | non mesuré |
| C4 | Processeur pendant un partage regardé | Partage animé de Bob regardé au centre de la vue d'appel pendant 1 min (T52.3) ; charge de Disvoice en % d'un cœur, comparée à la même mesure sur la V1.3 si possible | — (relevé) | non mesuré | non mesuré |
| C5 | Processeur au repos | Fenêtre au repos sur l'accueil, 1 min (T47.8) | proche de zéro | non mesuré | non mesuré |

### T43 — fond (prototype, branche `proto/v1.4`)

`git switch proto/v1.4`, puis `cargo run --release -p disvoice-client --example backdrop -- --track b --theme light --size 1440x900` (`--theme dark`, `--track d` pour le repli). Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T43.1 | Mac : comparer la piste B, en clair puis en sombre, à `Main.dc.html` et `MainSombre.dc.html` ouverts dans un navigateur (taches, grain, panneaux sans flou d'arrière-plan). Dire si le grain et les taches conviennent. | |
| T43.2 | Mac : redimensionner la fenêtre à la souris pendant 10 s. Aucune saccade, aucune couture dans le grain. | |
| T43.3 | Mac avec un écran externe : fenêtre en 2560×1440, puis la glisser d'un écran à l'autre. Le grain garde sa finesse. | |
| T43.4 | Windows 11, échelle 100 %, 125 % et 150 % : même essai que T43.1 et T43.2. Noter une couture, un liseré ou une couleur différente. | |
| T43.5 | Si B ne convient pas sur un système : essayer `--track d` et dire si ce repli suffit. | |

### T44 — langue et réglages d'interface

Rien n'est fait. Tant que T47 n'est pas là, le client reste sombre.

| N° | Essai | Résultat |
| --- | --- | --- |
| T44.1 | Système en français, « Système » choisi : interface en français. Système en anglais : interface en anglais dès le premier écran, bandeau du lancement compris. | |
| T44.2 | Réglages, onglet « Apparence » entre « Raccourcis » et « Identité » : choisir « English » change les textes tout de suite, sans relance ; revenir sur « Système ». | |
| T44.3 | Relancer : thème et langue choisis sont gardés. Abîmer `interface.json` à la main : le client démarre avec « Système », sans bandeau. | |
| T44.4 | « Système » choisi, changer l'apparence de macOS puis de Windows pendant que le client tourne : le client suit (visible à partir de T47). | |
| T44.5 | En anglais : mot de passe refusé, serveur injoignable sur l'accueil (« 1 server unreachable », « 2 servers unreachable »), heure d'un message en 12 h, réglage hors bornes, partage interrompu. Aucun mot français dans ces phrases. | |
| T44.6 | Client en anglais : le MCP et le bot répondent en français, les journaux et le `resume.txt` de l'export restent en français. | |
| T44.7 | Relire toute la traduction anglaise (`crates/client-core/src/i18n/en/`). | |

### T45 — vues traduites

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T45.1 | Passer en « English » et parcourir chaque écran : accueil, canaux, chat, réglages (tous les onglets), identité, administration (les trois onglets). Aucun mot français, aucun texte qui déborde d'un bouton, d'un onglet ou d'un titre en majuscules. | |
| T45.2 | En anglais, ouvrir chaque fenêtre : ajout d'un serveur, lien d'invitation, certificat changé, mot de passe, retrait d'un serveur, fiche d'un utilisateur avec la modération vocale, menu du serveur. | |
| T45.3 | En anglais, partage : choix de la source (sous Windows, « Screen 1 (primary) — 2560 × 1440 »), image en attente, « Open in a window », « Dock back », plein écran (« Esc: exit full screen »). | |
| T45.4 | Changer de langue pendant qu'un partage est regardé dans une fenêtre à part, puis en plein écran : titre et textes suivent tout de suite. | |
| T45.5 | Relire l'anglais des vues : `crates/client-core/src/i18n/en/` — `common.rs`, `identity.rs` (trois paragraphes), `settings.rs` (`SettingsPageLabel`), `audio.rs`, `servers.rs` (`HomeLabel`, `DialogLabel`, et les deux longs textes du certificat et du lien), `chat.rs`, `voice.rs`, `share.rs` (`ViewerLabel`), `admin.rs`. | |

### T46 — icône

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T46.1 | macOS, Dock : `Disvoice.app` lancée depuis le `.dmg` ou `/Applications` montre la tuile claire, les trois barres et le point corail, nette sur un écran Retina. | |
| T46.2 | macOS, Finder : icône en vues icônes, liste et colonnes, et dans le `.dmg` monté. | |
| T46.3 | Windows, explorateur : `disvoice.exe` aux tailles petite, moyenne, grande et très grande. Dire si la marge autour de la tuile la rend trop petite. | |
| T46.4 | Windows, barre des tâches : icône du client lancé, puis épinglé ; Alt+Tab ; barre de titre. | |
| T46.5 | Windows : même icône sur la fenêtre du partage d'écran. | |

### T47 — thème, police, fond

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T47.1 | Thème clair puis sombre : chaque écran lisible (accueil, serveur, chat, réglages et ses onglets, administration, fenêtres bloquantes, sélecteur de partage). | |
| T47.2 | Changer « Thème » dans les réglages : la fenêtre principale, la fenêtre du partage, le plein écran et les infobulles changent tout de suite. | |
| T47.3 | « Système » : changer le thème de macOS puis de Windows pendant que le client est ouvert ; le client suit. | |
| T47.4 | Lancer le client avec un système en clair : pas d'éclair sombre à l'ouverture. | |
| T47.5 | Police Geist partout, y compris en graisses moyenne et demi-grasse ; sous Windows, vérifier ces deux graisses (familles « Geist Medium » et « Geist SemiBold » dans les fichiers) et la police à chasse fixe Consolas. | |
| T47.6 | Fond : taches corail et pervenche, grain léger, comparés à la maquette, en clair et en sombre ; pas de couture entre les tuiles. | |
| T47.7 | Fond : déplacer la fenêtre d'un écran Retina à un écran non Retina ; le grain reste net. | |
| T47.8 | Fond : fenêtre au repos, aucun redessin (processeur du client proche de zéro). | |
| T47.9 | Mesures : relever dans les journaux « taches du fond calculées en N ms », « grain du fond calculé en N ms » et le délai de démarrage ; mémoire du processus. | |
| T47.10 | Survol : suggestion choisie après `@`, « Fermer » du bandeau d'erreur, boutons et liens, lisibles dans les deux thèmes. | |
| T47.11 | Tuiles d'initiales et avatars : même nom, même teinte ; anneau d'accent sur celui qui parle. | |

### T48 — navigation et barre d'appel

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T48.1 | Lancement : accueil avec la barre du haut (logo, point corail, onglets, engrenage), en clair et en sombre. | |
| T48.2 | « Vos serveurs » : la liste s'affiche ; un clic ouvre le serveur, sans barre du haut ; « ← Accueil » ramène à l'accueil. | |
| T48.3 | Serveur hors ligne : il s'ouvre sur son état, avec « ← Accueil ». | |
| T48.4 | Rejoindre un vocal : la barre d'appel apparaît ; elle reste sur l'accueil, « Vos serveurs », un autre serveur et un salon textuel, avec « salon / serveur » ; elle disparaît dans les réglages. | |
| T48.5 | Clic sur « salon / serveur » : retour au salon vocal. | |
| T48.6 | Volume des voix à 50 % puis 0 % : les voix baissent puis se taisent ; valeur gardée après relance. | |
| T48.7 | Micro, casque, « Partager », « Arrêter » et « Quitter » dans la barre ; micro inactif quand un admin l'a coupé. | |
| T48.8 | Fenêtre très étroite en vocal, avec un partage en erreur : « Quitter » reste visible. | |
| T48.9 | La barre d'appel ne cache ni la zone d'écriture ni une fenêtre bloquante. | |
| T48.10 | Client en anglais : nouveaux textes traduits. | |
| T48.11 | Écran sans serveur : phrase et bouton « Ajouter un serveur ». | |

### T49 — accueil

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T49.1 | Quitter le client, le relancer : « Depuis votre dernier passage · aujourd'hui, 21 h 40 » donne l'heure de la fermeture. Premier lancement : pas de phrase. | |
| T49.2 | Accueil ordinaire comparé à `Main` et `MainSombre` : bonjour, cinq chiffres, cartes, « On parle de vous », avec des noms longs. | |
| T49.3 | Accueil calme comparé à `Calme` et `CalmeSombre` : cartes « En direct », avatars, pastilles. | |
| T49.4 | « Rejoindre » sur une carte et « Rejoindre l'appel » sur l'accueil calme : on entre dans le salon ; aucun salon textuel ne perd ses non-lus. | |
| T49.5 | Une mention reçue en direct : entrée avec auteur, heure et texte sur deux lignes ; le clic ouvre le salon et l'entrée disparaît ; les non-lus des autres salons restent. | |
| T49.6 | Plus de trois salons avec mention : « Voir les n autres mentions ». | |
| T49.7 | Passage du calme à l'ordinaire : 11e non-lu ou première mention. | |
| T49.8 | Un serveur hors ligne : absent des chiffres. | |
| T49.9 | Accueil en anglais : phrases, pluriels, heure « 9:40 PM ». | |
| T49.10 | Écran sans serveur : « Bienvenue. » et « Ajouter un serveur ». | |

### T50 — Vos serveurs

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T50.1 | Onglet comparé à `Serveurs` et `ServeursSombre` : sections, cartes, phrase de résumé, fenêtre étroite. | |
| T50.2 | Étoile : le serveur apparaît dans « Favoris » et reste dans son dossier ; gardé après relance. | |
| T50.3 | « Nouveau dossier » : champ en saisie avec le focus ; Entrée valide, Échap abandonne, nom vide ou trop long refusé avec son message. | |
| T50.4 | Menu « … » d'un dossier vide puis plein : il passe au-dessus des cartes et des dossiers suivants ; un clic dans le menu n'ouvre pas la carte dessous ; couleur, renommer, supprimer. | |
| T50.5 | Glisser une carte vers un dossier, vers « Sans dossier », vers la zone qui crée un dossier ; la carte glissée ne s'éclaire pas sur elle-même. | |
| T50.6 | Ordre manuel : déposer une carte sur une autre la place avant ; l'ordre est gardé après relance. | |
| T50.7 | Tris « Activité », « Nom », « Ordre manuel » ; serveur hors ligne en dernier. | |
| T50.8 | Replier un dossier, relancer : il reste replié. | |
| T50.9 | Renommage en cours, changer d'onglet puis revenir : le champ est fermé. | |
| T50.10 | Abîmer `library.json` à la main, relancer : rangement vide, `library.json.bak` présent. | |
| T50.11 | Depuis l'accueil, « Voir tous vos serveurs » ouvre l'onglet ; menu du serveur (« Retirer ») toujours au-dessus des salons. | |

### T51 — dans un serveur

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T51.1 | Serveur en appel comparé à `Appel` et `AppelSombre` : panneau des salons, vue d'appel, colonne des membres, barre d'appel. | |
| T51.2 | Vue d'appel à deux machines : anneau corail sur celui qui parle ; pictogramme et état pour un micro coupé, un casque coupé, « Coupé par un admin », « Partage son écran ». | |
| T51.3 | Cliquer un salon textuel pendant l'appel : son chat s'ouvre, l'appel continue, la barre d'appel nomme le salon ; cliquer le salon vocal ramène la vue d'appel. | |
| T51.4 | Bouton du chat du salon vocal depuis la vue d'appel, puis retour par le salon vocal et par la barre d'appel. | |
| T51.5 | Quitter le vocal depuis la vue d'appel après des messages reçus dans son chat : le chat s'affiche et n'a plus de non-lus. | |
| T51.6 | Être déplacé par un admin pendant la vue d'appel : la vue d'appel montre le nouveau salon. | |
| T51.7 | Colonne des membres : « En ligne · n », « En vocal · {salon} », clic sur un membre pour sa fiche ; elle reste affichée pendant un partage regardé. | |
| T51.8 | Menu du serveur (F65) et fiche utilisateur (modération comprise) depuis la vue d'appel. | |
| T51.9 | Serveur avec catégories, salons hors catégorie et catégorie vide : rien ne manque. | |
| T51.10 | Fenêtre étroite : le centre reste utilisable. | |
| T51.11 | Hors appel, dans un serveur : micro et casque sont en bas du panneau des salons et y basculent ; en appel, ils n'y sont plus (barre d'appel), sur ce serveur comme sur un autre. | |

### T52 — partage dans la vue d'appel

Rien n'est fait.

| N° | Essai | Résultat |
| --- | --- | --- |
| T52.1 | Regarder un partage : l'image est au centre de la vue d'appel, avatars en petit au-dessus, colonne des membres présente ; comparer à la maquette, en clair et en sombre. | |
| T52.2 | Redimensionner la fenêtre, faire défiler les petits avatars : l'image suit sa place, sans traîner ni déborder. | |
| T52.3 | Partage animé regardé pendant une minute : fenêtre fluide, processeur du client comparé à la V1.3 (panneau de droite). | |
| T52.4 | Menu du serveur et infobulles par-dessus l'image, sur macOS et Windows. | |
| T52.5 | Ouvrir une fiche depuis un petit avatar, les réglages, une fenêtre bloquante : la place de l'image est vide, l'image revient à la fermeture. | |
| T52.6 | Ouvrir un chat, aller à l'accueil : le son du partage continue, la barre d'appel dit « Vous regardez le partage de … » ; « Revenir à l'appel » remontre l'image tout de suite. | |
| T52.7 | Vue d'appel → « Ouvrir dans une fenêtre » → plein écran → Échap → « Ramener » ; puis « Ramener » depuis l'accueil et depuis un chat : la vue d'appel revient avec l'image. | |
| T52.8 | Fermer la fenêtre à part par le système : le partage revient dans la vue d'appel. | |
| T52.9 | Celui qui partage arrête ou quitte ; être déplacé par un admin ; quitter le vocal : les avatars reviennent en grand. | |
| T52.10 | Windows : pas de clignotement gênant quand l'image revient. | |
| T52.11 | Fenêtre très basse ou très étroite pendant un partage. | |

### Retours de la séance (09/12/2026)

Écarts relevés par Bastien en lançant le client `0.4.0-beta.1`, comparés aux maquettes de `docs/design/v1.4/`. Corrigés par T54, et R7 par T55 ([HISTORIQUE.md](HISTORIQUE.md)) ; chacun est à revoir à l'écran.

- **R1 — Barre d'appel** : son bas descend sous celui des deux colonnes (salons, membres). Dans la maquette, il est aligné sur elles. Revu après T54 :
- **R2 — Accueil, en haut à droite** : l'engrenage est un petit « ⚙ » en pastille ; la maquette (`Main`) montre un bouton carré de 44 px (coins arrondis, bordure légère, icône dessinée de 18 px), suivi de l'avatar de l'utilisateur avec sa pastille verte. Ajouter l'avatar, sans action pour l'instant (édition du profil plus tard). La cloche des notifications reste absente. Revu après T54 :
- **R3 — Vue d'appel, en haut à droite** : le bouton du chat est trop petit (même défaut que R2) ; ajouter à côté le bouton « Plus d'options » (trois points), sans action pour l'instant. « Inviter dans le serveur » reste absent. Revu après T54 :
- **R4 — « Retirer »** : le lien souligné à côté du nom du serveur n'est pas dans la maquette. Il passe dans le menu ouvert par un clic sur le nom du serveur ; « Retirer ce serveur » de l'écran hors ligne ne change pas. Revu après T54 :
- **R5 — Micro coupé** : l'icône d'un micro coupé par l'utilisateur est grise ; la maquette la veut corail (`#F08A68` en sombre, `#B23A17` en clair), dans la colonne des salons comme sur le gros avatar de la vue d'appel. Même couleur pour le casque coupé. Le rouge d'un micro coupé par un admin ne change pas. Revu après T54 :
- **R6 — Curseurs** : le volume des voix est une rangée de 10 pastilles avec − et + ; la maquette montre une barre continue avec une poignée qu'on fait glisser. Tous les curseurs du client passent à ce modèle. Revu après T54 :
- **R7 — Chat d'un salon vocal** : depuis l'appel, « chat » ouvre le chat du salon et on ne peut plus revenir à l'appel : l'en-tête n'a aucun bouton. Le seul chemin est le texte « Salon vocal / Mon serveur » de la barre d'appel, tronqué et sans rien qui montre qu'on peut cliquer. Ajouter dans l'en-tête de ce chat un bouton « Revenir à l'appel », visible seulement quand on est dans ce salon (même action que le texte de la barre, `Intent::OpenCall`). Corrigé par T55 ([HISTORIQUE.md](HISTORIQUE.md)) : le bouton porte l'icône et le texte, sur fond teinté. Revu après T55 :

À regarder en plus après T54 (non vérifié à l'écran par l'agent) : la barre d'appel à la plus petite taille de fenêtre (860 × 600), dans un serveur, sur l'accueil et sur « Vos serveurs », avec et sans partage en cours ; un glisser de curseur en thème sombre ; les infobulles de l'avatar et de « Plus d'options » ; le curseur de volume dans la fenêtre du partage.

À regarder en plus après T55 (non vérifié à l'écran par l'agent) : le bouton « Revenir à l'appel » en thème sombre ; l'en-tête du chat à 860 points de large (la note « Chat du canal vocal » doit céder avant le nom du salon, le bouton garde sa taille) ; le survol du bouton.

Mis de côté : le nombre total de membres sous le nom du serveur (« 12 en ligne · 41 membres ») demande un changement de protocole ; noté dans [PISTES.md](PISTES.md).

### Choix à valider (V1.4)

Décisions marquées « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md), section « V1.4 — choix du cadrage ». Répondre « gardé » ou « à changer » pour chacune. Rien n'est validé.

- **Cadrage** — Retirés de la maquette : recherche, notifications, « Créer un serveur », « Inviter », « Plus d'options », aperçu du dernier message, nombre total de membres, durée d'un vocal, capacité d'un salon, description d'un salon, latence. Réponse :
- **Cadrage** — Les membres hors ligne ne sont pas affichés (F183) : le protocole ne les donne pas. Réponse :
- **Cadrage** — Panneaux translucides sans flou d'arrière-plan (GPUI n'en a pas). Réponse :
- **Cadrage** — Accueil calme : aucune mention et 10 non-lus au plus. Réponse :
- **Cadrage** — Pseudo du bonjour : celui du premier serveur de la liste. Réponse :
- **Cadrage** — Dernière visite écrite au lancement et à la fermeture. Réponse :
- **Cadrage** — « On parle de vous » : une entrée par salon, texte montré seulement pour une mention reçue depuis le lancement. Réponse :
- **Cadrage** — Cinq chiffres sur l'accueil (mentions personnelles et `@tous` à part). Réponse :
- **Cadrage** — Le panneau des salons garde les catégories du serveur. Réponse :
- **Cadrage** — Barre d'appel visible sur tous les écrans en vocal. Réponse :
- **Cadrage** — Volume de la barre : « volume des voix », 0 à 100 %, multiplié par le volume de chacun. Réponse :
- **Cadrage** — « Thème » et « Langue » dans un onglet « Apparence ». Réponse :
- **Cadrage** — Tri « Activité » : mentions puis non-lus, pas la date du dernier message. Réponse :
- **Cadrage** — Un favori reste aussi dans son dossier ; supprimer un dossier ne demande pas de confirmation. Réponse :
- **Cadrage** — Catalogues en types Rust : une clé manquante empêche de compiler. Réponse :
- **Cadrage** — Journaux et `resume.txt` restent en français. Réponse :
- **T44** — Un message gardé (bandeau, erreurs des panneaux) suit la langue affichée ; les erreurs du formulaire d'ajout d'un serveur et de la lecture des journaux restent dans la langue du moment. Réponse :
- **T44** — La langue du système est lue une fois au lancement : en changer demande de relancer le client. Réponse :
- **T44** — Heures : « 27/11/2026 21:40 » en français, « 11/27/2026 9:40 PM » en anglais, quelle que soit la région. Réponse :
- **T44** — Le détail brut d'une erreur du système, d'un fichier ou d'un codec est repris tel quel dans la phrase traduite. Réponse :
- **T44** — Un `interface.json` illisible donne les valeurs par défaut, sans bandeau. Réponse :
- **T44** — « Français » et « English » s'écrivent dans leur langue. Réponse :
- **T46** — Icône Windows sur la grille macOS (tuile avec marge), liseré léger autour de la tuile. Réponse :
- **T45** — Anglais : « Valider » → « Save », « fiche » → « User profile », « Ramener » → « Dock back », « Mentions @tous » → « @tous mentions », durées en `m`, `h`, `d`. Réponse :
- **T47** — Couleurs ajoutées hors maquette : danger, attente, voile, survol, sélection, texte sur la vidéo. Réponse :
- **T47** — La bascule devient un interrupteur ; onglets d'administration en barre, ceux des réglages en colonne. Réponse :
- **T47** — Page des réglages et fenêtres du partage sur fond uni : le fond à taches n'existe que dans la fenêtre principale. Réponse :
- **T47** — Colonne des canaux à 248 pixels. Réponse :
- **T47** — Initiales sans emoji (tuile vide pour un nom tout en emoji), « ß » devient « S ». Réponse :
- **T47** — Blanc sur l'accent corail gardé malgré un contraste de 3,77. Réponse :
- **T47** — Si le moteur ne démarre pas, le client sort avec le code 1 après avoir écrit l'erreur. Réponse :
- **T47** — Graisse 700 de Geist non embarquée (400, 500 et 600 seulement). Réponse :
- **T47** — Titre en deux tons sur l'écran sans serveur et l'écran hors ligne. Réponse :
- **T48** — Barre d'appel sous la partie principale et non par-dessus ; absente des réglages. Réponse :
- **T48** — Hors vocal, micro et casque ne sont plus sur l'accueil ni sur « Vos serveurs ». Réponse :
- **T48** — « Volume des voix » plutôt que « Volume du salon », par pas de 10 %. Réponse :
- **T48** — « Ajoutez un serveur pour commencer. » remplace la phrase qui parlait de la barre de gauche ; « Quitter » remplace « Raccrocher ». Réponse :
- **T48** — « Réglages » en engrenage avec bulle ; « disvoice » en minuscules dans la barre du haut. Réponse :
- **T49** — Textes de l'accueil repris de la maquette (« Bienvenue. », « messages non lus », « mentions de votre nom », « Tout est lu. »…), à la place de ceux de la V1.3. Réponse :
- **T49** — Nom du jour de 2 à 6 jours, date à partir de 7 jours ; jour compté par rapport au lancement. Réponse :
- **T49** — « Voir les n autres mentions » compte des salons ; texte d'une mention perdu après une reconnexion. Réponse :
- **T49** — « Salons qui parlent » = salons vocaux occupés. Réponse :
- **T49** — Jusqu'à 4 personnes tous les noms, au-delà 3 noms et « et n autres ». Réponse :
- **T49** — Pas de bandeau si la date du dernier passage ne s'écrit pas. Réponse :
- **T50** — Tri en onglets ; « Sans dossier » toujours affiché ; « Favoris » n'est pas une cible de dépôt. Réponse :
- **T50** — Hors ordre manuel, déposer sur une carte range dans sa section sans changer l'ordre. Réponse :
- **T50** — Renommage clos quand on quitte le champ : validé si le nom convient, abandonné sinon. Réponse :
- **T50** — `library.json` illisible : rangement vide, copie `.bak`, pas de bandeau. Réponse :
- **T50** — Deux dossiers peuvent porter le même nom ; couleur d'un nouveau dossier prise à tour de rôle. Réponse :
- **T51** — État sous un avatar, un seul : admin, casque, micro, partage, parle, vous, écoute. Réponse :
- **T51** — Le chat du salon vocal n'est pas marqué lu tant que la vue d'appel le cache. Réponse :
- **T51** — Participants listés sous chaque salon vocal ; pas de nombre sur un salon vocal vide. Réponse :
- **T52** — La place de l'image reste vide sous une fenêtre, les réglages ou une fiche. Réponse :
- **T52** — « Regarder » et « Ramener » ramènent la vue d'appel à l'écran, même depuis l'accueil ou un chat. Réponse :
- **T52** — Hors de la vue d'appel, le partage continue sans image et reste décodé. Réponse :
- **T52** — La colonne des membres reste pendant un partage. Réponse :

## 9. V1.5

Une séance, à faire sur la V1.5 complète (`0.5.0-beta.1`). Rien ici n'est vérifié. Les cases « Revu » sont à Bastien.

### Déroulé conseillé de la séance (T70)

À préparer :

- Serveur local en release (`cargo build --release -p disvoice-server -p disvoice-client-cli`, puis comme au début de ce fichier), client `cargo run --release -p disvoice-client`.
- Deux clients : **alice**, admin (jeton des logs), sur le Mac ; **bob**, membre, sur le PC Windows (il couvre aussi T56.4 et T66.9). Un troisième pseudo (carol) pour T68.6, par `disvoice-cli`.
- Canaux : un canal texte ordinaire, un canal en « depuis l'arrivée » où bob arrive après des messages, un canal réservé aux admins, un salon vocal. La mise en forme se bascule sur le canal ordinaire (T61.5).
- Un fil long d'au moins 300 messages dans le canal ordinaire, envoyé par la ligne de commande (voir T70.2), avec quelques messages mis en forme : spoiler (dont un avec un emoji dedans), code, lien, liste, `@bob` dans du code et hors du code. Il sert aux sauts, aux épinglés, à la recherche (plus de 25 résultats pour un même mot) et à la mesure de mémoire.

Ordre, pour ne monter qu'une fois chaque situation :

1. **Mémoire d'abord**, client neuf : T70.2 (fil de 300 messages, sélecteur d'emojis), avec T56.5 et la fin de T66.9.
2. **Saisie et barre d'outils** (alice seule) : T63.1 à T63.9, T56.3.
3. **Affichage** (alice et bob) : T56.1, T56.2, T61.1 à T61.4, T61.8, puis le réglage du canal T61.5, T63.8, T66.7, T70.3, et le défilement T61.6, T61.7.
4. **Emojis et réactions** : T66.1 (en premier), T66.2 à T66.8, puis Windows : T56.4, T66.9.
5. **Réponses** : T68.1 à T68.8 (avec carol pour T68.6).
6. **Sauts** : T65.1 à T65.8 ; ils se déclenchent depuis les épinglés, les réponses et la recherche, donc à faire avec les étapes 5, 7 et 8.
7. **Épinglés** : T67.1 à T67.8.
8. **Recherche** : T69.1 à T69.9, T70.1.
9. **Coupures de réseau à la fin** : T69.10, T66.8 (« Liste indisponible »), T70.4.
10. **Choix à valider (V1.5)**, en bas de ce paragraphe : cocher ou répondre, en commençant par les choix en gras.

### T56 — texte riche, saisie, emojis (prototype, branche `proto/v1.5`)

`git switch proto/v1.5`, puis `cargo run --release -p disvoice-client --example chat_text -- --theme light --thread list --jump top --italic geist-file --picker category` (`--theme dark` pour le sombre). Rien n'est fait. Ces essais peuvent se faire sur le vrai client une fois la V1.5 terminée : les mêmes points y sont repris, tâche par tâche.

| N° | Essai | Revu |
| --- | --- | --- |
| T56.1 | Mac, thème sombre : les 8 mises en forme se distinguent (gras, italique, barré, code en ligne, bloc de code, citation, liste, spoiler). | |
| T56.2 | Mac : l'italique (fichier `Geist-Italic.ttf`) est bien penché et s'accorde avec le texte droit ; le code est en Geist Mono. | |
| T56.3 | Mac : composition au clavier dans la saisie (accent mort : `´` puis `e`, `^` puis `o`), clic sur une ligne repliée, glisser pour sélectionner, double-clic sur un mot. | |
| T56.4 | Windows : emojis en couleur dans une phrase, italique, police du code. Si les emojis sont en noir et blanc : le repli est la police d'emojis du système en police de repli. | |
| T56.5 | **À trancher** : le sélecteur d'emojis garde environ 70 Ko de mémoire par emoji distinct affiché, jamais rendus (+45 Mo pour la plus grosse catégorie, +134 Mo après avoir fait défiler tous les emojis). Accepter, ou demander une autre façon de les dessiner. | |

### T61 — affichage de la mise en forme

Deux clients (alice admin, bob membre) sur un serveur local, un canal avec des messages mis en forme. Seule une capture en clair a été regardée ; rien d'autre n'est vu à l'écran.

| N° | Essai | Revu |
| --- | --- | --- |
| T61.1 | Un message avec gras, italique, barré, code en ligne, bloc de code, citation, liste et spoiler : tout se distingue, en clair et en sombre (couleurs du lien, du code, du spoiler). | |
| T61.2 | Mise en page du fil : marge à gauche des messages, ligne « Début du canal » centrée, message sur toute la largeur. Un fil court s'affiche en bas de la zone : dire si cela convient. | |
| T61.3 | Cliquer un spoiler masqué : il s'affiche sur un fond léger, l'autre spoiler du message reste masqué. Un lien dans un spoiler masqué ne s'ouvre pas. Changer de canal et revenir : tout est remasqué. | |
| T61.4 | Cliquer un lien : le navigateur s'ouvre sur l'adresse affichée ; le curseur est une main au survol. | |
| T61.5 | Admin : Administration → canal → « Mise en forme : activée ». La désactiver : chez bob, sans recharger, les messages passent en texte brut (signes visibles, liens gardés). La réactiver : la mise en forme revient. | |
| T61.6 | Défilement : lire plus haut dans un fil long, puis faire basculer la mise en forme, modifier le message du haut, révéler un spoiler : le fil ne saute pas. Un message qui arrive quand on est en bas fait suivre le fil ; quand on lit plus haut, non. | |
| T61.7 | « Charger plus ancien » : la lecture reste sur le message qu'on lisait (il remonte seulement de la hauteur de la ligne). | |
| T61.8 | `@bob` dans du code n'est pas mis en évidence ; hors du code, si. | |

### T63 — saisie à plusieurs lignes et barre d'outils

Seule une capture en clair de la barre au-dessus du champ vide a été regardée ; rien d'autre n'est vu à l'écran.

| N° | Essai | Revu |
| --- | --- | --- |
| T63.1 | Écrire une phrase plus large que le champ : elle se replie au mot. Maj+Entrée ajoute une ligne et le champ grandit ; Entrée envoie le message sur plusieurs lignes. | |
| T63.2 | À la 9ᵉ ligne, le champ défile et le curseur reste visible ; la molette fait défiler le champ. | |
| T63.3 | Flèches ↑ / ↓ entre lignes repliées et lignes écrites : la colonne est gardée. Maj+↑ / ↓ sélectionnent. Clic et glisser sur plusieurs lignes. | |
| T63.4 | Coller un texte venu de Windows (fins de ligne `\r\n`) : pas de caractère parasite. Accent mort au milieu d'un texte sur plusieurs lignes : le soulignement provisoire est au bon endroit. | |
| T63.5 | Barre : un bouton sur une sélection, puis un second clic qui l'enlève. Sans sélection, au milieu d'un mot : la paire s'insère, le second clic l'enlève. Gras sur deux lignes de liste : la liste reste une liste. Le focus reste dans le champ. | |
| T63.6 | ⌘B / ⌘I (Ctrl sous Windows) dans la zone d'écriture ; sans effet dans les autres champs. | |
| T63.7 | `@` au début de la 2ᵉ ligne ouvre la liste des pseudos ; ↑ / ↓ la parcourent, Entrée complète. | |
| T63.8 | Canal sans mise en forme : pas de barre, ⌘B sans effet. Modification d'un message : la barre marche. | |
| T63.9 | Thème sombre : barre, sélection, curseur. Dessin des sept icônes (comparer à Lucide) ; `eye-off` pour le spoiler : dire si cela convient. | |

### T65 — saut à un message et retour aux derniers messages

Rien n'a été vu à l'écran. Les sauts se déclenchent depuis les épinglés, les réponses et la recherche (T67 à T69) : faire ces essais avec eux.

| N° | Essai | Revu |
| --- | --- | --- |
| T65.1 | Remonter dans un fil long : le bouton « Revenir aux derniers messages » apparaît (place, ombre, contraste en clair et en sombre). Cliquer : le fil redescend, le bouton disparaît. | |
| T65.2 | Sauter à un ancien message : il s'affiche en haut de la zone, sur un fond de couleur, en clair et en sombre, y compris s'il me mentionne. Le fond reste quand on défile, part au saut suivant ou au retour. | |
| T65.3 | Sauter à l'un des tout derniers messages : le fil reste en bas, le bouton n'apparaît pas, les messages sont marqués lus. | |
| T65.4 | Fil détaché, un autre client écrit : le fil ne bouge pas, le canal garde son compteur de non-lus. | |
| T65.5 | « Charger les messages suivants » : la vue s'ouvre sur le premier message ajouté, rien n'est marqué lu. Avec une dernière page courte, le fil est en bas et tout est lu. | |
| T65.6 | Fil remonté, puis changer de canal et revenir : le canal se rouvre en bas, sans fond de couleur. Même essai avec le chat d'un salon vocal caché par la vue d'appel. | |
| T65.7 | Aux derniers messages, en bas : un message qui arrive fait suivre le fil ; fil remonté, non. Après un défilement à la molette, le bouton et le marquage lu suivent sans retard visible. | |
| T65.8 | Sauter à un message supprimé entre-temps : le fil reste où il est, « Ce message n'est plus disponible. » s'affiche. | |

### T67 — épinglés et colonne de droite

Rien n'a été vu à l'écran. Deux clients : alice (admin) et bob (membre).

| N° | Essai | Revu |
| --- | --- | --- |
| T67.1 | Alice survole un message : « Épingler » est proposé ; bob ne l'a pas. Après l'épinglage, la marque « Épinglé » apparaît à côté de la date chez les deux, et la ligne « Un message a été épinglé. » sous le dernier message. Elle ne compte pas comme non-lu et disparaît au changement de canal. | |
| T67.2 | Bouton de l'en-tête (dessin de l'épingle à comparer à Lucide, infobulle, teinte quand la liste est ouverte) : la colonne de droite passe des membres aux épinglés, et revient aux membres par le bouton et par un changement de canal. | |
| T67.3 | Liste : auteur, date, extrait sur une ligne, spoiler masqué ; « Aucun message épinglé. » pour un canal sans épinglé ; survol ; thème sombre. | |
| T67.4 | Cliquer un épinglé ancien : le fil saute au message, mis en évidence (essais T65.2 à T65.6). | |
| T67.5 | Modifier puis supprimer un message épinglé : la liste suit sans la rouvrir. Alice désépingle : la marque et la ligne de la liste disparaissent chez bob. | |
| T67.6 | Canal « depuis l'arrivée » : bob ne voit dans la liste que les épinglés postérieurs à son arrivée. | |
| T67.7 | 51ᵉ épinglé : « Ce canal a déjà 50 messages épinglés. ». Avec beaucoup de longs messages épinglés, le lien en bas de la liste charge la suite. | |
| T67.8 | Fil remonté par un saut, alice épingle un message : pas de ligne « Un message a été épinglé. » chez bob (écart à F219) : dire si cela convient. | |

### T66 — emojis et réactions

Rien n'a été vu à l'écran. Deux clients : alice (admin) et bob (membre).

| N° | Essai | Revu |
| --- | --- | --- |
| T66.1 | **À vérifier en premier.** Survoler une pastille : l'infobulle « qui a réagi » s'ouvre. Monter le curseur sur l'infobulle : elle reste ouverte, sans clignoter ; alice peut cliquer « Retirer », bob ne l'a pas. Elle se ferme quand on la quitte. | |
| T66.2 | Pastilles sous un message, la mienne mise en avant, en clair et en sombre. Cliquer une pastille ajoute ou retire ma réaction ; la nouvelle va à la fin. | |
| T66.3 | Sélecteur : onglets des catégories, grille qui défile, recherche (« heart », « broken heart »), « Aucun emoji trouvé », fermeture par un clic dehors et par Échap. Il s'ouvre au-dessus de la zone d'écriture même depuis « Réagir » : dire si cela convient. | |
| T66.4 | Focus de la recherche : après un clic sur une marge du sélecteur, la frappe va encore dans la recherche ; de même quand on le rouvre par « Réagir » sur un autre message. | |
| T66.5 | Message à 5 emojis : le sélecteur affiche le texte de la limite, onglets inactifs ; cliquer une pastille existante marche toujours. Un sixième emoji envoyé d'ailleurs est refusé avec le même texte. | |
| T66.6 | Complétion : `:sm` ouvre la liste, flèches, Entrée ou Tab insèrent l'emoji (pas son nom), Échap ferme. Rien après « 10:10 » ni dans du code. `@` propose encore les pseudos. | |
| T66.7 | Bouton emoji dans un canal avec puis sans mise en forme. La barre d'outils et la saisie à plusieurs lignes (essais T63) marchent encore. | |
| T66.8 | Infobulle à 3 personnes, puis à plus de 50 (« et N autres »). Couper le réseau pendant le survol : « Liste indisponible ». | |
| T66.9 | Rendu des drapeaux et des teintes de peau, sous macOS et sous Windows. Mémoire du client avec le sélecteur ouvert sur la plus grosse catégorie (critère de T56 non tenu : dire si le repli convient). | |

### T68 — réponses

Rien n'a été vu à l'écran. Deux clients : alice et bob.

| N° | Essai | Revu |
| --- | --- | --- |
| T68.1 | « Répondre » au survol d'un message, entre Réagir et Modifier. La bande « Réponse à {pseudo} » s'affiche au-dessus de la saisie ; « Annuler » et Échap la retirent ; changer de canal la retire, le brouillon reste. | |
| T68.2 | Bob répond à un message d'alice : la ligne citée (auteur, extrait sur une ligne, spoiler masqué) est au-dessus de la réponse. Cliquer la ligne saute au message cité, mis en évidence, même s'il n'est pas chargé. | |
| T68.3 | Alice modifie puis supprime le message cité : la ligne suit, puis devient « Message supprimé », sans main au survol ni clic. | |
| T68.4 | Chez alice : la réponse de bob est surlignée, le son joue une fois, le canal a sa pastille, l'accueil la compte (chiffre, cartes, « On parle de vous » avec l'extrait, tri « Activité ») et n'est pas « calme ». | |
| T68.5 | Paramètres → Apparence : décocher « Me prévenir quand on répond à mes messages » : surlignage et pastilles disparaissent tout de suite. Une réponse qui mentionne aussi alice reste une mention. Recocher : ils reviennent. | |
| T68.6 | Alice répond à son propre message, bob répond à un message de carol : rien pour alice. | |
| T68.7 | Bob écrit une réponse ; alice supprime le message visé avant l'envoi : la bande disparaît. Suppression juste pendant l'envoi : le texte revient, avec l'avis « Réponse non envoyée… ». | |
| T68.8 | Échap, avec une bande posée : il ferme d'abord la liste des pseudos ou des emojis, puis la modification en cours, puis la bande. | |

### T69 — recherche

Rien n'a été vu à l'écran.

| N° | Essai | Revu |
| --- | --- | --- |
| T69.1 | Barre dans l'en-tête du chat : largeur, comportement avec un nom de canal long et une fenêtre étroite, invite « Rechercher », pastilles « Ce canal » / « Tout le serveur ». | |
| T69.2 | Taper un mot, Entrée : la colonne de droite montre les résultats (auteur, date, canal, extrait), les mots trouvés en évidence, lisibles en clair et en sombre. Sans accents ni majuscules, le début d'un mot suffit. | |
| T69.3 | Un seul caractère : « Tapez au moins deux caractères. ». Mot introuvable : « Aucun résultat. ». | |
| T69.4 | Plus de 25 résultats : « Voir plus de résultats » charge la suite, sans doublon. | |
| T69.5 | Cliquer un résultat d'un autre canal : le fil y saute, message mis en évidence, les résultats restent affichés. | |
| T69.6 | Mot caché dans un spoiler : le résultat sort, l'extrait ne révèle pas le spoiler. | |
| T69.7 | Résultats affichés, un autre client modifie un message trouvé (il reste s'il correspond encore, sort sinon), puis en supprime un (il sort). | |
| T69.8 | « Fermer » et Échap rendent la colonne aux membres, vident la barre et rendent le focus à la zone d'écriture. Passer des épinglés aux résultats et retour. Changer de serveur ferme les résultats. | |
| T69.9 | Membre dans un canal « depuis l'arrivée » : aucun résultat d'avant son arrivée. Canal réservé : absent de « Tout le serveur ». | |
| T69.10 | Couper puis rétablir le réseau, résultats affichés : la recherche est relancée et ses résultats reviennent (pas de « Recherche impossible »). Même essai avec la liste des épinglés ouverte. | |

### T70 — recette

Points relevés par la relecture de T70 ; rien n'est vu à l'écran. L'écart à F193 (spoiler des extraits) est corrigé par T70 ; T70.3 et T70.4 sont des écarts mineurs laissés à trancher.

| N° | Essai | Revu |
| --- | --- | --- |
| T70.1 | Vérifier à l'écran qu'un spoiler d'extrait est masqué comme dans le fil (F193, corrigé par T70). Un message `@alice voici ||secret 😀||` : le citer (réponse), l'épingler, le trouver par la recherche (« voici », puis « secret ») et le voir dans « On parle de vous ». Dans ces quatre extraits, le spoiler a le même aspect que dans le fil : ni le texte ni l'emoji ne se voient, ni à la sélection ni à la copie ; « secret » n'est pas mis en évidence. | |
| T70.2 | Mémoire du client avec un fil de 300 messages et le sélecteur d'emojis ouvert : mesure ci-dessous. | |
| T70.3 | Canal sans mise en forme : taper `` `:sm `` (après un accent grave). La liste des emojis s'ouvre, alors qu'avec la mise en forme elle ne s'ouvre pas dans du code ; une mention `` `@bob` ``, elle, ne compte jamais (F198). Dire si cela convient. | |
| T70.4 | Hors ligne, le bouton emoji de la zone d'écriture disparaît, comme la barre d'outils (T63). Dire si cela convient. | |

### Mesure de la mémoire du client (T70.2)

Non mesurée par T70 : le client n'a pas été lancé pendant que Bastien travaillait sur la machine. À faire par Bastien, sur le Mac, puis sur le PC Windows si possible.

1. Serveur local lancé, client fermé. Remplir le canal ordinaire (identifiant donné par `./target/release/disvoice-cli channels 127.0.0.1 --nickname carol list`) :
   `for i in $(seq 1 300); do ./target/release/disvoice-cli chat 127.0.0.1 --nickname carol send <canal> "Message $i : du texte pour remplir une ligne entière du fil, avec **un peu** de mise en forme."; done`
2. `cargo run --release -p disvoice-client`, se connecter, ouvrir un autre canal (court). Attendre 1 min. Relever la mémoire du processus `disvoice` : Moniteur d'activité, colonne « Mémoire » (Gestionnaire des tâches sous Windows). Valeur **A**.
3. Ouvrir le canal de 300 messages, remonter jusqu'au « Début du canal » (« Charger plus ancien » autant qu'il faut), redescendre. Attendre 30 s. Valeur **B**.
4. Ouvrir le sélecteur d'emojis par le bouton de la zone d'écriture, onglet de la plus grosse catégorie, faire défiler la grille jusqu'en bas. Attendre 30 s. Valeur **C**.
5. Fermer le sélecteur, attendre 30 s. Valeur **D** (la mémoire du sélecteur n'est pas rendue, voir T56.5).

Critères : fil, **B − A < 30 Mo** (T56) ; sélecteur, **C − B < 20 Mo** (T56, déjà non tenu au prototype : +45 Mo pour la plus grosse catégorie) ; client entier, **C < 150 Mo** (V1.4). Noter A, B, C, D ici :

| Mesure | Mac | Windows |
| --- | --- | --- |
| A — client connecté, canal court | | |
| B — fil de 300 messages lu en entier | | |
| C — sélecteur, plus grosse catégorie défilée | | |
| D — sélecteur refermé | | |

### Choix à valider (V1.5)

Tous les choix marqués « à valider par Bastien » dans [DECISIONS.md](DECISIONS.md) (« V1.5 — choix du cadrage », T57, T56, « V1.5 — en cours de route » de T58 à T69), une ligne chacun. Le détail est dans DECISIONS.md. Cocher, ou écrire la réponse dans la case.

Les plus lourds d'abord :

| N° | Choix | Revu |
| --- | --- | --- |
| V1 | **Mémoire du sélecteur d'emojis** (T56, T66) : critère de T56 non tenu (+45 Mo pour la plus grosse catégorie, +134 Mo après avoir tout vu, jamais rendus). Accepter, ou une autre façon de dessiner les emojis. | |
| V2 | **Invité d'un canal réservé** (T62) : `not_found` et non `forbidden` pour réagir, épingler, lister qui a réagi sur un message de ce chat. | |
| V3 | **Pas de ligne « Un message a été épinglé. » dans un fil détaché** (T67) : écart à F219. | |
| V4 | **Une seule recherche en route à la fois**, tous serveurs confondus (T69), faute d'identifiant de demande dans `search_results`. | |
| V5 | **Noms des emojis en anglais** (noms courts de GitHub), dans les deux langues (cadrage, T66). | |
| V6 | **Icônes écrites de mémoire d'après Lucide**, non comparées au dépôt officiel : les sept de la barre d'outils (T63) et `pin.svg` (T67). | |
| V7 | **Polices Geist téléchargées** (`vercel/geist-font` v1.9.2, OFL) : `Geist-Italic.ttf` et `GeistMono-Regular.ttf` embarquées (T56). | |

Mise en forme :

| N° | Choix | Revu |
| --- | --- | --- |
| M1 | Signes de Discord, pas de `_italique_` ni d'échappement, pas de blocs emboîtés ; `2 * 3 * 4` ne met rien en forme (cadrage). | |
| M2 | `2*3*4` met le 3 en italique ; la paire intérieure gagne ; spoiler dans un spoiler fondu (T58). | |
| M3 | Blocs reconnus strictement en début de ligne ; ` ``` ` suivi d'au plus un mot ; lignes vides du bord retirées (T58). | |
| M4 | Mot de langage d'un bloc de code caché, sans couleur (cadrage). | |
| M5 | Liens et mentions inactifs dans le code (cadrage). | |
| M6 | Mentions dans le code inactives même dans un canal sans mise en forme (cadrage). | |
| M7 | Spoiler révélé jusqu'au changement de canal ou à la modification ; jamais dans un extrait (cadrage) ; gardé par un passage à l'accueil (T61). | |
| M8 | Spoiler masqué : texte remplacé par des `x` de la couleur du fond, le texte bouge un peu à la révélation (T61). | |
| M9 | Extrait : début du texte, sans signes, numéros de liste gardés, code en texte, rien de cliquable (cadrage, T58). | |
| M10 | Option par canal valable aussi pour le chat vocal, et dans le fichier (`formatting`) (cadrage). | |
| M11 | Canal sans mise en forme : extraits en texte brut, spoilers visibles, raccourcis sans effet (cadrage). | |
| M12 | Fil court affiché en bas de la zone (T61). | |
| M13 | Couleurs ajoutées au thème (lien, code, spoiler, `target`, mise en évidence de la recherche) absentes de la maquette (T61, T65, T69). | |
| M14 | Bloc de code : une ligne longue passe à la ligne (T61). Texte anglais « Formatting: on / off » (T61). | |
| M15 | Limites de T61 : `**@bob**` mis en évidence sans être compté ; appui sur un lien relâché ailleurs reste armé (GPUI) ; « Charger plus ancien » remonte de la hauteur de sa ligne. | |
| M16 | Extraits (ligne citée, épinglés, résultats, « On parle de vous ») : spoiler masqué par des `x` comme dans le fil, longueur des mots visible (T70, correction de F193 ; essai T70.1). | |

Saisie et barre d'outils :

| N° | Choix | Revu |
| --- | --- | --- |
| S1 | Saisie jusqu'à 8 lignes, collage nettoyé (`\r`, caractères de contrôle) ; message modifié contenant `\r` nettoyé aussi (cadrage, T63). | |
| S2 | « Code » donne un bloc sur plusieurs lignes ; « Liste » à puces seulement ; chaque ligne entourée à part ; un bouton qui dépasserait 2 000 caractères ne fait rien (cadrage, T63). | |
| S3 | « Déjà mis en forme » lu par l'analyseur ; paire vide enlevée au second clic ; signes fondus dans la nouvelle paire (T63). | |
| S4 | Bloc de code au milieu d'une ligne mis sur ses propres lignes ; sélection gardée sans les signes après un bouton (T63). | |
| S5 | Barre cachée hors ligne ; un clic ne prend pas le focus ; infobulles sans le raccourci (T63). | |
| S6 | Raccourcis et Maj+Entrée seulement dans la zone d'écriture ; Début et Fin sur la ligne écrite (T63). | |
| S7 | Limites de T63 : accent grave seul dans du code, sortir du gras un mot entouré de blancs, Code sur un bloc déjà écrit : le bouton ne change rien. | |

Liens :

| N° | Choix | Revu |
| --- | --- | --- |
| L1 | `http://` et `https://` seulement, ponctuation finale et signes collés retirés, pas de confirmation avant d'ouvrir (cadrage). | |
| L2 | Limites : `<https://ex.fr>` garde le `>` ; `https://a.fr,https://b.fr` fait un seul lien (T58). | |

Emojis et réactions :

| N° | Choix | Revu |
| --- | --- | --- |
| E1 | Complétion après deux caractères, hors du code ; `:smile:` tapé en entier reste du texte (cadrage, T66). | |
| E2 | Recherche par début de nom ou de mot ; 53 emojis sans nom court introuvables ; 40 caractères, 80 résultats (T66). | |
| E3 | Teinte de base seulement dans le sélecteur ; deux teintes font deux pastilles (cadrage, T66). | |
| E4 | Nouvelle pastille à la fin, la mienne mise en avant, action d'admin « Retirer » ; ordre au rechargement par la plus ancienne réaction présente (cadrage, T62). | |
| E5 | Sélecteur fermé par Échap, clic dehors, après un choix ; ouvert au-dessus de la zone d'écriture même depuis « Réagir » (cadrage, T66). | |
| E6 | Qui a réagi : 50 pseudos puis « et {n} autres », demandés au serveur au survol (cadrage, T66). | |
| E7 | À 5 emojis : texte de la limite à la place de la grille ; un emoji déjà porté peut encore partir (cadrage, T66). | |
| E8 | « Retirer » enlève l'emoji entier pour tous, pas la réaction d'une personne (cadrage). | |
| E9 | Pas d'état optimiste : une pastille ne change qu'à la diffusion du serveur (T66). | |
| E10 | Emoji qui ferait dépasser 2 000 caractères non inséré ; insertion au curseur sans remplacer la sélection (T66). | |
| E11 | Réaction sans effet (déjà mise, absente) acquittée sans diffusion ; épingle déjà là acceptée même à 50 (T62). | |
| E12 | Réactions d'un utilisateur qui ne lit plus le canal gardées ; `pins` ne garde ni l'admin ni la date (T62). | |
| E13 | Ordre des vérifications : lire le message avant le rôle (`not_found` puis `forbidden`) (T62). | |
| E14 | Textes absents de la spec : « Réagir », « Retirer », « Emoji », « Rechercher un emoji », « Aucun emoji trouvé », « Liste indisponible », « Réaction refusée : {raison} », catégories (T66). | |
| E15 | Infobulle : une demande à l'ouverture, une de plus si l'emoji change ; réaction hors de la fenêtre chargée ignorée (T66). | |
| E16 | **Écart nouveau (T70)** : dans un canal sans mise en forme, la complétion `:nom` s'ouvre entre accents graves, alors qu'une mention n'y compte jamais (essai T70.3). | |
| E17 | **Écart nouveau (T70)** : le bouton emoji de la zone d'écriture est caché hors ligne, comme la barre d'outils (essai T70.4). | |

Réponses :

| N° | Choix | Revu |
| --- | --- | --- |
| R1 | Message cité illisible (arrivée postérieure) : « Message supprimé » (cadrage). | |
| R2 | Cible supprimée pendant la saisie : la bande part, le brouillon reste ; bande perdue au changement de canal, accueil compris (cadrage, T68). | |
| R3 | Réponse à un message supprimé : ne prévient plus (cadrage, T60). | |
| R4 | Réponses comptées avec les mentions dans les cartes, les tris et l'accueil calme (cadrage). | |
| R5 | Case « Me prévenir… » dans « Apparence » ; clé `reply_notice` ; le serveur compte toujours (cadrage, T68). | |
| R6 | Réponse et mention : comptée une fois, comme mention ; `@tous` avant réponse (cadrage, T60). | |
| R7 | Une réaction n'est ni un non-lu ni une mention (cadrage). | |
| R8 | Envoi refusé : `not_found` rend le texte sans la bande, avec l'avis ; autre erreur, avec la bande (T68). | |
| R9 | Échap : liste, sélecteur, modification, puis bande (T68). | |
| R10 | Ordre des actions : Réagir, Répondre, Modifier, Épingler, Supprimer ; ligne citée atténuée au-dessus de l'en-tête (T68). | |
| R11 | `reply_to` sans clé étrangère : l'identifiant du message cité supprimé est gardé (T60). | |
| R12 | Limites de T68 : réponses comptées à la connexion non décomptées après suppression du message cité ; canal supprimé pendant l'envoi dit « supprimé » ; bande perdue après un échec si le message visé n'est plus chargé. | |

Épinglés :

| N° | Choix | Revu |
| --- | --- | --- |
| P1 | Ligne « Un message a été épinglé. » sans le nom de l'admin, non gardée dans l'historique, rien à la désépingle (cadrage). | |
| P2 | Liste par date du message, le plus récent en premier (cadrage). | |
| P3 | Les 50 comptent aussi les épinglés qu'un lecteur ne voit pas (cadrage). | |
| P4 | Liste fermée au changement de canal et à la vue d'appel ; « Désépingler » seulement dans le fil (T67). | |
| P5 | Première page refusée : texte sans bouton « Réessayer » ; une redemande à la fois ; file de demandes par connexion (T67). | |
| P6 | Textes absents de la spec : « Messages épinglés », « Épinglé », « Épinglage impossible : {raison} », « Désépinglage impossible : {raison} » (T67). | |
| P7 | Pages d'épinglés : 50 au plus, puis coupe en octets qui garde les plus récents (T62). | |
| P8 | Pages `pins` sans identifiant de demande : une page mal rattachée peut s'afficher un instant ; lignes d'épinglage retirées dès l'envoi d'un saut, même refusé (T67). | |
| P9 | Textes du cadrage : « Aucun message épinglé. », « Aucun résultat. », « Revenir aux derniers messages », « Tapez au moins deux caractères. ». | |

Recherche :

| N° | Choix | Revu |
| --- | --- | --- |
| C1 | Barre dans l'en-tête du chat, résultats à la place des membres, « Ce canal » par défaut ; résultats gardés au changement de canal (cadrage, T69). | |
| C2 | « Tout le serveur » = le serveur ouvert seulement (cadrage). | |
| C3 | Correspondance par début de mot, tous les mots, mots d'un caractère ignorés, 100 caractères (cadrage). | |
| C4 | Pliage : minuscules, accents retirés, table à la main (œ, æ, ß…), pas de NFKD ; « ２０２６ » non plié, signes voyelles indiens retirés (T57, T58). | |
| C5 | 25 résultats du plus récent au plus ancien, pas de tri par pertinence (cadrage). | |
| C6 | Extrait décalé avant le premier mot trouvé, mot affiché entier en évidence ; rien en évidence dans un spoiler (cadrage, T58). | |
| C7 | Résultat devenu illisible : « Ce message n'est plus disponible. » et retiré ; modifié : suit ou disparaît (cadrage). | |
| C8 | Droits avant « aucun mot utilisable » ; `before` simple borne ; résultat refusé par la règle écarté avec un `warn` ; coupe en octets (T64). | |
| C9 | Migration `0008` : démarrage retardé de quelques secondes par million de messages, une fois (T64 ; 6,4 s mesuré par T70). | |
| C10 | Barre vide : rien ; un caractère : « Tapez au moins deux caractères. », rien n'est envoyé (T69). | |
| C11 | Résultats fermés au changement de serveur ; fermeture qui vide la barre ; relance depuis la première page à la reconnexion ou au changement de droits (T69). | |
| C12 | Nouveaux messages hors des résultats affichés ; saut refusé dit « Ce message n'est plus disponible. » (T69). | |
| C13 | Barre de 360 px au plus ; textes « Rechercher », « Résultats », « Recherche… », « Recherche impossible : {raison} » (T69). | |
| C14 | Limite : un mot fréquent dans des canaux illisibles répond plus lentement (≈ 23 ms au lieu de 2 à 3 ms) (T57, T64). | |
| C15 | Seule une vraie perte de connexion oublie les demandes en route ; hors ligne, « Réessayer » ne fait rien jusqu'à la reconnexion (T69). | |

Saut à un message :

| N° | Choix | Revu |
| --- | --- | --- |
| J1 | Mise en évidence jusqu'au saut suivant ou au retour, sans animation ; un message qui arrive fil remonté reste non lu (cadrage, T65). | |
| J2 | « Charger les messages suivants » ; « Revenir aux derniers messages » redemande la page si détaché (T65). | |
| J3 | Canal quitté détaché rouvert en bas ; envoyer ramène en bas ; `view_refreshed` aussi (T65). | |
| J4 | Saut hors ligne ignoré sans message ; saut refusé vers un autre canal : on reste, avec l'avis (T65). | |
| J5 | Message reçu pendant qu'une page rejoint la fin : un clic de plus sur « Charger les messages suivants » (T65). | |
| J6 | Place du fil tenue par le modèle seul ; mention reçue fil détaché gardée pour « On parle de vous » (T65). | |

Protocole et serveur :

| N° | Choix | Revu |
| --- | --- | --- |
| X1 | Droit de régler la mise en forme : celui de gérer les canaux ; fichier miroir qui n'écrit `formatting` qu'au changement (T59). | |
| X2 | Page `around` coupée côté le plus long d'abord ; `older` et `newer` (T59). | |
| X3 | `SearchQuery` : blancs acceptés au bord, pas une requête de blancs seuls (T59). | |
| X4 | Poids : `emojis` +649 Kio, `unicode-normalization` +134 Kio dans le serveur (T59, T60). | |

