# Disvoice V1 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1

Ce qui n'est pas listé ici n'est pas dans la V1.

### Connexion et identité

- **F01** — Pour ajouter un serveur, l'utilisateur saisit : adresse (hôte et port), pseudo, mot de passe serveur si besoin. *Étendue en V1.2.* *Étendue en V1.7.*
- **F02** — Au premier lancement, le client génère une identité locale (paire de clés). Elle identifie l'utilisateur sur chaque serveur, sans e-mail ni compte.
- **F03** — L'utilisateur peut exporter et réimporter son identité (fichier). Sans elle, il perd ses rôles.
- **F04** — Un pseudo est unique sur un serveur. Le serveur refuse un pseudo déjà lié à une autre identité. *Étendue en V1.7.*
- **F05** — Le client garde la liste des serveurs ajoutés, affichée dans une barre latérale à la Discord.
- **F06** — Le client reste connecté à plusieurs serveurs à la fois. Le chat de chaque serveur est lisible sans rejoindre de canal vocal.
- **F07** — Un seul canal vocal actif à la fois, tous serveurs confondus. En rejoindre un autre quitte le précédent.
- **F08** — En cas de coupure, le client se reconnecte seul et rejoint le dernier canal vocal.

### Canaux

- **F10** — Canaux listés à plat, regroupés par catégories. Pas de sous-canaux.
- **F11** — Deux types de canal : vocal (avec son propre chat) et texte seul.
- **F12** — Les participants d'un canal vocal sont visibles sous son nom, sans le rejoindre.
- **F13** — Seuls les admins créent, renomment, déplacent et suppriment canaux et catégories.

### Vocal

- **F20** — Activation vocale uniquement. Seuil réglable, avec un indicateur de niveau du micro. *Modifiée en V1.2.*
- **F21** — Boutons micro coupé et casque coupé (le casque coupé coupe aussi le micro).
- **F22** — Choix du périphérique d'entrée et de sortie.
- **F23** — Réglages personnels : gain du micro, réduction de bruit (on/off), annulation d'écho (on/off). *Modifiée en V1.2.*
- **F24** — Volume réglable par utilisateur, local au client. *Étendue en V1.7.*
- **F25** — Indicateur visuel de qui parle.
- **F26** — L'admin règle le débit audio par canal : 32 à 128 kbit/s, 64 par défaut.

### Chat

- **F30** — Messages en texte brut, 2 000 caractères maximum. *Modifiée en V1.5.* *Étendue en V1.6.*
- **F31** — Chaque message affiche auteur, date et heure.
- **F32** — Historique persistant et illimité, chargé par pages de 50 en remontant. *Étendue en V1.5.*
- **F33** — L'auteur modifie ou supprime ses messages. Un message modifié affiche « modifié ». *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.8.* *Modifiée en V1.16.*
- **F34** — Un admin supprime n'importe quel message. *Étendue en V1.5.* *Étendue en V1.6.* *Étendue en V1.8.* *Modifiée en V1.16.*
- **F35** — Les messages arrivent en temps réel. Compteur de non-lus par canal et par serveur. *Précisée en V1.5.* *Étendue en V1.8.*

### Rôles

| Action | Membre | Admin |
| --- | --- | --- |
| Rejoindre un canal, parler, écrire | Oui | Oui |
| Modifier ou supprimer ses messages | Oui | Oui |
| Supprimer le message d'un autre | Non | Oui |
| Gérer canaux et catégories | Non | Oui |
| Expulser ou bannir un utilisateur | Non | Oui |
| Promouvoir ou rétrograder un admin | Non | Oui |
| Changer le nom ou le mot de passe du serveur | Non | Oui |

### Administration

- **F40** — Toute l'administration se fait dans le client, via un menu réservé aux admins. *Modifiée en V1.16.*
- **F41** — Le bannissement vise l'identité de l'utilisateur (pas l'IP). Définitif ou d'une durée choisie. *Modifiée en V1.16.*
- **F42** — Au premier démarrage, le serveur affiche dans ses logs un jeton à usage unique. Le premier qui le saisit devient admin.

### Fichier de configuration

- **F50** — Le serveur lit un fichier TOML au démarrage : nom, ports, mot de passe, nombre maximum d'utilisateurs, débit audio par défaut, admins (clés publiques), canaux initiaux. *Modifiée en V1.1.*
- **F51** — Le fichier fourni par défaut est entièrement commenté, pour qu'une IA puisse le remplir sans autre doc. *Étendue en V1.1.*
- **F52** — Les canaux du fichier ne sont créés que si la base est vide. Ensuite, la base fait foi. *Remplacée en V1.1.*
