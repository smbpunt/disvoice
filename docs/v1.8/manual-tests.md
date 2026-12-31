# Disvoice V1.8 — Essais à la main

Partie V1.8 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 13. V1.8

### Retours de la séance Windows (20/12/2026)

Séance menée avec Bastien sur Windows seulement, fonctionnalité par fonctionnalité. Conformes : icône de la zone de notification (images, clics, menu, bulle, disparition après « Quitter »), badge (chiffre sur la barre des tâches, point seul sur l'icône de la zone de notification : gardé tel quel), retour de l'icône après redémarrage de l'Explorateur, lancement au démarrage (réduit, case décochée si Windows le désactive), notifications (muettes, clic, blocage, « Ne pas déranger », « Quitter »), sons, niveaux de notification, profil, confidentialité, photos masquées, ouverture d'un message privé, accueil, création et gestion d'un groupe, « écrit… » et « Vu », blocage dans les deux sens, clics sur les amis, photo du serveur, stockage.

Non testés : liste des messages privés (aspect, « Voir plus », « × »), aspect de « Amis en ligne », désactivation à chaud des messages privés, exemples du prototype (sautés : le client final fonctionne).

Corrigés par la passe de fixes du 20/12/2026 (T135 à T138, version `0.8.0-beta.2`), à revoir à l'écran (essais ci-dessous) :

- [x] **Icône « je parle »** — T137 : cinquième état de F351, macOS et Windows.
- [x] **« Ne pas déranger » et sons** — T138 : sons de messages coupés quand le mode de Windows est actif, case dans l'onglet « Notifications » (F344, F349). Sous macOS, la case est grisée.
- [x] **Groupe créé** — T135 : il n'apparaît chez les invités qu'au premier message du créateur (F322, change M5).
- [x] **Retirer un participant** — T136 : clic droit sur le participant, « Retirer du groupe », avec confirmation (F380).
- [x] **Gestion du groupe** — T136 : « Ajouter » et « Quitter le groupe » dans l'en-tête, près des épinglés ; crayon à droite du nom (F379).
- [x] **« Refuser les messages privés »** — T135 : ferme aussi les messages privés déjà ouverts, sauf pour les admins (F339).

### À corriger (relevé le 21/12/2026, pas encore pris en charge)

- [ ] **Texte qui déborde d'un champ d'une ligne** — fenêtre « Nom du groupe » (vu au renommage) : un texte plus long que le champ sort de la boîte. Cause : le champ d'une ligne (`crates/client/src/text_input/element.rs`, `paint`) dessine le texte depuis le bord gauche, sans défilement horizontal ni rognage ; tous les champs d'une ligne sont concernés. Correctif prévu : défilement qui garde le curseur visible, texte rogné aux bords du champ.

### Essais de la passe de fixes

Client `0.8.0-beta.2`, Windows d'abord (là où les retours ont été faits), deux ou trois clients sur le même serveur.

- [x] **T137.1** — Windows et macOS : en vocal, parler : l'icône s'allume (Windows : disque vert clair à onde blanche ; macOS : symbole vert) et revient en moins d'une seconde, au rythme de l'anneau du salon ; elle se distingue de « en vocal » à 16 px, en thème clair et sombre. *(fait le 21/12 sous Windows)*
- [x] **T137.2** — En appuyer-pour-parler : l'icône ne s'allume que touche enfoncée. *(fait le 21/12 sous Windows)*
- [ ] **T137.3** — Parler avec des non-lus : le point reste visible.
- [x] **T137.4** — Couper le micro en parlant (moi, puis un admin) : « micro coupé » ; couper le casque : « casque coupé ». *(fait le 21/12 sous Windows)*
- [x] **T138.1** — Windows 11, « Ne pas déranger » actif : aucun son de message (message privé, mention, message), la notification est retenue par Windows. À faire en premier : il n'est pas prouvé que Windows 11 publie encore l'état lu par le client. Windows 10 : Focus assist « Priorité seulement » ou « Alarmes seulement ». *(fait le 21/12 sous Windows 11)*
- [x] **T138.2** — Windows : décocher « Couper les sons de messages quand le système est en « Ne pas déranger » » : les sons de messages reviennent malgré le mode. *(fait le 21/12 sous Windows)*
- [x] **T138.3** — Windows, mode actif : rejoindre le vocal, les sons du vocal jouent toujours. *(fait le 21/12 sous Windows)*
- [ ] **T138.4** — macOS : la case est grisée avec « Indisponible sur ce système. ».
- [x] **T135.1** — Créer un groupe sans écrire : il n'apparaît pas chez les invités ; il apparaît chez eux au premier message du créateur, avec ce message. *(fait le 21/12 sous Windows)*
- [x] **T135.2** — Quitter un groupe vide qu'on a créé : il disparaît, sans trace chez les autres. *(fait le 21/12 sous Windows)*
- [x] **T135.3** — Cocher « Refuser les messages privés » : chez l'autre, la saisie du message privé ouvert passe à « {pseudo} n'accepte pas les messages privés. » sans relancer, et le bouton de la fiche est grisé ; elle revient quand on décoche. *(fait le 21/12 sous Windows)*
- [x] **T135.4** — Avec un compte admin : la saisie reste ouverte face à quelqu'un qui refuse, et le bouton de la fiche reste actif. *(fait le 21/12 sous Windows)*
- [x] **T135.5** — Celui qui refuse écrit le premier : l'autre lit le message mais ne peut pas répondre ; les groupes partagés restent actifs. *(fait le 21/12 sous Windows)*
- [x] **T136.1** — En-tête d'un groupe : « Ajouter » et « Quitter le groupe » avant les épinglés, avec un titre long ou une fenêtre étroite ; plus rien en bas de la colonne de droite. *(fait le 21/12 sous Windows)*
- [x] **T136.2** — Crayon à droite du nom du groupe : position, bulle « Renommer », visible du gestionnaire seulement ; il ouvre le renommage. *(fait le 21/12 sous Windows)*
- [x] **T136.3** — Clic droit sur un participant : « Retirer du groupe », menu bien placé, fermé par un clic dehors ; absent sur moi-même et chez un autre que le gestionnaire. *(fait le 21/12 sous Windows)*
- [x] **T136.4** — « Retirer {pseudo} du groupe ? » : Échap, « Annuler », « Retirer » ; à trois clients, la boîte se ferme quand le participant part pendant qu'elle est ouverte. *(fait le 21/12 sous Windows)*

Depuis la `0.15.0-beta.1`, plus de fenêtre pour renommer un groupe, retirer un participant ou retirer une photo : T133.6 est remplacé par T258.2 de la [V1.15](../v1.15/manual-tests.md), et ce que T136.2 et T136.4 ont vu se refait avec T253.1 et T258.1.

T127.3 ne vaut plus pour l'emplacement des boutons (voir T136.1 à T136.3). Les essais qui suivent sont ceux de la recette T134. Aucun n'est fait côté macOS. Rangés par T134 dans l'ordre d'une seule séance : macOS d'abord (un client, deux clients, l'admin, puis client fermé et prototypes), Windows ensuite. Les numéros `TNNN.n` sont ceux des tâches. T116.6, T116.7, T118.5 à T118.9 se font avec les exemples du prototype (branche `proto/v1.8`) ; les autres avec le client `0.8.0-beta.1`.

