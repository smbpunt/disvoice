//! Binaire `disvoice` : interface graphique GPUI au-dessus de
//! `disvoice-client-core`. Le moteur de l'application tourne dans un
//! runtime Tokio à part ; l'interface dessine ses écrans et lui transmet
//! les actions de l'utilisateur, sans jamais attendre le réseau.
//!
//! Sous Windows, en release, le binaire n'ouvre pas de console. Revers :
//! lancé depuis un terminal, `--help`, `--version`, les journaux et les
//! erreurs de démarrage n'y sont plus affichés. Les journaux restent dans
//! le fichier `disvoice.log` du dossier du client.
//!
//! Un lien `disvoice://` arrive par le système (macOS : `on_open_urls`) ou
//! en argument après `--` (Windows), éventuellement transmis par une
//! seconde instance. Son texte va tel quel au moteur, qui l'analyse et ne
//! connecte rien sans confirmation (F105).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backdrop;
mod chat_list;
mod fonts;
mod icons;
mod intents;
mod keys;
mod root;
mod shell;
mod text_input;
mod theme;
mod tooltip;
mod views;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Context as _;
use clap::Parser;
use disvoice_client_core::ManagerOptions;
use disvoice_client_core::app::{
    AboutInfo, AppConfig, AppHandle, Appearance, BuildInfo, Intent, ShareBackend, SystemInfo,
    TimeZoneChoice, launch_with_input,
};
use disvoice_platform::share::SystemShare;
use disvoice_platform::url::{self, Instance, Received, UrlError};
use gpui::{
    App, AppContext as _, Application, Bounds, WindowAppearance, WindowBounds, WindowOptions, px,
    size,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::{FilterExt as _, filter_fn};
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::shell::Shell;

/// Client vocal Disvoice.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Dossier du client (identité, serveurs, journaux) ; par défaut le dossier de
    /// données de l'utilisateur.
    #[arg(long, env = "DISVOICE_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// Lien d'invitation `disvoice://…`, toujours après `--` : quoi qu'il
    /// contienne, il n'est jamais lu comme une option.
    #[arg(last = true)]
    link: Option<String>,
}

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let args = Args::parse();
    let data_dir = match args.data_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .context("dossier de données introuvable, utiliser --data-dir")?
            .join("disvoice"),
    };
    // Vit jusqu'à la fin : vide le reste des journaux dans le fichier.
    let log_guard = init_logs(&data_dir);
    let (links, received) = unbounded_channel();
    if !claim_instance(args.link.as_deref(), &data_dir, &links) {
        return Ok(());
    }
    match url::register_scheme() {
        Ok(()) | Err(UrlError::Unavailable) => {}
        Err(error) => tracing::warn!("{error}"),
    }
    if let Some(link) = args.link {
        let _ = links.send(Received::Link(link));
    }
    let log_file = disvoice_client_core::log_file(&data_dir);
    // Icônes embarquées dans le binaire, jamais lues sur le disque (F139).
    let app = Application::new().with_assets(icons::Assets);
    app.on_open_urls(move |opened| {
        for link in opened {
            let _ = links.send(Received::Link(link));
        }
    });
    let launch = Launch {
        data_dir,
        log_guard,
        log_file,
        started,
        received,
    };
    app.run(move |cx| launch.run(cx));
    Ok(())
}

/// Ce que le lancement passe à la boucle de l'interface.
struct Launch {
    data_dir: PathBuf,
    log_guard: Option<WorkerGuard>,
    log_file: PathBuf,
    started: Instant,
    received: UnboundedReceiver<Received>,
}

impl Launch {
    /// Démarre le moteur puis ouvre la fenêtre ; un échec du moteur est
    /// écrit sur la sortie d'erreur et termine le processus en échec.
    fn run(self, cx: &mut App) {
        // Apparence du système (F162), lue avant le moteur : sa première
        // vue a déjà le bon thème, sans éclair du thème sombre par défaut.
        let system = appearance(cx.window_appearance());
        let (runtime, handle) = match start_engine(self.data_dir, system) {
            Ok(started) => started,
            Err(error) => {
                tracing::error!("{error:#}");
                eprintln!("{error:#}");
                // Vide les journaux avant de quitter en échec.
                drop(self.log_guard);
                std::process::exit(1);
            }
        };
        // Le runtime et les journaux vivent autant que l'application.
        cx.set_global(Engine {
            _runtime: runtime,
            _logs: self.log_guard,
        });
        let intents = handle.sender();
        open_window(cx, handle, self.log_file, self.started);
        follow_links(cx, self.received, intents);
    }
}

