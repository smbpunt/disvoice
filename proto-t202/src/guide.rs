//! The guided run for a person: stages in processes of their own (the way
//! gpui draws is chosen at the start), one file of results.
use std::io::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::*;
use serde_json::json;

use crate::observe::{Panel, unix_ms};
use crate::rules::Knobs;
use crate::sync::{Client, Setup, gaps};
use crate::{Args, Open, sys};

const VIDEOS: [&str; 10] = ["aqz-KE-bpKQ", "eRsGyueVLvQ", "R6MlUcmOul8", "M7lc1UVf-VE", "jNQXAC9IVRw", "LXb3EKWsInQ", "dQw4w9WgXcQ", "9bZkp7q19f0", "kJQP7kiw5Fk", "0e3GPea1Tyg"];
const RESULT: &str = "resultat.txt";

fn say(m: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(RESULT) { let _ = writeln!(f, "{m}"); }
}

/// The whole run: one process per stage.
pub fn all(args: Args) -> Result<()> {
    let ci = args.has("ci");
    let _ = std::fs::remove_file(RESULT);
    let _ = std::fs::create_dir_all("journaux");
    say("Disvoice, prototype T202 (lecteur YouTube)");
    #[cfg(windows)]
    {
        say(&format!("WebView2 : {}", sys::webview2_version().unwrap_or("ABSENT".into())));
        for (r, dpi) in sys::screens() { say(&format!("Écran : {} x {} en ({}, {}), échelle {} %", r.right - r.left, r.bottom - r.top, r.left, r.top, dpi * 100 / 96)); }
        if sys::webview2_version().is_none() {
            say("ARRÊT : WebView2 n'est pas installé sur ce PC. Le lecteur serait grisé dans Disvoice. Renvoyer ce fichier tel quel.");
            return Ok(());
        }
    }
    let me = std::env::current_exe()?;
    let stage = |name: &str, plain: bool, owned: bool| -> i32 {
        let mut c = std::process::Command::new(&me);
        c.args(["--stage", name]);
        if owned { c.arg("--owned"); }
        for f in ["ci", "by-hand"] { if args.has(f) { c.arg(format!("--{f}")); } }
        // The parent never passes its own choice on by accident.
        c.env_remove("GPUI_DISABLE_DIRECT_COMPOSITION");
        if plain { c.env("GPUI_DISABLE_DIRECT_COMPOSITION", "1"); }
        let (code, pid) = match c.spawn() { Ok(mut child) => { let pid = child.id(); (child.wait().ok().and_then(|s| s.code()).unwrap_or(-1), pid) } Err(e) => { say(&format!("étape {name} non lancée : {e}")); return -1 } };
        if code != 0 && code != 20 && code != 21 { say(&format!("PLANTAGE ou arrêt de l'étape {name} : code {code}")); }
        let folder = std::env::temp_dir().join(format!("disvoice-t202-{pid}"));
        if folder.exists() {
            let t = Instant::now();
            while std::fs::remove_dir_all(&folder).is_err() && t.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(300)); }
            say(&format!("  dossier temporaire du lecteur effacé : {} ({:.1} s)", if folder.exists() { "NON" } else { "oui" }, t.elapsed().as_secs_f64()));
        }
        code
    };
    let (mut plain, mut owned) = (cfg!(windows), false);
    if cfg!(windows) {
        say("\n== 1. Affichage, page de couleur sans YouTube (automatique)");
        let a = stage("pixels", true, false);
        let b = stage("pixels", false, false);
        let c = stage("pixels", false, true);
        let d = stage("pixels", true, true);
        say(&format!("Résumé : enfant sans composition {} ; enfant d'origine {} ; fenêtre qui suit {} ; fenêtre qui suit sans composition {}", word(a), word(b), word(c), word(d)));
        if a != 0 && c == 0 { (plain, owned) = (false, true); } else if a != 0 && d == 0 { (plain, owned) = (true, true); }
        say(&format!("Mode retenu pour la suite : {}", if owned { "fenêtre qui suit" } else { "enfant sans composition" }));
        if ci { std::process::exit(if [a, b, c, d].iter().any(|x| *x != 0 && *x != 20 && *x != 21) { 1 } else { 0 }); }
    }
    if ci { return Ok(()); }
    say("\n== 2. Dix vidéos, dix lecteurs neufs (automatique)");
    stage("play", plain, owned);
    say("\n== 3. Deux fenêtres synchronisées (automatique)");
    stage("sync", plain, owned);
    say("\n== 4. Gestes à la main");
    stage("hand", plain, owned);
    say("\n== 5. Mémoire et son (automatique)");
    stage("memory", plain, owned);
    if cfg!(windows) && !owned {
        say("\n== 6. Repli : fenêtre qui suit le client");
        stage("follow", false, true);
    }
    say("\nFIN du programme T202");
    Ok(())
}

