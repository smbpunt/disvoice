# Disvoice V1.5 — Essais à la main

Partie V1.5 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 9. V1.5

Une séance, à faire sur la V1.5 complète (`0.5.0-beta.2`). Rien ici n'est vérifié. Les cases « Revu » sont à Bastien.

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
| T69.1 | Remplacé par T71.6 et T71.7 (la barre est dans la rangée du haut depuis T71). | Écart : RS1, corrigé |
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

### T71 — barre de titre et recherche (F220, F228)

Rien n'a été vu à l'écran ; le code de Windows n'est compilé que par la CI. **À faire en premier** : si la fenêtre ne se déplace plus ou ne se ferme plus, le reste de la séance est gêné.

| N° | Essai | Revu |
| --- | --- | --- |
| T71.1 | Mac : glisser la fenêtre par toute la hauteur de la rangée du haut, autour du champ et des onglets ; elle suit la souris dès le départ ; un clic bref ne la déplace pas. Double-clic sur la rangée : agrandit (ou réduit, selon le réglage du système). | |
| T71.2 | Mac : les trois boutons du système répondent sur toute leur surface, rien de cliquable dessous ; ils sont un peu au-dessus du centre de la rangée : dire si cela convient. Plein écran : pas de place vide à gauche, puis retour. | |
| T71.3 | Windows : glisser et double-clic sur la rangée ; réduire, agrandir puis restaurer (l'icône change), fermer (rouge au survol) ; boutons collés en haut à droite ; redimensionnement par les bords, ombre. | |
| T71.4 | Mac et Windows : champ, onglets, engrenage et avatar se cliquent sans déplacer la fenêtre ; un clic dans la rangée n'enlève pas le focus de la zone d'écriture. | |
| T71.5 | Réglages, ajout d'un serveur, sélecteur de partage ouverts : la fenêtre se déplace encore, ses boutons marchent (Windows : non assombris) ; les onglets et le champ restent inactifs. Réglages : bande vide en haut, les boutons du système n'y recouvrent rien. | |
| T71.6 | Fenêtre étroite (860 px) : barre lisible, centrée, sans chevauchement. Thème clair et sombre. Fenêtres du partage d'écran : barre native gardée. | |
| T71.7 | Recherche : invite « Rechercher dans {serveur} » ; barre absente sur l'accueil et « Vos serveurs » ; Entrée ouvre les résultats, pastilles en haut ; un clic sur « Tout le serveur » relance tout de suite. | |
| T71.8 | Échap et « Fermer » : colonne rendue aux membres, barre vidée, focus à la zone d'écriture. Un caractère : « Tapez au moins deux caractères. ». Changement de canal : résultats gardés ; changement de serveur : résultats fermés, barre vidée. | |
| T71.9 | Mac : pendant un long glisser de la fenêtre en appel vocal, le client ne plante pas et les journaux ne se remplissent pas d'erreurs. | |

### T72 — raccourcis de saisie (F225)

Rien n'a été vu à l'écran ; les liaisons de Windows ne sont compilées que par la CI. À faire dans la zone d'écriture, la barre de recherche, le formulaire d'ajout d'un serveur et un champ de mot de passe.

| N° | Essai | Revu |
| --- | --- | --- |
| T72.1 | Mac, par mot : ⌥← / ⌥→, avec ⇧ la sélection, ⌥⌫ et ⌥Suppr. Aucun n'est pris par le système. | |
| T72.2 | Mac, par ligne et par texte : ⌘← / ⌘→, ⌘↑ / ⌘↓, avec ⇧ la sélection ; ⌘⌫ au milieu puis au début d'une ligne ; Maj+Début / Maj+Fin. | |
| T72.3 | Windows : Ctrl+← / Ctrl+→ (début du mot suivant), avec Maj la sélection, Ctrl+Retour arrière, Ctrl+Suppr, Début / Fin, Ctrl+Début / Ctrl+Fin, Ctrl+Z, Ctrl+Y. | |
| T72.4 | Annuler : une phrase tapée part d'un seul ⌘Z ; après ⌘Z puis une frappe, ⇧⌘Z ne fait rien ; gras par ⌘B, complétion `@pseudo`, `:nom`, emoji du sélecteur : un ⌘Z chacun ; après un message envoyé, ⌘Z ne rend rien. | |
| T72.5 | Accent mort (`^` puis `e`), accent par appui long, méthode de saisie : ⌘Z ne laisse pas de `^` seul et annule avec le mot autour. | |
| T72.6 | Double-clic sur un mot, un emoji, un signe, une ligne vide (rien) ; triple-clic sur une ligne de la zone d'écriture ; double-clic dans un mot de passe : tout est sélectionné, et ⌥← va au bout du champ. | |
| T72.7 | Rien de perdu : ⌘B, ⌘I, Maj+Entrée, Entrée, ↑ / ↓ dans la liste des pseudos et entre les lignes, Échap, Début / Fin. | |
| T72.8 | Long paragraphe replié : ⌘← va au début du paragraphe et ⌘⌫ efface jusque-là (ligne écrite, pas ligne affichée) : dire si cela convient. | |

### T73 — actions d'un message (F226, F227)

Rien n'a été vu à l'écran. Deux clients : alice (admin) et bob (membre).

| N° | Essai | Revu |
| --- | --- | --- |
| T73.1 | Survol : la barre d'icônes apparaît en haut à droite du message survolé seulement, sans bouger le texte ni changer la hauteur ; essayer un message d'une ligne, une réponse (ligne citée) et le premier message visible. Infobulles de Réagir, Répondre, Modifier et « … » (« Plus »). | |
| T73.2 | Clic droit sur un message, puis « … » : le menu s'ouvre près du pointeur ; près du bord bas ou droit de la fenêtre, il bascule et reste visible ; tout en haut du fil, il passe par-dessus la rangée du haut et reste cliquable. | |
| T73.3 | Contenu du menu : icônes, ordre, séparateur, « Supprimer » en rouge. Bob sur son message, bob sur celui d'alice, alice, message épinglé (« Désépingler »), hors ligne. Comparer les icônes à Lucide. | |
| T73.4 | Fermeture : un choix, un clic à côté (sur une pastille ou un lien : rien d'autre ne se passe), un clic droit sur un autre message (son menu s'ouvre), Échap avec le focus dans la zone d'écriture (le menu d'abord), la molette, un changement de canal ou de serveur. | |
| T73.5 | Pavé tactile du Mac : clic droit à deux doigts, le menu reste ouvert (il ne se referme pas tout seul). | |
| T73.6 | « Copier le texte » sur un message avec `**gras**` et `||spoiler||`, puis coller ailleurs : le texte tel qu'écrit. | |
| T73.7 | Les clics d'avant marchent : liens, spoilers, pastilles et leur infobulle, ligne citée, y compris sous le coin de la barre quand elle est cachée ; un clic dans un interstice de la barre ne fait rien. | |
| T73.8 | Fenêtre immobile, menu ouvert ou non : rien ne se redessine (critère de T56). Sous Windows : clic droit, presse-papiers, icônes. | |

