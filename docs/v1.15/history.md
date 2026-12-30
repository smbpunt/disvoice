# Disvoice V1.15 — Tâches terminées

Partie V1.15 de [HISTORY.md](../HISTORY.md).

## Étape 144

- [x] **T254** — Client : en-tête et maison (dev junior, simple).
  - **Fait le 30/12/2026** : maison dans la barre du haut (`views/home_button.rs`), posée à part de la recherche ; « ← Accueil » supprimé du panneau des canaux et de l'écran hors ligne ; bandeaux du serveur, du canal, d'un message privé et de la vue d'appel à 68 pixels (mesure `banner`).
  - **Exigences** : F165 : `the_house_replaces_the_back_link`, `the_keyboard_reaches_the_house_of_a_server` ; F589 : `the_house_is_left_of_the_centred_search`, `the_house_keeps_its_place_offline`, `the_house_leads_home_by_click_and_keyboard` ; F590 : `the_banners_have_one_height`, `the_call_banner_cuts_nothing`.
  - **Limites** : rien vu à l'écran ; les tests de hauteur lisent les mesures et le texte des vues, pas un rendu ; la maison ne déplace pas la fenêtre d'après le code seulement (T254.2).
  - **Revue** : `code-review medium` par un agent Opus, deux remarques, corrigées : Tab faisait sortir de la saisie vers la maison (`tab_stays_in_the_composer_of_a_channel_alone`).