fn word(code: i32) -> &'static str { match code { 0 => "VISIBLE ET EN PLACE", 20 => "invisible ou décalé", 21 => "page non chargée", _ => "PLANTAGE" } }

struct Guide { cx: AsyncApp, client: Rc<Client>, clicks: async_channel::Receiver<String> }

impl Guide {
    async fn wait(&self, seconds: f64) {
        // An automatic run on this Mac closes as soon as somebody is back.
        #[cfg(target_os = "macos")]
        if seconds >= 1. && !std::env::args().any(|a| a == "--by-hand") && sys::idle() < 5. { say("  quelqu'un est revenu : fermé"); std::process::exit(4); }
        let t = Instant::now();
        while t.elapsed().as_secs_f64() < seconds { self.cx.background_executor().timer(Duration::from_millis(15)).await; self.client.turn(); }
    }
    fn show(&mut self, title: &str, lines: &[&str], buttons: &[&str]) {
        *self.client.shared.panel.borrow_mut() = Panel { title: title.into(), lines: lines.iter().map(|s| s.to_string()).collect(), buttons: buttons.iter().map(|s| s.to_string()).collect() };
        self.client.log("panel", json!({"title": title, "lines": lines}));
        let _ = self.cx.update_window(self.client.window, |_, w, _| w.refresh());
    }
    /// The button clicked; "sans réponse" after `limit` seconds.
    async fn ask(&mut self, title: &str, lines: &[&str], buttons: &[&str], limit: f64) -> String {
        while self.clicks.try_recv().is_ok() {}
        self.show(title, lines, buttons);
        let t = Instant::now();
        loop {
            self.wait(0.05).await;
            if let Ok(b) = self.clicks.try_recv() { self.client.flush(); return b; }
            if t.elapsed().as_secs_f64() > limit { return "sans réponse".into(); }
        }
    }
    async fn question(&mut self, what: &str, lines: &[&str]) {
        let limit = self.limit();
        let a = self.ask("Question", lines, &["Oui", "Non"], limit).await;
        say(&format!("  {what} : {a}"));
    }
    fn limit(&self) -> f64 { if std::env::args().any(|a| a == "--auto") { 1. } else { 600. } }
}

/// A server of its own on a free port, then a client.
fn client(cx: &mut App, port: u16, name: &str, control: bool, open: Open, bounds: Bounds<Pixels>, stage: &str) -> Result<(Rc<Client>, async_channel::Receiver<String>)> {
    let c = Client::open(cx, Setup { name: name.into(), port, control, open, bounds, file: format!("journaux/{stage}-{name}.jsonl"), knobs: Knobs::default() })?;
    let (tx, rx) = async_channel::unbounded();
    *c.shared.clicks.borrow_mut() = Some(tx);
    let _ = c.window.update(cx, |root, w, cx| if let Ok(root) = root.downcast::<crate::observe::Root>() && let Some(f) = root.read(cx).focus.clone() { w.focus(&f); });
    Ok((c, rx))
}

