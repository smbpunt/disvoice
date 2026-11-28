//! Binaire `disvoice` : interface graphique GPUI au-dessus de
//! `disvoice-client-core`. Le moteur de l'application tourne dans un
//! runtime Tokio à part ; l'interface dessine ses écrans et lui transmet
//! les actions de l'utilisateur, sans jamais attendre le réseau.
//!
//! Sous Windows, en release, le binaire n'ouvre pas de console. Revers :
//! lancé depuis un terminal, `--help`, `--version`, les journaux et les
//! erreurs de démarrage n'y sont plus affichés.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod intents;
mod keys;
mod root;
mod text_input;
mod theme;
mod tooltip;
mod views;

use std::path::PathBuf;
use std::time::Instant;

use anyhow::Context as _;
use clap::Parser;
use disvoice_client_core::ManagerOptions;
use disvoice_client_core::app::{AppConfig, AppHandle, TimeZoneChoice, launch};
use gpui::{App, AppContext as _, Application, Bounds, WindowBounds, WindowOptions, px, size};

use crate::root::Root;

/// Client vocal Disvoice.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Dossier du client (identité, serveurs) ; par défaut le dossier de
    /// données de l'utilisateur.
    #[arg(long, env = "DISVOICE_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args = Args::parse();
    let data_dir = match args.data_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .context("dossier de données introuvable, utiliser --data-dir")?
            .join("disvoice"),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("disvoice-moteur")
        .enable_all()
        .build()
        .context("démarrage du runtime Tokio")?;
    let config = AppConfig {
        data_dir,
        zone: TimeZoneChoice::Local,
        manager: ManagerOptions::default(),
    };
    let handle = runtime
        .block_on(launch(config))
        .context("lancement du client")?;
    // Le runtime vit jusqu'à la fin de la boucle de l'interface.
    Application::new().run(move |cx| open_window(cx, handle, started));
    drop(runtime);
    Ok(())
}

/// Ouvre la fenêtre principale ; le délai depuis le lancement est journalisé
/// (exigence : démarrage du client < 2 s).
fn open_window(cx: &mut App, handle: AppHandle, started: Instant) {
    keys::bind(cx);
    let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        cx.new(|cx| Root::new(handle, window, cx))
    });
    if let Err(error) = opened {
        tracing::error!("ouverture de la fenêtre impossible : {error}");
        cx.quit();
        return;
    }
    cx.on_window_closed(|cx| cx.quit()).detach();
    cx.activate(true);
    tracing::info!(
        "fenêtre ouverte {} ms après le lancement",
        started.elapsed().as_millis()
    );
}
