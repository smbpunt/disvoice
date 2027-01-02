//! Music and videos of the voice channels, in English.

use disvoice_protocol::{FeatureState, PlaybackFailure, PlaybackMedia};

use crate::app::{CommandFault, CommandWord, PlaybackRefusal};
use crate::i18n::playback::{NotPlayed, PlaybackLabel, PlaybackText, minutes};
use crate::i18n::{Lang, VersionText};

const UNAVAILABLE: &str = "Not available on this server";

pub(crate) fn label(label: PlaybackLabel) -> &'static str {
    match label {
        PlaybackLabel::Music => "Music",
        PlaybackLabel::Video => "Video",
        PlaybackLabel::Bot => "Bot",
        PlaybackLabel::Waiting => "Waiting",
        PlaybackLabel::Loading => "Loading…",
        PlaybackLabel::Paused => "Paused",
        PlaybackLabel::Pause => "Pause for everyone",
        PlaybackLabel::Resume => "Resume for everyone",
        PlaybackLabel::PauseShort => "Pause",
        PlaybackLabel::ResumeShort => "Resume",
        PlaybackLabel::Next => "Next",
        PlaybackLabel::Speed => "Speed for everyone",
        PlaybackLabel::Progress => "Progress",
        PlaybackLabel::MyVolume => "Volume",
        PlaybackLabel::Queue(PlaybackMedia::Music) => "Music queue",
        PlaybackLabel::Queue(PlaybackMedia::Video) => "Video queue",
        PlaybackLabel::QueueShort => "Queue",
        PlaybackLabel::QueueEmpty => "Nothing is waiting in the queue.",
        PlaybackLabel::Remove => "Remove",
        PlaybackLabel::ClearQueue => "Empty the queue",
        PlaybackLabel::ClearHint => "Removes all that is waiting, for everyone",
        PlaybackLabel::ClearMine => "Remove my requests",
        PlaybackLabel::StopAll => "Stop everything",
        PlaybackLabel::StopHint => "Stops what plays and empties the queue, for everyone",
        PlaybackLabel::SeeVideo => "Go to the video",
        PlaybackLabel::JoinVideo => "Join and see the video",
        PlaybackLabel::InVoiceNow => "Playing in the voice channel",
        PlaybackLabel::WatchTogether => "Watch together",
        PlaybackLabel::Launching => "Launching…",
        PlaybackLabel::HeldRefused => "YouTube is refusing requests for now.",
        PlaybackLabel::HeldLost => "Interrupted: the server no longer receives the music.",
        PlaybackLabel::HeldReady => "Interrupted, ready to resume.",
    }
}

pub(crate) fn text(text: &PlaybackText) -> String {
    match text {
        PlaybackText::RequestedBy(name) => format!("Requested by {name}"),
        PlaybackText::NoteLead(PlaybackMedia::Music, name) => {
            format!("Music requested by {name}:")
        }
        PlaybackText::NoteLead(PlaybackMedia::Video, name) => {
            format!("Video requested by {name}:")
        }
        PlaybackText::PlaylistLead(PlaybackMedia::Music, name) => {
            format!("Music playlist requested by {name}:")
        }
        PlaybackText::PlaylistLead(PlaybackMedia::Video, name) => {
            format!("Video playlist requested by {name}:")
        }
        PlaybackText::PlaylistAdded(1) => "1 item added to the queue".to_owned(),
        PlaybackText::PlaylistAdded(count) => format!("{count} items added to the queue"),
        PlaybackText::NotPlayed(why) => not_played(*why).to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Music) => "Music: ".to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Video) => "Video: ".to_owned(),
        PlaybackText::Help(word, music) => help(*word, *music).to_owned(),
        PlaybackText::Fault(fault, music) => self::fault(*fault, *music),
        PlaybackText::Refused(refusal) => refused(*refusal),
        PlaybackText::Queued {
            place,
            added,
            requested,
        } => queued(*place, *added, *requested),
        PlaybackText::Failed(failure) => failed(*failure),
        PlaybackText::Searching(title) => format!("Searching for “{title}”…"),
        PlaybackText::Results(title) => format!("Results for “{title}”"),
        PlaybackText::NothingFound(title) => format!("No result for “{title}”"),
        PlaybackText::ResumeIn(left) => format!("Resume in {left}"),
        PlaybackText::HeldRefusedFor(left) => {
            format!("YouTube is refusing requests for now. It can resume in {left}.")
        }
        PlaybackText::MusicLost(1) => {
            "The music stopped, the server no longer receives it: 1 track removed from the queue"
                .to_owned()
        }
        PlaybackText::MusicLost(count) => {
            format!(
                "The music stopped, the server no longer receives it: {count} tracks removed from the queue"
            )
        }
        PlaybackText::LaunchRefused(reason) => format!("Cannot launch: {reason}"),
        PlaybackText::ActionRefused(reason) => format!("Playback unchanged: {reason}"),
    }
}

fn not_played(why: NotPlayed) -> &'static str {
    match why {
        NotPlayed::Blocked => "Not played: YouTube does not allow it to play here",
        NotPlayed::Live => "Not played: a live stream cannot be launched",
        NotPlayed::Failed => "Not played: the music could not be fetched",
        NotPlayed::Unknown => "Your version of Disvoice cannot tell whether it was played",
    }
}