### 1. macOS, client en paquet, un seul client

Client construit en paquet (`.app`), premier lancement sur ce Mac, un serveur local où l'on est admin.

- [ ] **T118.1** — macOS : au premier lancement, le système demande l'autorisation de notifier ; refusée, l'onglet « Notifications » le dit et ouvre les réglages du système.
- [ ] **T130.1** — macOS, client en paquet : la demande d'autorisation n'apparaît qu'une fois, au premier lancement ; refusée : « Ouvrir les réglages du système » ouvre le bon volet, et l'état se relit au retour ; une notification muette arrive fenêtre cachée ; un clic ramène la fenêtre et ouvre le lieu, réglages ouverts compris.
- [ ] **T123.1** — macOS, client en paquet : l'icône est dans la barre des menus ; son image suit hors vocal, en vocal, micro coupé, casque coupé ; son point suit les non-lus ; clic gauche : la fenêtre revient ; clic droit ou Contrôle-clic : le menu s'ouvre sous l'icône ; chaque entrée agit, même avec un panneau de réglages ou une demande de mot de passe ouverts.
- [ ] **T116.1** — macOS : l'icône est dans la barre des menus ; clic : la fenêtre revient ; clic droit : le menu.
- [ ] **T123.2** — macOS : fermer la fenêtre par la croix pendant un appel : l'appel continue et les messages restent non lus ; le Dock, l'icône, un second `open` et un lien `disvoice://` ramènent chacun la fenêtre à sa place, et le lieu affiché est alors marqué lu.
- [ ] **T116.2** — macOS : fermer la fenêtre par la croix pendant un appel : l'appel continue ; clic sur l'icône du Dock : la fenêtre revient à sa place.
- [ ] **T123.11** — macOS : fenêtre principale cachée et fenêtre d'un partage regardé visible : le clic du Dock ne ramène pas la fenêtre principale (limite connue de GPUI 0.2.2) ; l'icône et « Ouvrir Disvoice » la ramènent.
- [ ] **T123.4** — macOS : la pastille du Dock montre un nombre, « 99+ », « • », puis rien.
- [ ] **T116.4** — macOS et Windows : la pastille de l'icône du Dock ou de la barre des tâches montre un nombre, « 99+ », un point, puis rien.
- [ ] **T125.7** — Pastille de l'application (Dock ou barre des tâches) avec un message privé non lu, fenêtre en arrière-plan.
- [ ] **T123.5** — macOS, client en paquet : « Lancer au démarrage » inscrit et retire le client (Réglages > Général > Ouverture) ; après une réouverture de session avec « Démarrer réduit », seule l'icône apparaît (à vérifier : le lancement par `SMAppService` porte bien `keyAELaunchedAsLogInItem`, sinon « Démarrer réduit » ne s'applique jamais sous macOS) ; retiré dans les réglages du système, la case se décoche quand l'onglet est rouvert.
- [ ] **T116.5** — macOS et Windows : « Lancer Disvoice au démarrage de la session » coché, fermer puis rouvrir la session : le client démarre ; avec « Démarrer réduit » : icône seule. Retirer le lancement dans les réglages du système : la case se décoche.
- [ ] **T123.12** — macOS et Windows : un changement de « Lancer au démarrage » refusé par le système affiche « Le système a refusé ce changement. » à côté de la case, qui revient.
- [ ] **T123.10** — macOS et Windows : sans icône disponible, les réglages sont grisés avec « Indisponible sur ce système. », et la croix quitte.
- [ ] **T121.1** — Les deux nouveaux sons, à l'oreille (« Écouter ») : « Message privé » se distingue de « Mention », « Message » est nettement plus discret que les autres.
- [ ] **T121.2** — Onglet « Audio et micro », réglages avancés : les cinq catégories et les 21 sons sont lisibles en français et en anglais ; les sons d'une catégorie coupée sont atténués ; « Écouter » joue sur la sortie choisie, au volume réglé, en vocal et hors vocal, tout coupé et casque coupé.
- [ ] **T130.4** — Cloche barrée sur un lieu réglé sur « Rien », menu au clic droit d'un canal et d'une conversation, entrée du menu du serveur, onglet « Notifications », sons « Message » et « Message privé ».
- [ ] **T133.1** — Profil : taper un pseudo puis cliquer ailleurs ou Tab : enregistré, « Enregistré ✓ » 2 s à côté du champ ; passer à une autre application avec un pseudo à moitié tapé : rien n'est envoyé.
- [ ] **T133.2** — Accroche puis Entrée ; fermer les réglages avec un champ modifié : la valeur est enregistrée.
- [ ] **T133.3** — Pseudo déjà pris : le texte du refus à côté du champ, l'ancien pseudo revenu.
- [ ] **T129.3** — Onglet Profil : case « Refuser les messages privés », phrase sur le chiffrement, liste « Membres bloqués » avec avatars et « Débloquer », « Aucun membre bloqué. ».
- [ ] **T132.4** — « Masquer les photos » coché : initiales partout ; décoché : les tuiles reviennent sans relancer.