fn server() -> Result<u16> {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = l.local_addr()?.port();
    crate::net::serve(l, 0.04, vec![], |_| {});
    Ok(port)
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> { Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) } }

pub fn stage(args: Args) -> Result<()> {
    let name = args.get("stage").unwrap_or_default();
    let owned = args.has("owned");
    let volume = if cfg!(windows) || args.has("by-hand") { 20 } else { 1 };
    let open = move |v: &str| Open { video: v.into(), volume, owned, polled: true, ..Default::default() };
    let _ = std::fs::create_dir_all("journaux");
    let log = format!("{name}{}{}", if owned { "-suit" } else { "" }, if std::env::var("GPUI_DISABLE_DIRECT_COMPOSITION").is_ok() { "-sanscomp" } else { "" });
    Application::new().run(move |cx: &mut App| {
        let port = server().expect("server");
        let first = match name.as_str() { "pixels" => Open { offline: true, ..open("") }, "memory" => open("LXb3EKWsInQ"), "play" => Open { offline: true, ..open("") }, _ => open("aqz-KE-bpKQ") };
        let bounds = match name.as_str() { "sync" => at(20., 60., 760., 460.), "memory" => at(0., 30., 2000., 1100.), "hand" | "follow" => at(60., 60., 1150., 640.), _ => at(60., 60., 1000., 640.) };
        let made = client(cx, port, "A", true, first, bounds, &log);
        cx.spawn(async move |cx| {
            let mut code = 0;
            match made {
                Ok((client, clicks)) => {
                    let mut g = Guide { cx: cx.clone(), client, clicks };
                    match name.as_str() {
                        "pixels" => code = pixels(&mut g).await,
                        "play" => play(&mut g, open).await,
                        "sync" => sync(&mut g, port, open("aqz-KE-bpKQ")).await,
                        "hand" => hand(&mut g).await,
                        "memory" => memory(&mut g).await,
                        "follow" => follow(&mut g).await,
                        _ => {}
                    }
                    if let Some(p) = g.client.shared.player.borrow_mut().take() { p.close(); }
                    g.client.flush();
                }
                Err(e) => { say(&format!("  lecteur non créé : {e:#}")); code = 21; }
            }
            // `quit` gives no exit code.
            std::process::exit(code);
        }).detach();
    });
    Ok(())
}

async fn pixels(g: &mut Guide) -> i32 {
    g.client.shared.animate.set(true);
    let t = Instant::now();
    while !g.client.others.borrow().iter().any(|m| m == "offline") {
        g.wait(0.1).await;
        if t.elapsed().as_secs() > 25 { say(&format!("  page non chargée en 25 s ; {}", g.client.others.borrow().join(" | "))); return 21; }
    }
    say(&format!("  {} : page chargée en {:.1} s", g.client.others.borrow().iter().find(|m| m.starts_with("mode")).cloned().unwrap_or_default(), t.elapsed().as_secs_f64()));
    let mut good = true;
    #[cfg(windows)]
    {
        let screens = sys::screens();
        for (n, (r, dpi)) in screens.iter().enumerate() {
            for (k, share) in [0.55, 0.8, 0.4, 0.65].iter().enumerate() {
                let (w, h) = (((r.right - r.left) as f64 * share) as i32, ((r.bottom - r.top) as f64 * share) as i32);
                let x = r.left + 30 + 25 * k as i32;
                let hwnd = g.client.shared.player.borrow().as_ref().map(sys::window_of);
                if let Some(hwnd) = hwnd { sys::move_window(hwnd, x, r.top + 30, w, h); }
                g.wait(1.2).await;
                let p0 = g.client.shared.paints.get();
                g.wait(2.).await;
                let fps = (g.client.shared.paints.get() - p0) as f64 / 2.;
                if let Some(p) = &*g.client.shared.player.borrow() {
                    let (inside, around) = p.pixels();
                    good &= inside == 5 && around == 4;
                    say(&format!("  écran {} à {} %, fenêtre {w} x {h} : couleurs du lecteur {inside}/5, bord {around}/4, dessin {fps:.0} images/s ; intérieur {:?} {}", n + 1, dpi * 100 / 96, p.client_area(), p.facts()));
                }
            }
        }
    }
    if good { 0 } else { 20 }
}

