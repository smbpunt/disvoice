//! `list_users` (F90, F313): the connected users this session sees, each
//! with its profile, read one after the other. Read only: no tool writes
//! in a profile. Names, taglines and link handles chosen by members are
//! data: quoted, without invisible characters.

use std::fmt::Write as _;

use disvoice_protocol::{
    FeatureState, LinkSite, Nickname, Profile, ProfileFeatures, ProfileLink, Status, Timestamp,
    UserId,
};

use crate::state::Role;

use super::describe::ToolReply;
use super::explain;
use super::link::{LinkError, MemberLink, Presence, PresenceLink};
use super::quote::quoted;
use super::spec::ToolName;
use super::storage::plural;
use crate::UtcDateTime;

/// Failure of `list_users`: no partial list is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListFailure {
    /// The request that failed.
    pub(crate) error: LinkError,
    /// Member whose profile could not be read; `None`: the list itself.
    pub(crate) member: Option<(UserId, Nickname)>,
}

/// `list_users` as a tool reply: a refusal names the member whose profile
/// could not be read.
pub(crate) async fn reply<L: PresenceLink + MemberLink>(link: &mut L) -> ToolReply {
    match list(link).await {
        Ok(text) => ToolReply::Done(text),
        Err(failure) => {
            let why = explain::failure(ToolName::ListUsers, &failure.error, link.public_key());
            ToolReply::Refused(match failure.member {
                Some((user_id, nickname)) => format!(
                    "Profil de user_id {user_id} ({}) non lu, aucune liste donnée. {why}",
                    quoted(nickname.as_str())
                ),
                None => why,
            })
        }
    }
}

/// Connected users and their profiles, in words.
pub(crate) async fn list<L: PresenceLink + MemberLink>(
    link: &mut L,
) -> Result<String, ListFailure> {
    let presence = link.presence().await.map_err(|error| ListFailure {
        error,
        member: None,
    })?;
    let mut profiles = Vec::with_capacity(presence.users.len());
    // One request at a time, and only for the users this session sees: an
    // invisible member outside voice is absent from the list, and no
    // request asks about them (F286, F313).
    for user in &presence.users {
        let profile = link
            .profile(user.user_id)
            .await
            .map_err(|error| ListFailure {
                error,
                member: Some((user.user_id, user.nickname.clone())),
            })?;
        // Gone, or invisible, since the list was read: no longer a
        // connected user this session sees.
        if profile.status.is_some() {
            profiles.push(profile);
        }
    }
    Ok(text(&presence, &profiles))
}

/// Result of `list_users`.
pub(crate) fn text(presence: &Presence, profiles: &[Profile]) -> String {
    let mut text = format!("{} utilisateur(s) connecté(s) :\n", profiles.len());
    if let Some(off) = disabled(presence.features) {
        // Writing into a `String` cannot fail.
        let _ = writeln!(
            text,
            "Parties du profil désactivées sur ce serveur : {off}. Les membres ne les voient \
             pas ; elles restent lisibles ici parce que cette session est admin."
        );
    }
    for profile in profiles {
        push_user(&mut text, presence, profile);
    }
    text
}

/// The disabled parts, in words; `None` when all are enabled.
fn disabled(features: ProfileFeatures) -> Option<String> {
    let parts = [
        (features.photos, "photos"),
        (features.taglines, "accroches"),
        (features.links, "liens"),
    ];
    let off: Vec<&str> = parts
        .iter()
        .filter(|(state, _)| *state == FeatureState::Disabled)
        .map(|(_, name)| *name)
        .collect();
    (!off.is_empty()).then(|| off.join(", "))
}

/// Label of a field, marked when its part is disabled.
fn label(name: &str, state: FeatureState) -> String {
    match state {
        FeatureState::Enabled => name.to_owned(),
        FeatureState::Disabled => format!("{name} (partie désactivée)"),
    }
}

fn push_user(text: &mut String, presence: &Presence, profile: &Profile) {
    let role = match Role::of(&profile.standing) {
        Role::Admin => "admin",
        Role::Member => "membre",
    };
    let me = if profile.user_id == presence.me {
        ", cette session"
    } else {
        ""
    };
    let photo = match profile.avatar {
        Some(_) => "oui",
        None => "non",
    };
    let tagline = profile
        .tagline
        .as_ref()
        .map_or_else(|| "aucune".to_owned(), |tagline| quoted(tagline.as_str()));
    let features = presence.features;
    let _ = writeln!(
        text,
        "- user_id {} : {} ({role}{me})\n  statut : {} ; {} : {photo} ; membre depuis le {} ; \
         {}\n  {} : {tagline}\n  {} : {}",
        profile.user_id,
        quoted(profile.nickname.as_str()),
        profile.status.map_or("hors ligne", status_text),
        label("photo", features.photos),
        date(profile.member_since),
        plural(profile.message_count.get(), "message", "messages"),
        label("accroche", features.taglines),
        label("liens", features.links),
        links(profile.links.as_slice()),
    );
}

/// A status in French, the one table for the tools and the command line.
/// "invisible" is only ever read about one's own session: the server never
/// shows an Invisible member to anyone else (F286).
pub fn status_text(status: Status) -> &'static str {
    match status {
        Status::Online | Status::Unknown => "en ligne",
        Status::Away => "absent",
        Status::DoNotDisturb => "ne pas déranger",
        Status::Invisible => "invisible",
    }
}

fn links(links: &[ProfileLink]) -> String {
    if links.is_empty() {
        return "aucun".to_owned();
    }
    let links: Vec<String> = links
        .iter()
        .map(|link| format!("{} {}", site(link.site), quoted(link.handle.as_str())))
        .collect();
    links.join(", ")
}

fn site(site: LinkSite) -> &'static str {
    match site {
        LinkSite::Github => "GitHub",
        LinkSite::Gitlab => "GitLab",
        LinkSite::Twitch => "Twitch",
        LinkSite::Youtube => "YouTube",
        LinkSite::X => "X",
        LinkSite::Bluesky => "Bluesky",
        LinkSite::Instagram => "Instagram",
        LinkSite::Tiktok => "TikTok",
        LinkSite::Steam => "Steam",
        LinkSite::Reddit => "Reddit",
        LinkSite::Linkedin => "LinkedIn",
    }
}

/// Day of a timestamp, in UTC: « 27/11/2026 ».
fn date(timestamp: Timestamp) -> String {
    let date = UtcDateTime::of(timestamp);
    format!("{:02}/{:02}/{:04} (UTC)", date.day, date.month, date.year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_days_in_utc() {
        assert_eq!(date(Timestamp(0)), "01/01/1970 (UTC)");
        assert_eq!(date(Timestamp(951_782_400_000)), "29/02/2000 (UTC)");
        assert_eq!(date(Timestamp(1_795_804_200_000)), "27/11/2026 (UTC)");
        assert_eq!(date(Timestamp(-1)), "31/12/1969 (UTC)");
    }

    #[test]
    fn every_status_has_its_word() {
        assert_eq!(status_text(Status::Online), "en ligne");
        assert_eq!(status_text(Status::Away), "absent");
        assert_eq!(status_text(Status::DoNotDisturb), "ne pas déranger");
        assert_eq!(status_text(Status::Invisible), "invisible");
    }

    #[test]
    fn disabled_parts_are_named() {
        let mut features = ProfileFeatures::default();
        assert_eq!(disabled(features), None);
        features.photos = FeatureState::Disabled;
        features.links = FeatureState::Disabled;
        assert_eq!(disabled(features).as_deref(), Some("photos, liens"));
    }
}