/// Runtime Tokio du moteur et écriture des journaux, gardés par
/// l'application GPUI jusqu'à la fin.
struct Engine {
    _runtime: tokio::runtime::Runtime,
    _logs: Option<WorkerGuard>,
}

impl gpui::Global for Engine {}

/// Démarre le moteur de l'application dans son runtime Tokio, avec
/// l'écoute de la touche de push-to-talk du système (F101).
fn start_engine(
    data_dir: PathBuf,
    appearance: Appearance,
) -> anyhow::Result<(tokio::runtime::Runtime, AppHandle)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("disvoice-moteur")
        .enable_all()
        .build()
        .context("démarrage du runtime Tokio")?;
    // Partage d'écran du système (F117, F129) : sélecteur, capture et
    // codecs de `disvoice-platform`, indisponible là où il n'existe pas.
    let system = Arc::new(SystemShare::new());
    let config = AppConfig {
        data_dir,
        zone: TimeZoneChoice::Local,
        manager: ManagerOptions::default(),
        share: Some(ShareBackend {
            picker: system.clone(),
            codecs: system,
        }),
        about: about(),
        // Langue du système (F186) : lue une fois au lancement, avant le
        // premier message. Inconnue : chaîne vide, donc l'anglais.
        locale: sys_locale::get_locale().unwrap_or_default(),
        appearance,
    };
    let input = disvoice_platform::input::listener();
    let handle = runtime
        .block_on(launch_with_input(config, input))
        .context("lancement du client")?;
    Ok((runtime, handle))
}

/// Version, commit et date de construction (`build.rs`), système et sa
/// version (`disvoice-platform`), pour « À propos » (F147).
fn about() -> AboutInfo {
    AboutInfo {
        build: BuildInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit: env!("DISVOICE_COMMIT").to_owned(),
            built_at: env!("DISVOICE_BUILT_AT").to_owned(),
        },
        system: SystemInfo::current(disvoice_platform::share::system_version()),
    }
}

