//! Tailles de texte, graisses, rayons, espacements, dimensions, ombres et
//! polices, relevés sur la maquette. Les mêmes en clair et en sombre, sauf
//! la couleur des ombres.

use gpui::{BoxShadow, FontWeight, Pixels, Rgba, point, px};

/// Tailles de texte.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextSizes {
    /// Initiales d'un petit avatar (10).
    pub(crate) micro: Pixels,
    /// Pastilles et petites légendes (11).
    pub(crate) xs: Pixels,
    /// Titres de section en capitales, compteurs (12).
    pub(crate) caption: Pixels,
    /// Texte secondaire, dates, puces (13).
    pub(crate) sm: Pixels,
    /// Texte courant de l'interface (14).
    pub(crate) md: Pixels,
    /// Lignes des listes, messages (15).
    pub(crate) lg: Pixels,
    /// Titre d'une carte ou d'une fenêtre (17).
    pub(crate) xl: Pixels,
    /// Titre d'une page ou d'une section, grand titre en deux tons (22).
    pub(crate) title: Pixels,
    /// Chiffre de la bande de l'accueil (44).
    pub(crate) figure: Pixels,
    /// Bonjour de l'accueil, en deux tons (56).
    pub(crate) display: Pixels,
    /// Initiales d'un avatar de la vue d'appel (40).
    pub(crate) avatar: Pixels,
    /// Nom du salon en tête de la vue d'appel (34).
    pub(crate) call_title: Pixels,
}

/// Graisses de Geist embarquées (F159).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Weights {
    /// 400.
    pub(crate) regular: FontWeight,
    /// 500.
    pub(crate) medium: FontWeight,
    /// 600.
    pub(crate) semibold: FontWeight,
}

/// Rayons des coins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Radii {
    /// Petite marque, case (4).
    pub(crate) xs: Pixels,
    /// Puce, petit bouton (8).
    pub(crate) sm: Pixels,
    /// Ligne d'une liste, onglet (10).
    pub(crate) md: Pixels,
    /// Bouton, champ (12).
    pub(crate) lg: Pixels,
    /// Tuile d'initiales, bouton d'icône, menu (14).
    pub(crate) xl: Pixels,
    /// Carte (18).
    pub(crate) card: Pixels,
    /// Panneau, fenêtre bloquante (22).
    pub(crate) panel: Pixels,
}

/// Espacements (marges intérieures, écarts).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spacing {
    /// 2.
    pub(crate) hair: Pixels,
    /// 4.
    pub(crate) xs: Pixels,
    /// 6.
    pub(crate) sm: Pixels,
    /// 8.
    pub(crate) md: Pixels,
    /// 10.
    pub(crate) lg: Pixels,
    /// 12.
    pub(crate) xl: Pixels,
    /// 16.
    pub(crate) x2l: Pixels,
    /// 20.
    pub(crate) x3l: Pixels,
    /// 24.
    pub(crate) x4l: Pixels,
    /// 32.
    pub(crate) x5l: Pixels,
}

