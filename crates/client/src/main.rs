//! `disvoice` binary: GPUI graphical interface on top of
//! `disvoice-client-core`. The application engine runs in a separate
//! Tokio runtime; the interface draws its screens and passes the
//! user's actions to it, without ever waiting on the network.
//!
//! On Windows, in release, the binary opens no console. Downside:
//! launched from a terminal, `--help`, `--version`, logs and
//! startup errors are no longer shown there. Logs stay in
//! the `disvoice.log` file of the client folder.
//!
//! A `disvoice://` link arrives through the system (macOS: `on_open_urls`) or
//! as an argument after `--` (Windows), possibly forwarded by a
//! second instance. Its text goes as is to the engine, which parses it and
//! connects nothing without confirmation (F105).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backdrop;
mod chat_list;
mod desktop;
mod fonts;
mod icons;
mod intents;
mod keys;
#[cfg(feature = "measure")]
mod measure;
mod root;
mod shell;
mod site_icons;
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
    AboutInfo, AppConfig, AppHandle, Appearance, BuildInfo, DesktopBackend, IDLE_PERIOD, Intent,
    ShareBackend, SystemInfo, TimeZoneChoice, launch_with_input,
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
    /// Folder of the client (identity, servers, logs); by default the
    /// user's data folder.
    #[arg(long, env = "DISVOICE_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// Invitation link `disvoice://…`, always after `--`: whatever it
    /// holds, it is never read as an option.
    #[arg(last = true)]
    link: Option<String>,
    /// Launched by the session (`disvoice_platform::autostart::ARGUMENT`,
    /// written in the `Run` key under Windows), not by the user (F355).
    #[arg(long, hide = true)]
    autostart: bool,
    /// Picture memory measure (T83), without a server or any input; only
    /// in a binary built with the `measure` feature.
    #[cfg(feature = "measure")]
    #[arg(long, hide = true, value_enum, requires = "measure_out")]
    measure_pictures: Option<measure::Scenario>,
    /// T188, throwaway: the drifting backdrop.
    #[cfg(feature = "measure")]
    #[arg(long, hide = true, value_enum, requires = "measure_out")]
    proto_backdrop: Option<measure::proto::Plan>,
    /// File the figures of `--measure-pictures` are written to.
    #[cfg(feature = "measure")]
    #[arg(long, hide = true)]
    measure_out: Option<PathBuf>,
}

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let args = Args::parse();
    #[cfg(feature = "measure")]
    if let (Some(scenario), Some(out)) = (args.measure_pictures, args.measure_out.clone()) {
        return measure::run(scenario, out);
    }
    #[cfg(feature = "measure")]
    if let (Some(plan), Some(out)) = (args.proto_backdrop, args.measure_out.clone()) {
        return measure::proto::run(plan, out);
    }
    let data_dir = match args.data_dir {
        Some(dir) => dir,
        None => dirs::data_dir()
            .context("data folder not found, use --data-dir")?
            .join("disvoice"),
    };
    // Lives until the end: flushes the remaining logs into the file.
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
    // Icons embedded in the binary, never read from disk (F139).
    let app = Application::new().with_assets(icons::Assets);
    app.on_open_urls(move |opened| {
        for link in opened {
            let _ = links.send(Received::Link(link));
        }
    });
    // A click on the Dock icon, window hidden (F353).
    app.on_reopen(desktop::reopen);
    let launch = Launch {
        autostart: args.autostart,
        data_dir,
        log_guard,
        log_file,
        started,
        received,
    };
    app.run(move |cx| launch.run(cx));
    Ok(())
}

/// What the launch passes to the interface loop.
struct Launch {
    autostart: bool,
    data_dir: PathBuf,
    log_guard: Option<WorkerGuard>,
    log_file: PathBuf,
    started: Instant,
    received: UnboundedReceiver<Received>,
}

impl Launch {
    /// Starts the engine then opens the window; an engine failure is
    /// written to the error output and ends the process with a failure.
    fn run(self, cx: &mut App) {
        // System appearance (F162), read before the engine: its first
        // view already has the right theme, without a flash of the default dark theme.
        let system = appearance(cx.window_appearance());
        let (desktop, events) = desktop::open(self.autostart, cx);
        let (runtime, handle) = match start_engine(self.data_dir, system, desktop) {
            Ok(started) => started,
            Err(error) => {
                tracing::error!("{error:#}");
                eprintln!("{error:#}");
                // Flushes the logs before exiting on failure.
                drop(self.log_guard);
                std::process::exit(1);
            }
        };
        // The runtime and the logs live as long as the application.
        cx.set_global(Engine {
            _runtime: runtime,
            _logs: self.log_guard,
        });
        let intents = handle.sender();
        desktop::follow(events, &handle, cx);
        open_window(cx, handle, self.log_file, self.started);
        desktop::follow_links(cx, self.received, intents);
    }
}

/// Tokio runtime of the engine and log writer, kept alive by
/// the GPUI application until the end.
struct Engine {
    _runtime: tokio::runtime::Runtime,
    _logs: Option<WorkerGuard>,
}

impl gpui::Global for Engine {}

