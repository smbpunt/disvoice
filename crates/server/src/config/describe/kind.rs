//! Plain-language text of the type of a channel, with the settings that
//! only a voice channel has: bitrate, rights to share and to send a webcam.

use disvoice_protocol::{ChannelKind, SharePolicy};

use super::super::document::ChannelEntry;

/// « crée le canal vocal #salon dans « Jeux », partage … », with the rights
/// other than the default ones.
pub(super) fn creation_text(channel: &ChannelEntry, place: &str) -> String {
    let kind = channel.settings.kind;
    let mut parts = vec![format!(
        "crée le canal {} #{} {place}",
        kind_word(kind),
        channel.name
    )];
    match kind {
        ChannelKind::Voice { share, webcam, .. } => {
            if share != SharePolicy::default() {
                parts.push(share_text(share).to_owned());
            }
            if webcam != SharePolicy::default() {
                parts.push(webcam_text(webcam).to_owned());
            }
        }
        ChannelKind::Text => {}
    }
    parts.join(", ")
}

fn kind_word(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Voice { .. } => "vocal",
        ChannelKind::Text => "texte",
    }
}

/// What changes in the kind of a channel: bitrate, rights to share and to
/// send a webcam.
pub(super) fn kind_delta(from: ChannelKind, to: ChannelKind) -> Vec<String> {
    match (from, to) {
        (ChannelKind::Text, ChannelKind::Text) => Vec::new(),
        (
            ChannelKind::Voice {
                bitrate: old,
                share: old_share,
                webcam: old_webcam,
                // Not in the file yet (T205).
                playback: _,
            },
            ChannelKind::Voice {
                bitrate,
                share,
                webcam,
                playback: _,
            },
        ) => {
            let mut parts = Vec::new();
            if old != bitrate {
                parts.push(format!("débit {} → {} kbit/s", old.kbps(), bitrate.kbps()));
            }
            if old_share != share {
                parts.push(share_text(share).to_owned());
            }
            if old_webcam != webcam {
                parts.push(webcam_text(webcam).to_owned());
            }
            parts
        }
        (
            ChannelKind::Text,
            ChannelKind::Voice {
                bitrate,
                share,
                webcam,
                playback: _,
            },
        ) => {
            vec![
                format!("devient vocal à {} kbit/s", bitrate.kbps()),
                share_text(share).to_owned(),
                webcam_text(webcam).to_owned(),
            ]
        }
        (ChannelKind::Voice { .. }, ChannelKind::Text) => vec!["devient texte".to_owned()],
    }
}

/// Sharing right, in plain language (F119).
fn share_text(share: SharePolicy) -> &'static str {
    match share {
        SharePolicy::Everyone => "partage d'écran ouvert à tous",
        SharePolicy::Admins => "partage d'écran réservé aux admins",
        SharePolicy::Nobody => "partage d'écran interdit",
    }
}

/// Right to send a webcam, in plain language (F469).
fn webcam_text(webcam: SharePolicy) -> &'static str {
    match webcam {
        SharePolicy::Everyone => "webcam ouverte à tous",
        SharePolicy::Admins => "webcam réservée aux admins",
        SharePolicy::Nobody => "webcam interdite",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{Bitrate, PlaybackPolicy};

    fn voice(share: SharePolicy, webcam: SharePolicy) -> ChannelKind {
        ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share,
            webcam,
            playback: PlaybackPolicy::default(),
        }
    }

    /// F119: the plan text states the sharing right of a channel that
    /// becomes voice, or whose right changes.
    #[test]
    fn share_right_is_spelled_out() {
        let voice = |share| voice(share, SharePolicy::Everyone);
        let became = kind_delta(ChannelKind::Text, voice(SharePolicy::Nobody));
        assert_eq!(
            became,
            [
                "devient vocal à 64 kbit/s",
                "partage d'écran interdit",
                "webcam ouverte à tous"
            ]
        );
        let changed = kind_delta(voice(SharePolicy::Everyone), voice(SharePolicy::Admins));
        assert_eq!(changed, ["partage d'écran réservé aux admins"]);
        assert!(kind_delta(voice(SharePolicy::Admins), voice(SharePolicy::Admins)).is_empty());
    }

    /// F469: the same for the right to send a webcam, apart from the one to
    /// share.
    #[test]
    fn webcam_right_is_spelled_out() {
        let voice = |webcam| voice(SharePolicy::Admins, webcam);
        for (right, text) in [
            (SharePolicy::Everyone, "webcam ouverte à tous"),
            (SharePolicy::Admins, "webcam réservée aux admins"),
            (SharePolicy::Nobody, "webcam interdite"),
        ] {
            let became = kind_delta(ChannelKind::Text, voice(right));
            assert_eq!(became[2], text);
            let other = match right {
                SharePolicy::Everyone => SharePolicy::Nobody,
                SharePolicy::Admins | SharePolicy::Nobody => SharePolicy::Everyone,
            };
            assert_eq!(kind_delta(voice(other), voice(right)), [text]);
            assert!(kind_delta(voice(right), voice(right)).is_empty());
        }
    }
}
