//! Command line of `yt-dlp`: always the same options, and one target built
//! here from checked values. Nothing received is ever an option of its own.

use std::ffi::OsString;

use disvoice_protocol::{MAX_PLAYBACK_QUEUE, PlaybackSearch, PlaylistId, VideoId};

use super::process::INFO_FILE;
use crate::settings::Engine;

/// Results asked for in a search: more than the 5 wanted, live streams being
/// left out afterwards. Still one request to YouTube.
const SEARCHED: usize = 10;

/// Entries asked for in a playlist: as many as a queue takes, all in one run.
/// A person adds half of them at most: the others take the place of those that
/// are left out.
const LISTED: usize = MAX_PLAYBACK_QUEUE;

/// Options of every run: no configuration of anyone, no plugin, no cookie,
/// no update, no program started, short waits.
const FIXED: &[&str] = &[
    "--ignore-config",
    "--no-plugin-dirs",
    "--no-remote-components",
    "--no-js-runtimes",
    "--no-cookies",
    "--no-cookies-from-browser",
    "--no-cache-dir",
    "--no-update",
    "--no-progress",
    "--color=never",
    "--socket-timeout=10",
    "--retries=2",
    "--extractor-retries=1",
    "--fixup=never",
    "--downloader=native",
    "--use-extractors=youtube,youtube:search,youtube:playlist,youtube:tab",
];

/// Sound wanted: Opus in WebM, relayed as it is.
const FORMAT: &str = "--format=bestaudio[ext=webm][acodec=opus]";

