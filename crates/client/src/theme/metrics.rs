//! Text sizes, weights, radii, spacings and dimensions, taken from the
//! mockup. The same in every theme.

use gpui::{FontWeight, Pixels, px};

/// Text sizes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextSizes {
    /// Initials of a small avatar (10).
    pub(crate) micro: Pixels,
    /// Badges and small captions (11).
    pub(crate) xs: Pixels,
    /// Section titles in capitals, counters (12).
    pub(crate) caption: Pixels,
    /// Secondary text, dates, chips (13).
    pub(crate) sm: Pixels,
    /// Regular interface text (14).
    pub(crate) md: Pixels,
    /// List rows, messages (15).
    pub(crate) lg: Pixels,
    /// Title of a card or window (17).
    pub(crate) xl: Pixels,
    /// Title of a page or section, big two-tone title (22).
    pub(crate) title: Pixels,
    /// Figure of the home strip (44).
    pub(crate) figure: Pixels,
    /// Home greeting, two-tone (56).
    pub(crate) display: Pixels,
    /// Initials of an avatar of the call view (40).
    pub(crate) avatar: Pixels,
    /// Channel name at the top of the call view (34).
    pub(crate) call_title: Pixels,
}

/// Weights of the embedded Geist (F159).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Weights {
    /// 400.
    pub(crate) regular: FontWeight,
    /// 500.
    pub(crate) medium: FontWeight,
    /// 600.
    pub(crate) semibold: FontWeight,
}

/// Corner radii.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Radii {
    /// Small mark, checkbox (4).
    pub(crate) xs: Pixels,
    /// Chip, small button (8).
    pub(crate) sm: Pixels,
    /// List row, tab (10).
    pub(crate) md: Pixels,
    /// Button, field (12).
    pub(crate) lg: Pixels,
    /// Initials tile, icon button, menu (14).
    pub(crate) xl: Pixels,
    /// Card (18).
    pub(crate) card: Pixels,
    /// Panel, modal window (22).
    pub(crate) panel: Pixels,
}

/// Spacings (inner margins, gaps).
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

