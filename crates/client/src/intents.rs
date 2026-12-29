//! Sending the user's actions to the application engine.

use disvoice_client_core::app::{
    CardAnchor, CardTarget, FriendView, Intent, MemberCardIntent, MusicView,
};
use gpui::{App, ClickEvent, MouseDownEvent, Pixels, Point, Window};
use tokio::sync::mpsc::UnboundedSender;

/// Sender of actions; never blocks.
#[derive(Clone)]
pub(crate) struct Intents(UnboundedSender<Intent>);

impl Intents {
    pub(crate) fn new(sender: UnboundedSender<Intent>) -> Self {
        Self(sender)
    }

    /// Forwards an action.
    pub(crate) fn send(&self, intent: Intent) {
        if self.0.send(intent).is_err() {
            tracing::error!("application engine stopped: action lost");
        }
    }

    /// Click handler that forwards `intent`.
    pub(crate) fn on_click(
        &self,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, _| intents.send(intent.clone())
    }

    /// Click handler that forwards `intent` without the click
    /// reaching the element that contains the button.
    pub(crate) fn on_click_here(
        &self,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, cx| {
            cx.stop_propagation();
            intents.send(intent.clone());
        }
    }

    /// Right click handler that forwards `intent`, the click going no
    /// further (F342).
    pub(crate) fn on_right_click(
        &self,
        intent: Intent,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, cx| {
            cx.stop_propagation();
            intents.send(intent.clone());
        }
    }

    /// Click handler on a member: opens their card near the click, in
    /// the window as it is now (F306, F308). The click goes no further:
    /// a row that jumps or opens a channel stays put.
    pub(crate) fn on_open_card(
        &self,
        target: CardTarget,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |event, window, cx| {
            cx.stop_propagation();
            intents.open_card(target, event.position(), window);
        }
    }

    /// Opens the card of `target` near `at`, a point of `window`: for a
    /// clickable range of a text, which gives no click event.
    pub(crate) fn open_card(&self, target: CardTarget, at: Point<Pixels>, window: &Window) {
        let anchor = anchor(at, window);
        self.send(Intent::MemberCard(MemberCardIntent::Open(target, anchor)));
    }

    /// Click handler on the music of a channel: opens its card (F527), near the
    /// click unless a video is watched. The click goes no further: the channel
    /// it is drawn in is not joined.
    pub(crate) fn on_open_music(
        &self,
        music: &MusicView,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        let music = music.clone();
        move |event, window, cx| {
            cx.stop_propagation();
            intents.send(music.opened_from(anchor(event.position(), window)));
        }
    }

    /// Click handler on a member of "Amis en ligne": our direct message,
    /// or their card near the click (F375).
    pub(crate) fn on_open_friend(
        &self,
        friend: &FriendView,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        let friend = friend.clone();
        move |event, window, cx| {
            cx.stop_propagation();
            intents.send(friend.open(anchor(event.position(), window)));
        }
    }
}

/// The point `at` of `window`, for a card placed near it.
fn anchor(at: Point<Pixels>, window: &Window) -> CardAnchor {
    let size = window.viewport_size();
    CardAnchor::new(
        u32::from(at.x),
        u32::from(at.y),
        u32::from(size.width),
        u32::from(size.height),
    )
}