### 2. macOS, deux clients sur le même serveur

Deux identités (deux machines, ou un second client avec un autre dossier de données), puis une troisième pour les groupes.

- [ ] **T125.1** — Section « Messages privés » sous les salons : aspect des lignes (photo, extrait sur une ligne, pastille couleur mention), défilement avec plus de 50 conversations, « Voir plus ».
- [ ] **T125.2** — « × » de « Masquer » : visible, cliquable sans ouvrir la conversation, bulle « Masquer ».
- [ ] **T125.3** — En-tête « @ pseudo » et texte d'appel « Écrire à … » d'une conversation affichée.
- [ ] **T125.4** — Colonne de droite d'une conversation : les deux participants, avec leur statut.
- [ ] **T125.5** — Bouton « Envoyer un message privé » sur la fiche d'un autre, absent sur la mienne ; la fiche se ferme et la conversation s'affiche.
- [ ] **T125.6** — Chiffre « messages privés » en corail sur l'accueil, et entrée « {serveur} · {pseudo} » dans « On parle de vous ».
- [ ] **T127.1** — « + » montre la phrase sur le chiffrement et les membres en ligne ; un coché puis « Écrire » ouvre le message privé ; deux cochés puis « Créer le groupe » affichent le groupe « A, B » avec deux avatars.
- [ ] **T127.2** — Neuf membres cochés puis un dixième : la phrase de refus apparaît ; une recherche par pseudo liste les membres, la vider ramène ceux en ligne ; un coché hors ligne reste en tête.
- [ ] **T127.3** — Le gestionnaire voit « Ajouter », le crayon et « Retirer du groupe », un autre participant seulement « Quitter le groupe » ; renommer en « Raid » change le titre et ajoute la ligne discrète.
- [ ] **T127.4** — « Quitter le groupe » pose « Quitter ce groupe ? » ; « Annuler » ne fait rien ; « Quitter » retire le groupe chez moi et ajoute « X a quitté le groupe. » chez les autres.
- [ ] **T127.5** — Taper dans un groupe affiche « X écrit… » chez l'autre, qui disparaît environ 6 s après l'arrêt ou à l'envoi ; en Invisible hors vocal, rien n'apparaît.
- [ ] **T127.6** — « Vu » sous mon dernier message lu en message privé ; « Vu par a, b, c et 2 autres » en groupe ; un renommage met à jour « Vu par ».
- [ ] **T127.7** — Être retiré d'un groupe affiché ferme le fil, et le champ du nom ou la fenêtre d'ajout s'ils étaient ouverts.
- [ ] **T127.8** — Les lignes discrètes disparaissent après une reconnexion ou un changement de lieu ; l'extrait d'un groupe commence par « pseudo : ».
- [ ] **T129.1** — Fiche d'un membre qui refuse les messages privés, puis d'un membre banni : bouton grisé, texte dessous lisible.
- [ ] **T129.2** — Message privé avec un membre bloqué : le bandeau remplace la saisie, « Débloquer » est bien aligné, glisser un fichier ne fait rien, le menu d'un message n'offre ni « Répondre » ni « Modifier ».
- [ ] **T129.4** — Choix des membres : lignes grisées avec leur raison.
- [ ] **T133.4** — Aspect de « Amis en ligne » sur l'accueil calme et sur l'accueil chargé : photos, pastilles, « en vocal dans », « Voir tout ».
- [ ] **T133.5** — Clic sur un ami : le message privé s'ouvre ; messages privés désactivés : la fiche s'ouvre près du clic.
- [ ] **T133.7** — Clic sur « en vocal dans … » : rejoint le salon sans ouvrir le message privé.
- [ ] **T118.2** — macOS et Windows : une notification s'affiche pour un message privé, fenêtre cachée ; un clic ramène la fenêtre sur la conversation.
- [ ] **T118.3** — macOS et Windows : mode « Concentration » ou « Ne pas déranger » du système : rien ne s'affiche, et le client ne plante pas.