/// Dimensions des éléments et des colonnes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sizes {
    /// Trait fin des panneaux, des cartes et des champs.
    pub(crate) border: Pixels,
    /// Trait appuyé : anneau de celui qui parle, bord d'une pastille.
    pub(crate) border_thick: Pixels,
    /// Hauteur d'une ligne de texte d'un champ.
    pub(crate) line: Pixels,
    /// Curseur d'un champ de saisie.
    pub(crate) caret: Pixels,
    /// Petite icône (état d'un participant).
    pub(crate) icon_sm: Pixels,
    /// Icône d'un bouton.
    pub(crate) icon: Pixels,
    /// Grande icône (accueil).
    pub(crate) icon_lg: Pixels,
    /// Pastille d'état.
    pub(crate) dot: Pixels,
    /// Avatar d'un participant dans la liste des salons.
    pub(crate) avatar_sm: Pixels,
    /// Tuile d'initiales d'un serveur.
    pub(crate) tile: Pixels,
    /// Hauteur minimale d'une pastille de compteur.
    pub(crate) pill: Pixels,
    /// Hauteur d'une barre d'en-tête (chat, serveur).
    pub(crate) header: Pixels,
    /// Logo de la barre du haut (F163, F164), carré.
    pub(crate) logo: Pixels,
    /// Largeur de la colonne des canaux (et du panneau de l'accueil).
    pub(crate) channels_column: Pixels,
    /// Largeur de la colonne des onglets des réglages.
    pub(crate) settings_column: Pixels,
    /// Largeur d'une fenêtre bloquante.
    pub(crate) dialog: Pixels,
    /// Largeur du menu d'administration.
    pub(crate) dialog_wide: Pixels,
    /// Largeur du champ du port.
    pub(crate) port_field: Pixels,
    /// Largeur du nom d'un raccourci.
    pub(crate) shortcut_label: Pixels,
    /// Largeur de la marque d'un canal (« # »).
    pub(crate) channel_mark: Pixels,
    /// Retrait des participants et des partages sous leur canal.
    pub(crate) indent: Pixels,
    /// Retrait des réglages d'un canal dans l'administration.
    pub(crate) admin_indent: Pixels,
    /// Largeur de lecture de l'accueil.
    pub(crate) page: Pixels,
    /// Largeur de lecture des réglages.
    pub(crate) settings_page: Pixels,
    /// Hauteur des listes défilantes d'une fenêtre bloquante.
    pub(crate) dialog_list: Pixels,
    /// Hauteur du corps du menu d'administration.
    pub(crate) admin_body: Pixels,
    /// Épaisseur de la barre d'un curseur (R6).
    pub(crate) slider_track: Pixels,
    /// Poignée ronde d'un curseur, et hauteur de la zone où l'on clique.
    pub(crate) slider_handle: Pixels,
    /// Bouton carré de la maquette (`Main`, `Appel`), côté : réglages,
    /// chat du salon, « Plus d'options » (R2, R3) ; aussi mon avatar de la
    /// barre du haut.
    pub(crate) square_button: Pixels,
    /// Icône d'un bouton carré.
    pub(crate) square_icon: Pixels,
    /// Hauteur de la barre de niveau du micro.
    pub(crate) meter: Pixels,
    /// Largeur et hauteur d'une bascule.
    pub(crate) switch: (Pixels, Pixels),
    /// Largeur du curseur du volume des voix de la barre d'appel (F182).
    pub(crate) call_volume: Pixels,
    /// Largeur sous laquelle ce curseur ne descend pas : en dessous, les
    /// boutons de la barre d'appel passent à la ligne.
    pub(crate) call_volume_min: Pixels,
    /// Largeur minimale de l'état de la liaison dans la barre d'appel,
    /// coupé au-delà.
    pub(crate) call_link_min: Pixels,
    /// Largeur et hauteur sous lesquelles la fenêtre principale ne
    /// descend pas, relevées à l'écran : dans un serveur, entre les
    /// colonnes des salons et des membres, la barre d'appel tient sur deux
    /// lignes sans que ses boutons débordent.
    pub(crate) window_min: (Pixels, Pixels),
    /// Avatar de l'auteur d'une mention, tuile d'une pastille de serveur
    /// (accueil).
    pub(crate) avatar_md: Pixels,
    /// Avatar d'une carte « En direct » de l'accueil calme.
    pub(crate) avatar_lg: Pixels,
    /// Largeur de lecture de l'accueil (F167 à F171).
    pub(crate) home_page: Pixels,
    /// Largeur minimale d'une carte de serveur de l'accueil (F169).
    pub(crate) home_card: Pixels,
    /// Largeur de la colonne « On parle de vous » (F170).
    pub(crate) mention_column: Pixels,
    /// Largeur minimale d'une carte « En direct » (F171).
    pub(crate) live_card: Pixels,
    /// Lignes au plus du texte d'une mention de l'accueil (F170).
    pub(crate) mention_lines: usize,
    /// Largeur de lecture de « Vos serveurs », plus large pour les cartes
    /// côte à côte (F173).
    pub(crate) library_page: Pixels,
    /// Largeur d'une carte de « Vos serveurs » (F174).
    pub(crate) library_card: Pixels,
    /// Largeur du menu d'un dossier (F176).
    pub(crate) folder_menu: Pixels,
    /// Width of the menu of a message (F226).
    pub(crate) message_menu: Pixels,
    /// Avatar de la vue d'appel (F181).
    pub(crate) avatar_xl: Pixels,
    /// Pastille du pictogramme micro ou casque coupé sur un avatar de la
    /// vue d'appel (F181).
    pub(crate) avatar_badge: Pixels,
    /// Anneau d'accent autour de celui qui parle, dans la vue d'appel
    /// (F181).
    pub(crate) ring: Pixels,
    /// Largeur de la colonne des membres en ligne (F183).
    pub(crate) members_column: Pixels,
}

/// Opacités d'un élément entier.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Opacities {
    /// Bouton survolé.
    pub(crate) hover: f32,
    /// Bouton inactif.
    pub(crate) disabled: f32,
}

