# Disvoice V1.8 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.8, arrêtés avec Bastien le 19/12/2026. Les exigences numérotées restent à écrire dans `docs/SPEC.md`, les tâches dans `docs/PLAN.md`.

La V1.8 porte sur « rester joignable » : messages privés (et petits groupes), notifications système, arrière-plan avec icône de zone de notification, amis en ligne, réglage des sons, photo du serveur, profil plus fluide, blocage. La modification d'un message existe déjà (F33) et sert aux MP sans rien changer. Elle ne touche ni au vocal, ni à la vidéo, ni au partage d'écran.

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.8. Aucune compatibilité ascendante à prévoir (protocole, base, configuration). L'ordre de livraison des tâches est laissé à l'agent de planification. Principe général voulu par Bastien : **comportement normal et logique, comme la plupart des applis actuelles, avec la main laissée à l'utilisateur** ; en cas de doute, on fait ce que font Discord, Slack ou TeamSpeak.

## 1. Messages privés

### 1.1 Portée et conversations

- Les MP sont **propres à chaque serveur** (comme les profils) : aucune conversation ne passe d'un serveur à l'autre.
- Une conversation réunit **2 à 10 membres**. À deux, c'est un MP simple (un seul par paire de membres) ; à plus, c'est un groupe.
- **Texte seulement** : pas d'appel ni de vocal depuis un MP.
- Ils reprennent tout le chat des canaux : mise en forme, liens, emojis et réactions, réponses, images, pièces jointes, GIF (banque du serveur), mentions, recherche dans la conversation. Messages épinglés : oui, par conversation.
- Les fichiers et images comptent dans le quota de leur auteur (1.6).

### 1.2 Groupes

- Le **créateur gère** : il ajoute ou retire des participants et renomme le groupe. Chacun peut quitter. Si le créateur quitte, le plus ancien participant devient gestionnaire.
- Un participant ajouté ne voit que les messages **depuis son arrivée**.
- Un groupe peut être sans nom : il s'affiche alors par la liste de ses participants.

### 1.3 Démarrer une conversation

- Bouton **« Envoyer un message privé »** dans la fiche d'un membre (ouvre le MP existant ou le crée).
- Bouton **« + »** dans la section « Messages privés » : choix d'un ou plusieurs membres avec recherche (plusieurs = groupe).
- Un clic sur un membre de la liste « Amis en ligne » de l'accueil.

### 1.4 Où ils vivent

- Section **« Messages privés »** dans la colonne du serveur, avec la liste des conversations (photo, nom, dernier message, pastille de non-lus). Triée par dernier message.
- Les non-lus de MP comptent dans les pastilles du serveur et dans « À lire » de l'accueil, avec une pastille de mention distincte (un MP est toujours « personnel »).

### 1.5 Messages : suppression, modification, historique

- Historique conservé sans limite, sauf **rétention du serveur** (§ 6) : la durée fixée par l'admin s'applique à tous les MP (pas de réglage par conversation).
- Chacun peut **supprimer ses propres messages** (la suppression vaut pour tous les participants).
- Chacun peut **modifier ses propres messages** : c'est la modification déjà en place dans les canaux (F33, `edit_message`, mention « modifié », mentions recalculées, retrait de fichiers), reprise telle quelle pour les MP.
- Chacun peut **masquer une conversation** de sa liste ; elle réapparaît à la prochaine réponse, sans rien effacer.
- **Indicateurs** : « Untel écrit… » en direct et accusé de lecture (« vu »). Dans un groupe, l'accusé montre les participants qui ont lu.

### 1.6 Confidentialité

- **Aucun outil du client, d'admin ou du MCP ne montre le contenu des MP.** Les messages ne sont pas chiffrés de bout en bout : ils restent lisibles sur le disque par celui qui héberge le serveur, et c'est écrit tel quel dans les réglages et la doc.
- Un admin voit le poids global des MP dans la vue du stockage (§ 6), jamais leur contenu.

### 1.7 Quand quelqu'un part