### Retours de la séance (10/12/2026)

Écarts relevés par Bastien en lançant le client `0.5.0-beta.1`. RS1, RS3 et RS4 sont corrigés dans la `0.5.0-beta.2` (T71 à T73) ; RS2 est mis de côté.

- **RS1 — Recherche** (corrigé par T71, essais T71.1 à T71.9) : le champ est écrasé (une trentaine de pixels, on ne lit que « Re… »). La barre n'a qu'une largeur maximale, le champ part d'une largeur nulle et la place libre de l'en-tête va à la note vide après le nom du canal (`views/search_results.rs`, `views/chat.rs`). Les pastilles « Ce canal » / « Tout le serveur » n'ont pas non plus leur place dans l'en-tête. Décision, revue par Bastien le même jour sur une maquette : la barre de recherche va dans la barre de titre de la fenêtre, centrée, avec l'invite « Rechercher dans {serveur} », cachée sur l'accueil. Les résultats restent dans la colonne de droite ; les pastilles de portée sont en haut des résultats, et un clic relance la recherche affichée. La barre de titre native de la fenêtre disparaît : les boutons de la fenêtre se fondent dans la rangée du haut (F228). F220 est modifiée (T71). Une première décision (loupe dans l'en-tête, champ dans la colonne de droite) est abandonnée.
- **RS2 — Messages épinglés** : ne pas afficher le bouton de l'en-tête quand le canal n'a aucun épinglé. Le client ne connaît ce nombre qu'en ouvrant la liste (`FetchPins`) : il faut un changement de protocole. Mis de côté, noté dans [IDEAS.md](../IDEAS.md).
- **RS3 — Saisie** (corrigé par T72, essais T72.1 à T72.8) : les champs doivent se comporter comme n'importe quel champ texte du système. Il manque le déplacement, la sélection et l'effacement par mot (⌥ + flèches et ⌥⌫ sur Mac, Ctrl sur Windows), par ligne et par texte sur Mac (⌘ + flèches, ⌘⌫, ⌘↑ / ⌘↓), Maj + Début / Fin, annuler et rétablir (⌘Z, ⇧⌘Z ; Ctrl+Z, Ctrl+Y), le double-clic sur un mot et le triple-clic sur une ligne. Logique dans `client-core` (`app/text_field.rs`), raccourcis dans `crates/client/src/keys.rs`. Vaut pour tous les champs : zone d'écriture, recherche, formulaires.
- **RS4 — Actions d'un message** (corrigé par T73, essais T73.1 à T73.8) : « Réagir », « Répondre », « Modifier », « Épingler », « Supprimer » en liens texte prennent trop de place. Décision, sur le modèle de Discord :
  - au survol, une petite barre d'icônes flotte en haut à droite du message, par-dessus son coin : Réagir (icône d'emoji), Répondre, Modifier, puis « … » qui ouvre le menu ci-dessous ; chaque icône a son infobulle ;
  - un clic droit sur le message ouvre un menu avec toutes les actions permises, icône et texte : Réagir, Répondre, Modifier, Épingler ou Désépingler, Copier le texte, puis Supprimer à part, en rouge ;
  - « Copier le texte » est une action nouvelle, demandée par Bastien : elle copie le texte du message tel qu'écrit (signes de mise en forme compris), dans le presse-papiers, pour tout lecteur ;
  - les droits ne changent pas : une action interdite n'apparaît ni dans la barre ni dans le menu.