impl Opacities {
    pub(crate) fn new() -> Self {
        Self {
            hover: 0.85,
            disabled: 0.45,
        }
    }
}

/// Ombres : couleur du thème, géométrie de la maquette.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shadows {
    /// Carte (`0 10px 30px -18px`, 0,3).
    pub(crate) card: BoxShadow,
    /// Élément flottant (`0 24px 50px -20px`, 0,35).
    pub(crate) floating: BoxShadow,
}

/// Familles de polices.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fonts {
    /// Police de l'interface, embarquée (F159).
    pub(crate) ui: &'static str,
    /// Chasse fixe (empreintes, journaux), celle du système.
    pub(crate) mono: &'static str,
    /// Code des messages (F192) : Geist Mono, embarquée. L'italique des
    /// messages est celui de Geist (`ui`), embarqué aussi.
    pub(crate) code: &'static str,
}

impl TextSizes {
    pub(crate) fn new() -> Self {
        Self {
            micro: px(10.),
            xs: px(11.),
            caption: px(12.),
            sm: px(13.),
            md: px(14.),
            lg: px(15.),
            xl: px(17.),
            title: px(22.),
            figure: px(44.),
            display: px(56.),
            avatar: px(40.),
            call_title: px(34.),
        }
    }
}

impl Weights {
    pub(crate) fn new() -> Self {
        Self {
            regular: FontWeight::NORMAL,
            medium: FontWeight::MEDIUM,
            semibold: FontWeight::SEMIBOLD,
        }
    }
}

impl Radii {
    pub(crate) fn new() -> Self {
        Self {
            xs: px(4.),
            sm: px(8.),
            md: px(10.),
            lg: px(12.),
            xl: px(14.),
            card: px(18.),
            panel: px(22.),
        }
    }
}

impl Spacing {
    pub(crate) fn new() -> Self {
        Self {
            hair: px(2.),
            xs: px(4.),
            sm: px(6.),
            md: px(8.),
            lg: px(10.),
            xl: px(12.),
            x2l: px(16.),
            x3l: px(20.),
            x4l: px(24.),
            x5l: px(32.),
        }
    }
}

impl Sizes {
    pub(crate) fn new() -> Self {
        Self {
            border: px(1.),
            border_thick: px(2.),
            line: px(20.),
            caret: px(2.),
            icon_sm: px(14.),
            icon: px(16.),
            icon_lg: px(22.),
            dot: px(12.),
            avatar_sm: px(22.),
            tile: px(44.),
            pill: px(20.),
            header: px(52.),
            logo: px(30.),
            channels_column: px(248.),
            settings_column: px(220.),
            dialog: px(460.),
            dialog_wide: px(640.),
            port_field: px(110.),
            shortcut_label: px(224.),
            channel_mark: px(14.),
            indent: px(26.),
            admin_indent: px(22.),
            page: px(720.),
            settings_page: px(760.),
            dialog_list: px(320.),
            admin_body: px(440.),
            slider_track: px(4.),
            slider_handle: px(16.),
            square_button: px(44.),
            square_icon: px(18.),
            meter: px(8.),
            switch: (px(32.), px(18.)),
            call_volume: px(200.),
            call_volume_min: px(120.),
            call_link_min: px(64.),
            window_min: (px(860.), px(600.)),
            avatar_md: px(36.),
            avatar_lg: px(56.),
            home_page: px(1240.),
            home_card: px(300.),
            mention_column: px(340.),
            live_card: px(420.),
            mention_lines: 2,
            library_page: px(1080.),
            library_card: px(320.),
            folder_menu: px(220.),
            message_menu: px(200.),
            avatar_xl: px(132.),
            avatar_badge: px(34.),
            ring: px(3.),
            members_column: px(248.),
        }
    }
}

impl Shadows {
    /// Ombres de la couleur `color` (sans opacité).
    pub(crate) fn new(color: Rgba) -> Self {
        let shadow = |y: f32, blur: f32, spread: f32, a: f32| BoxShadow {
            color: Rgba { a, ..color }.into(),
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(spread),
        };
        Self {
            card: shadow(10., 30., -18., 0.3),
            floating: shadow(24., 50., -20., 0.35),
        }
    }
}

impl Fonts {
    pub(crate) fn new() -> Self {
        Self {
            ui: crate::fonts::FAMILY,
            mono: MONO,
            code: crate::fonts::MONO_FAMILY,
        }
    }
}

/// Chasse fixe du système : « Menlo » n'existe que sous macOS.
#[cfg(target_os = "macos")]
const MONO: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO: &str = "DejaVu Sans Mono";