- Membre expulsé ou banni : la conversation reste en **lecture seule** pour les autres. Expulsé puis revenu, il retrouve ses conversations. Banni : il n'en retrouve pas l'accès tant qu'il est banni.
- Un changement de pseudo se répercute dans tous les MP (les messages suivent l'identité, comme en 1.7).

## 2. Contrôles : blocage et MP fermés

- **Tout membre du serveur peut écrire à tout autre** (pas de demande d'accord préalable).
- **Bloquer** un membre, depuis sa fiche (boutons « Bloquer » / « Débloquer »). Le blocage est **enregistré sur le serveur** et suit l'identité ; le serveur l'applique.
  - Le bloqué ne peut plus écrire en MP au bloqueur : il reçoit « MP impossible », sans plus de détail. Il n'est pas prévenu qu'il est bloqué en dehors de cela.
  - Un bloqué ne peut pas ajouter le bloqueur à un groupe. Les groupes existants restent, mais les notifications du bloqué sont coupées.
  - Dans les canaux, **rien ne change** : ses messages restent visibles.
- Réglage **« Refuser les messages privés »** (profil ou réglages) : ferme les messages privés des autres membres, **conversations déjà ouvertes comprises** (retour de la séance Windows du 20/12/2026 ; elles restent lisibles), et **les admins peuvent toujours écrire**. Sur la fiche, le bouton est grisé avec une explication.
- Le fichier de configuration du serveur peut **désactiver les MP**, **désactiver les groupes** (§ 6).

## 3. Notifications système

- Une notification du système (macOS, Windows) pour :
  - un **message privé** (MP ou groupe) ;
  - une **mention `@pseudo`** ;
  - une **mention `@tous`** (réglable à part, car plus bruyante) ;
  - une **réponse à l'un de mes messages**, même sans mention ;
  - **tous les messages** d'un canal choisi (niveau « Tout »).
- **Trois niveaux** par canal, par serveur et par conversation de MP : **Tout / Mentions seulement / Rien**. Un canal sans réglage hérite du serveur, qui hérite du défaut du client. « Rien » coupe notifications, sons de message et pastilles de non-lus de ce canal.
- **Pas de notification** quand la fenêtre est au premier plan **et** le canal ou la conversation affichés. Pas non plus pour un canal que j'ai coupé, ni en statut **Ne pas déranger** (acquis en 1.7).
- Contenu : **auteur, lieu (serveur · canal, ou conversation) et aperçu du texte**. Un réglage client **« Masquer l'aperçu »** remplace l'aperçu par « Nouveau message ».
- Un **clic** sur la notification ouvre le bon serveur, canal ou conversation, et ramène la fenêtre au premier plan, même si elle était cachée dans la zone de notification.
- La notification est **muette** : c'est le son d'interface de § 5 qui joue, pour ne pas doubler.
- Au premier lancement, le client demande l'autorisation au système. Refusée : le réglage l'indique avec un lien vers les réglages du système.

## 4. Rester en arrière-plan

- Réglage client **« La croix réduit dans la zone de notification »**, **activé par défaut**. Activé : la croix cache la fenêtre, l'appli reste connectée (vocal et partage inclus). Désactivé : la croix quitte.
- **Icône** près de l'horloge (barre des menus sur macOS, zone de notification sur Windows). Fonctionnement « comme TeamSpeak » :
  - elle **change selon l'état vocal** : hors vocal, en vocal, micro coupé, casque coupé ;
  - son **menu** : Ouvrir Disvoice, **Couper / rétablir le micro**, **Couper / rétablir le son (casque)**, le statut (En ligne, Absent, Ne pas déranger, Invisible), Quitter ;
  - un clic sur l'icône rouvre la fenêtre.
- **Pastille** de non-lus et de mentions sur l'icône du dock ou de la barre des tâches (et celle de la zone de notification quand le système le permet).
- Réglage **« Lancer Disvoice au démarrage de la session »**, désactivé par défaut, avec l'option « démarrer réduit ».
- **Quitter** par le menu de l'icône ou par la commande Quitter de l'appli ferme vraiment le client.

## 5. Réglage des sons

- Un **interrupteur par son**, rangés par catégories : arrivées et départs en vocal, micro et casque, messages et mentions, actions d'admin, partage d'écran. Chaque catégorie a un interrupteur pour tout couper d'un coup, et chaque son un bouton **« Écouter »**.
- Les sons existants gardent leur comportement ; la case générale « Sons d'interface » et le volume restent au-dessus de la liste.
- Deux sons nouveaux : **MP reçu** (distinct du son de mention) et **message dans un canal que je suis en « Tout »** (plus discret). Aucun son à l'envoi.
- Générés dans le code, comme les autres (F59).

## 6. Serveur, MCP, administration

- **Photo du serveur** : choisie par un admin depuis le client, mêmes règles que la photo de profil (PNG, JPEG, WebP, pas de GIF animé, 2 Mo avant traitement ; recadrée en carré 256 px par le client, métadonnées retirées ; comptée dans le stockage). Affichée sur la **carte du serveur à l'accueil**, dans la **barre des serveurs** (icône ronde, à la place des initiales) et dans l'**en-tête de la colonne du serveur**. Le réglage client « Masquer les photos » la masque aussi. Un admin peut la retirer.
- Le fichier de configuration peut désactiver : **les MP**, **les groupes**, **la photo du serveur**, et fixer la **durée de rétention des MP** (aucune par défaut).
- **Vue du stockage** : une ligne « Messages privés » (poids global, sans contenu).
- **Nettoyage admin** : purger les MP de plus de X jours, sans accès au contenu ; il se confond avec la rétention et passe par la même mécanique.
- Le MCP ne lit **aucun contenu de MP** ; il peut lire l'état des MP (activés ou non) et la photo du serveur.

## 7. Amis en ligne et profil

### Amis en ligne (accueil)

- Sur l'accueil, **tous les serveurs connectés**, regroupés par serveur. Un même humain sur deux serveurs apparaît deux fois, sous son pseudo de chaque serveur.
- Les membres **en ligne, Absents ou Ne pas déranger** (les Invisibles n'y sont pas), avec **photo et statut**.
- **Tri** : par nombre de MP échangés avec moi (décroissant, MP à deux uniquement, groupes exclus), puis ordre alphabétique ; ceux sans MP en bas.
- Affiche **où il est** s'il est en vocal (« en vocal dans Général »), avec clic pour rejoindre le canal si c'est permis.
- **10 membres au maximum** par serveur, avec « Voir tout ». Un clic sur un membre ouvre le MP avec lui.

### Profil plus fluide

- **Sauvegarde automatique** : chaque champ (pseudo, accroche, liens) s'enregistre quand on le quitte, avec un petit « Enregistré ✓ ». Plus de bouton Enregistrer. En cas d'erreur (pseudo déjà pris), message à côté du champ et l'ancienne valeur revient.
- **Retirer sa photo** : petite boîte « Retirer la photo ? » avec Annuler et Retirer.
- **Fiche d'un membre** : s'ajoutent les boutons « Envoyer un message privé » et « Bloquer / Débloquer ».

## À trancher

- Aucun point bloquant. Les agents de planification précisent les détails d'écran dans les tâches ; Bastien ne les voit qu'à la recette.

## Hors V1.8

Appels et vocal dans un MP, chiffrement de bout en bout, demandes de MP (accord préalable), repli des messages d'un membre bloqué dans les canaux, notifications sur mobile, bannière de serveur.
