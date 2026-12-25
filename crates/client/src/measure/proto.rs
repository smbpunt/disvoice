//! T188, throwaway: measures of the drifting backdrop in the real client,
//! on the measuring thread of 50 members with pictures. `--proto-backdrop
//! PLAN --measure-out FILE`. Reads its costs from the system's own tools, so
//! that reading them costs this process nothing.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    AppHandle, Appearance, Intent, MEASURED_SERVER, MeasureCase, PictureUse, VideoId, WatchedVideo,
    WatchedVideos, decode_still, launch_measure, measure_background,
};
use disvoice_client_core::i18n::Lang;
use disvoice_client_core::media::{
    ColorRange, DisplayBuffer, FrameSize, Picture, VideoCodecs as _, VideoFrame,
};
use disvoice_client_core::presence::IdleReading;
use disvoice_platform::share::SystemShare;
use disvoice_protocol::{UserId, VideoKind};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Application, AsyncApp, BorrowAppContext as _, Bounds,
    Context, Entity, IntoElement, ParentElement as _, Render, RenderImage, Styled as _, Window,
    WindowBounds, WindowOptions, canvas, div, point, px, size,
};
use tokio::sync::watch;
use tracing::info;

use super::neon::{Drive, Lines, Wanted};
use crate::intents::Intents;
use crate::shell::Shell;
use crate::views::video::{VideoSurface, Videos};
use crate::{fonts, icons, theme, views};

/// What is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Plan {
    /// Fixed against each pace, interleaved.
    Cost,
    /// Memory of a window left alone, fixed then moving.
    Rest,
    /// The ways to paint the lines.
    Lines,
    /// Behind, covered, minimised, hidden, then back.
    Away,
    /// 1080p60 made here, watched meanwhile.
    Video,
    /// 50 changes of theme with a picture of 2560 × 1440.
    Themes2560,
    /// The same with 1920 × 1080.
    Themes1920,
    /// The same with 2560 × 2560.
    ThemesSquare,
    /// Changes of theme without a picture: the witness.
    ThemesBare,
    /// A minute of each pace, to look at.
    Look,
    /// Everything on Windows, run by the user.
    All,
}

static ON: AtomicBool = AtomicBool::new(false);

/// Is the prototype running?
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

/// What was drawn.
pub(crate) struct Counts {
    pub(crate) draws: AtomicU64,
    pub(crate) roots: AtomicU64,
    pub(crate) backdrops: AtomicU64,
    pub(crate) ticks: AtomicU64,
    pub(crate) sent: AtomicU64,
    pub(crate) shown: AtomicU64,
    pub(crate) painted: AtomicU64,
    offset: Mutex<(f32, f32)>,
    stamps: Mutex<Vec<Instant>>,
}

pub(crate) static COUNTS: Counts = Counts {
    draws: AtomicU64::new(0),
    roots: AtomicU64::new(0),
    backdrops: AtomicU64::new(0),
    ticks: AtomicU64::new(0),
    sent: AtomicU64::new(0),
    shown: AtomicU64::new(0),
    painted: AtomicU64::new(0),
    offset: Mutex::new((0., 0.)),
    stamps: Mutex::new(Vec::new()),
};

impl Counts {
    pub(crate) fn set_offset(&self, offset: (f32, f32)) {
        if let Ok(mut held) = self.offset.lock() {
            *held = offset;
        }
    }

    fn offset(&self) -> (f32, f32) {
        self.offset.lock().map(|held| *held).unwrap_or_default()
    }

    fn all(&self) -> [u64; 6] {
        [
            &self.draws,
            &self.roots,
            &self.backdrops,
            &self.ticks,
            &self.sent,
            &self.painted,
        ]
        .map(|count| count.load(Relaxed))
    }

    /// Called at the paint of the window.
    fn painted(&self) {
        self.draws.fetch_add(1, Relaxed);
        static LAST: AtomicU64 = AtomicU64::new(0);
        let shown = self.shown.load(Relaxed);
        if LAST.swap(shown, Relaxed) != shown {
            self.painted.fetch_add(1, Relaxed);
            if let Ok(mut stamps) = self.stamps.lock() {
                stamps.push(Instant::now());
            }
        }
    }
}