async fn play(g: &mut Guide, open: impl Fn(&str) -> Open) {
    let (mut ok, mut muted) = (0, 0);
    for (n, v) in VIDEOS.iter().enumerate() {
        g.show("Dix vidéos", &["Ne touchez à rien : dix vidéos de quelques secondes.", "Écoutez : il doit y avoir du son.", &format!("Vidéo {} sur 10", n + 1)], &[]);
        if let Some(p) = g.client.shared.player.borrow_mut().take() { p.close(); }
        g.client.errors.borrow_mut().clear();
        *g.client.last.borrow_mut() = json!(null);
        let (o, tx, shared) = (open(v), g.client.tx.clone(), g.client.shared.clone());
        let t = Instant::now();
        let _ = g.cx.update_window(g.client.window, |_, w, _| match sys::Player::open(w, &o, tx) {
            Ok(p) => { let f = shared.place.get(); p.set_frame(f.0, f.1, f.2, f.3, f.4); *shared.player.borrow_mut() = Some(p); }
            Err(e) => say(&format!("  lecteur non créé : {e:#}")),
        });
        // By hand here: the shared clock is not what is measured.
        let (mut started, mut asked) = (None, false);
        while t.elapsed().as_secs_f64() < 9. {
            g.wait(0.05).await;
            let l = g.client.last.borrow().clone();
            if !asked && l["s"].is_i64() { asked = true; if let Some(p) = &*g.client.shared.player.borrow() { p.eval("player.playVideo()"); } }
            if started.is_none() && l["s"] == 1 && l["t"].as_f64().unwrap_or(0.) > 0.3 { started = Some(t.elapsed().as_secs_f64()); }
            if started.is_some_and(|s| t.elapsed().as_secs_f64() > s + 4.) { break; }
        }
        let l = g.client.last.borrow().clone();
        if started.is_some() { ok += 1; }
        if l["m"] == true { muted += 1; }
        say(&format!("  {v} : {} ; codes d'erreur {:?} ; état {} position {} durée {} qualité {} muet {}", started.map_or("NE JOUE PAS".into(), |s| format!("joue en {s:.1} s")), g.client.errors.borrow(), l["s"], l["t"], l["d"], l["q"], l["m"]));
    }
    say(&format!("  Total : {ok} sur 10 jouent sans clic, {muted} muettes"));
    g.question("Images vues dans le cadre rouge", &["Avez-vous vu les vidéos à droite, dans le cadre rouge, sans rien par-dessus ?"]).await;
    g.question("Son entendu", &["Avez-vous entendu le son des vidéos, sans avoir cliqué ?"]).await;
    g.question("Publicité vue", &["Avez-vous vu une publicité ?"]).await;
}

