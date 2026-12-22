//! "Link previews" tab of the admin menu (F398, F399): the domain typed for
//! each list, the change on its way, and the pure rules of a list: an entry
//! is read as the protocol writes a domain, a list holds 100 domains at
//! most, each once. The requests are built by the model; the server remains
//! the sole judge of rights and of the domains it keeps.

use std::collections::VecDeque;

use disvoice_protocol::{
    FeatureState, LinkPreviewSettings, MAX_PREVIEW_DOMAINS, PreviewDomain, PreviewDomains,
};

use super::super::field_text::{Changes, FieldText, Revisions};
use super::super::intent::{DomainList, Field};
use crate::i18n::{Lang, LinkPreviewLabel, LinkPreviewText, Translated};

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewsPanel {
    /// Domain typed for the allowed list.
    pub(crate) allowed: FieldText,
    /// Domain typed for the blocked list.
    pub(crate) blocked: FieldText,
    /// Changes on their way, in order, each with the entry it adds: its
    /// field empties on the `ack`, if it still holds it.
    sent: VecDeque<Option<(DomainList, String)>>,
    /// Settings the last change on its way sends: the next change builds
    /// on them, not on settings the server has not told back yet, so that
    /// two quick changes both count.
    pending: Option<LinkPreviewSettings>,
    /// Last refusal or input error, in the displayed language.
    pub(crate) error: Option<Translated>,
}

impl PreviewsPanel {
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            allowed: FieldText::written("", revisions),
            blocked: FieldText::written("", revisions),
            sent: VecDeque::new(),
            pending: None,
            error: None,
        }
    }

    /// Field of a list.
    pub(crate) fn field(&self, list: DomainList) -> &FieldText {
        match list {
            DomainList::Allowed => &self.allowed,
            DomainList::Blocked => &self.blocked,
        }
    }

    /// Field of a list, to edit.
    pub(crate) fn field_mut(&mut self, list: DomainList) -> &mut FieldText {
        match list {
            DomainList::Allowed => &mut self.allowed,
            DomainList::Blocked => &mut self.blocked,
        }
    }

    /// A change goes with these settings, adding this entry if any.
    pub(crate) fn sending(
        &mut self,
        settings: LinkPreviewSettings,
        entry: Option<(DomainList, String)>,
    ) {
        self.sent.push_back(entry);
        self.pending = Some(settings);
    }

    /// The oldest change on its way was answered: the entry it added. The
    /// last one answered, the settings told by the server count again.
    pub(crate) fn answered(&mut self) -> Option<(DomainList, String)> {
        let entry = self.sent.pop_front().flatten();
        if self.sent.is_empty() {
            self.pending = None;
        }
        entry
    }

    /// Settings of the last change on its way.
    pub(crate) fn pending(&self) -> Option<&LinkPreviewSettings> {
        self.pending.as_ref()
    }

    /// A domain typed and not added yet (F68).
    pub(crate) fn changes(&self) -> Changes {
        self.allowed.changes().or(self.blocked.changes())
    }

    /// The input error said in the tab.
    pub(crate) fn refuse(&mut self, refusal: DomainRefusal) {
        self.error = Some(Translated::new(move |lang| refusal.text(lang)));
    }
}

/// Field of the domain to add to a list.
pub(crate) fn input_of(list: DomainList) -> Field {
    match list {
        DomainList::Allowed => Field::PreviewAllowedDomain,
        DomainList::Blocked => Field::PreviewBlockedDomain,
    }
}

/// List whose domain a field holds.
pub(crate) fn list_of(field: Field) -> Option<DomainList> {
    match field {
        Field::PreviewAllowedDomain => Some(DomainList::Allowed),
        Field::PreviewBlockedDomain => Some(DomainList::Blocked),
        Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
        | Field::NewCategory
        | Field::NewChannel
        | Field::Rename
        | Field::ServerName
        | Field::ServerPassword
        | Field::BanDuration
        | Field::FolderName
        | Field::EmojiSearch
        | Field::Search
        | Field::GifName
        | Field::StorageMaxFile
        | Field::StorageTotalQuota
        | Field::StorageMemberQuota
        | Field::StorageAlertPercent
        | Field::CleanupDays
        | Field::CleanupDirectDays
        | Field::MemberNickname
        | Field::ProfileNickname
        | Field::ProfileTagline
        | Field::ProfileLink
        | Field::MemberQuery
        | Field::GroupName => None,
    }
}

