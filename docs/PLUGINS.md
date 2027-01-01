# Disvoice — Système de plugins (conception)

**En réflexion, sans version prévue.** Écrit le 31/12/2026 à partir de quatre analyses, puis corrigé après trois relectures. Rien n'est codé. Décisions et questions : [§ 7](#7-décisions-et-questions).

## 1. En bref

Le but : que chacun puisse écrire un plugin (script, bot, lien avec un jeu, fonctionnalité avec interface) et l'ajouter à son serveur sans toucher au cœur.

- **Un plugin est un programme à part, qui se connecte au serveur**, dans n'importe quel langage. Le serveur n'exécute jamais son code.
- **Il annonce ce qu'il sait faire** : commandes, boutons, droits, réglages. Le serveur le transmet aux clients.
- **Il décrit son interface, Disvoice la dessine.** Aucun code tiers dans le client.
- **Il a ses propres permissions**, acceptées par un admin.
- **Le cœur garde le temps réel** : cadence du son, horloge commune, pause, lecteur YouTube.

Limite : l'interface se compose de textes, listes, boutons et formulaires. Un plateau de jeu dessiné librement n'est pas couvert.

**Pris à Discord** : les [commandes déclarées](https://docs.discord.com/developers/interactions/application-commands), les [composants](https://docs.discord.com/developers/components/reference) dessinés par le client, la [réponse différée](https://docs.discord.com/developers/interactions/receiving-and-responding). **Laissé** : le portail central, les pages web tierces et les événements par HTTP, qui supposent un service central ou une adresse publique.

## 2. Ce qu'on a déjà

1. **Le programme de musique est presque un plugin** : connexion sortante, clé à lui, messages à lui (`crates/protocol/src/companion`). On généralise ce modèle.
2. **La musique et la vidéo sont un seul code** dans le serveur, file comprise (`crates/server/src/playback`). La recherche et les playlists des vidéos passent aussi par le programme de musique.
3. **Le bot LLM est un client ordinaire avec tous les droits d'un admin.** Rien ne le distingue d'un humain à l'écran.
4. **L'interface n'a aucun point d'extension** : commandes, carte et file sont écrites en dur dans le client.

## 3. Le protocole

### Connexion

- WebSocket sur TLS, port du serveur, chemin `/plugin`. Le plugin appelle : aucun port à ouvrir chez lui.
- JSON typé par `type`, 64 Kio au plus par message. Seul le son est binaire.
- Le plugin a sa clé et signe le défi du serveur avec l'empreinte du certificat : une interception se voit. Son nom interne (`id`) est lié à sa clé : un autre ne peut pas le prendre.
- **L'API a sa propre version** : un changement du protocole des clients ne casse plus les plugins.
- Chaque demande porte un numéro et reçoit `ok` ou `error` (code, texte, délai avant de réessayer). Débit limité comme celui d'une session.

### Ce que le plugin annonce : le manifeste

Il est envoyé à chaque connexion et comparé à ce que l'admin a accepté.

- **Permissions**, et sites que le plugin contacte. Ces sites informent l'admin ; le serveur ne peut pas les imposer.
- **Commandes** : nom, aide, options (texte, nombre, choix, membre, canal), droit demandé.
- **Boutons sur les liens** de certains sites, comme « Regarder ensemble ».
- **Droits** à ajouter à « Qui peut ? » ([V1.16](v1.16/spec.md)), par exemple « Lancer une musique ». Réservés aux admins tant que l'admin n'a pas choisi les rôles.
- **Réglages**, dessinés par Disvoice. Jamais de secret : une clé d'API reste chez le plugin.

Chaque texte existe en français et en anglais.

### Les commandes

Le serveur envoie la liste aux clients, et la met à jour quand un plugin arrive, s'arrête ou change. Taper `!` les propose, avec leur aide et le nom du plugin ; une commande interdite est grisée, avec la raison. À l'envoi, le serveur vérifie le droit avant de prévenir le plugin. Rien n'est publié dans le chat.

- **Les plugins annoncent** `!play`, `!watch`, `!queue`, `!remove`, `!clear`. **Le cœur garde** `!pause`, `!resume`, `!seek`, `!skip`, `!speed`, `!stop`, qui marchent même si le plugin est arrêté.
- Quand une commande vaut pour deux plugins, on précise, comme aujourd'hui : `!queue musique`. C'est inutile si un seul joue.

### Les messages

| Famille | Serveur → plugin | Plugin → serveur |
| --- | --- | --- |
| Connexion | `hello`, `ready` (état complet), `refused`, `stopping` | `pair` (première fois), `auth`, `status` |
| Demandes | `interaction` : commande, clic, formulaire, ligne déplacée | `respond` : message, réponse privée, formulaire, « j'y travaille » |
| Chat | `message_created`, `message_edited`, `message_deleted` | `send_message`, `edit_message`, `delete_message` (les siens), `fetch_messages` |
| Vocal | `voice_joined`, `voice_left` | `move_member` |
| Droits | `rights_changed`, `channels_changed`, `settings_changed`, `member_renamed` | `can` |
| Interface | – | `set_panel`, `update_list` (plusieurs lignes à la fois), `remove_panel` |
| Lecture | `media_state`, `media_stopped`, `audio_open`, `audio_read`, `audio_close` | `media_play`, `media_next`, `media_wait`, trames Opus |
| Administration | `tool_result`, `confirmed`, `declined` | `list_tools`, `call_tool` |

- **Délais** : 3 secondes pour répondre à une demande, ou 15 minutes après « j'y travaille ».
- **Réponse privée** : vue du demandeur seul, jamais gardée.
- **Message silencieux** : ni non-lu, ni notification, et corrigé sans « modifié ». C'est ce que font les notes de lecture d'aujourd'hui.
- **`fetch_messages`** ne rend que ce que le plugin a le droit de lire, depuis son acceptation.

### Exemple : `!dé`

Le manifeste, puis un échange :

```json
{"id": "dice", "name": "Dé", "version": "1.0.0", "api": 1, "permissions": ["messages.write"],
 "commands": [{"name": "dé", "help": {"fr": "Lancer un dé", "en": "Roll a die"},
               "options": [{"name": "faces", "type": "number", "min": 2, "max": 100, "default": 6}]}]}
```

```json
{"type": "interaction", "interaction": "i-81", "command": "dé", "options": {"faces": 6}, "user": {"id": 12, "name": "Tom"}, "channel": 3}
{"type": "respond", "id": 1, "interaction": "i-81", "text": {"fr": "Le dé donne 4", "en": "The die says 4"}}
{"type": "ok", "id": 1, "message": 5120}
```

Si le plugin n'a plus le droit d'écrire là, la dernière ligne devient :

```json
{"type": "error", "id": 1, "code": "forbidden", "text": "messages.write is not allowed in this channel"}
```

Avec la bibliothèque Python fournie, qui cache la connexion et la clé, cela donnerait :

```python
from random import randint
from disvoice import Plugin

plugin = Plugin("dice", name="Dé", permissions=["messages.write"])

@plugin.command("dé", help={"fr": "Lancer un dé", "en": "Roll a die"}, faces=6)
def roll(request, faces):
    n = randint(1, faces)
    request.reply({"fr": f"Le dé donne {n}", "en": f"The die says {n}"})

plugin.run()
```

Pour essayer un plugin : un serveur local, et les refus visibles dans le journal du plugin.

### Droits

- **La vraie barrière, c'est la permission** : le plugin ne fait que ce qu'un admin a accepté, dans les canaux choisis.
- **Le droit de la personne est vérifié avant chaque commande et chaque clic.** Les règles d'aujourd'hui restent : un bouton nomme un droit et, si besoin, un demandeur. Il est permis à qui a le droit, au demandeur, et à tous ceux du vocal si le demandeur est parti. `can` répond à la même question, et le plugin ne lit jamais un rôle.
- **Un plugin peut citer un droit du cœur** : vider une file demande « Modérer le vocal ».
- **Ce que le serveur ne peut pas prouver** : un morceau joue parfois des heures après la demande. Le plugin dit qui l'a demandé, et le serveur le croit. Cela évite les erreurs, pas un plugin menteur.
- **Lire les messages, trois niveaux** : rien ; ce qui lui est adressé (mention, réponse, canal choisi) ; tout, dans ses canaux. Jamais les messages privés. **Les membres voient quels plugins lisent un canal.**
- **Administration** : lire et modifier sont deux permissions. Dans les deux cas, le plugin cite la demande ou le message d'origine, de moins de 15 minutes, et le serveur en déduit la personne et ses droits. **Chaque changement attend le clic d'un admin**, sur un plan affiché par le serveur.
- **Un plugin ne peut ni ajouter un plugin, ni changer des permissions** : le serveur refuse toute configuration venue d'un plugin qui touche à `[[plugins]]`.
- Les actions d'un plugin entrent dans le journal de la [1.18](v1.18/spec.md).

### Interface

- Un plugin est un **auteur à part** : badge « Plugin », ni membre, ni place prise sur le serveur. Il n'écrit jamais au nom de quelqu'un.
- Il apparaît dans la saisie, dans le chat, sur un lien, dans le panneau d'un canal, dans l'administration.
- **Composants** : texte, bouton, menu, champ, section, liste, avancement, volume. Pas d'image au départ : rien ne les transporte encore.
- **Panneau** : vu de ceux qui voient le canal, ou des seuls présents du vocal. Il se met à jour ligne par ligne.
- **Plugin arrêté** : ses commandes et son panneau sont grisés. À son retour, il reçoit l'état complet et republie son panneau.

### Lecture commune

C'est le service du cœur qui dit *« dans ce canal, voici ce qui joue, à telle position »*. La file, elle, appartient au plugin.

- **Deux sources** : `audio`, dont le plugin fournit les trames Opus de 20 ms, et `youtube`, jouée par le lecteur officiel de chaque client. Une de chaque au plus par canal : le premier arrivé garde la place, l'autre reçoit un refus.
- Le plugin dit quoi jouer et ce qui suit, pour enchaîner sans silence. Le serveur demande le son 10 secondes d'avance et tient la cadence.
- **Pause, position, suivant, vitesse et arrêt sont au cœur**, avec le droit « Contrôler celle des autres ». Après un arrêt, le plugin vide sa file ; s'il était absent, `ready` le lui dit.
- **Attente** : `media_wait` donne une raison et une heure de reprise, par exemple quand YouTube refuse l'adresse.
- Volume personnel, accord YouTube et recalage de la vidéo restent dans le client, inchangés.

## 4. Où tournent les plugins

**Dans un programme à part, et seulement ainsi** : un conteneur à côté du serveur, un script, ou un programme sur le PC du jeu. L'image du serveur est vide et ne sait rien lancer ; un plugin lancé par lui verrait la base et le certificat.

- **Le serveur se protège du plugin** : permissions, tailles, débit.
- **La machine se protège par le conteneur** : le modèle fourni reprend celui de la musique (lecture seule, aucun privilège, mémoire bornée). Un script lancé sans conteneur a les droits de celui qui le lance.

**Installer** : l'admin clique « Ajouter un plugin » et reçoit un code à usage unique, valable 15 minutes. Il lance le plugin avec ce code. Il voit alors ce que le plugin demande, accepte, puis choisit les canaux et les rôles. Les plugins acceptés figurent dans `disvoice.toml` (`[[plugins]]`).

**Mettre à jour** : on remplace le programme ; le serveur ne télécharge rien. Une permission, un site contacté ou un bouton sur un lien en plus attend l'accord de l'admin ; le reste continue de marcher.

## 5. Les trois fonctionnalités

| | Refaite avec ce protocole ? | Ce qui change ou coince |
| --- | --- | --- |
| **Bot LLM** | Oui | Moins de droits qu'aujourd'hui, mais modifier la configuration reste très puissant : la protection est le clic de confirmation |
| **Musique** | Oui, sur le papier | Aspect de la carte et de la file à prouver ; un morceau peut entrer dans la file juste après un droit perdu, puis en être retiré |
| **Vidéo** | Oui, sauf son lecteur | Le lecteur reste dans le client : un autre site, comme Twitch, demandera un ajout au cœur ; une vidéo par lien demandera un plugin installé |

Dans les deux derniers cas, la note du chat sera signée du plugin, avec « demandé par Tom », au lieu d'être au nom de Tom. Avant de sortir la musique et la vidéo, il faudra comparer leurs exigences une à une avec le protocole ([V1.14](v1.14/requirements.md), F514 à F567).

## 6. Plan

### Première partie : chacun peut écrire son plugin

| Étape | Difficulté | Risque principal |
| --- | --- | --- |
| 0. **Prototypes** : script Python qui se connecte, avec clé ou jeton ; file de 200 lignes dessinée depuis une description | Faible | Aucun ; ils peuvent changer ce document |
| 1. **Socle** : connexion, permissions, commandes, messages, administration, bibliothèque Python. Preuve : `!dé` | Forte | Une permission mal vérifiée ouvre un canal |
| 2. **Bot LLM** : la conversation d'abord, les outils d'administration ensuite | Moyenne, puis forte | Un texte piégé lu par le LLM ; outils partagés avec le MCP, à déplacer sans le casser |
| 3. **Panneaux** : composants, formulaires, vocal. Preuve : un score de partie qui range les joueurs par équipe | Forte | Un rendu moins soigné que le reste |

### Seconde partie, à décider plus tard : sortir la musique et la vidéo

Elle coûte cher et n'apporte presque rien de visible : les plugins de chacun n'en dépendent pas, sauf ceux qui jouent du son.

| Étape | Difficulté | Risque principal |
| --- | --- | --- |
| 4. **Lecture commune**, séparée de la file | Forte | Son haché, voix gênée, vidéo désynchronisée. La file est mêlée au son et aux notes : c'est le vrai travail |
| 5. **Plugin vidéo** | Forte | Interface moins soignée, droit perdu au mauvais moment |
| 6. **Plugin musique**, puis suppression de l'ancien code | Forte | Les mêmes |

La vidéo sort avant la musique, car elle se sert du programme de musique, et pas l'inverse.

**Hors de la première version** : écouter la voix des membres, images, pages web de plugin, messages privés, catalogue, adresse secrète pour poster sans connexion.

## 7. Décisions et questions

**Décidé par Bastien le 31/12/2026 :**

- la file va dans le plugin, et chaque plugin gère la sienne ;
- les plugins annoncent leurs commandes au serveur, qui les donne aux clients ;
- de préférence deux plugins, musique et vidéo ; ce point reste ouvert ;
- pas de version prévue : l'idée est dans « Plus tard » de la [feuille de route](ROADMAP.md#plus-tard-non-prioritaire).

**À trancher, le moment venu :**

1. **Comment séparer musique et vidéo ?** *Recommandation : deux plugins dans un seul programme.* Chacun a sa file, ses droits et son interrupteur, mais ils partagent `yt-dlp` (500 Mo) et l'attente quand YouTube refuse. `!watch titre` et les playlists restent.
2. **Clé ou jeton pour se connecter ?** La clé ne circule jamais, mais demande une bibliothèque de signature. Un jeton secret, comme chez Discord, est plus simple, mais sert à qui le vole. *Recommandation : la clé*, sauf si le prototype la montre trop lourde pour un petit script.
3. **Un plugin peut-il afficher sa propre page web ?** C'est la seule réponse à une interface libre, mais elle peut imiter Disvoice et consomme beaucoup. *Recommandation : pas au départ.*
4. **Un plugin a-t-il un rôle, comme un membre ?** *Recommandation : non*, sinon le bot LLM redevient Admin.
5. **Faut-il confirmer chaque changement fait par le bot LLM ?** Aujourd'hui, seuls l'expulsion, le bannissement et ce qui supprime demandent un code. *Recommandation : oui*, un clic par plan, avec les admins et les bannis mis en évidence.
6. **La note « Tom a lancé… » peut-elle être signée du plugin ?** *Recommandation : oui.*

**Quand** : après la 1.18. La 1.16 apporte « Qui peut ? », la 1.18 les codes à usage unique et le journal. [SPEC.md](SPEC.md) exclut encore « API publique » et « bots non admins » : à changer à ce moment-là.
