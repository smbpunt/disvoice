//! What `disvoice-cli playback queue` prints.

use disvoice_protocol::{CurrentPlayback, PlaybackEntry, PlaybackState};

use super::Told;

pub(super) fn print(told: &Told) {
    if told.current().next().is_none() {
        println!("Rien ne joue.");
        return;
    }
    told.current().for_each(print_current);
    for (number, entry) in (1..).zip(told.waiting()) {
        println!("  {number}. {}", line(entry));
    }
}

fn print_current(current: &CurrentPlayback) {
    let clock = current.clock;
    let state = match clock.state {
        PlaybackState::Waiting => "en attente d'un spectateur",
        PlaybackState::Loading => "chargement",
        PlaybackState::Paused => "en pause",
        PlaybackState::Playing => "en lecture",
    };
    let duration = current.entry.duration_ms;
    let duration = duration.map_or_else(|| "?".to_owned(), |length| time(length.get()));
    let speed = f64::from(clock.speed.percent()) / 100.0;
    println!(
        "{} : {state} à {} / {duration}, vitesse {speed}",
        line(&current.entry),
        time(clock.position_ms.get())
    );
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
}