/// Why an entry is not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DomainRefusal {
    /// Not a domain as the protocol writes it (F398).
    Invalid,
    /// Already in the list.
    Duplicate,
    /// The list holds 100 domains.
    Full,
}

impl DomainRefusal {
    fn text(self, lang: Lang) -> String {
        match self {
            Self::Invalid => LinkPreviewLabel::InvalidDomain.text(lang).to_owned(),
            Self::Duplicate => LinkPreviewLabel::Duplicate.text(lang).to_owned(),
            Self::Full => LinkPreviewText::Full.text(lang),
        }
    }
}

/// The domain typed, as the server keeps it (F398): blanks around and the
/// final dot removed, in lowercase ASCII, a name with accents converted to
/// its `xn--` form; anything else that is not a host name of two labels at
/// least (scheme, path, port, IP address) is refused here, before the
/// server. The same reading as the server's, so that what goes is kept.
pub(crate) fn parse_domain(text: &str) -> Result<PreviewDomain, DomainRefusal> {
    let text = text.trim();
    let forbidden = |c: char| c.is_whitespace() || c.is_control() || "/\\:@?#[]%*".contains(c);
    if text.is_empty() || text.chars().any(forbidden) {
        return Err(DomainRefusal::Invalid);
    }
    let text = text.strip_suffix('.').unwrap_or(text);
    match url::Host::parse(text) {
        Ok(url::Host::Domain(name)) => PreviewDomain::new(name).map_err(|_| DomainRefusal::Invalid),
        Ok(url::Host::Ipv4(_) | url::Host::Ipv6(_)) | Err(_) => Err(DomainRefusal::Invalid),
    }
}

/// A list of the settings.
pub(crate) fn domains(settings: &LinkPreviewSettings, list: DomainList) -> &PreviewDomains {
    match list {
        DomainList::Allowed => &settings.allowed_domains,
        DomainList::Blocked => &settings.blocked_domains,
    }
}

/// The settings with `text` added at the end of `list`.
pub(crate) fn added(
    settings: &LinkPreviewSettings,
    list: DomainList,
    text: &str,
) -> Result<LinkPreviewSettings, DomainRefusal> {
    let domain = parse_domain(text)?;
    let current = domains(settings, list).as_slice();
    if current.contains(&domain) {
        return Err(DomainRefusal::Duplicate);
    }
    if current.len() >= MAX_PREVIEW_DOMAINS {
        return Err(DomainRefusal::Full);
    }
    let mut items = current.to_vec();
    items.push(domain);
    let list_value = PreviewDomains::new(items).map_err(|_| DomainRefusal::Full)?;
    Ok(replaced(settings, list, list_value))
}

/// The settings without `domain` in `list`.
pub(crate) fn removed(
    settings: &LinkPreviewSettings,
    list: DomainList,
    domain: &PreviewDomain,
) -> Option<LinkPreviewSettings> {
    let items: Vec<PreviewDomain> = domains(settings, list)
        .as_slice()
        .iter()
        .filter(|kept| *kept != domain)
        .cloned()
        .collect();
    // Fewer domains than a valid list, each once: always a list. Were it
    // not, nothing goes: an empty allowed list would allow every domain.
    let list_value = PreviewDomains::new(items).ok()?;
    Some(replaced(settings, list, list_value))
}

/// The settings with the previews in `state`, the lists unchanged.
pub(crate) fn switched(settings: &LinkPreviewSettings, state: FeatureState) -> LinkPreviewSettings {
    LinkPreviewSettings {
        state,
        ..settings.clone()
    }
}

fn replaced(
    settings: &LinkPreviewSettings,
    list: DomainList,
    value: PreviewDomains,
) -> LinkPreviewSettings {
    let mut settings = settings.clone();
    match list {
        DomainList::Allowed => settings.allowed_domains = value,
        DomainList::Blocked => settings.blocked_domains = value,
    }
    settings
}

#[cfg(test)]
mod tests;
