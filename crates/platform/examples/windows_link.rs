//! Prototype T21 (jetable, branche `proto/v1.2`) : lien `disvoice://` sous
//! Windows, où GPUI ne transmet pas les URL.
//!
//! - Lancé sans argument : inscrit le schéma dans
//!   `HKCU\Software\Classes\disvoice` (commande `"<exe>" open "%1"`), prend
//!   le mutex nommé de l'instance unique, ouvre une fenêtre d'état et attend
//!   les liens (fenêtre de messages cachée, `WM_COPYDATA`).
//! - `open <lien>` (ce que lance Windows au clic) : si une instance tourne,
//!   lui passe le lien (`WM_COPYDATA`, avec l'heure de création de ce
//!   processus) et se termine ; sinon devient l'instance et affiche le lien
//!   elle-même (« à froid »).
//! - L'instance ouvre une fenêtre de confirmation (hôte, port, empreinte,
//!   sans rien ajouter) ; à son premier dessin, elle écrit les instants dans
//!   `%TEMP%\disvoice_t21_link.jsonl` et une ligne `T21_JSON`.
//! - `click <lien>` : note l'heure, ouvre le lien par le shell
//!   (`ShellExecuteW`, comme un clic) et attend la fenêtre de confirmation.
//! - `page` : écrit une page HTML de liens et l'ouvre dans le navigateur.
//! - `--unregister` : retire la clé du registre et supprime les fichiers
//!   temporaires (`%TEMP%\disvoice_t21_link.jsonl`,
//!   `%TEMP%\disvoice_t21_links.html`).
//!
//! Le lien spécial `disvoice://t21-quit` ferme l'instance.
//!
//! ```text
//! windows_link.exe
//! windows_link.exe click "disvoice://example.org:7777?fp=<64 hex>" --out t21.jsonl
//! ```

#[cfg(windows)]
#[path = "windows_shared/measure.rs"]
mod measure;