/// Dimensions of elements and columns.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sizes {
    /// Thin stroke of panels, cards and fields.
    pub(crate) border: Pixels,
    /// Strong stroke: ring of the speaker, edge of a badge.
    pub(crate) border_thick: Pixels,
    /// Height of a text line of a field.
    pub(crate) line: Pixels,
    /// Caret of an input field.
    pub(crate) caret: Pixels,
    /// Small icon (state of a participant).
    pub(crate) icon_sm: Pixels,
    /// Icon of a button.
    pub(crate) icon: Pixels,
    /// Large icon (home).
    pub(crate) icon_lg: Pixels,
    /// Status badge.
    pub(crate) dot: Pixels,
    /// Avatar of a participant in the channel list.
    pub(crate) avatar_sm: Pixels,
    /// Initials tile of a server.
    pub(crate) tile: Pixels,
    /// Minimum height of a counter badge.
    pub(crate) pill: Pixels,
    /// Height of the header of the other screens ("Vos serveurs").
    pub(crate) header: Pixels,
    /// Height of the banners over the columns of a server: server, channel,
    /// private message, call view (F590). `header` stays that of the other
    /// screens.
    pub(crate) banner: Pixels,
    /// House of the top row, side (F589).
    pub(crate) home_button: Pixels,
    /// Logo of the top bar (F163, F164), square.
    pub(crate) logo: Pixels,
    /// Width of the channels column (and of the home panel).
    pub(crate) channels_column: Pixels,
    /// Width of the settings tabs column.
    pub(crate) settings_column: Pixels,
    /// Width of a modal window.
    pub(crate) dialog: Pixels,
    /// Width of the port field.
    pub(crate) port_field: Pixels,
    /// Width of the name of a shortcut.
    pub(crate) shortcut_label: Pixels,
    /// Width of the mark of a channel ("#").
    pub(crate) channel_mark: Pixels,
    /// Indent of participants and shares under their channel.
    pub(crate) indent: Pixels,
    /// Indent of a channel's settings in the administration.
    pub(crate) admin_indent: Pixels,
    /// Least width of a name or text to confirm in the admin menu (F272).
    pub(crate) admin_text_min: Pixels,
    /// Reading width of the home.
    pub(crate) page: Pixels,
    /// Reading width of the settings.
    pub(crate) settings_page: Pixels,
    /// Greatest height of a long list of the settings, which scrolls by itself.
    pub(crate) settings_list: Pixels,
    /// Preview of the theme (F494).
    pub(crate) theme_preview: (Pixels, Pixels),
    /// Width of the window this preview stands for.
    pub(crate) previewed_window: Pixels,
    /// Height of the scrolling lists of a modal window.
    pub(crate) dialog_list: Pixels,
    /// Thickness of a slider bar (R6).
    pub(crate) slider_track: Pixels,
    /// Round handle of a slider, and height of the clickable area.
    pub(crate) slider_handle: Pixels,
    /// Square button of the mockup (`Main`, `Appel`), side: settings,
    /// room chat, "Plus d'options" (R2, R3); also my avatar of the
    /// top bar.
    pub(crate) square_button: Pixels,
    /// Icon of a square button.
    pub(crate) square_icon: Pixels,
    /// Height of the microphone level bar.
    pub(crate) meter: Pixels,
    /// Width and height of a toggle.
    pub(crate) switch: (Pixels, Pixels),
    /// Width of the voice volume slider of the call bar (F182).
    pub(crate) call_volume: Pixels,
    /// Width under which this slider does not shrink: below that, the
    /// buttons of the call bar wrap.
    pub(crate) call_volume_min: Pixels,
    /// Minimum width of the link status in the call bar,
    /// cut beyond.
    pub(crate) call_link_min: Pixels,
    /// Width and height under which the main window does not
    /// shrink, measured on screen: in a server, between the
    /// rooms and members columns, the call bar fits on two
    /// lines without its buttons overflowing.
    pub(crate) window_min: (Pixels, Pixels),
    /// Same for the separate window of the YouTube player: over its bar,
    /// 200 × 200 points at least are left for it (F532).
    pub(crate) player_window_min: (Pixels, Pixels),
    /// Avatar of the author of a mention, tile of a server badge (home).
    pub(crate) avatar_md: Pixels,
    /// Avatar of a "En direct" card of the calm home.
    pub(crate) avatar_lg: Pixels,
    /// Reading width of the home (F167 to F171).
    pub(crate) home_page: Pixels,
    /// Minimum width of a server card of the home (F169).
    pub(crate) home_card: Pixels,
    /// Width of the "On parle de vous" column (F170).
    pub(crate) mention_column: Pixels,
    /// Minimum width of a "En direct" card (F171).
    pub(crate) live_card: Pixels,
    /// Maximum lines of the text of a mention of the home (F170).
    pub(crate) mention_lines: usize,
    /// Reading width of "Vos serveurs", wider for the cards
    /// side by side (F173).
    pub(crate) library_page: Pixels,
    /// Width of a card of "Vos serveurs" (F174).
    pub(crate) library_card: Pixels,
    /// Least and largest width of the panel on the right of the administration
    /// page (F576).
    pub(crate) admin_panel: (Pixels, Pixels),
    /// Part of the window it takes between the two.
    pub(crate) admin_panel_share: f32,
    /// Least width of a window that has it beside the list.
    pub(crate) admin_panel_beside: Pixels,
    /// Width of the dropdown of a setting in it.
    pub(crate) channel_setting: Pixels,
    /// Width of the category of a channel to create (F582).
    pub(crate) admin_new_parent: Pixels,
    /// Width of the colour of a role to create (F592).
    pub(crate) admin_new_color: Pixels,
    /// Most that the roles of a member take of their row in the administration
    /// (F616).
    pub(crate) admin_member_roles: Pixels,
    /// Width of the menu of a folder (F176).
    pub(crate) folder_menu: Pixels,
    /// Width of the menu of a message (F226).
    pub(crate) message_menu: Pixels,
    /// Least width of the list of a dropdown (F484).
    pub(crate) select_menu: Pixels,
    /// Height of a value of a dropdown.
    pub(crate) select_row: Pixels,
    /// Avatar of the call view (F181).
    pub(crate) avatar_xl: Pixels,
    /// Badge of the muted microphone or headset pictogram on an avatar of the
    /// call view (F181).
    pub(crate) avatar_badge: Pixels,
    /// Accent ring around the speaker, in the call view
    /// (F181).
    pub(crate) ring: Pixels,
    /// Width of the online members column (F183).
    pub(crate) members_column: Pixels,
    /// Least height of the rows of a queue, under what plays (F562).
    pub(crate) queue_rows_min: Pixels,
}

/// Opacities of a whole element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Opacities {
    /// Hovered button.
    pub(crate) hover: f32,
    /// Inactive button.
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
            banner: px(68.),
            home_button: px(38.),
            logo: px(30.),
            channels_column: px(248.),
            settings_column: px(220.),
            dialog: px(460.),
            port_field: px(110.),
            shortcut_label: px(224.),
            channel_mark: px(14.),
            indent: px(26.),
            admin_indent: px(22.),
            admin_text_min: px(160.),
            page: px(720.),
            settings_page: px(760.),
            settings_list: px(240.),
            theme_preview: (px(300.), px(200.)),
            previewed_window: px(1200.),
            dialog_list: px(320.),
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
            player_window_min: (px(560.), px(440.)),
            avatar_md: px(36.),
            avatar_lg: px(56.),
            home_page: px(1240.),
            home_card: px(300.),
            mention_column: px(340.),
            live_card: px(420.),
            mention_lines: 2,
            library_page: px(1080.),
            library_card: px(320.),
            admin_panel: (px(400.), px(560.)),
            admin_panel_share: 0.32,
            admin_panel_beside: px(1140.),
            channel_setting: px(176.),
            admin_new_parent: px(134.),
            admin_new_color: px(112.),
            admin_member_roles: px(320.),
            folder_menu: px(220.),
            message_menu: px(200.),
            select_menu: px(160.),
            select_row: px(32.),
            avatar_xl: px(132.),
            avatar_badge: px(34.),
            ring: px(3.),
            members_column: px(248.),
            queue_rows_min: px(120.),
        }
    }
}
