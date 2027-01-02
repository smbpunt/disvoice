//! What `disvoice-cli playback queue` prints.

use disvoice_protocol::{CurrentPlayback, PlaybackEntry, PlaybackMedia, PlaybackState};

use super::Told;

/// Prints the music and the video, each with its queue, or only the one
/// `asked` for.
pub(super) fn print(told: &Told, asked: Option<PlaybackMedia>) {
    let lines = lines(told, asked);
    if lines.is_empty() {
        println!("Rien ne joue.");
    }
    for line in lines {
        println!("{line}");
    }
}

fn lines(told: &Told, asked: Option<PlaybackMedia>) -> Vec<String> {
    let mut lines = Vec::new();
    for media in PlaybackMedia::ALL {
        let wanted = asked.is_none_or(|asked| asked == media);
        let Some(current) = told.current(media).filter(|_| wanted) else {
            continue;
        };
        let title = match media {
            PlaybackMedia::Music => "Musique",
            PlaybackMedia::Video => "Vidéo",
        };
        lines.push(title.to_owned());
        lines.push(current_line(media, current));
        let waiting = (1..).zip(told.waiting(media));
        lines.extend(waiting.map(|(number, entry)| format!("  {number}. {}", line(entry))));
    }
    lines
}

fn current_line(media: PlaybackMedia, current: &CurrentPlayback) -> String {
    let clock = current.clock;
    let state = match clock.state {
        // Nobody is needed to hear a piece of music but someone in the channel.
        PlaybackState::Waiting => match media {
            PlaybackMedia::Music => "en attente",
            PlaybackMedia::Video => "en attente d'un spectateur",
        },
        PlaybackState::Loading => "chargement",
        PlaybackState::Paused => "en pause",
        PlaybackState::Playing => "en lecture",
        PlaybackState::Unknown => "état inconnu",
    };
    let duration = current.entry.duration_ms;
    let duration = duration.map_or_else(|| "?".to_owned(), |length| time(length.get()));
    let speed = f64::from(clock.speed.percent()) / 100.0;
    format!(
        "{} : {state} à {} / {duration}, vitesse {speed}",
        line(&current.entry),
        time(clock.position_ms.get())
    )
}

fn line(entry: &PlaybackEntry) -> String {
    format!("« {} » ({})", entry.title, entry.requester.nickname)
}

/// `m:ss`, or `h:mm:ss` from one hour on.
fn time(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_reads_as_on_a_player() {
        assert_eq!(time(0), "0:00");
        assert_eq!(time(83_900), "1:23");
        assert_eq!(time(3_723_000), "1:02:03");
    }

    /// F519: each queue under its own current entry, with its own numbers.
    #[test]
    fn the_music_and_the_video_are_shown_apart() {
        use super::super::told::fabricated::{plays, replaced};
        use PlaybackMedia::{Music, Video};
        let mut told = Told::nothing(disvoice_protocol::ChannelId::new(3).unwrap());
        assert_eq!(lines(&told, None), [""; 0]);
        for (media, number) in [(Music, 1), (Video, 5)] {
            told.hear(plays(3, media, Some(number)));
            told.hear(replaced(media, &[number + 1]));
        }
        let of = |title: &str, number: u64| {
            let waits = number + 1;
            [
                title.to_owned(),
                format!("« Titre {number} » (clio) : en lecture à 0:00 / ?, vitesse 1"),
                format!("  1. « Titre {waits} » (clio)"),
            ]
        };
        let (music, video) = (of("Musique", 1), of("Vidéo", 5));
        assert_eq!(lines(&told, Some(Music)), music);
        assert_eq!(lines(&told, Some(Video)), video);
        assert_eq!(lines(&told, None), [music, video].concat());
    }
}
