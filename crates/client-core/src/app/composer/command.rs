//! Commands written in the chat for the music and videos (F514): what a draft
//! asks for, in pure logic. Nothing is sent here, and nothing says whether it
//! is allowed ([`super::super::playback`]).
//!
//! A command starts at the very first character of the message. An unknown
//! word after the `!` makes an ordinary message ("!!!", "!bonjour").

use std::time::Duration;

use disvoice_protocol::{
    LinkRefusal, PlaybackMedia, PlaybackSearch, PlaybackSpeed, PlaybackVolume, YoutubeLink,
};

use crate::i18n::command_word;

/// A word known after the `!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandWord {
    /// Launches music.
    Play,
    /// Launches a video.
    Watch,
    /// Pauses for everyone.
    Pause,
    /// Plays again.
    Resume,
    /// Goes to a position.
    Seek,
    /// Goes to the next item.
    Skip,
    /// Removes an item that waits.
    Remove,
    /// Speed of a video.
    Speed,
    /// Volume for everyone.
    Volume,
    /// Opens the queue.
    Queue,
    /// Stops everything.
    Stop,
    /// Removes what waits.
    Clear,
}

impl CommandWord {
    /// All of them, as they are offered.
    pub(crate) const ALL: [Self; 12] = [
        Self::Watch,
        Self::Play,
        Self::Pause,
        Self::Resume,
        Self::Seek,
        Self::Skip,
        Self::Queue,
        Self::Remove,
        Self::Speed,
        Self::Volume,
        Self::Clear,
        Self::Stop,
    ];

    /// The word as it is written, `!` included.
    pub(crate) fn written(self) -> &'static str {
        command_word(self)
    }

    /// Is something to be written after it?
    pub(crate) fn takes_a_value(self) -> bool {
        match self {
            Self::Play | Self::Watch | Self::Seek | Self::Remove | Self::Speed | Self::Volume => {
                true
            }
            Self::Pause | Self::Resume | Self::Skip | Self::Queue | Self::Stop | Self::Clear => {
                false
            }
        }
    }
}

/// What to launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// A link to YouTube (F515).
    Link(YoutubeLink),
    /// A title to search for (F517).
    Title(PlaybackSearch),
}

/// Where to go in the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeekTo {
    /// `1:30`, `1:02:03`, `83`.
    At(Duration),
    /// `+30`.
    Forward(Duration),
    /// `-10`.
    Back(Duration),
}

/// A command well written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChatCommand {
    Launch(PlaybackMedia, Wanted),
    Pause,
    Resume,
    Seek(SeekTo),
    Skip,
    /// By its number in the queue, from 1.
    Remove(usize),
    Speed(PlaybackSpeed),
    Volume(PlaybackVolume),
    Queue,
    Stop,
    Clear,
}

/// What is to be corrected in a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandFault {
    /// Nothing after `!play` or `!watch`.
    NothingToLaunch(CommandWord),
    /// A link to another site than YouTube.
    OtherSite,
    /// A link to YouTube that names neither a video nor a playlist.
    NothingToPlay,
    /// A title too long, or on several lines.
    Title,
    /// Not a position.
    Position,
    /// Not a number of the queue.
    Number,
    /// Not one of the four speeds.
    Speed,
    /// Not a volume from 0 to 100.
    Volume,
    /// Something follows a word that stands alone.
    Alone(CommandWord),
}

impl ChatCommand {
    /// The word it starts with.
    pub(crate) fn word(&self) -> CommandWord {
        match self {
            Self::Launch(PlaybackMedia::Music, _) => CommandWord::Play,
            Self::Launch(PlaybackMedia::Video, _) => CommandWord::Watch,
            Self::Pause => CommandWord::Pause,
            Self::Resume => CommandWord::Resume,
            Self::Seek(_) => CommandWord::Seek,
            Self::Skip => CommandWord::Skip,
            Self::Remove(_) => CommandWord::Remove,
            Self::Speed(_) => CommandWord::Speed,
            Self::Volume(_) => CommandWord::Volume,
            Self::Queue => CommandWord::Queue,
            Self::Stop => CommandWord::Stop,
            Self::Clear => CommandWord::Clear,
        }
    }
}

/// Reads a draft: `None`, it is an ordinary message.
pub(crate) fn read(draft: &str) -> Option<Result<ChatCommand, CommandFault>> {
    let end = draft.find(char::is_whitespace).unwrap_or(draft.len());
    let (written, rest) = draft.split_at(end);
    let mut words = CommandWord::ALL.into_iter();
    let word = words.find(|word| word.written().eq_ignore_ascii_case(written))?;
    Some(command(word, rest.trim()))
}

