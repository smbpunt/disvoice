# Disvoice — Pistes pour les prochaines versions

Note de travail, à reprendre avant d'écrire la spec de chaque version. La liste des fonctionnalités et leur version cible est dans [FEUILLE-DE-ROUTE.md](FEUILLE-DE-ROUTE.md). Les pistes déjà livrées (identité visuelle, chat enrichi, stockage, messages privés, notifications, profil) en ont été retirées le 20/12/2026.

## 1. Bot musique (1.14)

Remplacé le 24/12/2026 par [v1.14/spec.md](v1.14/spec.md) : une fonction du serveur, utilisable dans tous les canaux à la fois, et non un bot unique qui se déplace. Ce qui suit reste comme étude des sources.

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

## 2. Aperçu de liens (1.9)

Écarté en V1.5 (F202) : « le serveur ne contacte rien, et un aperçu côté client révèle l'IP au site ». L'ajout en 1.9 demande donc de revoir le principe « aucun service tiers contacté » de [SPEC.md](SPEC.md), avec Bastien, en préparant la version. Piste : le serveur va chercher la page (limites de taille et de durée, aucune adresse du réseau local), garde titre, description et miniature, et un réglage admin coupe les aperçus ; pour YouTube, l'oEmbed suffit.

## 3. Petites pistes à placer

- **Canal AFK** : déplacement automatique après N minutes d'inactivité.
- **Bouton des épinglés masqué sans épinglé** (retour RS2, [v1.5/essais.md](v1.5/essais.md)) : le client ne connaît le nombre d'épinglés d'un canal qu'en ouvrant la liste ; il faut le donner dans le protocole et le tenir à jour à l'épinglage. À faire au fil de l'eau. Reporté par Bastien le 10/12/2026.
- **Écran d'administration à revoir** (onglet « Canaux » surtout) : chaque ligne aligne flèches, « Catégorie → », « Renommer » et un « Supprimer » rouge, plus une seconde rangée de boutons d'état (« Historique depuis l'arrivée », « Pour tous », « Mise en forme : activée ») qu'on ne distingue pas d'actions ; champs de création sans libellé ni invite ; « Dans : » et la catégorie affichée en double. Piste : une ligne par canal avec son nom, une fiche ou un menu pour les actions et les réglages. Demandé par Bastien le 10/12/2026, pour plus tard.
- **Erreurs affichées hors des catalogues** (relevé par T74, V1.6) : les textes de `MediaError`, `ShareError`, `AudioError`, `VoiceError`, `ConnectionError`, des erreurs de validation du protocole et de l'analyse du fichier de configuration sont écrits en français dans le code et insérés tels quels dans un texte affiché ou dans `invalid_config`. Les faire passer par les catalogues `i18n` (et choisir la langue des textes du serveur, du bot, du MCP et de la ligne de commande) est un travail à part.
