//! The card of the music of a voice channel (F527): near the click, or in the
//! right column while a video is watched in the call, whose player it would
//! pause otherwise (F533). It goes with the music, never with the video.

use disvoice_protocol::PlaybackMedia;

use super::super::super::command::Command;
use super::super::super::intent::{CardAnchor, MusicCardIntent};
use super::super::super::panels::Panel;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::share_viewer::ViewerPlace;
use super::super::side::Side;
use super::{Place, playing};
use crate::servers::ConnectionStatus;

/// The card that floats near a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MusicCard {
    /// Whose music.
    pub(crate) place: Place,
    /// Click that opened it, which places it.
    pub(crate) anchor: CardAnchor,
}

impl AppModel {
    pub(in super::super) fn music_card_intent(
        &mut self,
        action: MusicCardIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            MusicCardIntent::Open(server, channel, anchor) => {
                self.open_music_card((server, channel), anchor, states);
            }
            MusicCardIntent::Close if self.floating_music().is_some() => {
                self.close_floating_music();
            }
            MusicCardIntent::Close => self.close_music_in_column(),
        }
        Vec::new()
    }

    fn open_music_card(&mut self, place: Place, anchor: CardAnchor, states: &dyn ServerStates) {
        if self.selected() != Some(place.0) || !plays_music(place, states) {
            return;
        }
        // Over a player, `settle_music_card` moves it to the column at once.
        if self.side.shown.music() != Some(place) {
            self.panel = Some(Panel::Music(MusicCard { place, anchor }));
        }
    }

    /// The card that floats, if it is open.
    fn floating_music(&self) -> Option<Place> {
        match &self.panel {
            Some(Panel::Music(card)) => Some(card.place),
            Some(
                Panel::Settings(_)
                | Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Group(_),
            )
            | None => None,
        }
    }

    /// The music whose card is open, near a click or in the column.
    pub(crate) fn music_cards(&self) -> impl Iterator<Item = Place> {
        let floating = self.floating_music().into_iter();
        floating.chain(self.side.shown.music())
    }

    pub(super) fn close_floating_music(&mut self) {
        if self.floating_music().is_some() {
            self.close_panel();
        }
    }

    fn close_music_in_column(&mut self) {
        if self.side.shown.music().is_some() {
            self.show_side(Side::Members);
        }
    }

    /// Is the player seated in the call view on screen?
    fn watches_in_call(&self, states: &dyn ServerStates) -> bool {
        self.playback.watch.is_some()
            && self.playback.place() == ViewerPlace::Call
            && self.call_shown(states)
    }

    /// Nothing left for a card to show. Cut from the server, it stays with what
    /// it knows, but not once the connection is given up (kick, server closed).
    fn music_over(&self, (server, channel): Place, states: &dyn ServerStates) -> bool {
        let given_up = self
            .slot(server)
            .is_none_or(|slot| matches!(slot.status, ConnectionStatus::Stopped(_)));
        let known = states.state(server).is_some();
        given_up || (known && !plays_music((server, channel), states))
    }

    /// After each action or event: the card closes with its music and with its
    /// server. One that floats leaves the call to a player that comes there.
    pub(super) fn settle_music_card(&mut self, states: &dyn ServerStates) {
        if let Some(place) = self.floating_music() {
            if self.selected() != Some(place.0) || self.music_over(place, states) {
                self.close_floating_music();
            } else if self.watches_in_call(states) {
                self.close_floating_music();
                self.show_side(Side::Music(place));
            }
        }
        if let Some(place) = self.side.shown.music() {
            let elsewhere = self.selected().is_some_and(|shown| shown != place.0);
            if elsewhere || self.music_over(place, states) {
                self.close_music_in_column();
            }
        }
    }
}

fn plays_music(place: Place, states: &dyn ServerStates) -> bool {
    playing((place, PlaybackMedia::Music), states).is_some()
}
