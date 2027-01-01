//! Plain-language text of the parts of the server that are switched on or
//! off: GIF library (F252), parts of the profile (F312), direct messages
//! and groups and their retention, picture of the server (F366, F367),
//! link previews and their domains (F398, F399), music and videos and the key
//! of the music program (F542, F545); and of the attenuation of the priority
//! speaker (F438).

use disvoice_protocol::{
    CleanupCount, FeatureState, GifLibraryState, PreviewDomains, PriorityAttenuation,
    ProfileFeatures, Retention,
};

use crate::link_preview::domains::DomainLists;
use crate::playback::settings::CompanionKey;
use crate::server_info::DirectFeatures;

/// « passe l'atténuation de la parole prioritaire de 70 à 40 % » (F438).
pub(super) fn attenuation_text(from: PriorityAttenuation, to: PriorityAttenuation) -> String {
    let what = "l'atténuation de la parole prioritaire";
    super::between(what, from.percent(), to.percent(), " %")
}

/// « désactive la banque de GIF ».
pub(super) fn gif_library_text(state: GifLibraryState) -> &'static str {
    match state {
        GifLibraryState::Enabled => "active la banque de GIF",
        GifLibraryState::Disabled => "désactive la banque de GIF",
    }
}

/// « désactive la photo du serveur (rien n'est effacé) » (F366).
pub(super) fn server_photo_text(state: FeatureState) -> &'static str {
    match state {
        FeatureState::Enabled => "active la photo du serveur",
        FeatureState::Disabled => "désactive la photo du serveur (rien n'est effacé)",
    }
}

/// « désactive les aperçus de liens (rien n'est effacé) » (F399).
pub(super) fn link_previews_text(state: FeatureState) -> &'static str {
    match state {
        FeatureState::Enabled => "active les aperçus de liens",
        FeatureState::Disabled => "désactive les aperçus de liens (rien n'est effacé)",
    }
}

/// « aperçus de liens : autorise a.example, bloque b.example », the
/// domains added to and taken from each list (F398).
pub(super) fn preview_domains_text(from: &DomainLists, to: &DomainLists) -> String {
    let mut parts = Vec::new();
    parts.extend(moved_domains("autorise", &to.allowed, &from.allowed));
    parts.extend(moved_domains("n'autorise plus", &from.allowed, &to.allowed));
    parts.extend(moved_domains("bloque", &to.blocked, &from.blocked));
    parts.extend(moved_domains("débloque", &from.blocked, &to.blocked));
    format!("aperçus de liens : {}", parts.join(", "))
}

/// « bloque a.example, b.example »: the domains of `these` missing from
/// `others`, if any.
fn moved_domains(verb: &str, these: &PreviewDomains, others: &PreviewDomains) -> Option<String> {
    let missing: Vec<&str> = these
        .as_slice()
        .iter()
        .filter(|domain| !others.as_slice().contains(domain))
        .map(|domain| domain.as_str())
        .collect();
    (!missing.is_empty()).then(|| format!("{verb} {}", missing.join(", ")))
}

/// « désactive la musique et les vidéos sur tout le serveur (aucun réglage
/// n'est effacé) » (F542).
pub(super) fn playback_text(state: FeatureState) -> &'static str {
    match state {
        FeatureState::Enabled => "active la musique et les vidéos",
        FeatureState::Disabled => {
            "désactive la musique et les vidéos sur tout le serveur (aucun réglage n'est effacé)"
        }
    }
}

/// « déclare le programme de musique d75a…511a » (F545); the caller gives two
/// different values.
pub(super) fn companion_key_text(from: Option<CompanionKey>, to: Option<CompanionKey>) -> String {
    let short = |key: CompanionKey| super::short_key(&key.get());
    match (from, to) {
        (Some(from), Some(to)) => format!(
            "change la clé du programme de musique : {} → {}",
            short(from),
            short(to)
        ),
        (None, Some(to)) => format!("déclare le programme de musique {}", short(to)),
        (Some(from), None) => format!("retire le programme de musique {}", short(from)),
        (None, None) => "ne change pas le programme de musique".to_owned(),
    }
}

