//! Prototype T20 (jetable, branche `proto/v1.2`) : touche globale par
//! `CGEventTap` en écoute seule (rien n'est avalé : l'application au premier
//! plan, un jeu par exemple, reçoit la touche).
//!
//! Compte les appuis de la touche choisie (clavier, ou bouton de souris
//! autre que le clic gauche) et mesure le délai entre l'horodatage de
//! l'événement (posé par le système à son entrée) et sa réception ici.
//!
//! Deux modes :
//! - manuel (défaut) : on appuie soi-même `--presses` fois en comptant soi-même
//!   (par exemple 20 séries de 10), dans un jeu en plein écran ; l'essai
//!   s'arrête après `--idle-stop` secondes sans appui. Aucun repère sonore par
//!   défaut : le compte de l'exemple est comparé au compte de l'essayeur ;
//! - `--inject N` : l'exemple poste lui-même N appuis marqués (autorisation
//!   « Accessibilité » en plus) et vérifie qu'il les voit tous.
//!
//! Il faut l'autorisation « Surveillance des saisies » pour le processus
//! responsable (le terminal qui lance l'exemple). Sans elle, l'exemple le dit
//! et écrit « non mesuré ».
//!
//! ```text
//! cargo run --release -p disvoice-platform --example macos_hotkey -- --presses 200
//! ```

