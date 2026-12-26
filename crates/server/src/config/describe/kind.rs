//! Plain-language text of the type of a channel, with the settings that
//! only a voice channel has: bitrate, rights to share, to send a webcam and to
//! launch music or a video.

use disvoice_protocol::{ChannelKind, PlaybackPolicy, SharePolicy};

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
        ChannelKind::Voice {
            share,
            webcam,
            playback,
            ..
        } => {
            if share != SharePolicy::default() {
                parts.push(share_text(share).to_owned());
            }
            if webcam != SharePolicy::default() {
                parts.push(webcam_text(webcam).to_owned());
            }
            if playback != PlaybackPolicy::default() {
                parts.push(playback_text(playback).to_owned());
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

/// What changes in the kind of a channel: bitrate, rights to share, to send a
/// webcam and to launch music or a video.
pub(super) fn kind_delta(from: ChannelKind, to: ChannelKind) -> Vec<String> {
    match (from, to) {
        (ChannelKind::Text, ChannelKind::Text) => Vec::new(),
        (
            ChannelKind::Voice {
                bitrate: old,
                share: old_share,
                webcam: old_webcam,
                playback: old_playback,
            },
            ChannelKind::Voice {
                bitrate,
                share,
                webcam,
                playback,
            },
        ) => {
            let mut parts = Vec::new();
            if old != bitrate {
                parts.push(format!("débit {} → {} kbit/s", old.kbps(), bitrate.kbps()));
            }
            parts.extend(changed(old_share, share, share_text));
            parts.extend(changed(old_webcam, webcam, webcam_text));
            parts.extend(changed(old_playback, playback, playback_text));
            parts
        }
        (
            ChannelKind::Text,
            ChannelKind::Voice {
                bitrate,
                share,
                webcam,
                playback,
            },
        ) => {
            vec![
                format!("devient vocal à {} kbit/s", bitrate.kbps()),
                share_text(share).to_owned(),
                webcam_text(webcam).to_owned(),
                playback_text(playback).to_owned(),
            ]
        }
        (ChannelKind::Voice { .. }, ChannelKind::Text) => vec!["devient texte".to_owned()],
    }
}

/// Text of a right, if it changed.
fn changed<R: PartialEq + Copy>(from: R, to: R, text: fn(R) -> &'static str) -> Option<String> {
    (from != to).then(|| text(to).to_owned())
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

/// Right to launch music or a video, in plain language (F541).
fn playback_text(playback: PlaybackPolicy) -> &'static str {
    match playback {
        PlaybackPolicy::Everyone => "musique et vidéos ouvertes à tous",
        PlaybackPolicy::Admins => "musique et vidéos réservées aux admins",
        PlaybackPolicy::Nobody => "musique et vidéos interdites, aux admins aussi",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::Bitrate;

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
                "webcam ouverte à tous",
                "musique et vidéos ouvertes à tous"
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

    /// F541: the same for the right to launch music and videos.
    #[test]
    fn playback_right_is_spelled_out() {
        let voice = |playback| ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share: SharePolicy::Admins,
            webcam: SharePolicy::Admins,
            playback,
        };
        for (right, text) in [
            (
                PlaybackPolicy::Everyone,
                "musique et vidéos ouvertes à tous",
            ),
            (
                PlaybackPolicy::Admins,
                "musique et vidéos réservées aux admins",
            ),
            (
                PlaybackPolicy::Nobody,
                "musique et vidéos interdites, aux admins aussi",
            ),
        ] {
            let became = kind_delta(ChannelKind::Text, voice(right));
            assert_eq!(became[3], text);
            let other = match right {
                PlaybackPolicy::Everyone => PlaybackPolicy::Nobody,
                PlaybackPolicy::Admins | PlaybackPolicy::Nobody => PlaybackPolicy::Everyone,
            };
            assert_eq!(kind_delta(voice(other), voice(right)), [text]);
            assert!(kind_delta(voice(right), voice(right)).is_empty());
        }
    }
}