/// Seconds of processor and graphics card, of this process and of the
/// system's compositor.
#[derive(Debug, Clone, Copy, Default)]
struct Cost {
    cpu: f64,
    gpu: f64,
    system_cpu: f64,
    system_gpu: f64,
    /// Billions of instructions and of cycles, joules, resident and
    /// footprint in MB; macOS only.
    own: [f64; 5],
}

#[cfg(not(windows))]
impl Cost {
    fn read() -> Self {
        let me = std::process::id();
        let text = |program: &str, args: &[&str]| {
            let out = Command::new(program).args(args).output();
            out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
                .unwrap_or_default()
        };
        let processes = text("ps", &["-axo", "pid=,time=,comm="]);
        let seconds = |time: &str| {
            time.split(':').fold(0., |sum, part| {
                sum * 60. + part.parse::<f64>().unwrap_or(0.)
            })
        };
        let mut cost = Self {
            own: own_counters(),
            ..Self::default()
        };
        let mut server = 0;
        for line in processes.lines() {
            let mut words = line.split_whitespace();
            let (Some(pid), Some(time)) = (words.next(), words.next()) else {
                continue;
            };
            let pid = pid.parse::<u32>().unwrap_or(0);
            if pid == me {
                cost.cpu = seconds(time);
            } else if line.ends_with("/WindowServer") {
                (cost.system_cpu, server) = (seconds(time), pid);
            }
        }
        let clients = text("ioreg", &["-r", "-w0", "-c", "AGXDeviceUserClient"]);
        let (mut creator, mut used) = (0, 0.);
        // The two properties of a client come in either order.
        for line in clients.lines() {
            if line.contains("+-o ") {
                (creator, used) = (0, 0.);
            }
            if let Some((_, rest)) = line.split_once("\"IOUserClientCreator\" = \"pid ") {
                creator = rest
                    .split(',')
                    .next()
                    .and_then(|pid| pid.parse().ok())
                    .unwrap_or(0);
            }
            for part in line.split("\"accumulatedGPUTime\"=").skip(1) {
                let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
                used += digits.parse::<f64>().unwrap_or(0.) / 1e9;
            }
            if creator != 0 && used != 0. {
                if creator == me {
                    cost.gpu += used;
                } else if creator == server {
                    cost.system_gpu += used;
                }
                used = 0.;
            }
        }
        cost
    }
}

/// `proc_pid_rusage`, version 6, as 64-bit words: a 16-byte identifier, then
/// the counters in the order of `sys/resource.h`.
#[cfg(target_os = "macos")]
fn own_counters() -> [f64; 5] {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut words = [0u64; 96];
    let pid = i32::try_from(std::process::id()).unwrap_or(0);
    // SAFETY: the buffer is larger than `rusage_info_v6` (58 words).
    let status = unsafe { proc_pid_rusage(pid, 6, words.as_mut_ptr()) };
    if status != 0 {
        return [f64::NAN; 5];
    }
    let word = |index: usize| words[2 + index] as f64;
    [
        word(29) / 1e9,
        word(30) / 1e9,
        word(40) / 1e9,
        word(6) / 1_048_576.,
        word(7) / 1_048_576.,
    ]
}

#[cfg(not(target_os = "macos"))]
fn own_counters() -> [f64; 5] {
    [f64::NAN; 5]
}

/// The figures a PowerShell script prints, one per line, without a console.
#[cfg(windows)]
fn powershell(script: &str) -> Vec<f64> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let text = out
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    let figures = text.lines();
    figures
        .map(|line| line.trim().parse().unwrap_or(f64::NAN))
        .collect()
}

