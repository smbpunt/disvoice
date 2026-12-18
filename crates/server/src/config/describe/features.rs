//! Plain-language text of the parts of the server that are switched on or
//! off: GIF library (F252), parts of the profile (F312).

use disvoice_protocol::{FeatureState, GifLibraryState, ProfileFeatures};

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
    let changed: Vec<String> = parts
        .into_iter()
        .filter(|(_, before, after)| before != after)
        .map(|(name, _, after)| match after {
            FeatureState::Enabled => format!("active {name}"),
            FeatureState::Disabled => format!("désactive {name}"),
        })
        .collect();
    format!("profil : {} (rien n'est effacé)", changed.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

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