#[cfg(not(windows))]
fn main() {
    eprintln!("windows_link : prototype Windows seulement.");
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use clap::{Parser, Subcommand};
    use gpui::{
        App, AppContext as _, Application, AsyncApp, Bounds, Context, IntoElement,
        ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowOptions, div, px, rgb,
        size,
    };
    use windows::Win32::Foundation::{
        ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Shell::{
        SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW,
        GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE, MSG, RegisterClassW, SMTO_ABORTIFHUNG,
        SW_SHOWNORMAL, SendMessageTimeoutW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_COPYDATA,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    use crate::measure::{self, json_opt, json_str};

    const CLASS: PCWSTR = w!("DisvoiceT21Link");
    const MUTEX: PCWSTR = w!("Local\\DisvoiceT21Link");
    const KEY: &str = "Software\\Classes\\disvoice";
    /// Marque des messages `WM_COPYDATA` de ce prototype.
    const COPYDATA_TAG: usize = 0x5432_314C;

    /// Prototype T21 : lien `disvoice://` et instance unique.
    #[derive(Parser, Debug)]
    struct Args {
        #[command(subcommand)]
        command: Option<Command>,
        /// Retire la clé `HKCU\Software\Classes\disvoice`, supprime les
        /// fichiers temporaires du prototype et quitte.
        #[arg(long)]
        unregister: bool,
        /// Fichier où ajouter les lignes JSON. Accepté avant ou après la
        /// sous-commande (`--out f click …` comme `click … --out f`).
        #[arg(long, global = true)]
        out: Option<PathBuf>,
    }

    #[derive(Subcommand, Debug)]
    enum Command {
        /// Ouvre un lien (commande inscrite dans le registre).
        Open { url: String },
        /// Mesure le délai entre l'ouverture du lien par le shell et la
        /// fenêtre de confirmation.
        Click {
            url: String,
            /// Attente maximale, en secondes.
            #[arg(long, default_value_t = 10)]
            timeout: u64,
        },
        /// Écrit une page HTML de liens et l'ouvre dans le navigateur.
        Page,
    }

    fn link_log() -> PathBuf {
        std::env::temp_dir().join("disvoice_t21_link.jsonl")
    }

    fn links_page() -> PathBuf {
        std::env::temp_dir().join("disvoice_t21_links.html")
    }

    /// Supprime les fichiers temporaires du prototype (journal des liens,
    /// page de liens) ; un fichier absent n'est pas une erreur.
    fn remove_temp_files() {
        for path in [link_log(), links_page()] {
            match std::fs::remove_file(&path) {
                Ok(()) => println!("supprimé : {}", path.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => eprintln!("suppression de {} : {e}", path.display()),
            }
        }
    }

    fn append(path: &Path, line: &str) {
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

    /// Écart en ms entre deux instants FILETIME (100 ns), `None` si négatif.
    fn ms(from: Option<u64>, to: Option<u64>) -> Option<f64> {
        from.zip(to)
            .filter(|(a, b)| b >= a)
            .map(|(a, b)| (b - a) as f64 / 1e4)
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

    /// `disvoice://hôte:port?fp=<empreinte SHA-256 en hexadécimal>` (comme T20).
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
        let fingerprint = fingerprint.trim_end_matches('/');
        if fingerprint.len() != 64 || !fingerprint.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("empreinte invalide (64 chiffres hexadécimaux attendus)".into());
        }
        Ok(Invite {
            host: host.to_owned(),
            port,
            fingerprint: fingerprint.to_ascii_lowercase(),
        })
    }

    /// Lien reçu par l'instance.
    #[derive(Clone, Debug)]
    struct Received {
        url: String,
        cold: bool,
        /// Création du processus lancé par le lien (FILETIME).
        sender_start: Option<u64>,
        /// Envoi par ce processus (FILETIME).
        sender_sent: Option<u64>,
        received: u64,
    }

    // -----------------------------------------------------------------------
    // Registre
    // -----------------------------------------------------------------------

    fn set_string(root: HKEY, subkey: &str, name: Option<&str>, value: &str) -> anyhow::Result<()> {
        let subkey = HSTRING::from(subkey);
        let mut key = HKEY::default();
        // SAFETY: clé créée (ou ouverte) puis fermée ; données UTF-16
        // terminées par zéro, longueur en octets.
        unsafe {
            RegCreateKeyExW(
                root,
                &subkey,
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
            .ok()?;
            let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2);
            let name = name.map(HSTRING::from);
            let result = RegSetValueExW(
                key,
                name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
                None,
                REG_SZ,
                Some(bytes),
            );
            let _ = RegCloseKey(key);
            result.ok()?;
        }
        Ok(())
    }

    fn register() -> anyhow::Result<String> {
        let exe = std::env::current_exe()?;
        let command = format!("\"{}\" open \"%1\"", exe.display());
        set_string(HKEY_CURRENT_USER, KEY, None, "URL:Disvoice (prototype T21)")?;
        set_string(HKEY_CURRENT_USER, KEY, Some("URL Protocol"), "")?;
        set_string(
            HKEY_CURRENT_USER,
            &format!("{KEY}\\shell\\open\\command"),
            None,
            &command,
        )?;
        // SAFETY: notification sans paramètre du changement d'associations.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        Ok(command)
    }

    fn unregister() -> anyhow::Result<()> {
        let key = HSTRING::from(KEY);
        // SAFETY: suppression récursive d'une clé de l'utilisateur courant.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) }.ok()?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Instance unique
    // -----------------------------------------------------------------------

    /// Prend le mutex nommé ; `Ok(None)` si une autre instance le tient.
    fn take_mutex() -> anyhow::Result<Option<HANDLE>> {
        // SAFETY: création d'un mutex nommé ; le handle est volontairement
        // gardé jusqu'à la fin du processus (il marque l'instance).
        unsafe {
            let handle = CreateMutexW(None, false, MUTEX)?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                return Ok(None);
            }
            Ok(Some(handle))
        }
    }

    /// Passe le lien à l'instance qui tourne. Rend la durée de l'envoi.
    fn forward(url: &str) -> anyhow::Result<Duration> {
        let start = measure::process_creation_filetime();
        let deadline = Instant::now() + Duration::from_secs(3);
        // La fenêtre de messages peut ne pas exister encore (instance en
        // train de démarrer) : on réessaie pendant 3 s.
        let hwnd = loop {
            // SAFETY: recherche d'une fenêtre de messages par sa classe.
            match unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, PCWSTR::null()) } {
                Ok(h) if !h.0.is_null() => break h,
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                _ => anyhow::bail!("instance trouvée (mutex) mais pas sa fenêtre de messages"),
            }
        };
        let sent = measure::now_filetime();
        let payload = format!(
            "{url}\n{}\n{sent}",
            start.map_or("-".into(), |s| s.to_string())
        );
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_TAG,
            cbData: payload.len() as u32,
            lpData: payload.as_ptr() as *mut _,
        };
        let t0 = Instant::now();
        // SAFETY: l'instance pourra passer au premier plan (ce processus a
        // été lancé par un geste de l'utilisateur) ; `cds` et `payload`
        // vivent pendant l'appel synchrone.
        let result = unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let mut answer = 0usize;
            let r = SendMessageTimeoutW(
                hwnd,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(&cds as *const COPYDATASTRUCT as isize),
                SMTO_ABORTIFHUNG,
                3000,
                Some(&mut answer),
            );
            (r.0 != 0, answer)
        };
        anyhow::ensure!(
            result.0 && result.1 == 1,
            "WM_COPYDATA non accepté par l'instance"
        );
        Ok(t0.elapsed())
    }

    thread_local! {
        static LINKS: std::cell::RefCell<Option<async_channel::Sender<Received>>> =
            const { std::cell::RefCell::new(None) };
    }

    extern "system" fn message_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_COPYDATA {
            let received = measure::now_filetime();
            // SAFETY: `lparam` pointe sur une COPYDATASTRUCT valide pendant
            // le traitement du message ; on copie les octets aussitôt.
            let payload = unsafe {
                let cds = &*(lparam.0 as *const COPYDATASTRUCT);
                if cds.dwData != COPYDATA_TAG || cds.lpData.is_null() {
                    return LRESULT(0);
                }
                let bytes =
                    std::slice::from_raw_parts(cds.lpData.cast::<u8>(), cds.cbData as usize);
                String::from_utf8_lossy(bytes).into_owned()
            };
            let mut parts = payload.split('\n');
            let url = parts.next().unwrap_or_default().to_owned();
            let sender_start = parts.next().and_then(|s| s.parse().ok());
            let sender_sent = parts.next().and_then(|s| s.parse().ok());
            let item = Received {
                url,
                cold: false,
                sender_start,
                sender_sent,
                received,
            };
            let sent =
                LINKS.with_borrow(|tx| tx.as_ref().is_some_and(|tx| tx.try_send(item).is_ok()));
            return LRESULT(isize::from(sent));
        }
        // SAFETY: traitement par défaut des autres messages.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// Fil de la fenêtre de messages qui reçoit les liens des autres
    /// processus.
    fn message_thread(tx: async_channel::Sender<Received>) -> anyhow::Result<()> {
        LINKS.with_borrow_mut(|slot| *slot = Some(tx));
        // SAFETY: classe et fenêtre de messages créées sur ce fil, qui porte
        // la boucle de messages.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = windows::Win32::UI::WindowsAndMessaging::WNDCLASSW {
                lpfnWndProc: Some(message_wndproc),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            anyhow::ensure!(RegisterClassW(&class) != 0, "RegisterClassW");
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                w!("Disvoice T21 link"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance.into()),
                None,
            )?;
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Fenêtres
    // -----------------------------------------------------------------------

    struct ConfirmView {
        item: Received,
        invite: Result<Invite, String>,
        logged: bool,
        out: Option<PathBuf>,
    }

    impl Render for ConfirmView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            if !self.logged {
                self.logged = true;
                log_shown(&self.item, self.invite.is_ok(), self.out.as_deref());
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
                    .child("Rien n'est ajouté ni contacté (prototype : aucun bouton n'agit)."),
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
        }
    }

    /// Premier dessin de la fenêtre de confirmation : instants et délais.
    fn log_shown(item: &Received, valid: bool, out: Option<&Path>) {
        let shown = measure::now_filetime();
        let start_to_shown = ms(item.sender_start, Some(shown));
        let received_to_shown = ms(Some(item.received), Some(shown));
        let sent_to_received = ms(item.sender_sent, Some(item.received));
        let line = format!(
            concat!(
                "{{\"url\":{},\"cold\":{},\"sender_start_ft\":{},\"sender_sent_ft\":{},\"received_ft\":{},",
                "\"shown_ft\":{},\"valid\":{},\"start_to_shown_ms\":{},\"sent_to_received_ms\":{},\"received_to_shown_ms\":{}}}"
            ),
            json_str(&item.url),
            item.cold,
            item.sender_start.map_or("null".into(), |v| v.to_string()),
            item.sender_sent.map_or("null".into(), |v| v.to_string()),
            item.received,
            shown,
            valid,
            json_opt(start_to_shown),
            json_opt(sent_to_received),
            json_opt(received_to_shown),
        );
        append(&link_log(), &line);
        // Pas le critère : l'origine est la création du processus lancé par
        // le shell, donc le temps du shell avant elle n'est pas compté. Le
        // critère est le délai clic → fenêtre que mesure `click`.
        println!(
            "lien {} ({}) : processus lancé par le lien → fenêtre dessinée {} ms (sans le temps du shell, pas le critère : voir la sortie de `click`) ; envoi → réception {} ms ; réception → fenêtre {} ms",
            item.url,
            if item.cold {
                "à froid, aucune instance"
            } else {
                "instance déjà lancée"
            },
            measure::text_opt(start_to_shown, ""),
            measure::text_opt(sent_to_received, ""),
            measure::text_opt(received_to_shown, "")
        );
        let json = format!(
            "{{\"test\":\"link_instance\",\"criterion\":false,\"machine\":{},\"record\":{line}}}",
            json_str(&measure::machine())
        );
        measure::emit_json(&json, out);
    }

    struct StatusView {
        text: String,
    }

    impl Render for StatusView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .p_4()
                .bg(rgb(0x202020))
                .text_color(rgb(0xffffff))
                .child(self.text.clone())
        }
    }

    fn open_confirm(item: Received, out: Option<PathBuf>, cx: &mut App) {
        let bounds = Bounds::centered(None, size(px(640.), px(240.)), cx);
        let invite = parse(&item.url);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            move |window, cx| {
                window.activate_window();
                cx.new(|_| ConfirmView {
                    item,
                    invite,
                    logged: false,
                    out,
                })
            },
        );
        if let Err(error) = opened {
            eprintln!("fenêtre de confirmation : {error}");
        }
        cx.activate(true);
    }

    /// Instance principale : fenêtre d'état, liens reçus.
    fn run_instance(first: Option<Received>, out: Option<PathBuf>, registered: String) {
        let (tx, rx) = async_channel::unbounded::<Received>();
        if let Err(e) = std::thread::Builder::new()
            .name("messages".into())
            .spawn(move || {
                if let Err(e) = message_thread(tx) {
                    eprintln!("fenêtre de messages : {e:#}");
                }
            })
        {
            eprintln!("fil de messages : {e}");
            return;
        }
        Application::new().run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(640.), px(200.)), cx);
            let text = format!(
                "Disvoice T21 : instance en attente de liens. Inscrit : {registered}. Journal : {}",
                link_log().display()
            );
            if let Err(e) = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..WindowOptions::default()
                },
                |_, cx| cx.new(|_| StatusView { text }),
            ) {
                eprintln!("fenêtre d'état : {e}");
            }
            if let Some(item) = first {
                open_confirm(item, out.clone(), cx);
            }
            cx.spawn(async move |cx: &mut AsyncApp| {
                while let Ok(item) = rx.recv().await {
                    if item.url.starts_with("disvoice://t21-quit") {
                        let _ = cx.update(|cx| cx.quit());
                        return;
                    }
                    let out = out.clone();
                    let _ = cx.update(|cx| open_confirm(item, out, cx));
                }
            })
            .detach();
        });
    }

    // -----------------------------------------------------------------------
    // Mesure du « clic »
    // -----------------------------------------------------------------------

    fn shell_open(url: &str) -> anyhow::Result<()> {
        let url = HSTRING::from(url);
        // SAFETY: ouverture d'une URL par le shell, comme un clic ; chaînes
        // terminées par zéro vivantes pendant l'appel.
        let code = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &url,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        anyhow::ensure!(
            code.0 as isize > 32,
            "ShellExecuteW a échoué (code {})",
            code.0 as isize
        );
        Ok(())
    }

    fn field(line: &str, key: &str) -> Option<u64> {
        let start = line.find(&format!("\"{key}\":"))? + key.len() + 3;
        line[start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    }

    fn click(url: &str, timeout: u64, out: Option<&Path>) -> anyhow::Result<()> {
        let log = link_log();
        let before = std::fs::read_to_string(&log)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        // SAFETY: recherche d'une fenêtre de messages par sa classe.
        let running = unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASS, PCWSTR::null()) }
            .is_ok_and(|h| !h.0.is_null());
        let clicked = measure::now_filetime();
        shell_open(url)?;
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
        let machine = measure::machine();
        let Some(line) = found else {
            println!(
                "non mesuré : pas de fenêtre de confirmation en {timeout} s (schéma inscrit ? lancer d'abord windows_link.exe sans argument)"
            );
            let json = format!(
                "{{\"test\":\"link\",\"criterion\":true,\"machine\":{},\"measured\":false,\"url\":{},\"app_was_running\":{running}}}",
                json_str(&machine),
                json_str(url)
            );
            measure::emit_json(&json, out);
            return Ok(());
        };
        let shown = field(&line, "shown_ft");
        let start = field(&line, "sender_start_ft");
        let click_to_window = ms(Some(clicked), shown);
        let click_to_process = ms(Some(clicked), start);
        let process_to_window = ms(start, shown);
        println!(
            "=== T21 windows_link : {url} ({}) ===",
            if running {
                "instance déjà lancée"
            } else {
                "aucune instance"
            }
        );
        println!("machine : {machine}");
        println!(
            "clic (ShellExecute) → fenêtre de confirmation dessinée : {} ms (critère < 2000 ms)",
            measure::text_opt(click_to_window, "")
        );
        println!(
            "  dont clic → processus du lien créé {} ms, processus → fenêtre {} ms",
            measure::text_opt(click_to_process, ""),
            measure::text_opt(process_to_window, "")
        );
        let json = format!(
            "{{\"test\":\"link\",\"criterion\":true,\"machine\":{},\"measured\":true,\"url\":{},\"app_was_running\":{running},\"click_to_window_ms\":{},\"click_to_process_ms\":{},\"process_to_window_ms\":{},\"record\":{line}}}",
            json_str(&machine),
            json_str(url),
            json_opt(click_to_window),
            json_opt(click_to_process),
            json_opt(process_to_window),
        );
        measure::emit_json(&json, out);
        Ok(())
    }

    fn page() -> anyhow::Result<()> {
        let fp = "ab".repeat(32);
        let path = links_page();
        let html = format!(
            "<!doctype html><meta charset=\"utf-8\"><title>Disvoice T21</title>\
             <h1>Liens Disvoice (prototype T21)</h1>\
             <p><a href=\"disvoice://example.org:7777?fp={fp}\">disvoice://example.org:7777</a></p>\
             <p><a href=\"disvoice://192.168.1.20:7777?fp={fp}\">disvoice://192.168.1.20:7777</a></p>\
             <p><a href=\"disvoice://example.org:7777?fp=00\">lien invalide (empreinte trop courte)</a></p>\
             <p><a href=\"disvoice://t21-quit\">fermer l'instance</a></p>"
        );
        std::fs::write(&path, html)?;
        shell_open(&path.display().to_string())?;
        println!("page ouverte : {}", path.display());
        Ok(())
    }

    pub fn main() -> anyhow::Result<()> {
        let launched = measure::now_filetime();
        let args = Args::parse();
        if args.unregister {
            remove_temp_files();
            unregister()?;
            println!("clé HKCU\\{KEY} retirée.");
            return Ok(());
        }
        match args.command {
            Some(Command::Click { url, timeout }) => {
                return click(&url, timeout, args.out.as_deref());
            }
            Some(Command::Page) => return page(),
            Some(Command::Open { url }) => match take_mutex()? {
                None => {
                    let took = forward(&url)?;
                    println!(
                        "lien passé à l'instance déjà lancée (WM_COPYDATA en {:.2} ms)",
                        took.as_secs_f64() * 1e3
                    );
                    return Ok(());
                }
                Some(_mutex) => {
                    // Aucune instance : celle-ci le devient et affiche le lien.
                    let registered = register().unwrap_or_else(|e| format!("échec ({e:#})"));
                    let item = Received {
                        url,
                        cold: true,
                        sender_start: measure::process_creation_filetime(),
                        sender_sent: Some(launched),
                        received: measure::now_filetime(),
                    };
                    run_instance(Some(item), args.out, registered);
                    return Ok(());
                }
            },
            None => {}
        }
        let Some(_mutex) = take_mutex()? else {
            println!("une instance tourne déjà (mutex Local\\DisvoiceT21Link).");
            return Ok(());
        };
        let registered = register()?;
        println!("schéma inscrit : HKCU\\{KEY} → {registered}");
        println!("en attente de liens ; journal : {}", link_log().display());
        run_instance(None, args.out, registered);
        Ok(())
    }
}