#[cfg(windows)]
impl Cost {
    /// Counters of the system by their class, whose name is not translated.
    /// The raw utilisation of an engine is a running time, in 100 ns.
    fn read() -> Self {
        let me = std::process::id();
        let script = format!(
            "$d=(Get-Process dwm|Select-Object -First 1).Id;\
             $g=Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine;\
             function s($p){{$t=0;$g|Where-Object{{$_.Name -like \"pid_${{p}}_*\"}}|\
             ForEach-Object{{$t+=[double]$_.UtilizationPercentage}};$t/1e7}};\
             $c=[Globalization.CultureInfo]::InvariantCulture;\
             $a=(Get-Process -Id {me}).TotalProcessorTime.TotalSeconds;\
             $b=(Get-Process -Id $d).TotalProcessorTime.TotalSeconds;\
             foreach($v in $a,(s {me}),$b,(s $d)){{([double]$v).ToString($c)}}"
        );
        let mut values = powershell(&script).into_iter();
        let mut next = || values.next().unwrap_or(f64::NAN);
        Self {
            cpu: next(),
            gpu: next(),
            system_cpu: next(),
            system_gpu: next(),
            own: own_counters(),
        }
    }
}

/// Resident memory and physical footprint, in MB.
fn memory() -> (f64, f64) {
    #[cfg(windows)]
    {
        let id = std::process::id();
        let script = format!(
            "$p=Get-Process -Id {id};[long]($p.WorkingSet64/1kb);[long]($p.PrivateMemorySize64/1kb)"
        );
        let mut values = powershell(&script).into_iter().map(|kb| kb / 1024.);
        let mut next = || values.next().unwrap_or(f64::NAN);
        (next(), next())
    }
    #[cfg(not(windows))]
    {
        let own = own_counters();
        (own[3], own[4])
    }
}

/// The shell, the video over the chat, and a mark painted at each draw.
struct Stage {
    shell: Entity<Shell>,
    videos: Videos,
    video: Option<Entity<VideoSurface>>,
    /// What is measured now, for who watches (Windows only).
    label: String,
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let video = self.video.clone().map(|video| {
            div()
                .absolute()
                .top(px(70.))
                .bottom(px(90.))
                .left(px(290.))
                .right(px(290.))
                .child(video)
        });
        div()
            .size_full()
            .child(self.shell.clone())
            .children(video)
            .children((!self.label.is_empty()).then(|| {
                div()
                    .absolute()
                    .right(px(24.))
                    .bottom(px(24.))
                    .p(px(8.))
                    .bg(gpui::black())
                    .text_color(gpui::white())
                    .child(self.label.clone())
            }))
            .child(
                canvas(|_, _, _| {}, |_, _, _, _| COUNTS.painted())
                    .absolute()
                    .size_0(),
            )
    }
}

/// A window of this program laid over the measured one.
struct Cover;

impl Render for Cover {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(gpui::black())
    }
}

/// Runs `plan` in its own window, writes the figures to `out`, then quits.
pub(crate) fn run(plan: Plan, out: PathBuf) -> anyhow::Result<()> {
    ON.store(true, Relaxed);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    super::record_to(&out)?;
    let launched = {
        let _inside = runtime.enter();
        launch_measure(MeasureCase::Photos)
    };
    let Some(handle) = launched else {
        return Ok(());
    };
    let app = Application::new().with_assets(icons::Assets);
    app.run(move |cx| open(cx, handle, plan));
    runtime.shutdown_background();
    Ok(())
}

fn whole_screen(cx: &App) -> Bounds<gpui::Pixels> {
    let screen = cx
        .primary_display()
        .map_or(size(px(1440.), px(900.)), |display| display.bounds().size);
    Bounds::new(
        point(px(0.), px(38.)),
        size(screen.width, screen.height - px(86.)),
    )
}

