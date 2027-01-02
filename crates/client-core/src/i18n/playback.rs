//! Music and videos of the voice channels (F514 to F529): commands of the
//! chat, banner, queue, and what a launch becomes.

use disvoice_protocol::{FeatureState, PlaybackFailure, PlaybackMedia, RetryDelay};

use super::{Lang, en, fr};
use crate::app::{CommandFault, CommandWord, PlaybackRefusal};

/// Fixed text of the music and videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackLabel {
    /// What plays is music (F527).
    Music,
    /// What plays is a video (F527).
    Video,
    /// Tag of the music among the participants: not a person (F527).
    Bot,
    /// Nobody watches yet.
    Waiting,
    /// The item is being prepared, or the queue is awaited.
    Loading,
    /// Paused for everyone.
    Paused,
    /// Button: pause for everyone (F523).
    Pause,
    /// Button: play again.
    Resume,
    /// The same two on the card of the music, short (F527).
    PauseShort,
    /// Greyed as long as the music cannot be played again (F549, F564).
    ResumeShort,
    /// Button: next item.
    Next,
    /// Speed of a video.
    Speed,
    /// Progress bar.
    Progress,
    /// My own volume of the music, on its card (F526).
    MyVolume,
    /// Title of the queue of the music or of the videos, and the button that
    /// opens it (F528).
    Queue(PlaybackMedia),
    /// The button that opens it on the card of the music, short.
    QueueShort,
    /// Nothing waits.
    QueueEmpty,
    /// Button of an item that waits.
    Remove,
    /// Admin's button: removes all that waits, in two presses (F562).
    ClearQueue,
    /// Its tooltip: what will be lost.
    ClearHint,
    /// Member's button: removes what they asked for and waits (F562).
    ClearMine,
    /// Admin's button: what plays and its queue (F562).
    StopAll,
    /// Its tooltip: what will be lost.
    StopHint,
    /// Under the note of a video, in its voice channel (F539).
    SeeVideo,
    /// The same, out of it.
    JoinVideo,
    /// Beside them; the voice channel is never named.
    InVoiceNow,
    /// Button of the preview of a video (F518).
    WatchTogether,
    /// A launch is on its way, until the server answers.
    Launching,
    /// The music is held back: YouTube refuses the requests (F564).
    HeldRefused,
    /// The music is held back: its program is away (F549).
    HeldLost,
    /// Held back until someone plays it again (F549, F564).
    HeldReady,
}

impl PlaybackLabel {
    /// Text in this language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::playback::label(self),
            Lang::En => en::playback::label(self),
        }
    }
}

/// Whole minutes left before YouTube can be asked again (F564), never too few.
pub(super) fn minutes(wait: RetryDelay) -> u64 {
    wait.get().div_ceil(60_000)
}

/// A command as it is written, `!` included (F514): the same in both
/// languages.
pub(crate) fn command_word(word: CommandWord) -> &'static str {
    match word {
        CommandWord::Play => "!play",
        CommandWord::Watch => "!watch",
        CommandWord::Pause => "!pause",
        CommandWord::Resume => "!resume",
        CommandWord::Seek => "!seek",
        CommandWord::Skip => "!skip",
        CommandWord::Remove => "!remove",
        CommandWord::Speed => "!speed",
        CommandWord::Queue => "!queue",
        CommandWord::Stop => "!stop",
        CommandWord::Clear => "!clear",
    }
}

/// How a command names the music or the video (F514): both languages are read,
/// whatever the one displayed.
pub(crate) fn media_words(media: PlaybackMedia) -> &'static [&'static str] {
    match media {
        PlaybackMedia::Music => &["musique", "music"],
        PlaybackMedia::Video => &["vidéo", "video"],
    }
}

/// Why the item of a note was not played (F539).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotPlayed {
    /// YouTube does not allow it here.
    Blocked,
    /// It is a live stream.
    Live,
    /// The music could not be fetched.
    Failed,
    /// This version does not know what became of it.
    Unknown,
}

/// Sentence of the music and videos, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackText {
    /// Who asked for the item.
    RequestedBy(String),
    /// Start of the note of a playback, before its title: music or video, and
    /// who asked for it (F539).
    NoteLead(PlaybackMedia, String),
    /// The same for a playlist (F563).
    PlaylistLead(PlaybackMedia, String),
    /// How many of its items were added (F563).
    PlaylistAdded(u64),
    /// Why the item of a note was not played (F539).
    NotPlayed(NotPlayed),
    /// Before the title of a note, in an excerpt.
    NotePrefix(PlaybackMedia),
    /// What a command does, in the list offered after `!` (F529), with the
    /// music program or without: a title can only be searched for with it.
    Help(CommandWord, FeatureState),
    /// A command badly written (F514), with the music program or without.
    Fault(CommandFault, FeatureState),
    /// Not possible here, now or for me: nothing was sent.
    Refused(PlaybackRefusal),
    /// Launched (F519): place of the first item added (0: it plays at once),
    /// how many were added, and out of how many.
    Queued {
        /// Place in the queue.
        place: u64,
        /// Added.
        added: u64,
        /// Asked for.
        requested: u64,
    },
    /// Not launched (F520).
    Failed(PlaybackFailure),
    /// This title is being searched for (F517).
    Searching(String),
    /// Over the results of this title.
    Results(String),
    /// No result for this title.
    NothingFound(String),
    /// "Resume", greyed for this long, as `9:32` (F564).
    ResumeIn(String),
    /// The same wait, for whoever has no such button.
    HeldRefusedFor(String),
    /// The music is lost, and this many items with it (F549).
    MusicLost(u64),
    /// The server refused a launch, for this reason.
    LaunchRefused(String),
    /// The server refused an action on what plays, for this reason.
    ActionRefused(String),
}

