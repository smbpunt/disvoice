//! Application model, without interface or network: added servers, displayed
//! screen, server and channel, add form, blocking windows, composer, history
//! pagination, voice, audio settings, identity, administration and files.
//!
//! It receives the user's actions and the servers' events, and returns the
//! effects to execute ([`Command`]). The state of each server (channels,
//! messages, unreads) stays the manager's, read through [`ServerStates`].

mod about;
pub(crate) mod admin;
pub(crate) mod admin_theme;
mod alerts;
mod asked;
pub(crate) mod attach;
pub(crate) mod autostart;
mod blocking;
pub(crate) mod bodies;
pub(crate) mod bubble;
mod bubble_places;
mod chat;
pub(crate) mod desktop;
pub(crate) mod direct;
mod dispatch;
mod event_alerts;
mod events;
mod follow;
pub(crate) mod friends;
pub(crate) mod gallery;
mod gestures;
pub(crate) mod gifs;
pub(crate) mod groups;
mod home;
mod identity;
mod input;
mod interface;
mod jump;
pub(crate) mod launcher;
mod launcher_actions;
mod launcher_events;
mod library;
mod link_previews;
mod lost_rights;
pub(crate) mod member_card;
pub(crate) mod member_picker;
mod mentions;
mod message_menu;
mod moderation;
pub(crate) mod mosaic;
mod navigation;
mod nickname;
pub(crate) mod notifications;
pub(crate) mod participant_menu;
pub(crate) mod photo_wants;
pub(crate) mod photos;
pub(crate) mod pins;
pub(crate) mod playback;
mod playback_admin;
mod presence;
pub(crate) mod preview_settings;
mod priority;
mod priority_settings;
pub(crate) mod profile;
mod reactions;
pub(crate) mod replies;
pub(crate) mod search;
mod select;
pub(crate) mod server_photo;
pub(crate) mod server_theme;
mod servers;
mod settings;
pub(crate) mod share;
mod share_change;
mod share_events;
pub(crate) mod share_viewer;
mod share_watch;
mod shortcuts;
mod side;
mod slot;
pub(crate) mod storage;
pub(crate) mod themes;
pub(crate) mod transfers;
pub(crate) mod typing;
mod unheard;
mod video_admin;
mod video_follow;
mod voice;
pub(crate) mod watched;
pub(crate) mod webcam;
mod webcam_events;
pub(crate) mod webcams_seen;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::PathBuf;

use disvoice_protocol::{ChannelId, SpeakingState};

use super::about::AboutInfo;
use super::audio_prefs::AudioPrefs;
use super::command::Command;
use super::composer::Composer;
use super::field_text::Revisions;
use super::focus::FocusMove;
use super::form::AddServerForm;
use super::intent::Intent;
use super::interface_prefs::{Appearance, InterfacePrefs};
use super::modal::Modals;
use super::panels::Panel;
use super::states::ServerStates;
use super::themes::Themes;
use super::thread::Thread;
use super::time::TimeZoneChoice;
use crate::audio::{InputError, Level, MicTestAction, MicTestPhase, NoiseStatus};
use crate::i18n::{Lang, Translated};
use crate::server_list::ServerList;
use crate::servers::{ServerId, VoiceStatus};
pub(crate) use alerts::{Addressing, MessagePlace, message_cue};
pub(crate) use bodies::Place;
#[cfg(test)]
pub(crate) use bodies::analyse;
pub(crate) use launcher_events::{LauncherEvent, LauncherNeeds, Previewed, TabBlock};
pub(crate) use launcher_events::{definitions, paces};
pub(crate) use mentions::{candidates, mentions_me};
pub(crate) use navigation::{Pane, Screen};
pub(crate) use presence::STATUSES;
use settings::Grip;
pub use share::OwnShare;
pub(crate) use share::{Outgoing, SentSound, ShareEvent, ShareModel};
pub(crate) use shortcuts::WatchRequest;
pub(crate) use slot::Slot;
pub(crate) use voice::{AudioPlan, mic_lock};
pub(crate) use webcam_events::WebcamEvent;