/// What to ask `yt-dlp`.
#[derive(Debug, Clone, Copy)]
pub(super) enum Job<'a> {
    /// Information of a video.
    Describe(&'a VideoId),
    /// Search by title.
    Search(&'a PlaybackSearch),
    /// First entries of a playlist.
    List(&'a PlaylistId),
    /// Sound of a video, on the standard output, from the information left in
    /// [`INFO_FILE`] by the program.
    Sound(&'a VideoId),
}

impl Job<'_> {
    /// Name for the logs, without anything received.
    pub(super) fn name(self) -> &'static str {
        match self {
            Job::Describe(_) => "describe",
            Job::Search(_) => "search",
            Job::List(_) => "list",
            Job::Sound(_) => "sound",
        }
    }

    /// Arguments of `yt-dlp` for this job. Without `engine`, `yt-dlp` uses
    /// the only client of YouTube that needs no JavaScript.
    pub(super) fn arguments(self, engine: Option<&Engine>) -> Vec<OsString> {
        let mut arguments: Vec<OsString> = FIXED.iter().map(OsString::from).collect();
        match engine {
            None => arguments.push(
                "--extractor-args=youtube:player_client=visionos;skip=hls,dash,translated_subs"
                    .into(),
            ),
            Some(engine) => {
                let mut runtime = OsString::from(format!("--js-runtimes={}:", engine.kind.name()));
                runtime.push(&engine.path);
                arguments.push(runtime);
                arguments.push("--extractor-args=youtube:skip=hls,dash,translated_subs".into());
            }
        }
        let target = match self {
            Job::Sound(_) => {
                arguments.extend([
                    FORMAT.into(),
                    "--output=-".into(),
                    format!("--load-info-json={INFO_FILE}").into(),
                ]);
                return arguments;
            }
            Job::Describe(video) => {
                arguments.extend([
                    "--no-playlist".into(),
                    FORMAT.into(),
                    // Without it, a live stream is only "no formats found".
                    "--ignore-no-formats-error".into(),
                ]);
                format!("https://www.youtube.com/watch?v={video}")
            }
            Job::Search(text) => {
                arguments.push("--flat-playlist".into());
                format!("ytsearch{SEARCHED}:{text}")
            }
            Job::List(playlist) => {
                arguments.extend([
                    "--yes-playlist".into(),
                    "--flat-playlist".into(),
                    format!("--playlist-items=1:{LISTED}").into(),
                ]);
                format!("https://www.youtube.com/playlist?list={playlist}")
            }
        };
        arguments.extend(["--dump-single-json".into(), "--".into(), target.into()]);
        arguments
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(arguments: Vec<OsString>) -> Vec<String> {
        arguments
            .into_iter()
            .map(|argument| argument.into_string().unwrap())
            .collect()
    }

    /// Everything before `--`, and the only thing after it.
    fn split(arguments: Vec<OsString>) -> (Vec<String>, String) {
        let mut arguments = texts(arguments);
        let target = arguments.pop().unwrap();
        assert_eq!(arguments.pop().unwrap(), "--");
        assert!(arguments.iter().all(|a| a.starts_with("--") && a != "--"));
        (arguments, target)
    }

    /// F547: a value that looks like an option stays inside the target, and
    /// changes none of the options.
    #[test]
    fn what_is_received_only_enters_the_target() {
        let video = |id: &str| VideoId::new(id).unwrap();
        let (options, target) = split(Job::Describe(&video("-abcdefghij")).arguments(None));
        assert_eq!(target, "https://www.youtube.com/watch?v=-abcdefghij");
        let (same, _) = split(Job::Describe(&video("aaaaaaaaaaa")).arguments(None));
        assert_eq!(options, same);

        let search = |text: &str| PlaybackSearch::new(text).unwrap();
        let (options, _) = split(Job::Search(&search("a song")).arguments(None));
        for hostile in [
            "--exec=touch /tmp/x",
            "-o/etc/passwd",
            "--",
            "$(reboot); `reboot` | reboot & \"'\\",
            "https://example.org/x",
            "ytsearchall:x",
            "%(title)s",
        ] {
            let (same, target) = split(Job::Search(&search(hostile)).arguments(None));
            assert_eq!(options, same, "{hostile}");
            assert_eq!(target, format!("ytsearch10:{hostile}"));
        }

        let list = PlaylistId::new("--exec").unwrap();
        let (options, target) = split(Job::List(&list).arguments(None));
        assert_eq!(target, "https://www.youtube.com/playlist?list=--exec");
        assert!(options.iter().any(|o| o == "--playlist-items=1:200"));
    }

    /// The sound goes to the standard output, from the file of the program:
    /// no address is given.
    #[test]
    fn a_sound_has_no_target() {
        let video = VideoId::new("aaaaaaaaaaa").unwrap();
        let arguments = texts(Job::Sound(&video).arguments(None));
        assert!(arguments.iter().all(|a| a.starts_with("--") && a != "--"));
        for needed in ["--output=-", "--load-info-json=info.json"] {
            assert!(arguments.iter().any(|a| a == needed), "{needed}");
        }
        for refused in [
            "https:",
            "aaaaaaaaaaa",
            "--dump",
            "--ignore-no-formats-error",
        ] {
            assert!(!arguments.iter().any(|a| a.contains(refused)), "{refused}");
        }
    }

    #[test]
    fn no_run_reads_a_configuration_or_starts_a_program() {
        let video = VideoId::new("aaaaaaaaaaa").unwrap();
        let engine: Engine = "deno:/usr/bin/deno".parse().unwrap();
        let describe = |engine| split(Job::Describe(&video).arguments(engine)).0;
        let sound = texts(Job::Sound(&video).arguments(None));
        for options in [describe(None), describe(Some(&engine)), sound] {
            for needed in [
                "--ignore-config",
                "--no-plugin-dirs",
                "--no-remote-components",
                "--no-cookies",
                "--no-update",
            ] {
                assert!(options.iter().any(|o| o == needed), "{needed}");
            }
            for refused in ["--exec", "--downloader-args", "--postprocessor", "--config"] {
                assert!(!options.iter().any(|o| o.starts_with(refused)), "{refused}");
            }
        }
    }

    /// The engine of the admin comes after `--no-js-runtimes`, which clears
    /// the list; without one, no engine is named.
    #[test]
    fn the_engine_is_that_of_the_admin_or_none() {
        let video = VideoId::new("aaaaaaaaaaa").unwrap();
        let place = |arguments: &[String], wanted: &str| arguments.iter().position(|a| a == wanted);
        let without = texts(Job::Describe(&video).arguments(None));
        assert!(!without.iter().any(|a| a.starts_with("--js-runtimes")));
        let engine: Engine = "quickjs:/opt/qjs".parse().unwrap();
        let with = texts(Job::Describe(&video).arguments(Some(&engine)));
        let cleared = place(&with, "--no-js-runtimes").unwrap();
        let named = place(&with, "--js-runtimes=quickjs:/opt/qjs").unwrap();
        assert!(cleared < named);
        assert!(!with.iter().any(|a| a.contains("visionos")));
    }
}
