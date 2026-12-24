//! A live image in a GPUI window, and a button: enough for the programs run
//! by hand.

use std::sync::Arc;

use disvoice_client_core::media::VideoFrame;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, InteractiveElement as _, IntoElement,
    ObjectFit, ParentElement as _, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window, div, img, px,
    rgb,
};
use proto_t165_sys::windows_facts::Handle;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tokio::sync::watch;

pub type Feed = watch::Receiver<Option<Arc<VideoFrame>>>;

pub struct Live {
    #[cfg(target_os = "macos")]
    surface: Option<disvoice_platform::share::CVPixelBuffer>,
    image: Option<Arc<RenderImage>>,
    _feed: Task<()>,
}

impl Live {
    pub fn new(mut feed: Feed, window: &Window, cx: &mut Context<Self>) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let frame = feed.borrow_and_update().clone();
                let image = match (&frame, cfg!(target_os = "macos")) {
                    (Some(frame), false) => {
                        let frame = Arc::clone(frame);
                        Some(cx.background_spawn(async move { to_image(&frame) }).await)
                    }
                    _ => None,
                };
                let shown = this.update_in(cx, |this: &mut Self, window, cx| {
                    #[cfg(target_os = "macos")]
                    {
                        this.surface = frame
                            .as_ref()
                            .and_then(|frame| disvoice_platform::share::video_surface(frame).ok());
                    }
                    if let Some(old) = std::mem::replace(&mut this.image, image) {
                        let _ = window.drop_image(old);
                    }
                    cx.notify();
                });
                if shown.is_err() || feed.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            #[cfg(target_os = "macos")]
            surface: None,
            image: None,
            _feed: task,
        }
    }
}

fn to_image(frame: &VideoFrame) -> Arc<RenderImage> {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    let size = frame.size();
    let image = image::RgbaImage::from_raw(size.width(), size.height(), bgra).expect("size");
    Arc::new(RenderImage::new([image::Frame::new(image)]))
}

impl Render for Live {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut content: Option<AnyElement> = self.image.as_ref().map(|image| {
            img(Arc::clone(image))
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element()
        });
        #[cfg(target_os = "macos")]
        if let Some(surface) = &self.surface {
            content = Some(
                gpui::surface(surface.clone())
                    .object_fit(ObjectFit::Contain)
                    .size_full()
                    .into_any_element(),
            );
        }
        content.get_or_insert_with(|| div().into_any_element());
        div().size_full().bg(rgb(0x000000)).children(content)
    }
}

/// The window, as the system knows it.
pub fn system_handle(window: &Window) -> Handle {
    // `Window::window_handle` is another thing: the trait is named.
    Handle(match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::AppKit(handle)) => handle.ns_view.as_ptr() as isize,
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    })
}

pub fn button(
    label: impl Into<SharedString>,
    action: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    div()
        .id(label.clone())
        .px(px(10.))
        .py(px(5.))
        .bg(rgb(0x3b5bdb))
        .text_color(rgb(0xffffff))
        .rounded(px(5.))
        .cursor_pointer()
        .child(label)
        .on_click(action)
}