async fn sync(g: &mut Guide, port: u16, open: Open) {
    g.wait(5.).await;
    let made = g.cx.update(|cx| client(cx, port, "B", false, open, at(800., 60., 760., 460.), "sync"));
    let Ok(Ok((b, _))) = made else { say("  seconde fenêtre non ouverte"); return };
    let t = Instant::now();
    let script: [(f64, bool, &str); 16] = [
        (15., true, "player.pauseVideo()"), (18., true, "player.playVideo()"), (24., true, "player.seekTo(120,true)"),
        (31., true, "player.setPlaybackRate(1.5)"), (39., true, "player.setPlaybackRate(1)"), (46., false, "player.pauseVideo()"), (50., false, "player.playVideo()"),
        (56., false, "player.seekTo(300,true)"), (62., true, "ours:{\"q\":\"control\",\"action\":\"pause\"}"), (65., true, "ours:{\"q\":\"control\",\"action\":\"resume\"}"),
        (71., true, "ours:{\"q\":\"control\",\"action\":\"seek\",\"pos\":400}"), (78., true, "!hide"), (82., true, "!show"), (88., true, "player.seekTo(player.getCurrentTime()-10,true)"), (94., false, "!hide"), (98., false, "!show"),
    ];
    let mut next = script.iter().peekable();
    while t.elapsed().as_secs_f64() < 108. {
        g.wait(0.015).await;
        b.turn();
        while next.peek().is_some_and(|s| s.0 <= t.elapsed().as_secs_f64()) && let Some((_, on_a, o)) = next.next() { if *on_a { &g.client } else { &b }.test(o, &mut g.cx); }
    }
    for (what, calm) in [("tout compris", false), ("plus de 3 s après un ordre ou un chargement", true)] {
        let v = gaps(&g.client, &b, calm);
        if v.is_empty() { say(&format!("  écart {what} : aucune mesure")); continue; }
        say(&format!("  écart {what} : {} mesures, médiane {:.2} s, 95 % sous {:.2} s, au pire {:.2} s ; sous 1 s : {:.1} %", v.len(), v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1], 100. * v.iter().filter(|x| **x < 1.).count() as f64 / v.len() as f64));
    }
    say(&format!("  gestes reconnus chez A (attendu : pause, resume, seek, speed 1.5, speed 1, seek) : {}", g.client.gestures.borrow().join(" ; ")));
    say(&format!("  gestes reconnus chez B (attendu : pause, resume, seek) : {}", b.gestures.borrow().join(" ; ")));
    let mem = g.client.shared.player.borrow().as_ref().map(|p| p.processes()).unwrap_or_default();
    say(&format!("  mémoire des deux lecteurs : {:.0} Mo en {} processus", mem.iter().filter_map(|(_, p)| sys::usage(*p)).map(|u| u.0).sum::<f64>(), mem.len()));
    b.flush();
    if let Some(p) = b.shared.player.borrow_mut().take() { p.close(); }
}

async fn hand(g: &mut Guide) {
    #[cfg(windows)]
    sys::raw_keys(g.client.tx.clone());
    g.wait(5.).await;
    let steps: [(&str, &str, &str); 10] = [
        ("Pause", "Cliquez au milieu de la vidéo pour la mettre en pause. Attendez 2 secondes. Cliquez encore pour la relancer.", "pause, resume"),
        ("Barre rouge", "Passez la souris sur la vidéo. Cliquez à deux endroits de la barre d'avancement, à 4 secondes d'écart.", "seek, seek"),
        ("Glisser", "Faites glisser le point rouge de la barre et lâchez-le plus loin.", "seek"),
        ("Vitesse", "Roue dentée, « Vitesse de lecture » : mettez 1,5. Attendez 2 secondes, puis remettez « Normale ».", "speed 1.5, speed 1"),
        ("Clavier de la vidéo", "Cliquez sur la vidéo (elle se met en pause), puis appuyez sur Espace pour la relancer, puis deux fois sur la flèche droite, lentement.", "pause, resume, seek, seek"),
        ("Rien", "Ne touchez à rien pendant 10 secondes.", "aucun"),
        ("Échap et F8", "Cliquez sur la vidéo, appuyez sur Échap, puis gardez F8 enfoncée 2 secondes. (F8 joue la touche pour parler.)", "pause, puis « escape » et « F8 » ci-dessous"),
        ("Clavier rendu", "Cliquez ici, dans la partie grise, puis tapez abc.", "3 touches ci-dessous"),
        ("Taille et place", "Tirez les bords de la fenêtre, agrandissez-la, déplacez-la, et mettez-la sur l'autre écran si vous en avez un. La vidéo doit rester dans le cadre rouge.", "aucun"),
        ("Réduire", "Réduisez la fenêtre dans la barre des tâches, attendez 5 secondes, rouvrez-la.", "aucun"),
    ];
    for (title, what, expected) in steps {
        g.client.gestures.borrow_mut().clear();
        g.client.others.borrow_mut().clear();
        g.client.shared.keys.set(0);
        let limit = g.limit();
        let a = g.ask(title, &[what, "Puis cliquez :"], &["C'est fait, tout allait bien", "C'est fait, mais quelque chose clochait", "Impossible"], limit).await;
        g.wait(1.5).await;
        let l = g.client.last.borrow().clone();
        say(&format!("  {title} : {a} ; vu : [{}] ; attendu : [{expected}] ; touches reçues par le client : {} ; autres : {} ; état {} vitesse {}",
            g.client.gestures.borrow().join(" ; "), g.client.shared.keys.get(),
            g.client.others.borrow().iter().filter(|m| !m.starts_with("navigation")).cloned().collect::<Vec<_>>().join(" | "), l["s"], l["r"]));
        // Each step starts from a video that plays.
        if l["s"] != 1 { if let Some(p) = &*g.client.shared.player.borrow() { p.eval("player.playVideo()"); } g.wait(2.).await; }
    }
    g.question("Vidéo toujours à sa place", &["Pendant les déplacements et changements de taille, la vidéo est-elle restée dans le cadre rouge ?"]).await;
    g.question("Traînées ou clignotements", &["Avez-vous vu des traînées, du noir ou des clignotements en changeant la taille ?"]).await;
}