### 3. macOS, l'admin

Le client admin, le fichier de configuration du serveur ouvert à côté.

- [ ] **T132.1** — Tuile d'un serveur avec photo (coins arrondis, recadrage) : cartes de l'accueil, accueil calme, « Vos serveurs » (carte glissée comprise), en-tête du panneau des salons ; serveur hors ligne : sa dernière photo.
- [ ] **T132.2** — Fenêtre « Photo du serveur » (aperçu, boutons) en clair et en sombre, avec le sélecteur de fichiers du système ; absente pour un membre.
- [ ] **T132.3** — Onglet « Stockage » : lignes « Messages privés » et « Photo du serveur », les deux nettoyages côte à côte, aperçu puis confirmation de la purge.
- [ ] **T129.5** — Désactivation à chaud par la configuration, messages privés puis groupes seuls : section, « + » et conversation affichée partent ; réactivation : la liste revient.

### 4. macOS, client fermé : « Quitter », puis les exemples du prototype

Machine libre (rien d'autre ne tourne), branche `proto/v1.8`.

- [ ] **T123.3** — macOS : « Quitter » du menu de l'icône et Cmd+Q quittent le vocal, les autres voient le membre hors ligne, et le processus sort ; noter ce que fait Cmd+Q fenêtre cachée ; « Quitter » du Dock et la fermeture de session ferment le client.
- [ ] **T116.7** — macOS : `crates/client/examples/tray_probe/bundle.sh` puis `target/tray_probe/TrayProbe.app/Contents/MacOS/tray_probe --login-item` : noter si le système affiche une notification « élément de connexion ajouté » et si « TrayProbe » apparaît un instant dans Réglages > Général > Ouverture ; à la fin, il n'y figure plus.
- [ ] **T118.5** — macOS, exemple du prototype (branche `proto/v1.8`), machine libre : ouvrir le centre de notifications et répondre « Autoriser » à la demande de « NotifyProbe » laissée par l'agent (sinon : Réglages > Notifications > NotifyProbe, activer). Puis (si `target/notify_probe/NotifyProbe.app` n'existe plus : `crates/client/examples/notify_probe/bundle.sh`) `open -W -n --stdout /tmp/notify_probe.out target/notify_probe/NotifyProbe.app`, et lire `/tmp/notify_probe.out` : (a) état `authorized` avant et après, (b) ligne « (b) add: p50 …, p95 … » (critère : moins de 1 s au p95, 20 ok, 0 erreur) et « (b) delivered: 20 » ; les 20 bannières s'affichent sans son et disparaissent du centre de notifications à la fin. Si l'autorisation accordée n'affiche rien avec la signature ad hoc : le repli « Indisponible sur ce système. » est choisi.
- [ ] **T118.6** — macOS, après T118.5 : `open -W -n --stdout /tmp/notify_probe.out target/notify_probe/NotifyProbe.app --args --click 120`, cliquer la notification « Click this notification » dans les 120 s : la sortie contient « (d) delegate: opened notify_probe.20 » ; noter la valeur « main thread ».
- [ ] **T118.9** — macOS et Windows, exemple du prototype, « Ne pas déranger » ou « Concentration » du système actif : relancer T118.5 (ou T118.7) ; noter ce que le système affiche (rien à l'écran, notifications rangées dans le centre de notifications ou non, résumé à la sortie du mode), que les temps de (b) ne changent pas et que l'exemple ne plante pas. Puis `--click 120` pendant le mode : noter si la notification peut encore être ouverte depuis le centre et si le délégué la reçoit.

### 5. Windows, client du zip

Client lancé depuis le zip de la CI, deux écrans si possible, un second client (Mac) pour envoyer des messages. Refaire aussi sous Windows ce qui vaut pour les deux systèmes : T116.4, T116.5, T118.2, T118.3, T123.10, T123.12, et T125.7 dans la barre des tâches.

- [ ] **T123.6** — Windows : les essais T123.1 à T123.3 dans la zone de notification, sur un second écran aussi ; l'icône disparaît aussitôt après « Quitter » (pas d'icône fantôme) ; bulle d'aide au survol ; menu au clavier (Maj+F10) bien placé ; puis passer `HIDING` à `Minimize` et comparer (choix à valider par Bastien, avec T116.6).
- [ ] **T116.3** — Windows : les deux mêmes essais (zone de notification, barre des tâches), sur un second écran aussi.
- [ ] **T123.7** — Windows : la pastille de la barre des tâches montre un nombre, « 99+ », un point, rien ; elle revient après avoir caché puis rouvert ; fenêtre cachée, le point est sur l'icône de la zone de notification.
- [ ] **T116.9** — Windows : fenêtre cachée, la pastille des non-lus est visible sur l'icône de la zone de notification (le bouton de la barre des tâches n'existe plus).
- [ ] **T123.8** — Windows : « Lancer au démarrage » écrit la valeur `Run` avec `--autostart` ; le démarrage réduit marche, icône présente même si l'Explorateur tarde ; désactivé dans « Applications de démarrage » ou le Gestionnaire des tâches, la case se décoche ; la recocher lève la marque `StartupApproved`.
- [ ] **T123.9** — Windows : après un redémarrage de l'Explorateur, l'icône revient.
- [ ] **T116.8** — Windows : redémarrer l'Explorateur (Gestionnaire des tâches) client caché : l'icône revient dans la zone de notification.
- [ ] **T118.4** — Windows : la notification porte le nom et l'icône de Disvoice, client lancé depuis le zip.
- [ ] **T130.2** — Windows, toast : muet, au nom « Disvoice » ; un clic, depuis la bannière et depuis le centre de notifications, rouvre la fenêtre cachée et ouvre le lieu ; notifications coupées dans les réglages de Windows : « bloquées » ; centre vide après « Quitter ».
- [ ] **T130.3** — Windows, repli : passer `DELIVERY` à `Balloon`, la bulle est muette et son clic ouvre le lieu (choix à valider par Bastien).