Écarts relevés par Bastien sous Windows sur la `0.5.0-beta.2` (même jour), non corrigés :

- **RS5 — Boutons du partage regardé** : « Plein écran », « Ouvrir dans une fenêtre » et « Ne plus regarder » débordent de la vue d'appel à droite (« Ne plus regarde » coupé sous la colonne des membres), fenêtre de 1100 px de large.
- **RS6 — Boutons de la fenêtre sous Windows** (suite de T71) : réduire, agrandir et fermer ne sont pas collés au coin en haut à droite, ils flottent dans la rangée du haut ; pas dans le style de Windows. Ils sont aussi trop hauts : respecter les conventions de Windows sur la taille de leur rectangle.
- **RS7 — « Plein écran »** du partage regardé ne fait rien sous Windows.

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

Tous les choix marqués « à valider par Bastien » dans [v1.5/decisions.md](decisions.md) (« V1.5 — choix du cadrage », T57, T56, « V1.5 — en cours de route » de T58 à T69), une ligne chacun. Le détail est dans DECISIONS.md. Cocher, ou écrire la réponse dans la case.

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
| R10 | Ordre des actions : Réagir, Répondre, Modifier, Épingler, Supprimer ; ligne citée atténuée au-dessus de l'en-tête (T68). | Changé : T73 |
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
| C1 | Barre dans la rangée du haut de la fenêtre (T71, à la place de l'en-tête du chat), résultats à la place des membres, « Ce canal » par défaut ; résultats gardés au changement de canal (cadrage, T69). | Changé : T71 |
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
| C13 | Barre de 340 px, jamais moins de 200 (T71) ; textes « Rechercher dans {serveur} », « Résultats », « Recherche… », « Recherche impossible : {raison} » (T69, T71). | Changé : T71 |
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
