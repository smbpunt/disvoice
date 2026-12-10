//! Modèle de l'application, sans interface ni réseau : serveurs ajoutés,
//! écran, serveur et canal affichés, formulaire d'ajout, fenêtres
//! bloquantes, zone d'écriture, pagination de l'historique, vocal, réglages
//! audio, identité et administration.
//!
//! Il reçoit les actions de l'utilisateur et les événements des serveurs,
//! et rend les effets à exécuter ([`Command`]). L'état de chaque serveur
//! (canaux, messages, non-lus) reste celui du gestionnaire, lu par
//! [`ServerStates`].

mod about;
mod admin;
mod alerts;
pub(crate) mod bodies;
mod chat;
mod events;
mod follow;
mod home;
mod identity;
mod input;
mod interface;
mod jump;
mod library;
mod mentions;
mod message_menu;
mod moderation;
mod navigation;
pub(crate) mod pins;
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
mod voice;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;

use disvoice_protocol::{ChannelId, SpeakingState};

use super::about::AboutInfo;
use super::audio_prefs::AudioPrefs;
use super::command::{Command, Origin};
use super::composer::{Arrow, Composer};
use super::field_text::Revisions;
use super::focus::{Direction, FocusMove};
use super::form::{AddServerForm, FormStage};
use super::intent::Intent;
use super::interface_prefs::{Appearance, InterfacePrefs};
use super::modal::Modals;
use super::panels::Panel;
use super::states::ServerStates;
use super::thread::Thread;
use super::time::TimeZoneChoice;
use crate::audio::{InputError, Level, MicTestAction, MicTestPhase, NoiseStatus};
use crate::connection::ConnectRequest;
use crate::i18n::{Lang, Translated};
use crate::server_list::ServerList;
use crate::servers::{ServerId, VoiceStatus};
pub(crate) use bodies::Place;
#[cfg(test)]
pub(crate) use bodies::analyse;
pub(crate) use mentions::{candidates, mentions_me};
pub(crate) use moderation::can_moderate;
pub(crate) use navigation::{Pane, Screen};
use settings::Grip;
pub(crate) use share::{Outgoing, PickerStage, ShareEvent, ShareModel, Watching};
pub(crate) use shortcuts::WatchRequest;
pub(crate) use slot::Slot;
pub(crate) use voice::{AudioPlan, server_muted};

/// État de l'interface.
#[derive(Debug, Clone)]
pub(crate) struct AppModel {
    pub(crate) saved: ServerList,
    pub(crate) slots: Vec<Slot>,
    /// Écran affiché : accueil (où le client s'ouvre), « Vos serveurs » ou
    /// un serveur (F164, F165).
    pub(crate) screen: Screen,
    pub(crate) form: Option<AddServerForm>,
    pub(crate) modals: Modals,
    /// Zone d'écriture du canal affiché.
    pub(crate) composer: Composer,
    /// Brouillons des autres canaux, gardés pendant qu'ils sont cachés.
    drafts: HashMap<(ServerId, ChannelId), String>,
    pub(crate) notice: Option<Translated>,
    pub(crate) zone: TimeZoneChoice,
    revisions: Revisions,
    /// Panneau ouvert (réglages, administration, identité…).
    pub(crate) panel: Option<Panel>,
    /// Réglages audio persistés.
    pub(crate) prefs: AudioPrefs,
    /// Dernier état du transport vocal de chaque serveur.
    pub(crate) voice_links: HashMap<ServerId, VoiceStatus>,
    /// Parle-t-on, d'après l'activation vocale (F25) ?
    pub(crate) speaking: SpeakingState,
    /// Niveau du micro, quand la chaîne audio tourne (F20).
    pub(crate) level: Option<Level>,
    /// Dernier refus de l'écoute de la touche de push-to-talk (F103).
    pub(crate) input_error: Option<InputError>,
    /// Dernier refus de l'écoute des raccourcis du micro et du casque
    /// (F145, même autorisation que F103).
    pub(crate) shortcut_error: Option<InputError>,
    /// Nombre de saisies de la touche de push-to-talk et des raccourcis
    /// (F100, F143) : une nouvelle saisie retente une écoute refusée.
    pub(crate) input_attempt: u64,
    /// Étape réelle du test du micro, publiée par la chaîne audio (F127).
    pub(crate) mic_test: MicTestPhase,
    /// État de la réduction de bruit, publié par la chaîne audio (F126).
    pub(crate) noise_status: NoiseStatus,
    /// Le micro était coupé avant de couper le casque (F21).
    muted_before_deafen: bool,
    /// Clé publique de l'identité, affichée dans son panneau (F03).
    pub(crate) public_key: String,
    /// Serveur dont le menu sur le nom est ouvert (F65).
    pub(crate) server_menu: Option<ServerId>,
    /// Curseur tenu (clic ou glisser en cours) et sa valeur à l'appui.
    grip: Option<Grip>,
    /// Dernier champ où Tab a mené (F71), oublié quand le formulaire
    /// affiché change.
    pub(crate) focus_moved: Option<FocusMove>,
    /// Partage d'écran émis et regardé (F117–F125).
    pub(crate) share: ShareModel,
    /// Ce que retiennent les bandeaux des événements (F134).
    alerts: alerts::AlertMemory,
    /// Construction et système, pour « À propos » et l'export (F147,
    /// F148).
    pub(crate) about: AboutInfo,
    /// Dossier des données du client (F147).
    pub(crate) data_dir: PathBuf,
    /// Thème et langue choisis (F161, F186).
    pub(crate) interface: InterfacePrefs,
    /// Langue du système, résolue ; le français tant que l'interface ne
    /// l'a pas donnée.
    system_lang: Lang,
    /// Apparence du système ; sombre tant que l'interface ne l'a pas
    /// donnée.
    system_appearance: Appearance,
    /// Mentions dépliées et dernière visite de l'accueil (F167, F170).
    pub(crate) home: home::HomeMemory,
    /// Rangement de « Vos serveurs » et ce que l'onglet a en cours (F173).
    pub(crate) shelf: library::Shelf,
    /// Texte analysé des messages du canal affiché et spoilers révélés
    /// (F190 à F194, F200).
    pub(crate) bodies: bodies::Bodies,
    /// Fil du canal affiché : en bas ou non, message visé par un saut
    /// (F214, F35).
    pub(crate) thread: Thread,
    /// Sélecteur d'emojis et infobulle des réactions (F203, F208).
    pub(crate) reacting: super::reactions::ReactUi,
    /// Colonne de droite, membres ou épinglés, et suivi des épinglés.
    pub(crate) side: side::SideColumn,
    /// Menu of a message, open or not (F226).
    pub(crate) message_menu: message_menu::MessageMenu,
}