/// Starts the application engine in its Tokio runtime, with
/// listening for the system push-to-talk key (F101).
fn start_engine(
    data_dir: PathBuf,
    appearance: Appearance,
    desktop: DesktopBackend,
) -> anyhow::Result<(tokio::runtime::Runtime, AppHandle)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("disvoice-moteur")
        .enable_all()
        .build()
        .context("starting the Tokio runtime")?;
    // System screen share (F117, F129): picker, capture and
    // codecs of `disvoice-platform`, unavailable where it does not exist.
    let system = SystemShare::new().with_plain_pictures(views::video::plain_pictures());
    let system = Arc::new(system);
    let config = AppConfig {
        data_dir,
        zone: TimeZoneChoice::Local,
        manager: ManagerOptions::default(),
        share: Some(ShareBackend {
            picker: system.clone(),
            codecs: system,
            // `None` where Disvoice cannot film.
            cameras: disvoice_platform::camera::system(),
        }),
        about: about(),
        // System language (F186): read once at launch, before the
        // first message. Unknown: empty string, hence English.
        locale: sys_locale::get_locale().unwrap_or_default(),
        appearance,
        // System idle time and screen state (F288, F289), read by the
        // engine outside the interface.
        idle: disvoice_platform::idle::idle_source(),
        idle_period: IDLE_PERIOD,
        desktop: Some(desktop),
    };
    let input = disvoice_platform::input::listener();
    let handle = runtime
        .block_on(launch_with_input(config, input))
        .context("launching the client")?;
    Ok((runtime, handle))
}

/// Version, commit and build date (`build.rs`), system and its
/// version (`disvoice-platform`), for "About" (F147).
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

/// Takes the first-instance role for this data folder
/// (`true`), or passes the link to the one already running (`false`: this
/// process exits). Single instance unavailable: this process continues
/// alone.
fn claim_instance(link: Option<&str>, data_dir: &Path, links: &UnboundedSender<Received>) -> bool {
    let data_dir = std::path::absolute(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let links = links.clone();
    let deliver = move |received| {
        let _ = links.send(received);
    };
    match url::claim_instance(link, &data_dir, deliver) {
        Ok(Instance::Primary) => true,
        Ok(Instance::Forwarded) => {
            tracing::info!("client already running: link forwarded, this process ends");
            false
        }
        Err(error) => {
            tracing::warn!("{error}");
            true
        }
    }
}

/// Logs to the console and to the file in the client folder,
/// written by a dedicated thread: neither the interface nor the Tokio tasks
/// wait on the disk. File inaccessible: console only.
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
            tracing::warn!("log file inaccessible: {error}");
            None
        }
    }
}

/// Log file: nothing more verbose than `info` for the
/// WebSocket layer, whatever `RUST_LOG` says. At `trace`, tungstenite writes the
/// content of every frame, hence the `hello` and the server password;
/// yet this file goes into the debug export, which must never
/// contain them (F132, F148). A separate filter, not a directive added
/// to the `RUST_LOG` filter, which a more specific directive would bypass.
/// The console keeps the requested filter.
fn quiet_websocket(metadata: &tracing::Metadata<'_>) -> bool {
    let websocket = ["tungstenite", "tokio_tungstenite"].iter().any(|name| {
        metadata
            .target()
            .strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
    });
    !websocket || *metadata.level() <= tracing::Level::INFO
}

/// Light or dark system appearance (F162): passed when the window
/// opens, then on each of its changes, as long as the window
/// lives.
fn follow_appearance(window: &mut gpui::Window, intents: UnboundedSender<Intent>) {
    let _ = intents.send(Intent::SystemAppearance(appearance(window.appearance())));
    window
        .observe_window_appearance(move |window, _| {
            let _ = intents.send(Intent::SystemAppearance(appearance(window.appearance())));
        })
        .detach();
}

/// System appearance according to GPUI: the macOS "vibrant" variants
/// count as light or dark.
fn appearance(system: WindowAppearance) -> Appearance {
    match system {
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
    }
}

/// Size of the main window when it opens.
const WINDOW_SIZE: (f32, f32) = (1100., 720.);

/// The main window, centred; not shown when launched by the session with
/// "Start minimized", the icon only (F355).
fn window_options(shown: bool, cx: &App) -> WindowOptions {
    let (width, height) = WINDOW_SIZE;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let theme = theme::current(cx);
    let (min_width, min_height) = theme.size.window_min;
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(min_width, min_height)),
        // The top row stands in for the title bar (F228).
        titlebar: views::window_controls::titlebar(&theme),
        show: shown,
        ..WindowOptions::default()
    }
}

/// Opens the main window; the delay since launch is logged
/// (requirement: client startup < 2 s).
fn open_window(cx: &mut App, handle: AppHandle, log_file: PathBuf, started: Instant) {
    keys::bind(handle.sender(), cx);
    // Embedded font (F159) and theme, before the first window (F156).
    fonts::load(cx);
    theme::install(handle.views().borrow().appearance, cx);
    let shown = handle.views().borrow().desktop.show_at_launch;
    let options = window_options(shown, cx);
    let intents = handle.sender();
    // Last visit (F167): written by the engine before exiting.
    let closing = handle.closing();
    cx.on_app_quit(move |_| closing.record_visit()).detach();
    let opened = cx.open_window(options, |window, cx| {
        follow_appearance(window, intents);
        desktop::window_opened(window, &handle, shown, cx);
        cx.new(|cx| Shell::new(handle, log_file, window, cx))
    });
    let main = match opened {
        Ok(main) => main.window_id(),
        Err(error) => {
            tracing::error!("cannot open the window: {error}");
            cx.quit();
            return;
        }
    };
    // Only the main window quits: closing the full screen
    // of a watched share does not stop the application.
    cx.on_window_closed(move |cx| {
        if !cx.windows().iter().any(|window| window.window_id() == main) {
            cx.quit();
        }
    })
    .detach();
    if shown {
        cx.activate(true);
    }
    tracing::info!(
        "window opened {} ms after launch",
        started.elapsed().as_millis()
    );
}
