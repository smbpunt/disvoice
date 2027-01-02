//! "Link previews" tab of the admin menu (F398 to F400): showing it asks the
//! server for the settings; the switch and each list go alone
//! (`set_link_preview_settings`, F624): what is not touched stays as the server
//! has it. A list goes whole, built from what the server last told. The tab follows `link_preview_settings`, the answer as the
//! broadcast to every admin (another admin, the configuration file). A
//! domain is read by the protocol's type before it goes; a refusal is said
//! in the tab, « Domaine invalide. » for a domain the server does not keep.

use disvoice_protocol::{
    ClientMessage, Edit, ErrorCode, FeatureState, LinkPreviewRequest, LinkPreviewSettings,
    LinkPreviewSettingsEdit,
};

use super::AppModel;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminTab, DomainList, LinkPreviewIntent};
use crate::app::panels::Panel;
use crate::app::panels::admin::AdminPanel;
use crate::app::panels::previews::{DomainRefusal, added, domains, removed, switched};
use crate::app::states::ServerStates;
use crate::i18n::{ConnectionText, LinkPreviewText, Translated};
use crate::servers::{RequestError, ServerId};

/// Request of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewSettingsRequest {
    /// `get_link_preview_settings`: the settings come after the `ack`.
    Read,
    /// `set_link_preview_settings`.
    Write,
}

impl AppModel {
    /// Asks for the settings of the tab shown, even when some are known: the
    /// file may have changed them while I was not an admin.
    pub(super) fn read_preview_settings(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(panel) = self.previews_tab() else {
            return Vec::new();
        };
        panel.previews.error = None;
        let server = panel.server;
        if states.state(server).is_none() {
            return Vec::new();
        }
        let message = LinkPreviewRequest::GetLinkPreviewSettings;
        vec![request(server, message, PreviewSettingsRequest::Read)]
    }

    /// Switch and lists of the tab.
    pub(super) fn preview_settings_intent(
        &mut self,
        action: LinkPreviewIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, settings)) = self.shown_settings(states) else {
            return Vec::new();
        };
        let next = match action {
            LinkPreviewIntent::SetEnabled(state) => {
                Ok((switched(&settings, state), switch_edit(state), None))
            }
            LinkPreviewIntent::AddDomain(list) => {
                self.with_typed(&settings, list).map(|(next, typed)| {
                    let edit = list_edit(&next, list);
                    (next, edit, Some((list, typed)))
                })
            }
            LinkPreviewIntent::RemoveDomain(list, domain) => {
                let Some(next) = removed(&settings, list, &domain) else {
                    return Vec::new();
                };
                let edit = list_edit(&next, list);
                Ok((next, edit, None))
            }
            LinkPreviewIntent::Ask(_)
            | LinkPreviewIntent::Opened
            | LinkPreviewIntent::Remove(_)
            | LinkPreviewIntent::WatchTogether(_)
            | LinkPreviewIntent::ToggleHidden => return Vec::new(),
        };
        let Some(panel) = self.previews_tab() else {
            return Vec::new();
        };
        match next {
            Ok((next, edit, entry)) => {
                panel.previews.error = None;
                panel.previews.sending(next, entry);
                let message = LinkPreviewRequest::SetLinkPreviewSettings(edit);
                vec![request(server, message, PreviewSettingsRequest::Write)]
            }
            Err(refusal) => {
                panel.previews.refuse(refusal);
                Vec::new()
            }
        }
    }

    /// Answer to a request of the tab: the `ack` of a change empties the
    /// field of the domain added, if it still holds it; a refusal is said
    /// in the tab.
    pub(crate) fn preview_settings_answered(
        &mut self,
        server: ServerId,
        request: PreviewSettingsRequest,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let zone = self.zone;
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        if panel.server != server {
            return Vec::new();
        }
        let previews = &mut panel.previews;
        let entry = match request {
            PreviewSettingsRequest::Write => previews.answered(),
            PreviewSettingsRequest::Read => None,
        };
        let error = match result {
            Ok(()) => {
                if let Some((list, text)) = entry {
                    let field = previews.field_mut(list);
                    if field.text() == text {
                        field.write("", &mut self.revisions);
                    }
                }
                return Vec::new();
            }
            // Read again once connected (F579).
            Err(RequestError::Interrupted) if request == PreviewSettingsRequest::Read => {
                return Vec::new();
            }
            Err(RequestError::Rejected(ErrorCode::MalformedMessage))
                if request == PreviewSettingsRequest::Write =>
            {
                previews.refuse(DomainRefusal::Invalid);
                return Vec::new();
            }
            Err(error) => error,
        };
        previews.error = Some(Translated::new(move |lang| {
            let why = ConnectionText::Request(error.clone(), zone).text(lang);
            match request {
                PreviewSettingsRequest::Read => LinkPreviewText::ReadFailed(why),
                PreviewSettingsRequest::Write => LinkPreviewText::SetFailed(why),
            }
            .text(lang)
        }));
        Vec::new()
    }

    /// The open admin menu, on the "Link previews" tab.
    fn previews_tab(&mut self) -> Option<&mut AdminPanel> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::LinkPreviews => Some(panel),
            Some(_) | None => None,
        }
    }

    /// Server of the tab shown and the settings a change builds on: those
    /// of the last change on its way, otherwise those the server told.
    fn shown_settings(&self, states: &dyn ServerStates) -> Option<(ServerId, LinkPreviewSettings)> {
        let panel = match self.panel.as_ref() {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::LinkPreviews => panel,
            Some(_) | None => return None,
        };
        let state = states.state(panel.server)?;
        let settings = match panel.previews.pending() {
            Some(pending) => pending.clone(),
            None => state.link_preview_settings()?.clone(),
        };
        Some((panel.server, settings))
    }

    /// The settings with the domain typed for `list` added, and what was typed.
    fn with_typed(
        &self,
        settings: &LinkPreviewSettings,
        list: DomainList,
    ) -> Result<(LinkPreviewSettings, String), DomainRefusal> {
        let typed = match self.panel.as_ref() {
            Some(Panel::Admin(panel)) => panel.previews.field(list).text().to_owned(),
            Some(_) | None => return Err(DomainRefusal::Invalid),
        };
        let next = added(settings, list, &typed)?;
        Ok((next, typed))
    }
}

/// The switch alone.
fn switch_edit(state: FeatureState) -> LinkPreviewSettingsEdit {
    LinkPreviewSettingsEdit {
        state: Edit::To(state),
        ..LinkPreviewSettingsEdit::default()
    }
}

/// `list` alone, as `next` has it.
fn list_edit(next: &LinkPreviewSettings, list: DomainList) -> LinkPreviewSettingsEdit {
    let domains = Edit::To(domains(next, list).clone());
    let unchanged = LinkPreviewSettingsEdit::default();
    match list {
        DomainList::Allowed => LinkPreviewSettingsEdit {
            allowed_domains: domains,
            ..unchanged
        },
        DomainList::Blocked => LinkPreviewSettingsEdit {
            blocked_domains: domains,
            ..unchanged
        },
    }
}

fn request(server: ServerId, message: LinkPreviewRequest, why: PreviewSettingsRequest) -> Command {
    Command::Request {
        server,
        message: ClientMessage::LinkPreview(message),
        purpose: Purpose::PreviewSettings(why),
    }
}
