//! Application model, without interface or network: added servers, displayed
//! screen, server and channel, add form, blocking windows, composer, history
//! pagination, voice, audio settings, identity, administration and files.
//!
//! It receives the user's actions and the servers' events, and returns the
//! effects to execute ([`Command`]). The state of each server (channels,
//! messages, unreads) stays the manager's, read through [`ServerStates`].

mod about;
mod admin;
mod alerts;
mod asked;
pub(crate) mod attach;
pub(crate) mod bodies;
mod chat;
mod events;
mod follow;
pub(crate) mod gifs;
mod home;
mod identity;
mod input;
mod interface;
mod jump;
mod library;
pub(crate) mod member_card;
mod mentions;
mod message_menu;
mod moderation;
mod navigation;
mod nickname;
pub(crate) mod photo_wants;
pub(crate) mod photos;
pub(crate) mod pins;
mod presence;
pub(crate) mod profile;
mod reactions;
pub(crate) mod replies;
pub(crate) mod search;
mod servers;
mod settings;
pub(crate) mod share;
mod share_events;
pub(crate) mod share_viewer;
mod shortcuts;
mod side;
mod slot;
pub(crate) mod storage;
pub(crate) mod transfers;
mod voice;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;

use disvoice_protocol::{ChannelId, SpeakingState};

use super::about::AboutInfo;
use super::audio_prefs::AudioPrefs;
use super::command::Command;
use super::composer::{Arrow, Composer};
use super::field_text::Revisions;
use super::focus::{Direction, FocusMove};
use super::form::AddServerForm;
use super::intent::Intent;
use super::interface_prefs::{Appearance, InterfacePrefs};
use super::modal::Modals;
use super::panels::Panel;
use super::states::ServerStates;
use super::thread::Thread;
use super::time::TimeZoneChoice;
use crate::audio::{InputError, Level, MicTestAction, MicTestPhase, NoiseStatus};
use crate::i18n::{Lang, Translated};
use crate::server_list::ServerList;
use crate::servers::{ServerId, VoiceStatus};
pub(crate) use bodies::Place;
#[cfg(test)]
pub(crate) use bodies::analyse;
pub(crate) use mentions::{candidates, mentions_me};
pub(crate) use navigation::{Pane, Screen};
pub(crate) use presence::STATUSES;
use settings::Grip;
pub(crate) use share::{Outgoing, PickerStage, ShareEvent, ShareModel, Watching};
pub(crate) use shortcuts::WatchRequest;
pub(crate) use slot::Slot;
pub(crate) use voice::{AudioPlan, server_muted};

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
    pub(crate) notice: Option<Translated>,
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
    /// System appearance; dark until the interface
    /// has given it.
    system_appearance: Appearance,
    /// Expanded mentions and last visit of the home (F167, F170).
    pub(crate) home: home::HomeMemory,
    /// Arrangement of "Your servers" and what the tab has in progress (F173).
    pub(crate) shelf: library::Shelf,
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
    /// Files attached to the drafts (F235).
    pub(crate) attached: attach::Attached,
    /// Files sent, edited, downloaded (F237, F238, F243).
    pub(crate) files: transfers::FilesState,
    /// My chosen status, last reading of the system, status menu (F284).
    pub(crate) presence: presence::Presence,
    /// My picture being sent from the "Profile" tab (F298).
    pub(crate) profile: profile::ProfileWork,
}

impl AppModel {
    /// Model at launch, with the list of registered servers (F05).
    pub(crate) fn new(saved: ServerList, zone: TimeZoneChoice) -> Self {
        Self {
            saved,
            slots: Vec::new(),
            screen: Screen::Home,
            form: None,
            modals: Modals::default(),
            composer: Composer::default(),
            drafts: HashMap::new(),
            notice: None,
            nickname_notes: Vec::new(),
            zone,
            revisions: Revisions::default(),
            storage: storage::StorageState::default(),
            panel: None,
            prefs: AudioPrefs::default(),
            voice_links: HashMap::new(),
            speaking: SpeakingState::Silent,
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
            alerts: alerts::AlertMemory::default(),
            about: AboutInfo::default(),
            data_dir: PathBuf::new(),
            interface: InterfacePrefs::default(),
            system_lang: Lang::Fr,
            system_appearance: Appearance::Dark,
            home: home::HomeMemory::default(),
            shelf: library::Shelf::default(),
            bodies: bodies::Bodies::default(),
            thread: Thread::default(),
            reacting: super::reactions::ReactUi::default(),
            side: side::SideColumn::default(),
            message_menu: message_menu::MessageMenu::default(),
            attached: attach::Attached::default(),
            files: transfers::FilesState::default(),
            presence: presence::Presence::default(),
            profile: profile::ProfileWork::default(),
        }
    }