impl AppModel {
    /// Modèle au lancement, avec la liste des serveurs enregistrés (F05).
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
            zone,
            revisions: Revisions::default(),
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
        }
    }

    /// Connexions à ouvrir au lancement : tous les serveurs enregistrés,
    /// sans mot de passe saisi ; le gestionnaire envoie celui gardé (F130),
    /// et il est redemandé si le serveur le refuse (F131).
    pub(crate) fn start(&self) -> Vec<Command> {
        self.saved
            .iter()
            .map(|saved| Command::Connect {
                request: ConnectRequest {
                    address: saved.address.clone(),
                    nickname: saved.nickname.clone(),
                    password: None,
                },
                origin: Origin::Saved,
                pin: None,
            })
            .collect()
    }

    /// Applique une action de l'utilisateur. Tant qu'une fenêtre bloquante
    /// ou le formulaire d'ajout est ouvert, seules leurs actions comptent.
    pub(crate) fn handle_intent(
        &mut self,
        intent: Intent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !self.accepts(&intent) || self.message_menu_takes(&intent) {
            return Vec::new();
        }
        // Toute autre action ferme le menu du serveur (F65) ; la fenêtre
        // du partage qui bouge, ce que dit le système et le défilement du
        // fil n'en sont pas.
        if !matches!(
            intent,
            Intent::ToggleServerMenu
                | Intent::PlaceViewerWindow(_)
                | Intent::SystemAppearance(_)
                | Intent::ThreadScrolled(_)
        ) {
            self.server_menu = None;
            self.shelf.close_menu_unless(&intent);
        }
        let shown = self.current();
        let form = self.keyboard_form();
        let audio_tab = self.wants_level();
        let mut commands = self.dispatch(intent, states);
        commands.extend(self.follow_voice(states));
        self.remember_room(states);
        self.shown_changed(shown);
        commands.extend(self.settle_thread(states));
        self.settle_message_menu(states);
        // Onglet audio quitté (fermeture, autre onglet) : le test du micro
        // s'arrête, même si la chaîne audio continue pour le vocal (F127).
        if audio_tab && !self.wants_level() && self.mic_test != MicTestPhase::Idle {
            commands.push(Command::MicTest(MicTestAction::Cancel));
        }
        if self.keyboard_form() != form {
            self.focus_moved = None;
        }
        commands.extend(self.end_rename_out_of_focus());
        commands.extend(self.share_reconcile(states));
        commands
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
            Intent::OpenUser(user) => self.open_user(user, states),
            Intent::Slide(slider, point) => self.slide(slider, point),
            Intent::ReleaseSlider(slider) => self.release_slider(slider),
            Intent::PlaceViewerWindow(placement) => self.place_viewer_window(placement),
            Intent::OpenSettings => self.open_settings(),
            Intent::ShowSettingsTab(tab) => self.show_settings_tab(tab),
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
            Intent::ToggleCues => self.toggle_cues(),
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
        }
    }

    pub(crate) fn slot(&self, id: ServerId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    fn slot_mut(&mut self, id: ServerId) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }

    /// Serveur affiché et son canal affiché.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        let slot = self.slot(self.selected()?)?;
        Some((slot.id, slot.channel?))
    }

    /// Serveur en cours d'ajout par le formulaire.
    fn form_server(&self) -> Option<ServerId> {
        match &self.form.as_ref()?.stage {
            FormStage::Connecting(server, _) => Some(*server),
            FormStage::Editing | FormStage::Submitted => None,
        }
    }
}