/// Interface state.
#[derive(Debug, Clone)]
pub(crate) struct AppModel {
    pub(crate) saved: ServerList,
    pub(crate) slots: Vec<Slot>,
    /// Displayed screen: home (where the client opens), "Your servers" or
    /// a server (F164, F165).
    pub(crate) screen: Screen,
    pub(crate) form: Option<AddServerForm>,
    pub(crate) modals: Modals,
    /// Composer of the displayed channel.
    pub(crate) composer: Composer,
    /// Drafts of the other channels, kept while they are hidden.
    drafts: HashMap<(ServerId, ChannelId), String>,
    pub(crate) notices: super::notice::NoticeBoard,
    /// Neutral lines, one per server: my nickname changed while I was
    /// offline (F283).
    pub(crate) nickname_notes: Vec<(ServerId, Translated)>,
    pub(crate) zone: TimeZoneChoice,
    revisions: Revisions,
    /// Storage requests numbered, cleanup awaited, clock (F255, F256).
    pub(crate) storage: storage::StorageState,
    /// Open panel (settings, administration, identity...).
    pub(crate) panel: Option<Panel>,
    /// Persisted audio settings.
    pub(crate) prefs: AudioPrefs,
    /// Last voice transport state of each server.
    pub(crate) voice_links: HashMap<ServerId, VoiceStatus>,
    /// Is anyone speaking, according to voice activation (F25)?
    pub(crate) speaking: SpeakingState,
    /// Server asked for my priority, its end not told yet (F441).
    priority_asked: Option<ServerId>,
    /// Microphone level, when the audio chain runs (F20).
    pub(crate) level: Option<Level>,
    /// Last refusal of the push-to-talk key listening (F103).
    pub(crate) input_error: Option<InputError>,
    /// Last refusal of the microphone and headset shortcuts listening
    /// (F145, same permission as F103).
    pub(crate) shortcut_error: Option<InputError>,
    /// Number of inputs of the push-to-talk key and the shortcuts
    /// (F100, F143): a new input retries a refused listening.
    pub(crate) input_attempt: u64,
    /// Actual step of the microphone test, published by the audio chain (F127).
    pub(crate) mic_test: MicTestPhase,
    /// Noise reduction state, published by the audio chain (F126).
    pub(crate) noise_status: NoiseStatus,
    /// The microphone was muted before muting the headset (F21).
    muted_before_deafen: bool,
    /// Public key of the identity, displayed in its panel (F03).
    pub(crate) public_key: String,
    /// Server whose menu on the name is open (F65).
    pub(crate) server_menu: Option<ServerId>,
    /// Held slider (click or drag in progress) and its value at press.
    grip: Option<Grip>,
    /// Last field Tab led to (F71), forgotten when the displayed
    /// form changes.
    pub(crate) focus_moved: Option<FocusMove>,
    /// Outgoing and watched screen share (F117–F125).
    pub(crate) share: ShareModel,
    pub(crate) webcam: webcam::WebcamModel,
    /// Player of the YouTube videos of my channel (F530 to F536).
    pub(crate) playback: playback::PlaybackModel,
    /// Launcher, if it is open (F448).
    pub(crate) launcher: Option<launcher::Launcher>,
    /// What the event banners keep (F134).
    alerts: alerts::AlertMemory,
    /// Build and system, for "About" and the export (F147,
    /// F148).
    pub(crate) about: AboutInfo,
    /// Client data folder (F147).
    pub(crate) data_dir: PathBuf,
    /// Theme and language chosen (F161, F186).
    pub(crate) interface: InterfacePrefs,
    /// System language, resolved; French until the interface
    /// has given it.
    system_lang: Lang,
    /// The themes that can be applied (F493), the imported ones included.
    pub(crate) themes: Themes,
    pub(crate) theme_work: themes::ThemeWork,
    /// System appearance; dark until the interface
    /// has given it.
    system_appearance: Appearance,
    /// Expanded mentions and last visit of the home (F167, F170).
    pub(crate) home: home::HomeMemory,
    /// "Amis en ligne" of the home (F375).
    pub(crate) friends: friends::FriendsMemory,
    /// Arrangement of "Your servers" and what the tab has in progress (F173).
    pub(crate) shelf: library::Shelf,
    /// The name changed in place and what waits for a second press (F568,
    /// F569).
    pub(crate) gestures: gestures::Gestures,
    /// Parsed text of the messages of the displayed channel and revealed spoilers
    /// (F190 to F194, F200).
    pub(crate) bodies: bodies::Bodies,
    /// Thread of the displayed channel: at the bottom or not, message targeted by a jump
    /// (F214, F35).
    pub(crate) thread: Thread,
    /// Emoji picker and reactions tooltip (F203, F208).
    pub(crate) reacting: super::reactions::ReactUi,
    /// Right column, members or pinned, and pinned tracking.
    pub(crate) side: side::SideColumn,
    /// Menu of a message, open or not (F226).
    pub(crate) message_menu: message_menu::MessageMenu,
    /// The open dropdown (F484).
    pub(crate) select: select::SelectMenu,
    /// Files attached to the drafts (F235).
    pub(crate) attached: attach::Attached,
    /// Files sent, edited, downloaded (F237, F238, F243).
    pub(crate) files: transfers::FilesState,
    /// My chosen status, last reading of the system, status menu (F284).
    pub(crate) presence: presence::Presence,
    /// My picture being sent from the "Profile" tab (F298).
    pub(crate) profile: profile::ProfileWork,
    /// The window and the system's desktop integration (F324, F350).
    pub(crate) desktop: desktop::DesktopState,
    /// Alert "nobody hears you" on screen (F445).
    unheard: Option<unheard::UnheardAlert>,
    /// Alerts "nobody hears you" received, shared with the test.
    #[cfg(test)]
    pub(crate) unheard_alerts: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Pages of my conversations and excerpts of their rows (F323).
    pub(crate) direct: direct::DirectMemory,
    /// Notification settings, levels and authorization (F341 to F349).
    pub(crate) notifications: notifications::NotificationsState,
    /// The last picture of each server of the list (F363).
    pub(crate) server_photos: super::server_photos::ServerPhotos,
    /// The picture of a server being sent (F361).
    pub(crate) server_photo_work: server_photo::ServerPhotoWork,
    /// Themes being given to their servers (F506).
    pub(crate) admin_themes: admin_theme::AdminThemes,
}