    /// Applies a user action. As long as a blocking window
    /// or the add form is open, only their actions count.
    pub(crate) fn handle_intent(
        &mut self,
        intent: Intent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !self.accepts(&intent)
            || self.message_menu_takes(&intent)
            || self.status_menu_takes(&intent)
        {
            return Vec::new();
        }
        self.close_menus_for(&intent);
        let shown = self.current();
        let form = self.keyboard_form();
        let audio_tab = self.wants_level();
        // The thread's position changes no avatar: its rows drawn do.
        let scrolled = matches!(intent, Intent::ThreadScrolled(_));
        let mut commands = self.dispatch(intent, states);
        commands.extend(self.follow_voice(states));
        self.remember_room(states);
        self.shown_changed(shown);
        commands.extend(self.settle_thread(states));
        self.settle_message_menu(states);
        // Audio tab left (closing, other tab): the microphone test
        // stops, even if the audio chain continues for voice (F127).
        if audio_tab && !self.wants_level() && self.mic_test != MicTestPhase::Idle {
            commands.push(Command::MicTest(MicTestAction::Cancel));
        }
        if self.keyboard_form() != form {
            self.focus_moved = None;
        }
        commands.extend(self.end_rename_out_of_focus());
        commands.extend(self.share_reconcile(states));
        if !scrolled {
            commands.extend(self.settle_photos(states));
        }
        commands
    }

    /// Any other action closes the server menu (F65) and the library's;
    /// the share window that moves, what the system says and the reports
    /// of what the screen drew are not one.
    fn close_menus_for(&mut self, intent: &Intent) {
        let keeps = matches!(
            intent,
            Intent::ToggleServerMenu | Intent::PlaceViewerWindow(_) | Intent::SystemAppearance(_)
        );
        if !keeps && !intent.reports_drawing() {
            self.server_menu = None;
            self.shelf.close_menu_unless(intent);
        }
    }

