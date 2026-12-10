//! T64 bench: the figures of the T57 prototype re-measured on the real
//! server. The server (`disvoice_server::start`) runs in a separate
//! process, on a database of a million messages generated like that of
//! T57; searches and sends go through real clients
//! (`client-core`: TLS, WebSocket, rights re-read through the registry,
//! database thread).
//!
//! Run by hand, in release (a full pass takes a few
//! minutes and writes about 400 MB into `--dir`):
//!
//! ```text
//! cargo run --release -p disvoice-server --example search_bench -- --dir <folder>
//! ```
//!
//! Options: `--messages N` (1,000,000), `--passes N` (3), `--seconds N`
//! (30, duration of the simultaneous trial), `--reuse` (keeps the 0007 database already
//! generated in `--dir`), `--only-checks` (only the cost of reactions
//! and the check against the pure rule, without the timing measurements).

mod check;
mod child;
mod clients;
mod corpus;
mod direct;
mod measure;
mod reactions;
mod run;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

/// Command-line options.
pub(crate) struct Options {
    pub(crate) dir: PathBuf,
    pub(crate) messages: usize,
    pub(crate) passes: usize,
    pub(crate) seconds: u64,
    pub(crate) reuse: bool,
    pub(crate) only_checks: bool,
}

fn parse(args: &[String]) -> Result<Options> {
    let mut options = Options {
        dir: PathBuf::new(),
        messages: 1_000_000,
        passes: 3,
        seconds: 30,
        reuse: false,
        only_checks: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().context("missing value");
        match arg.as_str() {
            "--dir" => options.dir = PathBuf::from(value()?),
            "--messages" => options.messages = value()?.parse()?,
            "--passes" => options.passes = value()?.parse()?,
            "--seconds" => options.seconds = value()?.parse()?,
            "--reuse" => options.reuse = true,
            "--only-checks" => options.only_checks = true,
            other => bail!("unknown option: {other}"),
        }
    }
    if options.dir.as_os_str().is_empty() {
        bail!("--dir is required");
    }
    Ok(options)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, data, config] = &args[..]
        && mode == "--serve"
    {
        return child::serve(data.as_ref(), config.as_ref());
    }
    run::run(&parse(&args)?)
}