impl AppModel {
    /// Model at launch, with the list of registered servers (F05) and the
    /// themes at hand.
    pub(crate) fn new(saved: ServerList, zone: TimeZoneChoice, themes: Themes) -> Self {
        Self {
            saved,
            slots: Vec::new(),
            screen: Screen::Home,
            form: None,
            modals: Modals::default(),
            composer: Composer::default(),
            drafts: HashMap::new(),
            notices: super::notice::NoticeBoard::default(),
            nickname_notes: Vec::new(),
            zone,
            revisions: Revisions::default(),
            storage: storage::StorageState::default(),
            panel: None,
            prefs: AudioPrefs::default(),
            voice_links: HashMap::new(),
            speaking: SpeakingState::Silent,
            priority_asked: None,
            level: None,
            input_error: None,
            shortcut_error: None,
            input_attempt: 0,
            mic_test: MicTestPhase::Idle,
            noise_status: NoiseStatus::AsChosen,
            muted_before_deafen: false,
            public_key: String::new(),
            server_menu: None,
            grip: None,
            focus_moved: None,
            share: ShareModel::default(),
            webcam: webcam::WebcamModel::default(),
            playback: playback::PlaybackModel::default(),
            launcher: None,
            alerts: alerts::AlertMemory::default(),
            about: AboutInfo::default(),
            data_dir: PathBuf::new(),
            interface: InterfacePrefs::default(),
            system_lang: Lang::Fr,
            themes,
            theme_work: themes::ThemeWork::default(),
            system_appearance: Appearance::Dark,
            home: home::HomeMemory::default(),
            friends: friends::FriendsMemory::default(),
            shelf: library::Shelf::default(),
            gestures: gestures::Gestures::default(),
            bodies: bodies::Bodies::default(),
            thread: Thread::default(),
            reacting: super::reactions::ReactUi::default(),
            side: side::SideColumn::default(),
            message_menu: message_menu::MessageMenu::default(),
            select: select::SelectMenu::default(),
            attached: attach::Attached::default(),
            files: transfers::FilesState::default(),
            presence: presence::Presence::default(),
            profile: profile::ProfileWork::default(),
            desktop: desktop::DesktopState::default(),
            unheard: None,
            #[cfg(test)]
            unheard_alerts: std::sync::Arc::default(),
            direct: direct::DirectMemory::default(),
            notifications: notifications::NotificationsState::default(),
            server_photos: super::server_photos::ServerPhotos::default(),
            server_photo_work: server_photo::ServerPhotoWork::default(),
            admin_themes: admin_theme::AdminThemes::default(),
        }
    }

    /// Applies a user action. As long as a blocking window
    /// or the add form is open, only their actions count.
    pub(crate) fn handle_intent(
        &mut self,
        intent: Intent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        // What the player says several times a second is no gesture: nothing
        // open is in its way, nothing else follows it.
        if let Intent::Playback(report) = &intent
            && report.is_report()
        {
            return self.playback_intent(*report, states);
        }
        let intent = self.resolve_choice(intent);
        let intent = match self.take_gesture(intent, states) {
            ControlFlow::Continue(intent) => intent,
            ControlFlow::Break(commands) => return commands,
        };
        // The windows of the player are not under what is open in this one.
        if !self.playback.acts_apart(&intent) {
            if !self.accepts(&intent)
                || self.select_takes(&intent)
                || self.message_menu_takes(&intent)
                || self.status_menu_takes(&intent)
                || self.share_menu_takes(&intent)
            {
                return Vec::new();
            }
            self.close_menus_for(&intent);
        }
        let (shown, hidden) = (self.current(), self.page_over_the_chat());
        let audio_tab = self.wants_level();
        let profile_draft = self.profile_draft(states);
        // The thread's position changes no avatar: its rows drawn do.
        let scrolled = matches!(intent, Intent::ThreadScrolled(_));
        let mut commands = self.dispatch(intent, states);
        commands.extend(self.follow_voice(states));
        self.remember_room(states);
        self.shown_changed(shown);
        commands.extend(self.settle_thread(states));
        self.read_once_uncovered(hidden, &mut commands, states);
        commands.extend(self.profile_left(profile_draft, states));
        self.settle_menus(states);
        self.settle_removal(states);
        commands.extend(self.settle_gestures(states));
        // Audio tab left (closing, other tab): the microphone test
        // stops, even if the audio chain continues for voice (F127).
        if audio_tab && !self.wants_level() && self.mic_test != MicTestPhase::Idle {
            commands.push(Command::MicTest(MicTestAction::Cancel));
        }
        let form = self.keyboard_form();
        self.focus_moved = self.focus_moved.filter(|moved| Some(moved.form) == form);
        commands.extend(self.share_reconcile(states));
        if !scrolled {
            commands.extend(self.settle_photos(states));
        }
        commands
    }
}