async fn memory(g: &mut Guide) {
    g.show("Mémoire", &["Ne touchez à rien pendant une minute.", "Une grande vidéo joue, puis se ferme."], &[]);
    #[cfg(windows)]
    let sound = std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(12)); crate::sound::listen(6) });
    let mut top = 0f64;
    for _ in 0..40 {
        g.wait(1.).await;
        let p = g.client.shared.player.borrow().as_ref().map(|p| p.processes()).unwrap_or_default();
        top = top.max(p.iter().filter_map(|(_, p)| sys::usage(*p)).map(|u| u.0).sum());
    }
    let p = g.client.shared.player.borrow().as_ref().map(|p| (p.processes(), p.facts())).unwrap_or_default();
    let own = |w: &str| say(&format!("  Disvoice seul {w} : {:.0} Mo", sys::usage(std::process::id() as i32).map_or(0., |u| u.0)));
    say(&format!("  qualité {} ; lecteur : {:.0} Mo au plus, {} ; {}", g.client.last.borrow()["q"], top, p.0.iter().map(|(n, p)| format!("{n} {:.0}", sys::usage(*p).map_or(0., |u| u.0))).collect::<Vec<_>>().join(", "), p.1));
    own("pendant");
    #[cfg(windows)]
    say(&format!("  son : {}", sound.join().unwrap_or("échec".into())));
    if let Some(p) = g.client.shared.player.borrow_mut().take() { p.close(); }
    g.wait(10.).await;
    let left: Vec<String> = p.0.iter().filter_map(|(n, p)| sys::usage(*p).map(|u| format!("{n} {:.0} Mo", u.0))).collect();
    say(&format!("  10 s après la fermeture, processus du lecteur encore là : {}", if left.is_empty() { "aucun".into() } else { left.join(", ") }));
    own("10 s après");
}

async fn follow(g: &mut Guide) {
    g.wait(4.).await;
    g.client.gestures.borrow_mut().clear();
    let limit = g.limit();
    let a = g.ask("Seconde façon", &["Même vidéo, posée autrement.", "Déplacez la fenêtre, changez sa taille, réduisez-la puis rouvrez-la, mettez une autre application devant puis revenez.", "La vidéo doit suivre et rester dans le cadre rouge.", "Puis cliquez :"], &["Elle suit bien", "Elle suit avec retard", "Elle ne suit pas"], limit).await;
    say(&format!("  la vidéo suit la fenêtre : {a}"));
    g.question("Cachée avec la fenêtre", &["Quand la fenêtre était réduite ou recouverte par une autre application, la vidéo était-elle bien cachée aussi ?"]).await;
    say(&format!("  journal {:.0}", unix_ms()));
}