fn open(cx: &mut App, handle: AppHandle, plan: Plan) {
    fonts::load(cx);
    theme::install(Appearance::Dark, cx);
    cx.set_global(Wanted {
        drive: Drive::Fixed,
        picture: None,
        lines: Lines::Layer,
    });
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(whole_screen(cx))),
        titlebar: views::window_controls::titlebar(&theme::current(cx)),
        ..WindowOptions::default()
    };
    let intents = handle.sender();
    let (publish, feed) = watch::channel(Vec::new());
    let (_, none): (_, WatchedVideos) = watch::channel(Vec::new());
    let videos = Videos {
        feeds: none.clone(),
        preview: feed,
        own: none,
        intents: Intents::new(handle.sender()),
    };
    let opened = cx.open_window(options, move |window, cx| {
        let shell = cx.new(|cx| Shell::new(handle, super::out_log(), window, cx));
        cx.new(|_| Stage {
            shell,
            videos,
            video: None,
            label: String::new(),
        })
    });
    let Ok(window) = opened else {
        cx.quit();
        return;
    };
    cx.activate(true);
    if cfg!(target_os = "macos") {
        watch_for_the_user(cx);
    }
    cx.spawn(async move |cx| {
        let _ = intents.send(Intent::SelectServer(MEASURED_SERVER));
        let bench = Bench { window, publish };
        bench.plan(plan, cx).await;
        info!(done = true);
        let _ = cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The machine is the user's: everything closes at their first key.
fn watch_for_the_user(cx: &App) {
    cx.background_executor()
        .spawn(async move {
            let idle = disvoice_platform::idle::idle_source();
            loop {
                if let IdleReading::Available { idle, .. } = idle.read()
                    && idle < Duration::from_secs(5)
                {
                    info!(user_back = true);
                    std::process::exit(3);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        })
        .detach();
}

struct Bench {
    window: gpui::WindowHandle<Stage>,
    publish: watch::Sender<Vec<WatchedVideo>>,
}

async fn sleep(cx: &AsyncApp, seconds: f32) {
    cx.background_executor()
        .timer(Duration::from_secs_f32(seconds))
        .await;
}

async fn read_cost(cx: &AsyncApp) -> (Cost, Instant, [u64; 6]) {
    let cost = cx.background_executor().spawn(async { Cost::read() }).await;
    (cost, Instant::now(), COUNTS.all())
}

fn drive(cx: &mut AsyncApp, drive: Drive) {
    let _ = cx.update(|cx| cx.update_global::<Wanted, _>(|wanted, _| wanted.drive = drive));
}

impl Bench {
    async fn plan(&self, plan: Plan, cx: &mut AsyncApp) {
        info!(?plan, load = %super::scenarios::load());
        // Pictures of the thread and glyphs in place.
        sleep(cx, 8.).await;
        match plan {
            Plan::Cost => self.cost(4, cx).await,
            Plan::Rest => self.rest(cx).await,
            Plan::Lines => self.lines(cx).await,
            Plan::Away => self.away(cx).await,
            Plan::Video => self.video(4, cx).await,
            Plan::Themes2560 => self.themes(Some((2560, 1440)), cx).await,
            Plan::Themes1920 => self.themes(Some((1920, 1080)), cx).await,
            Plan::ThemesSquare => self.themes(Some((2560, 2560)), cx).await,
            Plan::ThemesBare => self.themes(None, cx).await,
            Plan::Look => {
                for pace in [Drive::Timer(12.), Drive::Timer(8.), Drive::Screen] {
                    info!(look = ?pace);
                    self.say(format!("{pace:?}"), cx);
                    drive(cx, pace);
                    sleep(cx, 60.).await;
                }
            }
            Plan::All => {
                self.cost(3, cx).await;
                self.away(cx).await;
                self.video(3, cx).await;
                self.themes(Some((2560, 1440)), cx).await;
            }
        }
    }

    /// Names what goes on, in the corner; nothing on macOS, where nobody looks.
    fn say(&self, label: String, cx: &mut AsyncApp) {
        if cfg!(target_os = "macos") {
            return;
        }
        let _ = self.window.update(cx, |stage, _, cx| {
            stage.label = label;
            cx.notify();
        });
    }

    /// One phase of 20 s after 3 s of settling.
    async fn phase(&self, name: &str, pace: Drive, seconds: f32, cx: &mut AsyncApp) {
        drive(cx, pace);
        self.say(format!("{name}: {pace:?}"), cx);
        sleep(cx, 3.).await;
        if let Ok(mut stamps) = COUNTS.stamps.lock() {
            stamps.clear();
        }
        let (before, begun, counted) = read_cost(cx).await;
        sleep(cx, seconds).await;
        // The counts first: reading the cost takes a while.
        let (now, elapsed) = (COUNTS.all(), begun.elapsed().as_secs_f64());
        let (after, ended, _) = read_cost(cx).await;
        let took = (ended - begun).as_secs_f64();
        let share = |after: f64, before: f64| format!("{:.2}", (after - before) / took * 100.);
        let each: Vec<u64> = now.iter().zip(counted).map(|(a, b)| a - b).collect();
        let active = self
            .window
            .update(cx, |_, window, _| window.is_window_active())
            .unwrap_or(false);
        info!(
            phase = name,
            pace = ?pace,
            active,
            seconds = format_args!("{elapsed:.1}"),
            cpu = share(after.cpu, before.cpu),
            gpu = share(after.gpu, before.gpu),
            ws_cpu = share(after.system_cpu, before.system_cpu),
            ws_gpu = share(after.system_gpu, before.system_gpu),
            // Millions of cycles and of instructions, milliwatts.
            mcycles = format_args!("{:.1}", (after.own[1] - before.own[1]) / took * 1e3),
            minstr = format_args!("{:.1}", (after.own[0] - before.own[0]) / took * 1e3),
            mw = format_args!("{:.1}", (after.own[2] - before.own[2]) / took * 1e3),
            resident = format_args!("{:.0}", after.own[3]),
            footprint = format_args!("{:.0}", after.own[4]),
            load = %super::scenarios::load(),
            draws = each[0],
            roots = each[1],
            backdrops = each[2],
            ticks = each[3],
            sent = each[4],
            painted = each[5],
            offset = ?COUNTS.offset(),
        );
        if each[4] > 0 {
            intervals(name, pace);
        }
    }

    async fn cost(&self, rounds: usize, cx: &mut AsyncApp) {
        for round in 0..rounds {
            let mut paces = vec![
                Drive::Fixed,
                Drive::Timer(12.),
                Drive::Snapped(12.),
                Drive::Timer(8.),
            ];
            // The other way round every other time: a slow trend cancels out.
            if round % 2 == 1 {
                paces.reverse();
            }
            for pace in paces {
                self.phase("cost", pace, 20., cx).await;
            }
        }
        self.phase("cost", Drive::Screen, 20., cx).await;
    }

    async fn rest(&self, cx: &mut AsyncApp) {
        // No field has the keyboard: no caret, nothing draws any more.
        let _ = self.window.update(cx, |_, window, _| window.blur());
        for pace in [
            Drive::Fixed,
            Drive::Timer(12.),
            Drive::Fixed,
            Drive::Timer(8.),
            Drive::Fixed,
        ] {
            self.phase("rest", pace, 25., cx).await;
        }
    }

    async fn lines(&self, cx: &mut AsyncApp) {
        for round in 0..3 {
            let mut all = [Lines::None, Lines::Quads, Lines::Layer, Lines::Strip];
            if round % 2 == 1 {
                all.reverse();
            }
            for lines in all {
                let _ = cx.update(|cx| cx.update_global::<Wanted, _>(|w, _| w.lines = lines));
                info!(?lines);
                self.phase("lines", Drive::Fixed, 10., cx).await;
                self.phase("lines", Drive::Timer(12.), 15., cx).await;
            }
        }
    }

    async fn away(&self, cx: &mut AsyncApp) {
        let pace = Drive::Timer(12.);
        self.phase("front", pace, 5., cx).await;
        // Covered by a window that does not take the keyboard: still active.
        let bounds = cx.update(|cx| whole_screen(cx)).unwrap_or_default();
        // Larger all round: the corners of the measured one are round.
        let larger = Bounds::new(
            bounds.origin - point(px(20.), px(5.)),
            bounds.size + size(px(40.), px(60.)),
        );
        let cover = self.cover(larger, false, cx);
        self.phase("covered, still active", pace, 8., cx).await;
        close(cover, cx);
        self.phase("front again", pace, 5., cx).await;
        // Another window has the keyboard, this one is in sight.
        let corner = Bounds::new(bounds.origin, size(px(300.), px(200.)));
        let cover = self.cover(corner, true, cx);
        self.phase("behind, in sight", pace, 8., cx).await;
        close(cover, cx);
        self.front(cx);
        self.phase("front again", pace, 5., cx).await;
        let _ = self
            .window
            .update(cx, |_, window, _| window.minimize_window());
        self.phase("minimised", pace, 8., cx).await;
        self.front(cx);
        self.phase("front again", pace, 5., cx).await;
        if cfg!(target_os = "macos") {
            let _ = cx.update(|cx| cx.hide());
            self.phase("hidden", pace, 8., cx).await;
            self.front(cx);
            self.phase("front again", pace, 5., cx).await;
        }
    }

    fn front(&self, cx: &mut AsyncApp) {
        let _ = cx.update(|cx| cx.activate(true));
        let _ = self
            .window
            .update(cx, |_, window, _| window.activate_window());
    }

    fn cover(
        &self,
        bounds: Bounds<gpui::Pixels>,
        focus: bool,
        cx: &mut AsyncApp,
    ) -> Option<AnyWindowHandle> {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus,
            kind: if focus {
                gpui::WindowKind::Normal
            } else {
                gpui::WindowKind::PopUp
            },
            ..WindowOptions::default()
        };
        let opened = cx.open_window(options, |_, cx| cx.new(|_| Cover));
        opened.ok().map(Into::into)
    }

    async fn video(&self, rounds: usize, cx: &mut AsyncApp) {
        let Some(video) = self.play(cx) else {
            info!(video = "not started");
            return;
        };
        let _ = self.window.update(cx, |stage, window, cx| {
            let surface =
                cx.new(|cx| VideoSurface::preview((video, Lang::Fr), &stage.videos, window, cx));
            stage.video = Some(surface);
            cx.notify();
        });
        for round in 0..rounds {
            let mut paces = vec![Drive::Fixed, Drive::Timer(12.), Drive::Timer(8.)];
            if round % 2 == 1 {
                paces.reverse();
            }
            for pace in paces {
                self.phase("video", pace, 20., cx).await;
            }
        }
        let _ = self.window.update(cx, |stage, window, cx| {
            if let Some(surface) = stage.video.take() {
                surface.update(cx, |surface, _| surface.release(window));
            }
            cx.notify();
        });
        self.publish.send_replace(Vec::new());
    }

    /// 1080p60 on a thread of its own, in the display buffers of the client.
    fn play(&self, _: &mut AsyncApp) -> Option<VideoId> {
        let video = VideoId {
            user: UserId::new(9).ok()?,
            kind: VideoKind::Share,
        };
        let frame_size = FrameSize::new(1920, 1080).ok()?;
        let (pictures, latest) = watch::channel(None);
        self.publish.send_replace(vec![WatchedVideo {
            video,
            pictures: latest,
        }]);
        std::thread::spawn(move || {
            let frames: Vec<_> = (0..8).filter_map(|step| moving(frame_size, step)).collect();
            let system = SystemShare::new();
            let mut buffers: Vec<Option<Arc<dyn DisplayBuffer>>> = (0..4)
                .map(|_| system.display_buffer(frame_size).ok().flatten())
                .collect();
            let begun = Instant::now();
            for index in 0u32.. {
                let due = begun + Duration::from_secs(1) * index / 60;
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                let frame = &frames[index as usize % frames.len()];
                let picture = ready(&mut buffers, index as usize, frame);
                COUNTS.sent.fetch_add(1, Relaxed);
                if pictures.send(Some(picture)).is_err() {
                    break;
                }
            }
        });
        Some(video)
    }

    /// 50 changes of theme, each with its picture decoded again.
    async fn themes(&self, sides: Option<(u32, u32)>, cx: &mut AsyncApp) {
        let files: Vec<Arc<[u8]>> = sides
            .into_iter()
            .flat_map(|(w, h)| (0..2).filter_map(move |seed| measure_background(w, h, seed)))
            .collect();
        drive(cx, Drive::Timer(12.));
        sleep(cx, 5.).await;
        let report = async |change: usize, cx: &AsyncApp| {
            let read = cx.background_executor().spawn(async { memory() });
            let (resident, footprint) = read.await;
            info!(
                ?sides,
                change,
                resident = format_args!("{resident:.1}"),
                footprint = format_args!("{footprint:.1}"),
            );
        };
        report(0, cx).await;
        for change in 1..=50 {
            let picture = match files.get(change % 2).cloned() {
                Some(file) => {
                    let decoded = cx.background_executor().spawn(async move {
                        let frame = decode_still(&file, PictureUse::Viewer).ok()?;
                        Some(Arc::new(RenderImage::new([frame])))
                    });
                    decoded.await
                }
                None => None,
            };
            let appearance = match change % 2 {
                0 => Appearance::Dark,
                _ => Appearance::Light,
            };
            let _ = cx.update(|cx| {
                cx.update_global::<Wanted, _>(|wanted, _| wanted.picture = picture);
                theme::apply(appearance, cx);
            });
            sleep(cx, 0.6).await;
            if change <= 2 || change % 10 == 0 {
                report(change, cx).await;
            }
        }
        sleep(cx, 15.).await;
        report(51, cx).await;
        let _ = cx.update(|cx| cx.update_global::<Wanted, _>(|wanted, _| wanted.picture = None));
        sleep(cx, 5.).await;
        report(52, cx).await;
    }
}

fn close(window: Option<AnyWindowHandle>, cx: &mut AsyncApp) {
    if let Some(window) = window {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
}

/// A frame whose bars move with `step`.
fn moving(frame_size: FrameSize, step: usize) -> Option<Arc<VideoFrame>> {
    let (width, height) = (frame_size.width() as usize, frame_size.height() as usize);
    let mut data = Vec::with_capacity(frame_size.nv12_len());
    for y in 0..height {
        data.extend((0..width).map(|x| ((x + step * 32) ^ y) as u8));
    }
    data.resize(frame_size.nv12_len(), 128);
    VideoFrame::new(frame_size, ColorRange::Full, Duration::ZERO, data)
        .ok()
        .map(Arc::new)
}

/// The frame in the first buffer nobody holds, as the client does.
fn ready(
    buffers: &mut [Option<Arc<dyn DisplayBuffer>>],
    first: usize,
    frame: &Arc<VideoFrame>,
) -> Picture {
    let count = buffers.len();
    for index in (first..first + count).map(|index| index % count) {
        if let Some(buffer) = &mut buffers[index]
            && let Some(free) = Arc::get_mut(buffer)
            && free.fill(frame).is_ok()
        {
            return Picture::Ready(Arc::clone(buffer));
        }
    }
    Picture::Frame(Arc::clone(frame))
}

/// Time between two new pictures of the video on screen.
fn intervals(name: &str, pace: Drive) {
    let Ok(stamps) = COUNTS.stamps.lock() else {
        return;
    };
    let mut gaps: Vec<f64> = stamps
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |rank: f64| {
        let last = gaps.len().saturating_sub(1) as f64;
        gaps.get((rank * last) as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    let late = gaps.iter().filter(|gap| **gap > 25.).count();
    info!(
        intervals = name,
        ?pace,
        p50 = format_args!("{:.1}", at(0.5)),
        p95 = format_args!("{:.1}", at(0.95)),
        p99 = format_args!("{:.1}", at(0.99)),
        max = format_args!("{:.1}", at(1.)),
        over_25_ms = late,
    );
}
