//! Prototype T20 (jetable, branche `proto/v1.2`) : lien `disvoice://` ouvert
//! par `on_open_urls` de GPUI, dans un bundle signé ad hoc
//! (`macos_link_bundle.sh`), et tenue des autorisations d'une version à
//! l'autre.
//!
//! Lancé par macOS (clic sur un lien, ou `open disvoice://…`) : ouvre une
//! fenêtre de confirmation qui affiche l'hôte, le port et l'empreinte, sans
//! rien ajouter. L'instant où la fenêtre est dessinée pour la première fois
//! est écrit dans `$TMPDIR/disvoice_t20_link.jsonl`.
//!
//! Lancé sans lien (Finder, `open -a`) : fenêtre des autorisations
//! (« Enregistrement de l'écran », « Surveillance des saisies ») avec la
//! version du bundle, et deux boutons pour les demander. Chaque état est
//! écrit dans `$TMPDIR/disvoice_t20_perms.jsonl`.
//!
//! Sous-commande `click <lien>` (dans un terminal) : note l'heure, fait
//! `open <lien>` comme un clic, attend que la fenêtre de confirmation soit
//! dessinée et écrit le délai (ligne `T20_JSON`). Le lien spécial
//! `disvoice://t20-quit` ferme l'application.

#[cfg(target_os = "macos")]
#[path = "macos_shared/measure.rs"]
mod measure;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_link : prototype macOS seulement.");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::PathBuf;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use clap::{Parser, Subcommand};
    use gpui::{
        App, AppContext as _, Application, AsyncApp, Bounds, Context, InteractiveElement as _,
        IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
        Timer, Window, WindowBounds, WindowOptions, div, px, rgb, size,
    };
    use objc2_core_graphics::{
        CGPreflightListenEventAccess, CGPreflightScreenCaptureAccess, CGRequestListenEventAccess,
        CGRequestScreenCaptureAccess,
    };

    use crate::measure::{self, json_str};

    /// Version du bundle, gravée à la compilation par `macos_link_bundle.sh`
    /// (le binaire change donc d'une version à l'autre, comme en vrai).
    const BUILD: &str = match option_env!("T20_BUILD") {
        Some(v) => v,
        None => "dev",
    };

    #[derive(Parser, Debug)]
    struct Args {
        #[command(subcommand)]
        command: Option<Command>,
    }

    #[derive(Subcommand, Debug)]
    enum Command {
        /// Mesure le délai entre `open <lien>` et la fenêtre de confirmation.
        Click {
            url: String,
            /// Attente maximale, en secondes.
            #[arg(long, default_value_t = 10)]
            timeout: u64,
            #[arg(long)]
            out: Option<PathBuf>,
        },
    }

    fn unix_ns(t: SystemTime) -> u128 {
        t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos())
    }

    fn link_log() -> PathBuf {
        std::env::temp_dir().join("disvoice_t20_link.jsonl")
    }

    fn perms_log() -> PathBuf {
        std::env::temp_dir().join("disvoice_t20_perms.jsonl")
    }

    fn append(path: &PathBuf, line: &str) {
        use std::io::Write as _;
        let written = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| writeln!(f, "{line}"));
        if let Err(error) = written {
            eprintln!("écriture de {} : {error}", path.display());
        }
    }

    /// Heure de démarrage du processus (noyau), en ns depuis 1970.
    fn process_start_ns() -> Option<u128> {
        // SAFETY: `proc_pidinfo` remplit une `proc_bsdinfo` de la taille
        // passée, pour notre propre pid.
        unsafe {
            let mut info: libc::proc_bsdinfo = std::mem::zeroed();
            let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
            let n = libc::proc_pidinfo(
                libc::getpid(),
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            );
            (n == size).then(|| {
                u128::from(info.pbi_start_tvsec) * 1_000_000_000
                    + u128::from(info.pbi_start_tvusec) * 1_000
            })
        }
    }

    // -----------------------------------------------------------------------
    // Lien
    // -----------------------------------------------------------------------

    #[derive(Clone, Debug)]
    struct Invite {
        host: String,
        port: u16,
        fingerprint: String,
    }

    /// `disvoice://hôte:port?fp=<empreinte SHA-256 en hexadécimal>`.
    fn parse(url: &str) -> Result<Invite, String> {
        let rest = url
            .strip_prefix("disvoice://")
            .ok_or("le lien ne commence pas par disvoice://")?;
        let (authority, query) = rest.split_once('?').ok_or("empreinte absente (?fp=…)")?;
        let authority = authority.trim_end_matches('/');
        let (host, port) = authority.rsplit_once(':').ok_or("port absent")?;
        if host.is_empty() {
            return Err("hôte absent".into());
        }
        let port: u16 = port.parse().map_err(|_| "port invalide")?;
        let fingerprint = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("fp="))
            .ok_or("empreinte absente (fp=…)")?;
        if fingerprint.len() != 64 || !fingerprint.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("empreinte invalide (64 chiffres hexadécimaux attendus)".into());
        }
        Ok(Invite {
            host: host.to_owned(),
            port,
            fingerprint: fingerprint.to_ascii_lowercase(),
        })
    }

    struct ConfirmView {
        url: String,
        invite: Result<Invite, String>,
        received: SystemTime,
        cold: bool,
        start_ns: Option<u128>,
        logged: bool,
    }

    impl Render for ConfirmView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            if !self.logged {
                self.logged = true;
                let shown = SystemTime::now();
                append(
                    &link_log(),
                    &format!(
                        "{{\"url\":{},\"build\":{},\"cold\":{},\"process_start_unix_ns\":{},\"received_unix_ns\":{},\"shown_unix_ns\":{},\"valid\":{}}}",
                        json_str(&self.url),
                        json_str(BUILD),
                        self.cold,
                        self.start_ns.map_or("null".into(), |v| v.to_string()),
                        unix_ns(self.received),
                        unix_ns(shown),
                        self.invite.is_ok()
                    ),
                );
            }
            let body = match &self.invite {
                Ok(invite) => div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child("Ajouter ce serveur ?")
                    .child(format!("Hôte : {}", invite.host))
                    .child(format!("Port : {}", invite.port))
                    .child(format!("Empreinte : {}", invite.fingerprint))
                    .child("Rien n'est ajouté ni contacté sans validation (prototype : aucun bouton n'agit)."),
                Err(reason) => div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child("Lien invalide")
                    .child(reason.clone()),
            };
            div()
                .size_full()
                .p_4()
                .bg(rgb(0x202020))
                .text_color(rgb(0xffffff))
                .child(body)
                .child(format!("version du bundle : {BUILD}"))
        }
    }

    // -----------------------------------------------------------------------
    // Autorisations
    // -----------------------------------------------------------------------

    struct PermsView {
        screen: bool,
        listen: bool,
    }

    impl PermsView {
        fn refresh(&mut self, cx: &mut Context<Self>) {
            let (screen, listen) = (
                CGPreflightScreenCaptureAccess(),
                CGPreflightListenEventAccess(),
            );
            if (screen, listen) != (self.screen, self.listen) {
                self.screen = screen;
                self.listen = listen;
                log_perms("changement");
                cx.notify();
            }
        }
    }

    fn log_perms(event: &str) {
        append(
            &perms_log(),
            &format!(
                "{{\"event\":{},\"build\":{},\"exe\":{},\"unix_ns\":{},\"screen_recording\":{},\"input_monitoring\":{}}}",
                json_str(event),
                json_str(BUILD),
                json_str(
                    &std::env::current_exe()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                ),
                unix_ns(SystemTime::now()),
                CGPreflightScreenCaptureAccess(),
                CGPreflightListenEventAccess()
            ),
        );
    }

    impl Render for PermsView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let yes_no = |b: bool| if b { "accordée" } else { "NON accordée" };
            let button = |id: &'static str, label: &'static str| {
                div()
                    .id(id)
                    .px_3()
                    .py_1()
                    .bg(rgb(0x3a6ea5))
                    .rounded_md()
                    .cursor_pointer()
                    .child(label)
            };
            div()
                .size_full()
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .bg(rgb(0x202020))
                .text_color(rgb(0xffffff))
                .child(format!("Disvoice T20 — version du bundle : {BUILD}"))
                .child(format!(
                    "Enregistrement de l'écran : {}",
                    yes_no(self.screen)
                ))
                .child(format!(
                    "Surveillance des saisies : {}",
                    yes_no(self.listen)
                ))
                .child(
                    button("screen", "Demander l'enregistrement de l'écran").on_click(|_, _, _| {
                        let granted = CGRequestScreenCaptureAccess();
                        log_perms(&format!("demande écran → {granted}"));
                    }),
                )
                .child(
                    button("listen", "Demander la surveillance des saisies").on_click(|_, _, _| {
                        let granted = CGRequestListenEventAccess();
                        log_perms(&format!("demande saisies → {granted}"));
                    }),
                )
                .child(format!("Journal : {}", perms_log().display()))
        }
    }

    // -----------------------------------------------------------------------
    // Application
    // -----------------------------------------------------------------------

    fn run_app() {
        let start_ns = process_start_ns();
        let launched = Instant::now();
        let (tx, rx) = async_channel::unbounded::<(Vec<String>, SystemTime)>();
        let app = Application::new();
        app.on_open_urls(move |urls| {
            let _ = tx.try_send((urls, SystemTime::now()));
        });
        app.run(move |cx: &mut App| {
            cx.activate(true);
            cx.spawn(async move |cx: &mut AsyncApp| {
                // Lancé pour un lien : il arrive tout de suite. Sinon,
                // fenêtre des autorisations.
                let first =
                    futures_first(rx.recv(), Timer::after(Duration::from_millis(700))).await;
                let mut pending = match first {
                    Some(Ok(item)) => Some(item),
                    _ => {
                        log_perms("lancement");
                        let _ = cx.update(open_perms_window);
                        None
                    }
                };
                let mut handled = 0u32;
                loop {
                    let (urls, received) = match pending.take() {
                        Some(item) => item,
                        None => match rx.recv().await {
                            Ok(item) => item,
                            Err(_) => return,
                        },
                    };
                    for url in urls {
                        if url.starts_with("disvoice://t20-quit") {
                            let _ = cx.update(|cx| cx.quit());
                            return;
                        }
                        let cold = handled == 0 && launched.elapsed() < Duration::from_secs(5);
                        handled += 1;
                        let _ =
                            cx.update(|cx| open_confirm_window(url, received, cold, start_ns, cx));
                    }
                }
            })
            .detach();
        });
    }

    /// Premier des deux futurs : `Some` si le canal a rendu quelque chose.
    async fn futures_first<A, B, T>(a: A, b: B) -> Option<T>
    where
        A: std::future::Future<Output = T>,
        B: std::future::Future,
    {
        use std::pin::pin;
        use std::task::Poll;
        let mut a = pin!(a);
        let mut b = pin!(b);
        std::future::poll_fn(|cx| {
            if let Poll::Ready(v) = a.as_mut().poll(cx) {
                return Poll::Ready(Some(v));
            }
            if b.as_mut().poll(cx).is_ready() {
                return Poll::Ready(None);
            }
            Poll::Pending
        })
        .await
    }

    fn open_confirm_window(
        url: String,
        received: SystemTime,
        cold: bool,
        start_ns: Option<u128>,
        cx: &mut App,
    ) {
        let bounds = Bounds::centered(None, size(px(640.), px(240.)), cx);
        let invite = parse(&url);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            move |_, cx| {
                cx.new(|_| ConfirmView {
                    url,
                    invite,
                    received,
                    cold,
                    start_ns,
                    logged: false,
                })
            },
        );
        if let Err(error) = opened {
            eprintln!("fenêtre de confirmation : {error}");
        }
        cx.activate(true);
    }

    fn open_perms_window(cx: &mut App) {
        let bounds = Bounds::centered(None, size(px(560.), px(260.)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_, cx| {
                let view = cx.new(|_| PermsView {
                    screen: CGPreflightScreenCaptureAccess(),
                    listen: CGPreflightListenEventAccess(),
                });
                let weak = view.downgrade();
                cx.spawn(async move |cx: &mut AsyncApp| {
                    loop {
                        Timer::after(Duration::from_secs(1)).await;
                        if weak.update(cx, |v, cx| v.refresh(cx)).is_err() {
                            return;
                        }
                    }
                })
                .detach();
                view
            },
        );
        if let Err(error) = opened {
            eprintln!("fenêtre des autorisations : {error}");
        }
    }

    // -----------------------------------------------------------------------
    // Mesure du « clic »
    // -----------------------------------------------------------------------

    fn click(url: &str, timeout: u64, out: Option<&std::path::Path>) -> anyhow::Result<()> {
        let log = link_log();
        let before = std::fs::read_to_string(&log)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        // L'application tourne-t-elle déjà ? (sans compter ce processus-ci,
        // lancé peut-être depuis le binaire du bundle).
        let me = std::process::id().to_string();
        let running = std::process::Command::new("pgrep")
            .args(["-f", "DisvoiceT20.app/Contents/MacOS/"])
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .any(|pid| pid.trim() != me)
            })
            .unwrap_or(false);
        let clicked = SystemTime::now();
        let status = std::process::Command::new("open").arg(url).status()?;
        anyhow::ensure!(status.success(), "open {url} a échoué ({status})");
        let deadline = Instant::now() + Duration::from_secs(timeout);
        let mut found = None;
        while Instant::now() < deadline {
            if let Ok(text) = std::fs::read_to_string(&log) {
                found = text
                    .lines()
                    .skip(before)
                    .find(|l| l.contains(&json_str(url)))
                    .map(str::to_owned);
                if found.is_some() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let field = |line: &str, key: &str| -> Option<u128> {
            let start = line.find(&format!("\"{key}\":"))? + key.len() + 3;
            line[start..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .ok()
        };
        let clicked_ns = unix_ns(clicked);
        let machine = measure::machine();
        let Some(line) = found else {
            println!(
                "non mesuré : pas de fenêtre de confirmation en {timeout} s (bundle inscrit ? voir macos_link_bundle.sh)"
            );
            let json = format!(
                "{{\"test\":\"link\",\"machine\":{},\"measured\":false,\"url\":{},\"app_was_running\":{running}}}",
                json_str(&machine),
                json_str(url)
            );
            measure::emit_json("T20", &json, out);
            return Ok(());
        };
        let ms = |a: Option<u128>, b: Option<u128>| {
            a.zip(b)
                .filter(|(a, b)| b >= a)
                .map(|(a, b)| (b - a) as f64 / 1e6)
        };
        let shown = field(&line, "shown_unix_ns");
        let received = field(&line, "received_unix_ns");
        let start = field(&line, "process_start_unix_ns");
        let click_to_window = ms(Some(clicked_ns), shown);
        let click_to_url = ms(Some(clicked_ns), received);
        let url_to_window = ms(received, shown);
        let click_to_process = if running {
            None
        } else {
            ms(Some(clicked_ns), start)
        };
        println!(
            "=== T20 macos_link : {} ({}) ===",
            url,
            if running {
                "application déjà lancée"
            } else {
                "application fermée"
            }
        );
        println!("machine : {machine}");
        println!(
            "clic (open) → fenêtre de confirmation dessinée : {} ms",
            measure::text_opt(click_to_window, "")
        );
        println!(
            "  dont clic → processus démarré {} ms, clic → lien reçu {} ms, lien reçu → fenêtre {} ms",
            measure::text_opt(click_to_process, ""),
            measure::text_opt(click_to_url, ""),
            measure::text_opt(url_to_window, "")
        );
        let json = format!(
            "{{\"test\":\"link\",\"machine\":{},\"measured\":true,\"url\":{},\"app_was_running\":{running},\"click_to_window_ms\":{},\"click_to_process_ms\":{},\"click_to_url_ms\":{},\"url_to_window_ms\":{},\"record\":{line}}}",
            json_str(&machine),
            json_str(url),
            measure::json_opt(click_to_window),
            measure::json_opt(click_to_process),
            measure::json_opt(click_to_url),
            measure::json_opt(url_to_window),
        );
        measure::emit_json("T20", &json, out);
        Ok(())
    }

    pub fn main() -> anyhow::Result<()> {
        // Lancé par LaunchServices, le processus peut recevoir des
        // arguments propres au système (`-psn_…`) : on ne lit la ligne de
        // commande que si elle commence par une sous-commande connue.
        let args: Vec<String> = std::env::args().collect();
        if args
            .get(1)
            .is_some_and(|a| a == "click" || a == "help" || a == "--help")
        {
            match Args::parse().command {
                Some(Command::Click { url, timeout, out }) => {
                    return click(&url, timeout, out.as_deref());
                }
                None => return Ok(()),
            }
        }
        run_app();
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::parse;

        #[test]
        fn parses_invite() {
            let fp = "ab".repeat(32);
            let invite = parse(&format!("disvoice://example.org:7777?fp={fp}")).unwrap();
            assert_eq!(invite.host, "example.org");
            assert_eq!(invite.port, 7777);
            assert!(parse("disvoice://example.org?fp=00").is_err());
        }
    }
}