fn command(word: CommandWord, value: &str) -> Result<ChatCommand, CommandFault> {
    if !word.takes_a_value() && !value.is_empty() {
        return Err(CommandFault::Alone(word));
    }
    Ok(match word {
        CommandWord::Play => ChatCommand::Launch(PlaybackMedia::Music, wanted(word, value)?),
        CommandWord::Watch => ChatCommand::Launch(PlaybackMedia::Video, wanted(word, value)?),
        CommandWord::Pause => ChatCommand::Pause,
        CommandWord::Resume => ChatCommand::Resume,
        CommandWord::Seek => ChatCommand::Seek(destination(value).ok_or(CommandFault::Position)?),
        CommandWord::Skip => ChatCommand::Skip,
        CommandWord::Remove => {
            let number = number(value).and_then(|number| usize::try_from(number).ok());
            let number = number.filter(|number| *number > 0);
            ChatCommand::Remove(number.ok_or(CommandFault::Number)?)
        }
        CommandWord::Speed => ChatCommand::Speed(speed(value).ok_or(CommandFault::Speed)?),
        CommandWord::Volume => {
            let percent = value.strip_suffix('%').map_or(value, str::trim_end);
            let volume = number(percent).and_then(|percent| PlaybackVolume::new(percent).ok());
            ChatCommand::Volume(volume.ok_or(CommandFault::Volume)?)
        }
        CommandWord::Queue => ChatCommand::Queue,
        CommandWord::Stop => ChatCommand::Stop,
        CommandWord::Clear => ChatCommand::Clear,
    })
}

fn wanted(word: CommandWord, value: &str) -> Result<Wanted, CommandFault> {
    if value.is_empty() {
        return Err(CommandFault::NothingToLaunch(word));
    }
    match YoutubeLink::parse(value) {
        Ok(link) => Ok(Wanted::Link(link)),
        Err(LinkRefusal::OtherSite) => Err(CommandFault::OtherSite),
        Err(LinkRefusal::NothingToPlay) => Err(CommandFault::NothingToPlay),
        Err(LinkRefusal::NotALink) => PlaybackSearch::new(value)
            .map(Wanted::Title)
            .map_err(|_| CommandFault::Title),
    }
}

/// Digits only: neither a sign nor a blank.
fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

fn destination(text: &str) -> Option<SeekTo> {
    if let Some(forward) = text.strip_prefix('+') {
        return moment(forward).map(SeekTo::Forward);
    }
    if let Some(back) = text.strip_prefix('-') {
        return moment(back).map(SeekTo::Back);
    }
    moment(text).map(SeekTo::At)
}

/// Seconds, `minutes:seconds` or `hours:minutes:seconds`; under 60 after a
/// colon.
fn moment(text: &str) -> Option<Duration> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut seconds: u64 = 0;
    for (place, part) in parts.into_iter().enumerate() {
        let value = number(part)?;
        if place > 0 && (value >= 60 || part.len() > 2) {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(value)?;
    }
    Some(Duration::from_secs(seconds))
}

fn speed(text: &str) -> Option<PlaybackSpeed> {
    match text.replace(',', ".").as_str() {
        "1" | "1.0" => Some(PlaybackSpeed::Normal),
        "1.25" => Some(PlaybackSpeed::Faster),
        "1.5" | "1.50" => Some(PlaybackSpeed::Fast),
        "2" | "2.0" => Some(PlaybackSpeed::Double),
        _ => None,
    }
}

/// The commands among `offered` that the word being typed can become (F529);
/// empty once it is written whole, and past it.
pub(crate) fn proposed(draft: &str, caret: usize, offered: &[CommandWord]) -> Vec<CommandWord> {
    let word = draft.split(char::is_whitespace).next().unwrap_or_default();
    if !word.starts_with('!') || caret == 0 || caret > word.len() {
        return Vec::new();
    }
    let begins = |command: &&CommandWord| {
        let start = command.written().get(..word.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(word))
    };
    let found: Vec<CommandWord> = offered.iter().filter(begins).copied().collect();
    let whole = found.iter().any(|one| one.written().len() == word.len());
    if whole { Vec::new() } else { found }
}

/// Draft where this command replaces the word being typed, and the cursor
/// place.
pub(crate) fn complete(draft: &str, chosen: CommandWord) -> (String, usize) {
    let end = draft.find(char::is_whitespace).unwrap_or(draft.len());
    let (word, rest) = (chosen.written(), draft[end..].trim_start());
    let text = if chosen.takes_a_value() || !rest.is_empty() {
        format!("{word} {rest}")
    } else {
        word.to_owned()
    };
    let caret = text.len() - rest.len();
    (text, caret)
}

#[cfg(test)]
mod tests;
