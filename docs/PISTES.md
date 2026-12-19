# Disvoice — Pistes pour les prochaines versions

Note de travail (05/12/2026), à reprendre avant d'écrire la spec de chaque version. La liste des fonctionnalités et leur version cible est dans [FEUILLE-DE-ROUTE.md](FEUILLE-DE-ROUTE.md).

Validé par Bastien le 05/12/2026 : mise à jour par le client, messages privés, notifications système, recherche, canal AFK, avatars, rôles personnalisés, journal des admins, transport de fichiers (un port TCP de plus est acceptable), choix de laisser l'appli tourner en arrière-plan à la fermeture.

Quatre chantiers demandés : bot musique, identité visuelle, chat enrichi, stockage côté admin. Puis des idées pour se rapprocher d'un produit fini.

## 1. Bot musique

### Comment font les autres

- **TeamSpeak** (TS3AudioBot, SinusBot) : un programme à part, qui se connecte comme un vrai client avec sa propre identité, et qu'on pilote par le chat (`!play <lien>`). Pour YouTube et le reste, ils appellent `yt-dlp` puis `ffmpeg`.
- **Discord** (bots autohébergés) : même principe, avec souvent un serveur audio à part (Lavalink) qui fait la résolution des liens et l'encodage Opus.
- **YouTube** est la source la plus utilisée et la plus fragile : il faut mettre `yt-dlp` à jour en permanence, et YouTube bloque les IP de serveurs (erreur 429, « bot détecté », jetons PO à fournir). Les gros bots publics (Groovy, Rythm) ont fermé en 2021 après une mise en demeure de Google.
- **Spotify** : aucune API officielle ne donne le son à un bot. Les bots « Spotify » lisent seulement le titre du morceau, puis le cherchent et le jouent depuis YouTube. L'autre voie, `librespot` (client Spotify non officiel, en Rust), exige un compte Premium, et ses auteurs disent eux-mêmes que l'usage est probablement interdit par Spotify.

### Ce qui colle à Disvoice

Le même modèle que `disvoice-bot` (F91) : un binaire `disvoice-music`, processus séparé, sa propre identité, qui rejoint un canal vocal et y envoie de l'Opus comme un utilisateur. Le serveur ne change presque pas et ne contacte toujours rien d'extérieur.

Chaîne : source → décodage → 48 kHz → Opus 20 ms → envoi existant de `client-core` (feature `audio` sans cpal, encodeur seulement).

Sources possibles, de la plus sûre à la plus risquée :

| Source                                                          | Légalité                            | Stabilité                        | Coût                                                      |
| --------------------------------------------------------------- | ----------------------------------- | -------------------------------- | --------------------------------------------------------- |
| Dossier de fichiers (mp3, flac, ogg)                            | Sans souci                          | Totale                           | Faible : décodage `symphonia`, pur Rust                   |
| Serveur musical autohébergé (Navidrome, Jellyfin, API Subsonic) | Sans souci                          | Totale                           | Faible : une API HTTP simple, dans l'esprit autohébergé   |
| Webradios (flux Icecast / HTTP)                                 | Selon la radio                      | Bonne                            | Très faible                                               |
| YouTube, SoundCloud… via `yt-dlp`                               | Contraire aux conditions de YouTube | Casse souvent                    | Moyen : Python + ffmpeg dans l'image du bot, mises à jour |
| Liens Spotify → recherche sur YouTube                           | Idem YouTube                        | Idem                             | Moyen                                                     |
| Spotify direct (`librespot`)                                    | Probablement interdit               | Risque de bannissement du compte | Moyen                                                     |

Décision (Bastien, 05/12/2026) : une seule source, YouTube via `yt-dlp`, seule à jouer n'importe quel morceau à la demande (`!play <titre ou lien>`). Le bot met `yt-dlp` à jour seul, au démarrage et chaque jour. Pas de fichiers, de Subsonic, de webradios ni de Spotify.

Vidéo YouTube en commun (même bot, même version) : `!watch <lien>` ; le bot décode la vidéo, la réencode en H.264 (720p) et la diffuse comme un partage d'écran. Tout le monde la regarde avec le lecteur de partage existant, déjà synchronisé ; aucun client n'a besoin de `yt-dlp` ni d'un navigateur. Coût : un cœur de processeur environ chez celui qui fait tourner le bot.

Points à trancher :