### 6. Windows, exemples du prototype

Machine libre, branche `proto/v1.8`. T118.9 se refait ici avec T118.7.

- [ ] **T116.6** — Windows, exemple du prototype : `cargo run -p disvoice-client --example tray_probe` sur la branche `proto/v1.8`, machine libre ; relever (a) à (d) comme sous macOS ((d) sans relecture : regarder la pastille de la barre des tâches pendant la mesure). Pendant les 60 s de (c), un clic sur l'icône écrit « icon: click », un clic droit « icon: menu ». Refaire avec `-- --minimize` (repli : fenêtre réduite) et comparer ; si la fenêtre cachée ne revient pas à sa place ou pas devant, choisir le repli. Puis `-- --login-item` : les trois appels réussissent et l'état suit (valeur `DisvoiceTrayProbe` de `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` absente à la fin).
- [ ] **T118.7** — Windows, exemple du prototype, machine libre : `cargo run -p disvoice-client --example notify_probe -- --click 60` : noter « (a) setting », la ligne « (b) show » (moins de 1 s au p95, 20 sur 20), que les toasts sont muets et portent « Disvoice (notify_probe) » ; cliquer « Click this notification » : la sortie contient « (d) toast: activated notify_probe.20 ». À la fin, plus aucun toast de l'exemple dans le centre de notifications, et la clé `HKCU\Software\Classes\AppUserModelId\Disvoice.NotifyProbe` absente. Si un toast ne s'affiche pas ou que le clic n'arrive pas : repli bulle (T118.8).
- [ ] **T118.8** — Windows, repli : `cargo run -p disvoice-client --example notify_probe -- --balloon --click 30` : les bulles s'affichent sans son au-dessus de l'icône ; un clic sur la dernière écrit « (d) balloon: clicked » ; l'icône a disparu à la fin. Comparer à T118.7 et choisir.
## Choix à valider (V1.8)

