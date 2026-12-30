//! Every action of the user, to the part of the model that handles it.

use super::super::command::Command;
use super::super::composer::Arrow;
use super::super::focus::Direction;
use super::super::intent::{AdminIntent, AdminTab, Intent};
use super::super::states::ServerStates;
use super::AppModel;
use super::blocking::adds_content;
use crate::audio::MicTestAction;

impl AppModel {
    pub(super) fn dispatch(&mut self, intent: Intent, states: &dyn ServerStates) -> Vec<Command> {
        if self.handled_by_suggestions(&intent, states) {
            return Vec::new();
        }
        match intent {
            Intent::Edit(field, text) => self.edit(field, text, states),
            Intent::Submit(field) => self.submit(field, states),
            Intent::Cancel => self.cancel(states),
            Intent::DismissOutside => self.dismiss_outside(states),
            Intent::FocusNext(field) => self.move_focus(field, Direction::Next),
            Intent::FocusPrevious(field) => self.move_focus(field, Direction::Previous),
            Intent::FieldLeft(field) => self.field_left(field, states),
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
            closed if adds_content(&closed) && self.entry_closed(states) => Vec::new(),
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
            Intent::DismissNotice(id) => self.dismiss_notice(id),
            Intent::HoverNotice(hovered) => self.hover_notice(hovered),
            Intent::JoinVoice(channel) => self.join_voice(channel, states),
            Intent::LeaveVoice => self.leave_voice(states),
            Intent::ToggleMic => self.toggle_mic(states),
            Intent::ToggleDeafen => self.toggle_deafen(),
            Intent::Slide(slider, point) => self.slide(slider, point, states),
            Intent::ReleaseSlider(slider) => self.release_slider(slider, states),
            Intent::StepSlider(slider, step) => self.step_slider(slider, step, states),
            Intent::PlaceViewerWindow(video, placement) => {
                self.place_viewer_window(video, placement)
            }
            Intent::PlacePlayerWindow(placement) => self.place_player_window(placement),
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
            Intent::Unheard(action) => self.unheard_intent(action),
            Intent::SetTheme(theme) => self.set_theme(theme),
            Intent::Theme(action) => self.theme_intent(action),
            Intent::ToggleFixedBackdrop => self.toggle_fixed_backdrop(),
            Intent::ToggleServerThemes => self.toggle_server_themes(),
            Intent::SetLanguage(language) => self.set_language(language),
            Intent::SystemAppearance(appearance) => self.system_appearance_changed(appearance),
            Intent::PathChosen(path) => self.path_chosen(&path),
            Intent::ExportIdentity => self.export_identity(),
            Intent::ImportIdentity => self.import_identity(),
            Intent::ConfirmImport => self.confirm_import(),
            Intent::OpenAdminToken => self.open_token(states),
            Intent::RedeemToken => self.redeem_token(),
            Intent::Admin(AdminIntent::ShowTab(AdminTab::LinkPreviews)) => {
                self.show_preview_settings(states)
            }
            Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)) => self.show_server_tab(states),
            Intent::Admin(action) => self.admin(action, states),
            Intent::Moderate(action) => self.moderate(action, states),
            Intent::Share(action) => self.share_intent(action, states),
            Intent::Video(action) => self.video_intent(action, states),
            Intent::Webcam(action) => self.webcam_intent(action, states),
            Intent::Playback(action) => self.playback_intent(action, states),
            Intent::PlaybackOrder(server, channel, order) => {
                self.playback_order((server, channel), order, states)
            }
            Intent::Launcher(action) => self.launcher_intent(action, states),
            Intent::OpenHomeChannel(id, channel) => self.open_home_channel(id, channel, states),
            Intent::JoinFromHome(id, channel) => self.join_from_home(id, channel, states),
            Intent::ShowAllMentions => self.show_all_mentions(),
            Intent::Friends(action) => self.friends_intent(action, states),
            Intent::Library(action) => self.library_intent(action, states),
            Intent::Gesture(action) => self.gesture_intent(action, states),
            Intent::React(action) => self.react(action, states),
            Intent::Pins(action) => self.pins_intent(action, states),
            Intent::Reply(action) => self.reply_intent(action, states),
            Intent::Search(action) => self.search_intent(action, states),
            Intent::MessageMenu(action) => self.message_menu_intent(action, states),
            Intent::Select(action) => self.select_intent(action),
            Intent::Files(action) => self.files_intent(action, states),
            Intent::Gifs(action) => self.gifs_intent(action, states),
            Intent::Storage(action) => self.storage_intent(action, states),
            Intent::ServerPhoto(action) => self.server_photo_intent(action, states),
            Intent::ServerTheme(action) => self.admin_theme_intent(action, states),
            Intent::Profile(action) => self.profile_intent(action, states),
            Intent::MemberCard(action) => self.member_card_intent(action, states),
            Intent::MusicCard(action) => self.music_card_intent(action, states),
            Intent::LinkPreview(action) => self.link_preview_intent(action, states),
            Intent::Direct(action) => self.direct_intent(action, states),
            Intent::Desktop(action) => self.desktop_intent(action, states),
            Intent::Notify(action) => self.notify_intent(action, states),
            Intent::Quit => self.quit(states),
        }
    }
}
