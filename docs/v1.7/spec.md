# Disvoice V1.7 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.7, arrêtés avec Bastien le 18/12/2026. Les exigences numérotées restent à écrire dans `docs/SPEC.md`, les tâches dans `docs/PLAN.md`.

La V1.7 porte sur le profil des membres : page de profil, pseudo, statut, accroche, liens, photo, fiche d'un membre. Elle ne touche ni à l'audio, ni à la vidéo, ni aux fichiers hors photo de profil.

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.7. Aucune compatibilité ascendante à prévoir (protocole, base, configuration). L'ordre de livraison des tâches est laissé à l'agent de planification.

## 1. Portée

- Le profil est **propre à chaque serveur** : le serveur reste autonome, aucun profil ne se copie d'un serveur à l'autre.
- Tous les membres du serveur voient les profils des autres.
- L'onglet « Identité » des réglages devient la page de profil ; l'export et l'import de la clé y restent.

## 2. Pseudo

- Changement depuis la page de profil, **sans limite** de fréquence. Règles de validité inchangées (F04 : unique par serveur).
- L'ancien pseudo est libre tout de suite.
- **Les messages suivent l'identité, pas le pseudo** : après un changement, les anciens messages affichent le nouveau pseudo. Les mentions `@pseudo` déjà écrites suivent aussi.
- Un admin peut forcer le changement du pseudo d'un membre ; l'action s'affiche dans le bandeau de F134.

## 3. Statut

- Quatre statuts : **En ligne, Absent, Ne pas déranger, Invisible**. Pas de texte libre. Un membre **Invisible** apparaît hors ligne pour les autres.
- **Absent automatique** après 15 minutes d'inactivité. Deux réglages client : l'activer ou non, et la durée.
  - L'inactivité est celle du **système entier** (plus aucun clavier ni souris), pas seulement celle de Disvoice : c'est ce que font Slack, Teams, Zoom et Discord. Le client interroge le système (macOS : temps écoulé depuis le dernier événement d'entrée ; Windows : `GetLastInputInfo`), dans `crates/platform`.
  - L'écran verrouillé ou la mise en veille passe Absent tout de suite, sans attendre la durée.
  - Dès qu'on touche au clavier ou à la souris, on revient à « En ligne ». Seul le passage automatique est annulé : un statut choisi à la main (Ne pas déranger, Invisible) n'est jamais changé.
  - Quelqu'un en vocal ne passe pas Absent tant qu'il y est (validé par Bastien le 18/12/2026).
- **Ne pas déranger** coupe tous les sons d'interface et les notifications.
- Au lancement, le statut revient à « En ligne ». Un membre hors ligne n'a pas de statut : il est hors ligne.

## 4. Accroche et liens

- **Accroche** : texte court sans mise en forme.
- **Liens** : 5 au maximum, sur une liste blanche de sites (GitHub, Twitch, YouTube…), avec une icône.
- Un clic sur un lien affiche un avertissement avant d'ouvrir le navigateur.
- Un admin peut supprimer l'accroche d'un membre ou l'un de ses liens.

## 5. Photo de profil

- PNG, JPEG, WebP, **pas de GIF animé**, poids max 2 Mo avant traitement.
- Le client la recadre en carré, la réduit (256 px) et retire les métadonnées. Le serveur ne décode rien.
- Elle compte dans le quota du membre, dans le stockage du serveur.
- Elle remplace l'avatar d'initiales partout où il apparaît (fil, liste des membres, vocal, accueil, fiche) ; sans photo, les initiales restent.
- Un réglage **client** masque toutes les photos (Apparence).
- Un admin peut retirer la photo d'un membre. Pas de validation préalable.

## 6. Fiche d'un membre

- Un clic sur un membre ouvre une **fenêtre flottante** : photo, pseudo, statut, accroche, liens, **membre depuis**, rôle, **nombre de messages**. Pas de bouton de message privé (1.8).
- Ouvrable depuis le plus d'endroits possible : liste des membres, avatar ou pseudo dans le fil, mention `@pseudo`, vocal, accueil.
- La fiche s'ouvre aussi pour un membre hors ligne (auteur d'un ancien message) : son statut affiche « Hors ligne ». Un membre **Invisible** apparaît hors ligne pour les autres.
- **Une seule fenêtre** : le profil en haut, puis le volume local et, pour un admin, les actions d'admin (couper, déplacer, expulser…) en bas.

## 7. Serveur, MCP, administration

- Le fichier de configuration du serveur peut désactiver chaque partie : photos, liens, accroches.
- Le MCP lit les profils (`list_users`) et n'en modifie aucun.
- Si le coût est faible : le **nombre total de membres** sous le nom du serveur (« 12 en ligne · 41 membres »), un champ de protocole de plus.

## À trancher

Rien : tous les points sont arrêtés.

## Hors V1.7

Bannière, couleur d'accent, pronoms, fuseau horaire, activité en cours, texte libre de statut, statut automatique « en jeu » (feuille de route, « Plus tard »), messages privés (1.8), copie d'un profil entre serveurs.