/// Prend la place de première instance pour ce dossier de données
/// (`true`), ou passe le lien à celle qui tourne déjà (`false` : ce
/// processus quitte). Instance unique indisponible : ce processus continue
/// seul.
fn claim_instance(link: Option<&str>, data_dir: &Path, links: &UnboundedSender<Received>) -> bool {
    let data_dir = std::path::absolute(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let links = links.clone();
    let deliver = move |received| {
        let _ = links.send(received);
    };
    match url::claim_instance(link, &data_dir, deliver) {
        Ok(Instance::Primary) => true,
        Ok(Instance::Forwarded) => {
            tracing::info!("client déjà lancé : lien transmis, fin de ce processus");
            false
        }
        Err(error) => {
            tracing::warn!("{error}");
            true
        }
    }
}

/// Passe la fenêtre au premier plan à chaque lien ou relance reçus, et
/// transmet le texte des liens au moteur.
fn follow_links(
    cx: &mut App,
    mut received: UnboundedReceiver<Received>,
    intents: UnboundedSender<Intent>,
) {
    cx.spawn(async move |cx| {
        while let Some(received) = received.recv().await {
            let _ = cx.update(|cx| {
                cx.activate(true);
                if let Some(window) = cx.windows().first() {
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
            });
            if let Received::Link(link) = received
                && intents.send(Intent::OpenInvite(link)).is_err()
            {
                break;
            }
        }
    })
    .detach();
}

/// Journaux vers la console et vers le fichier du dossier du client,
/// écrit par un thread dédié : ni l'interface ni les tâches Tokio
/// n'attendent le disque. Fichier inaccessible : console seule.
fn init_logs(data_dir: &Path) -> Option<WorkerGuard> {
    let filter =
        || tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let console = tracing_subscriber::fmt::layer().with_filter(filter());
    match disvoice_client_core::open_log_file(data_dir) {
        Ok(file) => {
            let (writer, guard) = tracing_appender::non_blocking(file);
            let file = tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(writer)
                .with_filter(filter().and(filter_fn(quiet_websocket)));
            tracing_subscriber::registry()
                .with(console)
                .with(file)
                .init();
            Some(guard)
        }
        Err(error) => {
            tracing_subscriber::registry().with(console).init();
            tracing::warn!("fichier des journaux inaccessible : {error}");
            None
        }
    }
}

/// Fichier des journaux : rien de plus bavard que `info` pour la couche
/// WebSocket, quel que soit `RUST_LOG`. En `trace`, tungstenite écrit le
/// contenu de chaque trame, donc le `hello` et le mot de passe du serveur ;
/// or ce fichier part dans l'export de débogage, qui ne doit jamais en
/// contenir (F132, F148). Un filtre à part, et non une directive ajoutée
/// au filtre de `RUST_LOG`, qu'une directive plus précise contournerait.
/// La console garde le filtre demandé.
fn quiet_websocket(metadata: &tracing::Metadata<'_>) -> bool {
    let websocket = ["tungstenite", "tokio_tungstenite"].iter().any(|name| {
        metadata
            .target()
            .strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
    });
    !websocket || *metadata.level() <= tracing::Level::INFO
}

/// Apparence claire ou sombre du système (F162) : transmise à l'ouverture
/// de la fenêtre, puis à chacun de ses changements, tant que la fenêtre
/// vit.
fn follow_appearance(window: &mut gpui::Window, intents: UnboundedSender<Intent>) {
    let _ = intents.send(Intent::SystemAppearance(appearance(window.appearance())));
    window
        .observe_window_appearance(move |window, _| {
            let _ = intents.send(Intent::SystemAppearance(appearance(window.appearance())));
        })
        .detach();
}

/// Apparence du système selon GPUI : les variantes « vibrantes » de macOS
/// comptent comme claires ou sombres.
fn appearance(system: WindowAppearance) -> Appearance {
    match system {
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
    }
}

/// Taille de la fenêtre principale à son ouverture.
const WINDOW_SIZE: (f32, f32) = (1100., 720.);

/// Ouvre la fenêtre principale ; le délai depuis le lancement est journalisé
/// (exigence : démarrage du client < 2 s).
fn open_window(cx: &mut App, handle: AppHandle, log_file: PathBuf, started: Instant) {
    keys::bind(cx);
    // Police embarquée (F159) et thème, avant la première fenêtre (F156).
    fonts::load(cx);
    theme::install(handle.views().borrow().appearance, cx);
    let (width, height) = WINDOW_SIZE;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let theme = theme::current(cx);
    let (min_width, min_height) = theme.size.window_min;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(min_width, min_height)),
        // The top row stands in for the title bar (F228).
        titlebar: views::window_controls::titlebar(&theme),
        ..WindowOptions::default()
    };
    let intents = handle.sender();
    // Dernière visite (F167) : écrite par le moteur avant de quitter.
    let closing = handle.closing();
    cx.on_app_quit(move |_| closing.record_visit()).detach();
    let opened = cx.open_window(options, |window, cx| {
        follow_appearance(window, intents);
        cx.new(|cx| Shell::new(handle, log_file, window, cx))
    });
    let main = match opened {
        Ok(main) => main.window_id(),
        Err(error) => {
            tracing::error!("ouverture de la fenêtre impossible : {error}");
            cx.quit();
            return;
        }
    };
    // Seule la fenêtre principale fait quitter : fermer le plein écran
    // d'un partage regardé n'arrête pas l'application.
    cx.on_window_closed(move |cx| {
        if !cx.windows().iter().any(|window| window.window_id() == main) {
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
    tracing::info!(
        "fenêtre ouverte {} ms après le lancement",
        started.elapsed().as_millis()
    );
}