    fn dispatch(&mut self, intent: Intent, states: &dyn ServerStates) -> Vec<Command> {
        if self.handled_by_suggestions(&intent, states) {
            return Vec::new();
        }
        match intent {
            Intent::Edit(field, text) => self.edit(field, text),
            Intent::Submit(field) => self.submit(field, states),
            Intent::Cancel => self.cancel(states),
            Intent::DismissOutside => self.dismiss_outside(states),
            Intent::FocusNext(field) => self.move_focus(field, Direction::Next),
            Intent::FocusPrevious(field) => self.move_focus(field, Direction::Previous),
            Intent::ArrowUp(field) => self.arrow(field, Arrow::Up, states),
            Intent::ArrowDown(field) => self.arrow(field, Arrow::Down, states),
            Intent::PickSuggestion(index) => self.pick_suggestion(index, states),
            Intent::Caret(field, caret) => self.caret(field, caret),
            Intent::Format(button, selection) => self.format(button, selection, states),
            Intent::OpenAddServer => self.open_add_server(),
            Intent::ConfirmAddServer => self.confirm_add_server(states),
            Intent::OpenInvite(link) => self.open_invite(&link, states),
            Intent::InviteCopied => self.invite_copied(),
            Intent::ConfirmPassword => self.confirm_password(),
            Intent::SelectServer(id) => self.select_server(id, states),
            Intent::OpenHome => self.open_home(),
            Intent::OpenServers => self.open_servers(),
            Intent::OpenCall => self.open_call(states),
            Intent::OpenHomeCard(id) => self.open_home_card(id, states),
            Intent::Reconnect(id) => self.reconnect(id),
            Intent::RemoveServer(id) => self.ask_removal(id),
            Intent::ConfirmRemoveServer => self.confirm_removal(),
            Intent::SelectChannel(channel) => self.select_channel(channel, states),
            Intent::LoadOlder => self.load_older(states),
            Intent::LoadNewer => self.load_newer(states),
            Intent::JumpToMessage(channel, message) => {
                self.jump_to_message(channel, message, states)
            }
            Intent::BackToLatest => self.back_to_latest(states),
            Intent::ThreadScrolled(reading) => self.thread_scrolled(reading, states),
            Intent::SendDraft => self.send_draft(states),
            Intent::StartEdit(id) => self.start_edit(id, states),
            Intent::DeleteMessage(id) => self.delete_message(id, states),
            Intent::RevealSpoiler(id, spoiler) => self.reveal_spoiler(id, spoiler, states),
            Intent::TrustCertificate => self.trust_certificate(),
            Intent::RejectCertificate => self.reject_certificate(),
            Intent::DismissNotice => self.dismiss_notice(),
            Intent::JoinVoice(channel) => self.join_voice(channel, states),
            Intent::LeaveVoice => self.leave_voice(states),
            Intent::ToggleMic => self.toggle_mic(states),
            Intent::ToggleDeafen => self.toggle_deafen(),
            Intent::Slide(slider, point) => self.slide(slider, point),
            Intent::ReleaseSlider(slider) => self.release_slider(slider),
            Intent::PlaceViewerWindow(placement) => self.place_viewer_window(placement),
            Intent::OpenSettings => self.open_settings(),
            Intent::ShowSettingsTab(tab) => self.show_settings_tab(tab, states),
            Intent::FilterLogs(filter) => self.filter_logs(filter),
            Intent::ToggleAdvancedAudio => self.toggle_advanced_audio(),
            Intent::ClickVersion(clicks) => self.click_version(clicks),
            Intent::ExportLogs(dir) => self.export_logs(dir),
            Intent::ToggleServerMenu => self.toggle_server_menu(states),
            Intent::SelectInput(choice) => self.select_input(choice),
            Intent::SelectOutput(choice) => self.select_output(choice),
            Intent::SetNoiseReduction(level) => self.set_noise_reduction(level),
            Intent::SetActivation(activation) => self.set_activation(activation),
            Intent::StartKeyCapture => self.start_key_capture(),
            Intent::CaptureKey(press) => self.capture_key(&press),
            Intent::CaptureMouse(button, modifiers) => self.capture_mouse(button, modifiers),
            Intent::ModifiersChanged(held) => self.modifiers_changed(&held),
            Intent::EditShortcut(line) => self.edit_shortcut(line),
            Intent::ClearShortcut(line) => self.clear_shortcut(line),
            Intent::StartMicTest => vec![Command::MicTest(MicTestAction::Start)],
            Intent::StopMicTest => vec![Command::MicTest(MicTestAction::Stop)],
            Intent::ToggleEchoCancellation => self.toggle_echo_cancellation(),
            Intent::Cues(action) => self.cues_intent(action),
            Intent::SetTheme(theme) => self.set_theme(theme),
            Intent::SetLanguage(language) => self.set_language(language),
            Intent::SystemAppearance(appearance) => self.system_appearance_changed(appearance),
            Intent::PathChosen(path) => self.path_chosen(&path),
            Intent::ExportIdentity => self.export_identity(),
            Intent::ImportIdentity => self.import_identity(),
            Intent::ConfirmImport => self.confirm_import(),
            Intent::OpenAdminToken => self.open_token(states),
            Intent::RedeemToken => self.redeem_token(),
            Intent::Admin(action) => self.admin(action, states),
            Intent::Moderate(action) => self.moderate(action, states),
            Intent::Share(action) => self.share_intent(action, states),
            Intent::OpenHomeChannel(id, channel) => self.open_home_channel(id, channel, states),
            Intent::JoinFromHome(id, channel) => self.join_from_home(id, channel, states),
            Intent::ShowAllMentions => self.show_all_mentions(),
            Intent::Library(action) => self.library_intent(action),
            Intent::React(action) => self.react(action, states),
            Intent::Pins(action) => self.pins_intent(action, states),
            Intent::Reply(action) => self.reply_intent(action, states),
            Intent::Search(action) => self.search_intent(action, states),
            Intent::MessageMenu(action) => self.message_menu_intent(action, states),
            Intent::Files(action) => self.files_intent(action, states),
            Intent::Gifs(action) => self.gifs_intent(action, states),
            Intent::Storage(action) => self.storage_intent(action, states),
            Intent::Profile(action) => self.profile_intent(action, states),
            Intent::MemberCard(action) => self.member_card_intent(action, states),
        }
    }

    /// Displayed server and its displayed channel.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        let slot = self.slot(self.selected()?)?;
        Some((slot.id, slot.channel?))
    }
}
