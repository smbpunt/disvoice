//! Prototype T20 (jetable, branche `proto/v1.2`) : contenu qui bouge à
//! l'écran, pour mesurer la capture dans des conditions réalistes.
//!
//! Affiche en plein écran (ou en fenêtre) la mire de `macos_codec` : barres
//! qui défilent, carré qui rebondit et pavé de bruit renouvelé à chaque
//! image, par `gpui::surface` comme en T18. ScreenCaptureKit rend alors une
//! image à chaque intervalle, et l'encodeur a du travail.
//!
//! ```text
//! cargo run --release -p disvoice-platform --example macos_mire -- --fps 60 --duration 600
//! ```

#[cfg(target_os = "macos")]
#[path = "macos_shared/pattern.rs"]
mod pattern;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_mire : prototype macOS seulement.");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use clap::Parser;
    use core_foundation::base::{CFType, TCFType as _};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_video::pixel_buffer::{
        CVPixelBuffer, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey,
        kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
        kCVPixelBufferWidthKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    };
    use core_video::pixel_buffer_pool::CVPixelBufferPool;
    use gpui::{
        App, AppContext as _, Application, AsyncApp, Bounds, Context, IntoElement, ObjectFit,
        ParentElement as _, Render, Styled as _, Timer, Window, WindowBounds, WindowOptions, div,
        px, rgb, size,
    };

    use crate::pattern::{Noise, Pattern};

    /// Prototype T20 : mire animée à l'écran.
    #[derive(Parser, Debug, Clone)]
    struct Args {
        /// Images par seconde affichées.
        #[arg(long, default_value_t = 60)]
        fps: u32,
        /// Durée, en secondes.
        #[arg(long, default_value_t = 600)]
        duration: u64,
        #[arg(long, value_enum, default_value_t = Noise::Blocks)]
        noise: Noise,
        /// Fenêtre de 760 × 428 points en haut à gauche au lieu du plein écran.
        #[arg(long)]
        window: bool,
    }

    /// `CVPixelBuffer` envoyé du fil producteur au fil principal.
    struct SendBuffer(CVPixelBuffer);

    // SAFETY: objet Core Foundation à compteur atomique ; le producteur ne
    // l'écrit plus après l'envoi (il en prend un neuf dans le pool).
    unsafe impl Send for SendBuffer {}

    const W: usize = 1920;
    const H: usize = 1080;

    fn pool() -> anyhow::Result<CVPixelBufferPool> {
        // SAFETY: lecture de constantes `CFStringRef` exportées par CoreVideo.
        let key = |k| unsafe { CFString::wrap_under_get_rule(k) };
        let io_surface: CFDictionary<CFString, CFType> = CFDictionary::from_CFType_pairs(&[]);
        let attributes = CFDictionary::from_CFType_pairs(&[
            (
                key(unsafe { kCVPixelBufferPixelFormatTypeKey }),
                CFNumber::from(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange as i64).as_CFType(),
            ),
            (
                key(unsafe { kCVPixelBufferWidthKey }),
                CFNumber::from(W as i64).as_CFType(),
            ),
            (
                key(unsafe { kCVPixelBufferHeightKey }),
                CFNumber::from(H as i64).as_CFType(),
            ),
            (
                key(unsafe { kCVPixelBufferIOSurfacePropertiesKey }),
                io_surface.as_CFType(),
            ),
            (
                key(unsafe { kCVPixelBufferMetalCompatibilityKey }),
                CFBoolean::true_value().as_CFType(),
            ),
        ]);
        CVPixelBufferPool::new(None, Some(&attributes))
            .map_err(|status| anyhow::anyhow!("CVPixelBufferPoolCreate : {status}"))
    }

    fn draw(
        pool: &CVPixelBufferPool,
        pattern: &mut Pattern,
        index: u64,
    ) -> anyhow::Result<SendBuffer> {
        let buffer = pool
            .create_pixel_buffer()
            .map_err(|status| anyhow::anyhow!("CVPixelBufferPoolCreatePixelBuffer : {status}"))?;
        let status = buffer.lock_base_address(0);
        anyhow::ensure!(status == 0, "CVPixelBufferLockBaseAddress : {status}");
        // SAFETY: tampon verrouillé ; plans de 1920 × 1080 (luma) et
        // 1920 × 540 (chroma) demandés au pool, lignes de `stride` octets.
        unsafe {
            pattern.render(
                index,
                buffer.get_base_address_of_plane(0).cast(),
                buffer.get_bytes_per_row_of_plane(0),
                buffer.get_base_address_of_plane(1).cast(),
                buffer.get_bytes_per_row_of_plane(1),
            );
        }
        buffer.unlock_base_address(0);
        Ok(SendBuffer(buffer))
    }

    struct MireView {
        current: Option<CVPixelBuffer>,
    }

    impl Render for MireView {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let root = div().size_full().bg(rgb(0x000000));
            match &self.current {
                Some(buffer) => root.child(
                    gpui::surface(buffer.clone())
                        .object_fit(ObjectFit::Fill)
                        .size_full(),
                ),
                None => root,
            }
        }
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        Application::new().run(move |cx: &mut App| {
            if let Err(error) = start(args, cx) {
                eprintln!("démarrage : {error:#}");
                cx.quit();
            }
        });
        Ok(())
    }

    fn start(args: Args, cx: &mut App) -> anyhow::Result<()> {
        let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
        let window_bounds = if args.window {
            // En haut à gauche, à côté de la vue de `macos_capture`.
            let origin = cx
                .primary_display()
                .map(|d| d.bounds().origin)
                .unwrap_or_else(|| gpui::point(px(0.), px(0.)));
            WindowBounds::Windowed(Bounds::new(origin, size(px(760.), px(428.))))
        } else {
            WindowBounds::Fullscreen(bounds)
        };
        let handle = cx.open_window(
            WindowOptions {
                window_bounds: Some(window_bounds),
                ..WindowOptions::default()
            },
            |_, cx| cx.new(|_| MireView { current: None }),
        )?;
        let view = handle
            .entity(cx)
            .map_err(|e| anyhow::anyhow!("fenêtre : {e}"))?;
        cx.activate(true);

        let mailbox: Arc<Mutex<Option<SendBuffer>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        {
            let mailbox = mailbox.clone();
            let stop = stop.clone();
            let period = Duration::from_secs_f64(1.0 / f64::from(args.fps.max(1)));
            let noise = args.noise;
            std::thread::Builder::new()
                .name("mire".into())
                .spawn(move || {
                    // Le pool CoreVideo n'est pas `Send` : créé dans ce fil.
                    let pool = match pool() {
                        Ok(pool) => pool,
                        Err(error) => {
                            eprintln!("{error:#}");
                            return;
                        }
                    };
                    let mut pattern = Pattern::new(W, H, noise);
                    let mut next = Instant::now();
                    let mut index = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        match draw(&pool, &mut pattern, index) {
                            Ok(buffer) => {
                                if let Ok(mut slot) = mailbox.lock() {
                                    *slot = Some(buffer);
                                }
                                let _ = wake_tx.try_send(());
                            }
                            Err(error) => {
                                eprintln!("image {index} : {error:#}");
                                return;
                            }
                        }
                        index += 1;
                        next += period;
                        let now = Instant::now();
                        if next > now {
                            std::thread::sleep(next - now);
                        } else {
                            next = now;
                        }
                    }
                })?;
        }
        cx.spawn(async move |cx: &mut AsyncApp| {
            while wake_rx.recv().await.is_ok() {
                let buffer = mailbox.lock().ok().and_then(|mut s| s.take());
                if let Some(buffer) = buffer
                    && view
                        .update(cx, |v, cx| {
                            v.current = Some(buffer.0);
                            cx.notify();
                        })
                        .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let duration = Duration::from_secs(args.duration);
        cx.spawn(async move |cx: &mut AsyncApp| {
            Timer::after(duration).await;
            stop.store(true, Ordering::Relaxed);
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
        Ok(())
    }
}