Choix de cadrage du 19/12/2026, détail dans [decisions.md](decisions.md#v18--choix-du-cadrage). Dans « Réponse » : « ok », ou ce qu'il faut changer.

| Réf. | Choix | Réponse |
| --- | --- | --- |
| M1 | Expulsé : la spec dit « expulsé ou banni ». Une expulsion ne fait que déconnecter et ne laisse aucune trace : le membre revient quand il veut. Seul le bannissement met un message privé en lecture seule. | |
| M2 | Banni dans un groupe : les autres continuent ; si le banni était le gestionnaire, le plus ancien des autres le devient. Banni, il reste participant et compte dans les 10. Débanni, il retrouve le groupe, sans redevenir gestionnaire. | |
| M3 | Dernier participant : quand le dernier participant quitte, le groupe est supprimé avec ses messages et ses fichiers. | |
| M4 | Groupe réduit : un groupe à un ou deux participants reste un groupe ; il ne se fond pas dans le message privé de la même paire. | |
| M5 | Conversation vide : un message privé à deux n'apparaît chez l'autre qu'au premier message. Un groupe apparaît chez tous dès sa création. | |
| M6 | `@tous` : du texte ordinaire dans une conversation. | |
| M7 | Épingler : tout participant épingle et désépingle, 50 au plus par conversation. | |
| M8 | Admin : aucun droit en plus dans une conversation : il ne supprime pas le message d'un autre et ne retire pas la réaction d'un autre. | |
| M9 | GIF : un GIF envoyé dans une conversation n'entre pas dans la banque du serveur ; on envoie depuis la banque. | |
| M10 | Recherche : « Tout le serveur » ne parcourt aucune conversation. | |
| M11 | Choix des membres : le « + » montre les connectés ; les membres hors ligne se trouvent par une recherche par pseudo, 25 résultats au plus. | |
| M12 | Limites : 100 groupes au plus par membre, pour borner ce qu'un seul membre peut créer ; nom d'un groupe de 64 caractères au plus. | |
| M13 | Lignes d'un groupe : arrivée, départ, retrait et renommage s'affichent chez ceux qui ont le groupe ouvert et ne sont pas gardés dans l'historique. | |
| M14 | Accusés : pas de réglage pour ne pas envoyer d'accusé de lecture (la spec n'en demande pas) ; un Invisible hors vocal n'en publie pas, ni de « écrit… ». | |
| M15 | Fin d'un bannissement temporaire : rien ne l'annonce aux connectés ; la conversation redevient ouverte à la reconnexion ou en la rouvrant. Limite connue, écrite dans `docs/PROTOCOL.md`. | |
| M16 | Non-lus à la connexion : le serveur envoie les non-lus des 100 conversations les plus récentes ; au-delà, ils arrivent avec les pages de la liste, et la pastille peut donc sous-compter chez un membre qui a plus de 100 conversations non lues. | |
| M17 | Quota d'un participant parti : ses fichiers restent comptés dans son quota tant que le groupe les garde, alors qu'il ne peut plus les supprimer. | |
| M18 | Fichiers et mise en forme : dans une conversation, la mise en forme est toujours activée et tout participant envoie des fichiers, quel que soit le réglage des canaux. | |
| M19 | Rajouté à un groupe : il ne voit que depuis sa nouvelle arrivée, pas ce qu'il avait lu avant de partir. | |
| M20 | Groupe masqué : il ne revient qu'au message suivant d'un autre ; seul un message privé à deux se rouvre à la main (fiche, « + »). | |
| B1 | Page : la liste « Membres bloqués » est dans la page de profil, par serveur ; 100 bloqués au plus. | |
| B2 | Bloquer un admin : permis. | |
| B3 | Celui qui bloque : il ne peut plus écrire non plus dans ce message privé ; sa saisie est remplacée par « Vous avez bloqué {pseudo}. » et « Débloquer ». | |
| B4 | « écrit… » et « Vu » : coupés dans les deux sens entre deux membres dont l'un a bloqué l'autre. | |
| B5 | Groupe partagé : les messages du membre bloqué s'y affichent, sans notification, sans son et sans non-lu ; ils ne font pas revenir un groupe que j'ai masqué. | |
| B6 | « Refuser les messages privés » : gardé par le serveur, par serveur ; vaut aussi pour l'ajout à un groupe ; un message privé ouvert mais resté vide ne permet pas de passer outre ; un admin passe outre, d'après son rôle au moment de la requête ; celui qui refuse peut toujours écrire le premier. | |
| B7 | Désactivation : messages privés ou groupes désactivés = cachés, refusés et gardés, comme les parties du profil en V1.7 (F312) ; la rétention continue de s'appliquer pendant ce temps. | |
| B8 | Ce qui laisse deviner un blocage : le bloqué reçoit « MP impossible. », le même refus que pour un membre qui refuse les messages privés ; mais la fiche qui propose encore « Envoyer un message privé », et les « Vu » qui s'arrêtent, peuvent le lui faire deviner. | |
| N1 | Niveaux : gardés par le client seul ; défaut « Mentions seulement » ; une conversation sans réglage vaut « Tout », sauf serveur réglé sur « Rien ». | |
| N2 | Premier plan : ni notification ni son quand la fenêtre est devant et que le lieu est affiché ; à l'inverse, un lieu n'est marqué lu que dans ce cas (F324), canaux compris. C'est un changement pour le son de mention (F115), qui jouait toujours. | |
| N3 | `@tous` : case « Me notifier pour @tous », cochée par défaut. | |
| N4 | Onglet : un onglet « Notifications » dans les réglages ; la case de F216 y déménage. | |
| N5 | Aperçu : 100 caractères au plus. | |
| N6 | Répondre : pas de réponse depuis la notification ; un clic ouvre le lieu. | |
| N7 | Historique : seuls les messages reçus en direct préviennent ; rien pour ce qui est arrivé pendant que le client était fermé. | |
| N8 | Case générale : « Notifications système », cochée par défaut, coupe toutes les notifications du système sans toucher aux sons. | |
| A1 | Icône : présente tant que le client tourne, que la croix réduise ou non. | |
| A2 | Clics : clic gauche = ouvrir, clic droit = menu. Repli du prototype : le menu au clic. | |
| A3 | Pastille : le nombre compte mentions personnelles, réponses et messages privés ; un point pour de simples non-lus. | |
| A4 | Démarrage : la case montre l'état du système, pas un réglage gardé par le client. | |
| A5 | Pas d'icône : là où le système n'offre pas l'icône, la croix quitte. | |
| S1 | « Écouter » : joue quels que soient les interrupteurs et le statut. | |
| S2 | Priorité : un seul son par message : « Message privé », sinon « Mention », sinon « Message ». | |
| S3 | « Message » : à la moitié du volume des autres. | |
| S4 | Rangement : « déplacé dans mon salon » et « déplacé hors de mon salon » dans « Arrivées et départs » ; « partage arrêté par un admin » dans « Partage d'écran » ; « profil modifié par un admin » dans « Actions d'admin ». | |
| P1 | Forme : la spec dit « ronde » et « barre des serveurs ». Il n'y a plus de barre des serveurs depuis la V1.4, et les initiales d'un serveur sont un carré aux coins arrondis : la photo garde cette forme, là où les initiales sont dessinées. | |
| P2 | Serveur hors ligne : le client garde sur son disque la dernière photo reçue de chaque serveur, pour l'accueil. | |
| P3 | Quota : dans le quota total seulement ; une ligne à elle dans la vue du stockage. | |
| P4 | Réglage : « Masquer les photos de profil » devient « Masquer les photos ». | |
| P5 | Désactivation : par le fichier de configuration seulement, comme `[profile]`. | |
| G1 | Rétention : mêmes durées que F258 ; les épinglés sont épargnés. Comme tout participant épingle, un membre peut ainsi soustraire jusqu'à 50 messages par conversation à la rétention et à la purge. | |
| G2 | Sauvegarde : pas de copie de la base avant une purge de messages privés. | |
| G3 | Autres nettoyages : « vider un canal » et « fichiers anciens » ne touchent à aucune conversation. | |
| G4 | Outils : le MCP, le bot et la ligne de commande n'ouvrent ni ne lisent aucune conversation. | |
| G5 | Ligne du stockage : la spec dit « poids global » ; la ligne donne aussi le nombre de conversations, de messages et de fichiers, sans rien d'autre. | |
| H1 | Tri : le serveur donne, à la connexion, les 200 membres avec qui j'ai le plus échangé en message privé à deux ; les groupes ne comptent pas. | |
| H2 | Deux serveurs : une même personne présente sur deux serveurs apparaît deux fois. | |
| H3 | Clic : ouvre le message privé ; la fiche si les messages privés sont désactivés ou refusés. | |
| H4 | Enregistrement : à la sortie du champ ou sur Entrée ; la photo garde son aperçu et son « Enregistrer ». | |
