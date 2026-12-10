//! Banc de T64 : les chiffres du prototype T57 remesurés sur le vrai
//! serveur. Le serveur (`disvoice_server::start`) tourne dans un processus
//! à part, sur une base d'un million de messages générée comme celle de
//! T57 ; les recherches et les envois passent par de vrais clients
//! (`client-core` : TLS, WebSocket, droits relus par le registre, fil de
//! la base).
//!
//! Lancer à la main, en release (une passe complète prend quelques
//! minutes et écrit environ 400 Mo dans `--dir`) :
//!
//! ```text
//! cargo run --release -p disvoice-server --example search_bench -- --dir <dossier>
//! ```
//!
//! Options : `--messages N` (1 000 000), `--passes N` (3), `--seconds N`
//! (30, durée de l'essai simultané), `--reuse` (garde la base 0007 déjà
//! générée dans `--dir`), `--only-checks` (seulement le coût des réactions
//! et le contrôle contre la règle pure, sans les mesures de temps).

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

/// Options de la ligne de commande.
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
        let mut value = || args.next().context("valeur manquante");
        match arg.as_str() {
            "--dir" => options.dir = PathBuf::from(value()?),
            "--messages" => options.messages = value()?.parse()?,
            "--passes" => options.passes = value()?.parse()?,
            "--seconds" => options.seconds = value()?.parse()?,
            "--reuse" => options.reuse = true,
            "--only-checks" => options.only_checks = true,
            other => bail!("option inconnue : {other}"),
        }
    }
    if options.dir.as_os_str().is_empty() {
        bail!("--dir est obligatoire");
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