/// « profil : désactive les photos, active les liens », the parts that
/// change only, data kept.
pub(super) fn profile_text(from: ProfileFeatures, to: ProfileFeatures) -> String {
    let parts = [
        ("les photos", from.photos, to.photos),
        ("les liens", from.links, to.links),
        ("les accroches", from.taglines, to.taglines),
    ];
    format!("profil : {} (rien n'est effacé)", changed(&parts))
}

/// « messages privés : désactive les groupes (rien n'est effacé) », the
/// switches that change only, conversations kept.
pub(super) fn direct_text(from: DirectFeatures, to: DirectFeatures) -> String {
    let parts = [
        ("les messages privés", from.messages, to.messages),
        ("les groupes", from.groups, to.groups),
    ];
    format!("messages privés : {} (rien n'est effacé)", changed(&parts))
}

/// « messages privés gardés 7 jours : supprime 1240 messages et 85
/// fichiers », what the new retention removes right away included (F368).
pub(super) fn direct_keep_text(keep: Retention, cut: CleanupCount) -> String {
    let kept = super::settings::kept_text("messages privés", keep);
    if cut == CleanupCount::default() {
        kept
    } else {
        format!("{kept} : supprime {}", super::removed_text(cut))
    }
}

/// « active X, désactive Y », the parts whose state changes.
fn changed(parts: &[(&str, FeatureState, FeatureState)]) -> String {
    let changed: Vec<String> = parts
        .iter()
        .filter(|(_, before, after)| before != after)
        .map(|(name, _, after)| match after {
            FeatureState::Enabled => format!("active {name}"),
            FeatureState::Disabled => format!("désactive {name}"),
        })
        .collect();
    changed.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_switches_of_direct_messages_that_change_are_named() {
        let to = DirectFeatures {
            groups: FeatureState::Disabled,
            ..DirectFeatures::default()
        };
        assert_eq!(
            direct_text(DirectFeatures::default(), to),
            "messages privés : désactive les groupes (rien n'est effacé)"
        );
    }

    #[test]
    fn a_direct_retention_says_what_it_removes_right_away() {
        assert_eq!(
            direct_keep_text(Retention::Days30, CleanupCount::default()),
            "messages privés gardés 30 jours"
        );
        let cut = CleanupCount {
            messages: 3,
            files: 1,
            bytes: 10,
        };
        assert_eq!(
            direct_keep_text(Retention::Days7, cut),
            "messages privés gardés 7 jours : supprime 3 messages et 1 fichier"
        );
        assert_eq!(
            direct_keep_text(Retention::Forever, CleanupCount::default()),
            "messages privés gardés pour toujours"
        );
    }

    #[test]
    fn only_the_parts_that_change_are_named() {
        let to = ProfileFeatures {
            photos: FeatureState::Disabled,
            ..ProfileFeatures::default()
        };
        assert_eq!(
            profile_text(ProfileFeatures::default(), to),
            "profil : désactive les photos (rien n'est effacé)"
        );
        let back = ProfileFeatures {
            links: FeatureState::Disabled,
            ..ProfileFeatures::default()
        };
        assert_eq!(
            profile_text(to, back),
            "profil : active les photos, désactive les liens (rien n'est effacé)"
        );
    }

    #[test]
    fn the_domains_that_move_are_named() {
        let lists = |allowed: &[&str], blocked: &[&str]| {
            let domains = |names: &[&str]| {
                let names = names
                    .iter()
                    .map(|name| disvoice_protocol::PreviewDomain::new(*name).unwrap());
                PreviewDomains::new(names.collect()).unwrap()
            };
            DomainLists {
                allowed: domains(allowed),
                blocked: domains(blocked),
            }
        };
        let from = lists(&["a.example", "b.example"], &["c.example"]);
        let to = lists(&["a.example", "d.example"], &["e.example"]);
        assert_eq!(
            preview_domains_text(&from, &to),
            "aperçus de liens : autorise d.example, n'autorise plus b.example, \
             bloque e.example, débloque c.example"
        );
        assert_eq!(
            link_previews_text(FeatureState::Disabled),
            "désactive les aperçus de liens (rien n'est effacé)"
        );
    }
}
