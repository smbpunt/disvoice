//! "Link previews" tab of the admin menu on screen (F398 to F400): what the
//! server contacts when they are enabled, the switch, and the two lists of
//! domains with their field, "Add", "Remove" and the cap of 100 said
//! plainly. Everything comes from the settings the server last told.

use disvoice_protocol::{FeatureState, MAX_PREVIEW_DOMAINS, PreviewDomain};

use super::super::arming::ArmTarget;
use super::super::intent::{AdminTab, DomainList, Field, Intent, LinkPreviewIntent};
use super::super::model::AppModel;
use super::super::panels::admin::AdminPanel;
use super::super::panels::previews::{domains, input_of, list_of};
use super::ConfirmView;
use super::{ActionView, FieldView, field_view};
use crate::i18n::{GestureLabel, Lang, LinkPreviewLabel, LinkPreviewText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// "Link previews" tab of the admin menu (F398 to F400).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminPreviewsView {
    /// What the server contacts when the previews are enabled (F400).
    pub contacts: String,
    /// The settings, once the server told them.
    pub settings: Option<PreviewSettingsView>,
    /// « Lecture des réglages… » until then.
    pub reading: Option<String>,
    /// Last refusal or input error.
    pub error: Option<String>,
}

impl AdminPreviewsView {
    /// Field of a list, when it is shown.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        let list = list_of(field)?;
        let settings = self.settings.as_ref()?;
        let shown = settings.lists.iter().find(|shown| shown.list == list)?;
        shown.field.as_ref()
    }
}

/// The settings of the previews.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSettingsView {
    /// « Aperçus de liens activés » or « désactivés ».
    pub state: String,
    /// Disables or enables them.
    pub toggle: ActionView,
    /// Allowed domains, then blocked domains.
    pub lists: Vec<DomainListView>,
}

/// A list of domains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainListView {
    /// Which list.
    pub list: DomainList,
    /// Its title.
    pub title: String,
    /// What it does.
    pub hint: String,
    /// « 3 sur 100 ».
    pub count: String,
    /// Its domains, in order.
    pub domains: Vec<DomainRowView>,
    /// « Aucun domaine. » for an empty list.
    pub empty: Option<String>,
    /// Field of the domain to add.
    pub input: Field,
    /// The domain to add, while the list is not full.
    pub field: Option<FieldView>,
    /// « Ajouter », while the list is not full.
    pub add: Option<ActionView>,
    /// The list is full: 100 domains at most.
    pub full: Option<String>,
}

/// A domain of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRowView {
    /// The domain, as the server keeps it.
    pub name: String,
    /// Its trash.
    pub remove: ConfirmView,
}

/// The tab, when it is shown.
pub(super) fn tab(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
) -> Option<AdminPreviewsView> {
    let lang = model.lang();
    if panel.tab != AdminTab::LinkPreviews {
        return None;
    }
    let settings = state.link_preview_settings();
    Some(AdminPreviewsView {
        contacts: LinkPreviewLabel::Contacts.text(lang).to_owned(),
        settings: settings.map(|settings| PreviewSettingsView {
            state: state_label(settings.state).text(lang).to_owned(),
            toggle: toggle(settings.state, lang),
            lists: [DomainList::Allowed, DomainList::Blocked]
                .into_iter()
                .map(|list| list_view(model, panel, settings, list))
                .collect(),
        }),
        reading: settings
            .is_none()
            .then(|| LinkPreviewLabel::Reading.text(lang).to_owned()),
        error: panel
            .previews
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
    })
}

fn state_label(state: FeatureState) -> LinkPreviewLabel {
    match state {
        FeatureState::Enabled => LinkPreviewLabel::Enabled,
        FeatureState::Disabled => LinkPreviewLabel::Disabled,
    }
}

/// The button that switches to the other state.
fn toggle(state: FeatureState, lang: Lang) -> ActionView {
    let (label, next) = match state {
        FeatureState::Enabled => (LinkPreviewLabel::Disable, FeatureState::Disabled),
        FeatureState::Disabled => (LinkPreviewLabel::Enable, FeatureState::Enabled),
    };
    ActionView {
        label: label.text(lang).to_owned(),
        intent: Intent::LinkPreview(LinkPreviewIntent::SetEnabled(next)),
    }
}

fn list_view(
    model: &AppModel,
    panel: &AdminPanel,
    settings: &disvoice_protocol::LinkPreviewSettings,
    list: DomainList,
) -> DomainListView {
    let lang = model.lang();
    let names = domains(settings, list).as_slice();
    let full = names.len() >= MAX_PREVIEW_DOMAINS;
    let (title, hint) = match list {
        DomainList::Allowed => (LinkPreviewLabel::Allowed, LinkPreviewLabel::AllowedHint),
        DomainList::Blocked => (LinkPreviewLabel::Blocked, LinkPreviewLabel::BlockedHint),
    };
    let text = |label: LinkPreviewLabel| label.text(lang).to_owned();
    DomainListView {
        list,
        input: input_of(list),
        title: text(title),
        hint: text(hint),
        count: LinkPreviewText::Count(names.len()).text(lang),
        domains: names
            .iter()
            .map(|domain| domain_row(model, panel.server, list, domain))
            .collect(),
        empty: names.is_empty().then(|| text(LinkPreviewLabel::NoDomain)),
        field: (!full).then(|| field_view(panel.previews.field(list))),
        add: (!full).then(|| ActionView {
            label: text(LinkPreviewLabel::Add),
            intent: Intent::LinkPreview(LinkPreviewIntent::AddDomain(list)),
        }),
        full: full.then(|| LinkPreviewText::Full.text(lang)),
    }
}

/// A domain and its trash.
fn domain_row(
    model: &AppModel,
    server: ServerId,
    list: DomainList,
    domain: &PreviewDomain,
) -> DomainRowView {
    let lang = model.lang();
    let remove = LinkPreviewLabel::RemoveDomain.text(lang);
    let question = GestureLabel::DeleteQuestion.text(lang);
    DomainRowView {
        name: domain.as_str().to_owned(),
        remove: model.confirm_view(
            ArmTarget::Domain(server, list, domain.clone()),
            (remove, question, remove),
        ),
    }
}
