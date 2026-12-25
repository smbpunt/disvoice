//! Throwaway prototype of T203: `yt-dlp` for the music of the V1.14.

mod fuzz;
mod growing;
mod ids;
mod kit;
mod load;
mod measure;
mod opus_toc;
mod reason;
mod report;
mod sound;
mod update;
mod webm;
mod ytdlp;

use std::env;
use std::path::PathBuf;

use anyhow::{Result, bail};

use crate::ytdlp::{Client, Engine};

#[global_allocator]
static MEMORY: fuzz::Counting = fuzz::Counting;

fn tools() -> ytdlp::Tools {
    let path = |name: &str, default: &str| PathBuf::from(env::var(name).unwrap_or(default.into()));
    let cache = path("CACHE", "/tmp/cache");
    ytdlp::Tools {
        ytdlp: path("YTDLP", "/data/yt-dlp/current/yt-dlp"),
        engines: path("ENGINES", "/usr/bin"),
        cache: (cache.as_os_str() != "none").then_some(cache),
        tmp: path("WORK", "/tmp"),
        client: match env::var("CLIENT").as_deref() {
            Ok("quickjs") => Client::Script(Engine::QuickJs),
            Ok("deno") => Client::Script(Engine::Deno),
            _ => Client::Plain,
        },
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] | ["kit"] => kit::run(),
        ["measure", kind, list, out, pause, bytes] => measure::run(
            &tools(),
            kind,
            list.as_ref(),
            out.as_ref(),
            pause.parse()?,
            bytes.parse()?,
        ),
        ["compare", file] => measure::compare(file.as_ref()),
        ["fuzz", file, rounds] => fuzz::run(file.as_ref(), rounds.parse()?),
        ["update", dir] => update::from_github(dir.as_ref()).map(|v| println!("{v:?}")),
        ["update-trials", real, dir] => update::trials(real.as_ref(), dir.as_ref()),
        ["load", list] => load::run(&tools(), list.as_ref()),
        _ => bail!("unknown command"),
    }
}