impl PlaybackText {
    /// Text in this language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::playback::text(self),
            Lang::En => en::playback::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use disvoice_protocol::RetryDelay;

    use super::*;

    fn failures() -> [PlaybackFailure; 12] {
        let retry_in_ms = RetryDelay::new(600_000).unwrap();
        [
            PlaybackFailure::MusicNotInstalled,
            PlaybackFailure::MusicUnavailable,
            PlaybackFailure::NotFound,
            PlaybackFailure::NotPlayable,
            PlaybackFailure::Live,
            PlaybackFailure::AdultsOnly,
            PlaybackFailure::TooLong,
            PlaybackFailure::QueueFull,
            PlaybackFailure::RateLimited,
            PlaybackFailure::YoutubeRefuses { retry_in_ms },
            PlaybackFailure::YoutubeUnavailable,
            PlaybackFailure::NoLongerAllowed,
        ]
    }

    /// F520: each reason has a sentence of its own, in both languages.
    #[test]
    fn each_failure_has_its_sentence() {
        let mut seen = HashSet::new();
        for lang in [Lang::Fr, Lang::En] {
            for failure in failures() {
                let text = PlaybackText::Failed(failure).text(lang);
                assert!(seen.insert(text), "{failure:?} {lang:?}");
            }
        }
    }

    /// F564: in whole minutes, never too few.
    #[test]
    fn a_refusal_of_youtube_says_how_long_to_wait() {
        for (ms, expected) in [
            (600_000, "Réessayez dans 10 minutes."),
            (540_001, "Réessayez dans 10 minutes."),
            (60_000, "Réessayez dans 1 minute."),
            (1, "Réessayez dans 1 minute."),
        ] {
            let retry_in_ms = RetryDelay::new(ms).unwrap();
            let failure = PlaybackFailure::YoutubeRefuses { retry_in_ms };
            let text = PlaybackText::Failed(failure).text(Lang::Fr);
            let said = format!("YouTube refuse les demandes pour le moment. {expected}");
            assert_eq!(text, said, "{ms}");
        }
    }

    /// F563: a playlist of music or of videos, one item alone included.
    #[test]
    fn the_note_of_a_playlist_says_how_many_were_added() {
        let (music, video) = (PlaybackMedia::Music, PlaybackMedia::Video);
        let lead = |media, lang| PlaybackText::PlaylistLead(media, "bob".to_owned()).text(lang);
        assert_eq!(
            lead(music, Lang::Fr),
            "Playlist de musiques demandée par bob :"
        );
        assert_eq!(
            lead(video, Lang::Fr),
            "Playlist de vidéos demandée par bob :"
        );
        assert_eq!(lead(video, Lang::En), "Video playlist requested by bob:");
        let added = |count, lang| PlaybackText::PlaylistAdded(count).text(lang);
        assert_eq!(added(1, Lang::Fr), "1 élément ajouté à la file");
        assert_eq!(added(25, Lang::Fr), "25 éléments ajoutés à la file");
        assert_eq!(added(1, Lang::En), "1 item added to the queue");
    }

    /// F546: the words of the specification.
    #[test]
    fn without_the_music_program_the_function_is_unavailable() {
        for text in [
            PlaybackText::Refused(PlaybackRefusal::Unavailable),
            PlaybackText::Failed(PlaybackFailure::MusicNotInstalled),
        ] {
            let text = text.text(Lang::Fr);
            assert_eq!(text, "Fonctionnalité non disponible sur ce serveur");
        }
    }

    /// F519: the place, and how much of a playlist fits.
    #[test]
    fn a_launch_says_its_place() {
        let queued = |place, added, requested| {
            let text = PlaybackText::Queued {
                place,
                added,
                requested,
            };
            text.text(Lang::Fr)
        };
        assert_eq!(queued(3, 1, 1), "Ajouté à la file, en position 3");
        assert_eq!(
            queued(3, 25, 80),
            "25 ajoutés sur 80, à partir de la position 3"
        );
        assert_eq!(queued(0, 25, 80), "25 ajoutés sur 80");
        assert_eq!(queued(0, 4, 4), "4 ajoutés sur 4");
    }

    /// F529: every command is explained.
    #[test]
    fn each_command_is_explained() {
        for lang in [Lang::Fr, Lang::En] {
            for music in [FeatureState::Enabled, FeatureState::Disabled] {
                let texts = CommandWord::ALL.map(|word| PlaybackText::Help(word, music).text(lang));
                assert_eq!(HashSet::from(texts).len(), CommandWord::ALL.len());
            }
        }
    }
}