#[cfg(target_os = "macos")]
#[path = "macos_shared/measure.rs"]
mod measure;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_hotkey : prototype macOS seulement.");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::time::{Duration, Instant};

    use clap::{Parser, ValueEnum};
    use objc2_core_foundation::{
        CFMachPort, CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
    };
    use objc2_core_graphics::{
        CGEvent, CGEventField, CGEventMask, CGEventSource, CGEventSourceStateID,
        CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
        CGPreflightListenEventAccess, CGPreflightPostEventAccess, CGRequestListenEventAccess,
        CGRequestPostEventAccess,
    };

    use crate::measure::{self, Stats, host_ns};

    /// Marque posée sur les événements injectés (`kCGEventSourceUserData`).
    const INJECT_TAG: i64 = 0x5432_3048;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
    enum Tap {
        /// Au point d'entrée des événements matériels (le plus tôt).
        Hid,
        /// À l'entrée de la session de l'utilisateur.
        Session,
    }

    /// Prototype T20 : touche globale en écoute seule.
    #[derive(Parser, Debug, Clone)]
    struct Args {
        /// Appuis attendus (l'essai s'arrête quand ils sont vus).
        #[arg(long, default_value_t = 200)]
        presses: u32,
        /// Durée maximale, en secondes.
        #[arg(long, default_value_t = 600)]
        duration: u64,
        /// Code de touche à compter (code virtuel macOS, ex. 9 = V). Obligatoire
        /// en mode manuel (ou `--mouse-button`) : un Cmd+Tab vers le jeu ne doit
        /// pas devenir la touche suivie. `--probe` affiche le code d'une touche.
        #[arg(long)]
        key: Option<i64>,
        /// Affiche le code de chaque touche ou bouton appuyé, sans rien
        /// mesurer (pour trouver la valeur de `--key`).
        #[arg(long)]
        probe: bool,
        /// Bouton de souris à compter (2 = milieu, 3 et 4 = latéraux) au
        /// lieu d'une touche.
        #[arg(long, conflicts_with = "key")]
        mouse_button: Option<i64>,
        /// Poste soi-même N appuis de `--key` (défaut F13) et vérifie qu'ils
        /// sont tous vus.
        #[arg(long)]
        inject: Option<u32>,
        /// Délai avant la première injection (le temps d'aller dans le jeu).
        #[arg(long, default_value_t = 10)]
        inject_delay: u64,
        /// Intervalle entre deux appuis injectés, en millisecondes.
        #[arg(long, default_value_t = 50)]
        inject_interval_ms: u64,
        #[arg(long, value_enum, default_value_t = Tap::Hid)]
        tap: Tap,
        /// Demande les autorisations manquantes (fenêtre du système).
        #[arg(long)]
        request: bool,
        /// Mode manuel : fin de l'essai après N secondes sans appui suivi.
        #[arg(long, default_value_t = 15)]
        idle_stop: u64,
        /// Fichier où ajouter la ligne JSON.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Target {
        Key(i64),
        Mouse(i64),
    }

    /// Base de temps de `CGEventGetTimestamp`, reconnue au premier
    /// événement (documentée en nanosecondes, mais vue en unités de
    /// `mach_absolute_time` sur Apple Silicon).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TimeBase {
        Nanos,
        MachTicks { numer: u64, denom: u64 },
    }

    struct State {
        target: Option<Target>,
        inject: bool,
        expected: u32,
        downs: u32,
        ups: u32,
        autorepeat: u32,
        /// Délais des appuis comptés (ms).
        latencies: Vec<f64>,
        /// Délais impossibles (horodatage dans le futur, base inconnue).
        bad_timestamps: u32,
        other_keys: u32,
        left_clicks: u32,
        disabled_timeout: u32,
        disabled_user: u32,
        time_base: Option<TimeBase>,
        timebase: (u64, u64),
        tap: Option<NonNull<CFMachPort>>,
        /// Mode injection : tous les appuis attendus vus.
        done: bool,
        /// Instant (horloge de l'hôte) du dernier appui suivi.
        last_press_ns: u64,
        /// Appels du rappel perdus faute d'accès à l'état (jamais attendu).
        busy: u32,
        /// Mode `--probe` : touches et boutons vus, dans l'ordre.
        probe: Option<Vec<Target>>,
    }

    impl State {
        fn to_ns(&self, ts: u64, base: TimeBase) -> u64 {
            match base {
                TimeBase::Nanos => ts,
                TimeBase::MachTicks { numer, denom } => {
                    (u128::from(ts) * u128::from(numer) / u128::from(denom)) as u64
                }
            }
        }

        /// Reconnaît la base de temps : celle qui donne un délai entre 0
        /// et 10 s.
        fn detect(&mut self, ts: u64, now: u64) -> Option<TimeBase> {
            if let Some(base) = self.time_base {
                return Some(base);
            }
            let (numer, denom) = self.timebase;
            let candidates = [TimeBase::MachTicks { numer, denom }, TimeBase::Nanos];
            let found = candidates.into_iter().find(|&base| {
                let ns = self.to_ns(ts, base);
                now >= ns && now - ns < 10_000_000_000
            });
            self.time_base = found;
            found
        }
    }

    /// Application au premier plan, d'après `lsappinfo` (pour prouver que
    /// l'essai a lieu dans le jeu).
    fn frontmost_app() -> String {
        let front = std::process::Command::new("lsappinfo")
            .arg("front")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default();
        let info = std::process::Command::new("lsappinfo")
            .args(["info", &front])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        // Première ligne : `"Nom" ASN:…` ; on garde le nom entre guillemets.
        info.split('"').nth(1).unwrap_or("inconnue").to_owned()
    }

    /// Rappel de `CGEventTapCreate`.
    ///
    /// # Safety
    ///
    /// Appelé par CoreGraphics seulement, sur le fil de la boucle qui porte la
    /// source du port, avec un `event` valide pendant l'appel et `user_info`
    /// égal au pointeur passé à la création (un `RefCell<State>` vivant jusqu'à
    /// l'invalidation du port).
    unsafe extern "C-unwind" fn tap_callback(
        _proxy: CGEventTapProxy,
        kind: CGEventType,
        event: NonNull<CGEvent>,
        user_info: *mut c_void,
    ) -> *mut CGEvent {
        let now = host_ns();
        // SAFETY: `user_info` est le `RefCell<State>` de `main`, qui vit
        // jusqu'à l'invalidation du port (le rappel n'est appelé que pendant
        // `CFRunLoopRunInMode`, sur ce fil).
        let cell = unsafe { &*(user_info as *const RefCell<State>) };
        let Ok(mut state) = cell.try_borrow_mut() else {
            // Impossible en pratique (un seul fil) ; compté si jamais.
            BUSY.with(|b| b.set(b.get() + 1));
            return event.as_ptr();
        };
        // SAFETY: événement valide pendant l'appel.
        let ev = unsafe { event.as_ref() };
        match kind {
            CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
                if kind == CGEventType::TapDisabledByTimeout {
                    state.disabled_timeout += 1;
                } else {
                    state.disabled_user += 1;
                }
                if let Some(tap) = state.tap {
                    // SAFETY: port vivant tant que la boucle tourne.
                    CGEvent::tap_enable(unsafe { tap.as_ref() }, true);
                }
                return event.as_ptr();
            }
            _ => {}
        }
        let field = |f: CGEventField| CGEvent::integer_value_field(Some(ev), f);
        let injected = field(CGEventField::EventSourceUserData) == INJECT_TAG;
        if state.inject && !injected {
            return event.as_ptr();
        }
        let (target, is_down) = match kind {
            CGEventType::KeyDown | CGEventType::KeyUp => (
                Target::Key(field(CGEventField::KeyboardEventKeycode)),
                kind == CGEventType::KeyDown,
            ),
            CGEventType::RightMouseDown
            | CGEventType::RightMouseUp
            | CGEventType::OtherMouseDown
            | CGEventType::OtherMouseUp => (
                Target::Mouse(field(CGEventField::MouseEventButtonNumber)),
                matches!(
                    kind,
                    CGEventType::RightMouseDown | CGEventType::OtherMouseDown
                ),
            ),
            CGEventType::LeftMouseDown => {
                state.left_clicks += 1;
                return event.as_ptr();
            }
            _ => return event.as_ptr(),
        };
        if let Some(seen) = state.probe.as_mut() {
            if is_down && field(CGEventField::KeyboardEventAutorepeat) == 0 {
                seen.push(target);
            }
            return event.as_ptr();
        }
        if state.target != Some(target) {
            if is_down {
                state.other_keys += 1;
            }
            return event.as_ptr();
        }
        if is_down && field(CGEventField::KeyboardEventAutorepeat) != 0 {
            state.autorepeat += 1;
            return event.as_ptr();
        }
        if !is_down {
            state.ups += 1;
            if state.inject && state.downs >= state.expected && state.ups >= state.downs {
                state.done = true;
            }
            return event.as_ptr();
        }
        state.downs += 1;
        state.last_press_ns = now;
        let ts = CGEvent::timestamp(Some(ev));
        match state.detect(ts, now) {
            Some(base) if now >= state.to_ns(ts, base) => {
                let ms = (now - state.to_ns(ts, base)) as f64 / 1e6;
                state.latencies.push(ms);
            }
            _ => state.bad_timestamps += 1,
        }
        event.as_ptr()
    }

    thread_local! {
        static BUSY: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    fn mask(kinds: &[CGEventType]) -> CGEventMask {
        kinds.iter().fold(0, |m, k| m | (1u64 << k.0))
    }

    #[allow(deprecated)]
    fn mach_timebase() -> (u64, u64) {
        let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: remplit la structure fournie.
        let rc = unsafe { libc::mach_timebase_info(&mut info) };
        if rc != 0 || info.denom == 0 {
            (1, 1)
        } else {
            (u64::from(info.numer), u64::from(info.denom))
        }
    }

    fn injector(args: &Args, key: i64, count: u32) {
        std::thread::sleep(Duration::from_secs(args.inject_delay));
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
        let location = match args.tap {
            Tap::Hid => CGEventTapLocation::HIDEventTap,
            Tap::Session => CGEventTapLocation::SessionEventTap,
        };
        for _ in 0..count {
            for down in [true, false] {
                if let Some(event) =
                    CGEvent::new_keyboard_event(source.as_deref(), key as u16, down)
                {
                    CGEvent::set_integer_value_field(
                        Some(&event),
                        CGEventField::EventSourceUserData,
                        INJECT_TAG,
                    );
                    CGEvent::post(location, Some(&event));
                }
                std::thread::sleep(Duration::from_millis(args.inject_interval_ms / 2));
            }
        }
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        let mut listen = CGPreflightListenEventAccess();
        let mut post = CGPreflightPostEventAccess();
        println!(
            "autorisations : Surveillance des saisies {} ; Accessibilité (poster des événements) {}",
            if listen { "accordée" } else { "NON accordée" },
            if post { "accordée" } else { "NON accordée" }
        );
        if args.request {
            if !listen {
                listen = CGRequestListenEventAccess();
            }
            if args.inject.is_some() && !post {
                post = CGRequestPostEventAccess();
            }
        }
        let target = match (args.key, args.mouse_button, args.inject) {
            (Some(k), _, _) => Some(Target::Key(k)),
            (_, Some(b), _) => Some(Target::Mouse(b)),
            (None, None, Some(_)) => Some(Target::Key(105)), // F13
            _ => None,
        };
        if target.is_none() && !args.probe {
            anyhow::bail!(
                "mode manuel : --key <code> ou --mouse-button <n> obligatoire (ex. --key 9 pour V). \
                 Pour trouver un code : macos_hotkey --probe, puis appuyer sur la touche."
            );
        }
        let expected = args.inject.unwrap_or(args.presses);
        let state = RefCell::new(State {
            target,
            inject: args.inject.is_some(),
            expected,
            downs: 0,
            ups: 0,
            autorepeat: 0,
            latencies: Vec::with_capacity(expected as usize + 16),
            bad_timestamps: 0,
            other_keys: 0,
            left_clicks: 0,
            disabled_timeout: 0,
            disabled_user: 0,
            time_base: None,
            timebase: mach_timebase(),
            tap: None,
            done: false,
            last_press_ns: 0,
            busy: 0,
            probe: args.probe.then(Vec::new),
        });
        let location = match args.tap {
            Tap::Hid => CGEventTapLocation::HIDEventTap,
            Tap::Session => CGEventTapLocation::SessionEventTap,
        };
        let events = mask(&[
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::LeftMouseDown,
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
        ]);
        // SAFETY: rappel conforme ; `state` vit jusqu'à la fin de `main`, et
        // le port est invalidé (plus aucun rappel) avant.
        let tap = unsafe {
            CGEvent::tap_create(
                location,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                events,
                Some(tap_callback),
                (&state as *const RefCell<State>).cast_mut().cast(),
            )
        };
        let Some(tap) = tap else {
            let reason = if listen {
                "CGEventTapCreate a échoué malgré l'autorisation"
            } else {
                "CGEventTapCreate refusé : « Surveillance des saisies » non accordée au terminal"
            };
            println!("non mesuré : {reason}");
            println!(
                "→ Réglages Système > Confidentialité et sécurité > Surveillance des saisies : cocher le terminal, le relancer (ou --request)."
            );
            let json = format!(
                "{{\"test\":\"hotkey\",\"machine\":{},\"measured\":false,\"reason\":{},\"permission_listen\":{listen},\"permission_post\":{post}}}",
                measure::json_str(&measure::machine()),
                measure::json_str(reason)
            );
            measure::emit_json("T20", &json, args.out.as_deref());
            return Ok(());
        };
        state.borrow_mut().tap = Some(NonNull::from(&*tap));
        let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)
            .ok_or_else(|| anyhow::anyhow!("CFMachPortCreateRunLoopSource"))?;
        let run_loop = CFRunLoop::current().ok_or_else(|| anyhow::anyhow!("pas de boucle"))?;
        // SAFETY: lecture d'une constante de CoreFoundation.
        run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        CGEvent::tap_enable(&tap, true);

        match args.inject {
            Some(count) => {
                let key = match target {
                    Some(Target::Key(k)) => k,
                    _ => 105,
                };
                println!(
                    "injection de {count} appuis (code {key}) dans {} s : passez au jeu en plein écran.",
                    args.inject_delay
                );
                let a = args.clone();
                std::thread::spawn(move || injector(&a, key, count));
            }
            None if args.probe => println!(
                "Appuyez sur les touches ou boutons dont vous voulez le code ({} s).",
                args.duration
            ),
            None => println!(
                "Appuyez exactement {} fois sur la touche (ou le bouton) à essayer, dans le jeu en plein écran, en comptant vous-même. Fin {} s après le dernier appui.",
                args.presses, args.idle_stop
            ),
        }

        let started = Instant::now();
        let deadline = started + Duration::from_secs(args.duration);
        let idle_ns = args.idle_stop * 1_000_000_000;
        let mut end = "durée écoulée";
        let mut shown = 0u32;
        let mut front_first = String::new();
        while Instant::now() < deadline {
            // SAFETY: lecture d'une constante de CoreFoundation.
            CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.25, false);
            let s = state.borrow();
            if let Some(seen) = &s.probe {
                for t in &seen[shown as usize..] {
                    match t {
                        Target::Key(k) => println!("touche : --key {k}"),
                        Target::Mouse(b) => println!("bouton de souris : --mouse-button {b}"),
                    }
                }
                shown = seen.len() as u32;
                continue;
            }
            if s.downs != shown {
                if shown == 0 {
                    println!("touche suivie : {:?}", s.target);
                    front_first = frontmost_app();
                }
                shown = s.downs;
                let last = s.latencies.last().copied().unwrap_or(f64::NAN);
                println!("appuis vus {} (dernier délai {last:.2} ms)", s.downs);
            }
            if s.done {
                end = "appuis attendus vus";
                break;
            }
            if !s.inject && s.downs > 0 && host_ns().saturating_sub(s.last_press_ns) > idle_ns {
                end = "plus d'appui";
                break;
            }
        }
        let front_end = frontmost_app();
        CGEvent::tap_enable(&tap, false);
        tap.invalidate();
        // SAFETY: lecture d'une constante de CoreFoundation.
        run_loop.remove_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        drop(source);
        drop(tap);
        let elapsed = started.elapsed().as_secs_f64();
        state.borrow_mut().busy = BUSY.with(std::cell::Cell::get);
        report(
            &args,
            &state.borrow(),
            end,
            elapsed,
            listen,
            post,
            &front_first,
            &front_end,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn report(
        args: &Args,
        s: &State,
        end: &str,
        elapsed: f64,
        listen: bool,
        post: bool,
        front_first: &str,
        front_end: &str,
    ) {
        let stats = Stats::of(&s.latencies);
        let under_20 = s.latencies.iter().filter(|&&ms| ms < 20.0).count();
        let mode = if s.inject { "injection" } else { "manuel" };
        let tap = format!("{:?}", args.tap).to_lowercase();
        let base = match s.time_base {
            Some(TimeBase::Nanos) => "nanosecondes".to_string(),
            Some(TimeBase::MachTicks { numer, denom }) => {
                format!("mach_absolute_time ({numer}/{denom})")
            }
            None => "inconnue".to_string(),
        };
        let machine = measure::machine();
        println!();
        println!("=== T20 macos_hotkey : mode {mode}, tap {tap}, fin : {end} ({elapsed:.1} s) ===");
        println!("machine : {machine}");
        println!("touche suivie : {:?}", s.target);
        println!(
            "appuis vus {} sur {} attendus ; relâchements {} ; répétitions automatiques ignorées {} ; autres touches {} ; clics gauches {}",
            s.downs, s.expected, s.ups, s.autorepeat, s.other_keys, s.left_clicks
        );
        println!(
            "délai horodatage → réception : {} ; sous 20 ms : {under_20}/{} ; horodatages inexploitables {}",
            stats.text(),
            s.latencies.len(),
            s.bad_timestamps
        );
        println!("base de temps des événements : {base}");
        println!(
            "application au premier plan : au premier appui « {front_first} », à la fin « {front_end} » ; appels perdus (état occupé) {}",
            s.busy
        );
        if !s.inject {
            println!(
                "→ comparer « appuis vus » au nombre d'appuis comptés par l'essayeur ({} prévus).",
                s.expected
            );
        }
        println!(
            "écoute désactivée par le système : {} fois (délai), {} fois (saisie sécurisée)",
            s.disabled_timeout, s.disabled_user
        );
        let json = format!(
            concat!(
                "{{\"test\":\"hotkey\",\"machine\":{},\"measured\":true,\"mode\":\"{}\",\"tap\":\"{}\",\"end\":{},",
                "\"duration_s\":{:.1},\"target\":{},\"expected\":{},\"downs\":{},\"ups\":{},\"autorepeat\":{},",
                "\"other_keys\":{},\"left_clicks\":{},\"latency\":{},\"under_20ms\":{},\"bad_timestamps\":{},",
                "\"time_base\":{},\"disabled_timeout\":{},\"disabled_user\":{},",
                "\"permission_listen\":{},\"permission_post\":{},\"front_first\":{},\"front_end\":{},\"busy\":{}}}"
            ),
            measure::json_str(&machine),
            mode,
            tap,
            measure::json_str(end),
            elapsed,
            measure::json_str(&format!("{:?}", s.target)),
            s.expected,
            s.downs,
            s.ups,
            s.autorepeat,
            s.other_keys,
            s.left_clicks,
            stats.json(),
            under_20,
            s.bad_timestamps,
            measure::json_str(&base),
            s.disabled_timeout,
            s.disabled_user,
            listen,
            post,
            measure::json_str(front_first),
            measure::json_str(front_end),
            s.busy
        );
        measure::emit_json("T20", &json, args.out.as_deref());
    }
}