- Commandes par le chat (`!play`, `!skip`, `!queue`, `!volume`) ou panneau dans le client (lecture en cours, file d'attente) ? Le chat d'abord, le panneau ensuite.
- Qui pilote : tout le monde, ou un rôle « DJ » ?
- Un bot par canal ou un seul bot qui se déplace ?
- Le volume par utilisateur (F24) existe déjà : chacun peut baisser le bot.

## 2. Identité visuelle

Travail de Bastien après la V1.3. Côté code : regrouper couleurs, polices, rayons et espacements dans un seul module de thème du client, s'il ne l'est pas déjà, pour que le changement d'identité ne touche qu'un endroit. Icône d'application et sons à revoir dans la foulée.

## 3. Chat enrichi

Aujourd'hui : texte brut, 2 000 caractères, aucun fichier. La V1.4 ouvrirait Markdown, emojis et partage de fichiers, aujourd'hui hors périmètre.

**Mise en forme**

- Sous-ensemble Markdown à la Discord : gras, italique, barré, souligné, code en ligne, blocs de code avec langage, citations, listes, liens cliquables, spoilers.
- Le serveur stocke le texte brut ; le client l'analyse (`pulldown-cmark`) et le dessine en GPUI. Rien de nouveau à valider côté serveur hormis la longueur.
- Coloration des blocs de code : `syntect` (plus lourd) ou une coloration simple par mots-clés. À mesurer contre la cible mémoire du client.
- Barre d'outils légère ou raccourcis (Ctrl+B, Ctrl+I) dans la saisie.

**Images et pièces jointes**

- Glisser-déposer, coller depuis le presse-papiers, bouton « Joindre ».
- Images affichées dans le fil, clic pour agrandir ; autres fichiers en carte téléchargeable.
- Transport : il n'y a qu'un port TCP (WebSocket). Deux options : envoi par morceaux dans le WebSocket, ou petit point HTTP sur le même port (envoi et téléchargement par jeton de session). À trancher.
- Stockage : fichiers sur disque dans le volume Docker, métadonnées dans SQLite. Taille maximale par fichier réglable (ex. 25 Mo), quota total.
- Le client réduit l'image, fabrique la miniature et retire les métadonnées EXIF (position GPS) avant l'envoi : le serveur reste léger, sans bibliothèque d'images. Le serveur vérifie quand même taille, type et droits.

**Autour**

- Réactions emoji, réponse à un message (citation cliquable), messages épinglés.
- Pas d'aperçu automatique des liens : le serveur ne contacte rien, et un aperçu côté client révèle l'IP au site.

## 4. Stockage et nettoyage (admin)

Un onglet « Stockage » dans le menu admin :

- **Voir** : taille de la base, des pièces jointes, place libre sur le disque ; par canal, nombre de messages, de fichiers et leur poids ; les plus gros fichiers.
- **Nettoyer** : supprimer les pièces jointes d'un canal, ou plus vieilles que N jours ; vider un canal (messages) ; supprimer un fichier. Chaque suppression affiche d'abord ce qui va partir (« 312 fichiers, 1,4 Go »), comme l'outil « plan » du MCP (F88), et demande une confirmation.
- **Automatique** : rétention par canal (pièces jointes gardées 30 jours, par exemple), quota total et par utilisateur, alerte dans le canal admin au-delà d'un seuil de remplissage.
- **Derrière** : `VACUUM` de SQLite après une grosse purge, ménage des fichiers orphelins au démarrage.
- Les mêmes actions dans le MCP et le bot admin, avec `allow_deletions` (F89).

## 5. Autres fonctionnalités vers un produit fini

Par intérêt estimé :

**Indispensables**

- **Mise à jour automatique du client** : aujourd'hui chaque version se réinstalle à la main.
- **Messages privés** entre membres d'un même serveur. Repris en V1.8.
- **Notifications système** (mention, message privé), avec réglage par serveur et par canal (muet, mentions seulement). Repris en V1.8.
- **Recherche dans l'historique** : SQLite FTS5, peu coûteux.
- **Sauvegarde du serveur** : une commande qui produit une archive (base + pièces jointes + configuration) et sa restauration.

**À la TeamSpeak (gamers)**

- **Canal AFK** : déplacement automatique après N minutes d'inactivité.
- **Limite de places** et **mot de passe** par canal.
- **Chuchotement** : parler à un utilisateur ou un canal sans le rejoindre.
- **Parole prioritaire** : la voix d'un admin baisse les autres.

**À la Discord**

- **Avatars** et **statut** (en ligne, absent, ne pas déranger, texte libre).
- **Rôles personnalisés** avec couleur, au-delà de membre et admin.
- **Soundboard** : petits sons joués dans le canal, proche du bot musique.
- **Journal d'audit** des actions d'admin, consultable dans le client.
- **Nombre total de membres** d'un serveur, sous son nom (« 12 en ligne · 41 membres », maquette V1.4) : `welcome` ne donne que les connectés, il faut un champ de protocole de plus. Reporté par Bastien le 09/12/2026. Repris en V1.7 (F314).
- **Bouton des épinglés masqué sans épinglé** (retour RS2, [v1.5/essais.md](v1.5/essais.md)) : le client ne connaît le nombre d'épinglés d'un canal qu'en ouvrant la liste ; il faut le donner dans le protocole et le tenir à jour à l'épinglage. À faire au fil de l'eau. Reporté par Bastien le 10/12/2026.
- **Écran d'administration à revoir** (onglet « Canaux » surtout) : chaque ligne aligne flèches, « Catégorie → », « Renommer » et un « Supprimer » rouge, plus une seconde rangée de boutons d'état (« Historique depuis l'arrivée », « Pour tous », « Mise en forme : activée ») qu'on ne distingue pas d'actions ; champs de création sans libellé ni invite ; « Dans : » et la catégorie affichée en double. Piste : une ligne par canal avec son nom, une fiche ou un menu pour les actions et les réglages. Demandé par Bastien le 10/12/2026, pour plus tard.

Déjà repoussés et toujours à garder en tête : client web (V2), client Linux, webcam, invitations à jeton.

- **Erreurs affichées hors des catalogues** (relevé par T74, V1.6) : les textes de `MediaError`, `ShareError`, `AudioError`, `VoiceError`, `ConnectionError`, des erreurs de validation du protocole et de l'analyse du fichier de configuration sont écrits en français dans le code et insérés tels quels dans un texte affiché ou dans `invalid_config`. Les faire passer par les catalogues `i18n` (et choisir la langue des textes du serveur, du bot, du MCP et de la ligne de commande) est un travail à part.