fn help(word: CommandWord, music: FeatureState) -> &'static str {
    match word {
        CommandWord::Play => "listen to music together: a title or a YouTube link",
        CommandWord::Watch => match music {
            FeatureState::Enabled => "watch a video together: a title or a YouTube link",
            FeatureState::Disabled => "watch a video together: a YouTube link",
        },
        CommandWord::Pause => "pause for everyone",
        CommandWord::Resume => "resume for everyone",
        CommandWord::Seek => "go to a position: 1:30, +30 or -10",
        CommandWord::Skip => "go to the next one",
        CommandWord::Remove => "remove from the queue, by its number",
        CommandWord::Speed => "speed of the video: 1, 1.25, 1.5 or 2",
        CommandWord::Queue => "see the queue",
        CommandWord::Stop => "stop what plays, with its queue",
        CommandWord::Clear => {
            "empty the queue of what plays; for a member, only what they asked for"
        }
    }
}

fn fault(fault: CommandFault, music: FeatureState) -> String {
    match fault {
        CommandFault::NothingToLaunch(word)
            if word == CommandWord::Play || music == FeatureState::Enabled =>
        {
            format!("Add a title or a YouTube link after {}", word.written())
        }
        CommandFault::NothingToLaunch(word) => {
            format!("Add a YouTube link after {}", word.written())
        }
        CommandFault::OtherSite => "Only YouTube links can be launched".to_owned(),
        CommandFault::NothingToPlay => {
            "This YouTube link leads to neither a video nor a playlist".to_owned()
        }
        CommandFault::Title => "Title too long, or on several lines".to_owned(),
        CommandFault::Position => {
            "Position expected after !seek: 1:30, 1:02:03, 83, +30 or -10".to_owned()
        }
        CommandFault::Number => "Number of the queue expected after !remove: 1, 2, 3…".to_owned(),
        CommandFault::Speed => "Speed expected after !speed: 1, 1.25, 1.5 or 2".to_owned(),
        CommandFault::Alone(word) => {
            format!(
                "{} is written alone, or followed by music or video",
                word.written()
            )
        }
    }
}

fn refused(refusal: PlaybackRefusal) -> String {
    match refusal {
        PlaybackRefusal::InConversation => {
            "Playback commands are written in a channel, not in a direct message"
        }
        PlaybackRefusal::Offline => "Not connected to the server",
        PlaybackRefusal::NotInVoice => "Join a voice channel of this server first",
        PlaybackRefusal::NotAllowed => {
            "The right of this voice channel does not let you launch music or a video"
        }
        PlaybackRefusal::Disabled | PlaybackRefusal::Unavailable => UNAVAILABLE,
        PlaybackRefusal::NothingPlays(None) => "Nothing is playing in your voice channel",
        PlaybackRefusal::NothingPlays(Some(PlaybackMedia::Music)) => {
            "No music is playing in your voice channel"
        }
        PlaybackRefusal::NothingPlays(Some(PlaybackMedia::Video)) => {
            "No video is playing in your voice channel"
        }
        PlaybackRefusal::WhichOne(word) => {
            let word = word.written();
            return format!("Music and a video are playing: write {word} music or {word} video");
        }
        PlaybackRefusal::NoControl => {
            "Only the person who requested it and those with the right can do this"
        }
        PlaybackRefusal::AdminOnly => "You do not have this right",
        PlaybackRefusal::NothingToClear => "Nothing to remove from the queue",
        PlaybackRefusal::NoSuchNumber(number) => {
            return format!("No number {number} in the queue");
        }
        PlaybackRefusal::MusicSpeed => "The speed can only be changed for a video",
    }
    .to_owned()
}

fn queued(place: u64, added: u64, requested: u64) -> String {
    match (requested, place) {
        (0 | 1, place) => format!("Added to the queue, in position {place}"),
        (requested, 0) => format!("{added} added out of {requested}"),
        (requested, place) => {
            format!("{added} added out of {requested}, from position {place}")
        }
    }
}

fn failed(failure: PlaybackFailure) -> String {
    match failure {
        PlaybackFailure::MusicNotInstalled => UNAVAILABLE,
        PlaybackFailure::MusicUnavailable => "Music is unavailable for now",
        PlaybackFailure::NotFound => "Private or unknown video",
        PlaybackFailure::NotPlayable => "This video only plays on YouTube",
        PlaybackFailure::Live => "A live stream cannot be launched",
        PlaybackFailure::AdultsOnly => "This video is restricted to adults",
        PlaybackFailure::TooLong => "Too long: 6 h at most for music, 12 h for a video",
        PlaybackFailure::QueueFull => "Queue full: 200 items at most, 100 of them per member",
        PlaybackFailure::RateLimited => "Too many requests in a minute: wait a little",
        PlaybackFailure::YoutubeRefuses { retry_in_ms } => {
            return match minutes(retry_in_ms) {
                1 => "YouTube is refusing requests for now. Try again in 1 minute.".to_owned(),
                minutes => {
                    format!("YouTube is refusing requests for now. Try again in {minutes} minutes.")
                }
            };
        }
        PlaybackFailure::YoutubeUnavailable => "YouTube does not answer: try again later",
        PlaybackFailure::Unknown => VersionText::UnknownRefusal.text(Lang::En),
        PlaybackFailure::NoLongerAllowed => {
            "Nothing was launched: you left the voice channel, or lost the right to launch there"
        }
    }
    .to_owned()
}
