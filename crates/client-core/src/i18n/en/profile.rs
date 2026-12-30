//! Profile, in English.

use crate::i18n::profile::{ProfileLabel, ProfileText, site_name};

pub(crate) fn label(label: ProfileLabel) -> &'static str {
    match label {
        ProfileLabel::Server => "Server",
        ProfileLabel::NoServer => NO_SERVER,
        ProfileLabel::Loading => "Reading the profile…",
        ProfileLabel::Photo => "Profile picture",
        ProfileLabel::ChoosePhoto => "Choose a picture…",
        ProfileLabel::Preparing => "Preparing the picture…",
        ProfileLabel::PreviewHint => "Preview: cropped around its centre, 256 px at most.",
        ProfileLabel::RemovePhoto => "Remove the picture",
        ProfileLabel::RemovePhotoQuestion => "Remove the picture?",
        ProfileLabel::Remove => "Remove",
        ProfileLabel::Nickname => "Nickname",
        ProfileLabel::Tagline => "Tagline",
        ProfileLabel::TaglineHint => TAGLINE_HINT,
        ProfileLabel::Links => "Links",
        ProfileLabel::NoLinks => "No link.",
        ProfileLabel::LinkField => "Address of your account or account name",
        ProfileLabel::AddLink => "Add",
        ProfileLabel::RemoveLink => "Delete this link from your profile",
        ProfileLabel::Save => "Save",
        ProfileLabel::Saving => "Saving…",
        ProfileLabel::Saved => "Saved ✓",
        ProfileLabel::Status => "Status",
        ProfileLabel::AutoAway => "Go away automatically",
        ProfileLabel::AwayDelay => "After",
        ProfileLabel::Unavailable => "Unavailable on this system.",
        ProfileLabel::Identity => "Identity",
        ProfileLabel::Retry => "Retry",
        ProfileLabel::PhotoBusy => "A picture is already being sent.",
        ProfileLabel::PhotosHidden => "Profile pictures are hidden on this device.",
        ProfileLabel::OtherSite => "This site is not in the list.",
        ProfileLabel::TooManyLinks => "Five links at most.",
        ProfileLabel::DuplicateLink => "This link is already in the list.",
        ProfileLabel::GifRefused => "GIFs are not accepted as a profile picture.",
        ProfileLabel::TooHeavy => "Image too heavy (2 MB at most).",
        ProfileLabel::NotAnImage => "This file is not a PNG, JPEG or WebP image.",
        ProfileLabel::TooManyPixels => "Image too large to be prepared.",
        ProfileLabel::NotPrepared => "The picture could not be prepared.",
        ProfileLabel::TaglineInvalid => "This tagline contains a refused character.",
        ProfileLabel::PartDisabled => "This part of the profile is disabled on this server.",
        ProfileLabel::AvatarTooLarge => "Picture too heavy for the server (256 KiB at most).",
        ProfileLabel::ServerNotAnImage => SERVER_NOT_AN_IMAGE,
        ProfileLabel::UploadExpired => "Upload expired: choose the picture again.",
        ProfileLabel::UploadIncomplete => "Upload incomplete: choose the picture again.",
        ProfileLabel::NoPhoto => "You have no picture on this server.",
        ProfileLabel::Site(site) => site_name(site),
    }
}

pub(crate) fn text(text: &ProfileText) -> String {
    match text {
        ProfileText::NicknameNow { server, nickname } => {
            format!("Your nickname on {server} is now {nickname}.")
        }
        ProfileText::NicknameTaken => "This nickname is already taken on this server.".to_owned(),
        ProfileText::NicknameFailed(reason) => format!("Nickname not changed: {reason}"),
        ProfileText::InvalidHandle(site) => {
            format!("Invalid account name for {}.", site_name(*site))
        }
        ProfileText::NotSaved(reason) => format!("Not saved: {reason}"),
        ProfileText::Minutes(minutes) => format!("{minutes} minutes"),
    }
}

/// No server connected: what the page still sets (F304).
const NO_SERVER: &str = "No server connected: picture, nickname, tagline and links are \
                         set for a connected server.";

/// What the tagline accepts (F293).
const TAGLINE_HINT: &str = "One line, 100 characters at most. Empty, the tagline is removed.";

/// `not_an_image` (F298).
const SERVER_NOT_AN_IMAGE: &str = "The server did not recognise the image: choose it again.";
