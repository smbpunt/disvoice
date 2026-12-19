//! Plain-language text of the parts of the server that are switched on or
//! off: GIF library (F252), parts of the profile (F312), direct messages
//! and groups (F367).

use disvoice_protocol::{FeatureState, GifLibraryState, ProfileFeatures};

use crate::server_info::DirectFeatures;

/// « désactive la banque de GIF ».
pub(super) fn gif_library_text(state: GifLibraryState) -> &'static str {
    match state {
        GifLibraryState::Enabled => "active la banque de GIF",
        GifLibraryState::Disabled => "désactive la banque de GIF",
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
}
