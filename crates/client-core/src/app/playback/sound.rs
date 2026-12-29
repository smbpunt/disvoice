//! The sound of the player (F526), pure logic. The volume of a video is that
//! of the player of YouTube: Disvoice gives it the one kept when it opens, then
//! never touches it. YouTube tells nothing of a change: what each sample shows
//! is compared with what was asked, and anything else is a choice of the person,
//! to keep. The one exception is the headset muted in Disvoice: the player is
//! muted, its volume left as it is.

use std::time::{Duration, Instant};

use crate::audio::MuteState;
use crate::player::{PlayerMute, PlayerOrder, PlayerSound, PlayerVolume};

/// An order not seen after this time was lost, and is given again.
const SEEN_WITHIN: Duration = Duration::from_secs(2);

/// What is on the screen of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OnAir {
    /// The video.
    Video,
    /// Something else, an advertisement supposedly: its volume says nothing of
    /// the person's.
    Another,
}

/// The sound of one player.
#[derive(Debug, Clone)]
pub(crate) struct ViewerSound {
    /// What the person chose, here or in the player before.
    chosen: PlayerSound,
    headset: MuteState,
    /// Muted or not, as last told to the player, or seen there.
    told: PlayerMute,
    /// What is known of the volume given at the opening.
    volume: Given,
    /// The last "mute" or "unmute", since then, is not seen yet: what a sample
    /// shows may be older.
    awaited: Option<Instant>,
}

/// The volume of the opening. It is never given again, however long the page
/// takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Given {
    /// Not seen yet; the player still shows the one it had before, the 100 % of
    /// YouTube (T241), once it said it.
    Awaited(Option<PlayerVolume>),
    /// Seen, or changed since: what is shown is the person's.
    Seen,
}

impl ViewerSound {
    /// For a player that opens now.
    pub(crate) fn new(chosen: PlayerSound, headset: MuteState, now: Instant) -> Self {
        let told = wanted(chosen.mute, headset);
        Self {
            chosen,
            headset,
            told,
            volume: Given::Awaited(None),
            awaited: Some(now),
        }
    }

    /// What the player opens with.
    pub(crate) fn opening(&self) -> PlayerSound {
        PlayerSound {
            mute: self.told,
            ..self.chosen
        }
    }

    /// What the person chose; never the silence of the headset.
    pub(crate) fn chosen(&self) -> PlayerSound {
        self.chosen
    }

    /// The page takes orders from now on.
    pub(crate) fn ready(&mut self, now: Instant) {
        self.awaited = Some(now);
    }

    /// The headset, as it is now: what to tell a player that takes orders.
    pub(crate) fn follow(&mut self, now: Instant, headset: MuteState) -> Option<PlayerOrder> {
        self.headset = headset;
        let wanted = wanted(self.chosen.mute, headset);
        (wanted != self.told).then(|| self.tell(now, wanted))
    }

    /// What a sample shows; `None`: the page does not say. The choice of the
    /// person follows, and what is to be told, if anything.
    pub(crate) fn seen(
        &mut self,
        now: Instant,
        seen: Option<PlayerSound>,
        on_air: OnAir,
    ) -> Option<PlayerOrder> {
        let seen = seen?;
        if on_air == OnAir::Video {
            self.volume_seen(seen.volume);
        }
        if seen.mute == self.told {
            self.awaited = None;
            return None;
        }
        if let Some(since) = self.awaited {
            let lost = now.saturating_duration_since(since) >= SEEN_WITHIN;
            return lost.then(|| self.tell(now, self.told));
        }
        // Changed there: a choice, but by an advertisement.
        if on_air == OnAir::Video {
            self.chosen.mute = seen.mute;
            self.told = seen.mute;
        } else if self.headset != MuteState::Deafened {
            return None;
        }
        // Sound turned on again in the player: not under a muted headset.
        let wanted = wanted(self.chosen.mute, self.headset);
        (wanted != seen.mute).then(|| self.tell(now, wanted))
    }

    fn volume_seen(&mut self, seen: PlayerVolume) {
        if let Given::Awaited(before) = self.volume
            && seen != self.chosen.volume
            && before.is_none_or(|before| before == seen)
        {
            self.volume = Given::Awaited(Some(seen));
            return;
        }
        self.volume = Given::Seen;
        self.chosen.volume = seen;
    }

    fn tell(&mut self, now: Instant, mute: PlayerMute) -> PlayerOrder {
        self.told = mute;
        self.awaited = Some(now);
        match mute {
            PlayerMute::On => PlayerOrder::Mute,
            PlayerMute::Off => PlayerOrder::Unmute,
        }
    }
}

/// Headset muted, nothing is heard; otherwise, as the person chose.
fn wanted(chosen: PlayerMute, headset: MuteState) -> PlayerMute {
    match headset {
        MuteState::Deafened => PlayerMute::On,
        MuteState::Open | MuteState::MicMuted => chosen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MuteState::{Deafened, MicMuted, Open};
    use PlayerMute::{Off, On};

    fn sound(percent: u8, mute: PlayerMute) -> PlayerSound {
        PlayerSound {
            volume: PlayerVolume::from_level(f32::from(percent) / 100.0),
            mute,
        }
    }

    /// A player and its time.
    struct Bench {
        rule: ViewerSound,
        now: Instant,
    }

    impl Bench {
        /// Open and seen as asked.
        fn playing(chosen: PlayerSound) -> Self {
            let now = Instant::now();
            let mut rule = ViewerSound::new(chosen, Open, now);
            rule.ready(now);
            assert_eq!(rule.seen(now, Some(chosen), OnAir::Video), None);
            Self { rule, now }
        }

        /// The next sample, 250 ms later.
        fn shows(&mut self, percent: u8, mute: PlayerMute) -> Option<PlayerOrder> {
            self.shows_on(OnAir::Video, percent, mute)
        }

        fn shows_on(&mut self, on: OnAir, percent: u8, mute: PlayerMute) -> Option<PlayerOrder> {
            self.now += Duration::from_millis(250);
            self.rule.seen(self.now, Some(sound(percent, mute)), on)
        }

        fn headset(&mut self, headset: MuteState) -> Option<PlayerOrder> {
            self.rule.follow(self.now, headset)
        }
    }

    /// F526, opening: the volume kept is given; the 100 % YouTube still says
    /// then is not a choice, and nothing is told again.
    #[test]
    fn the_volume_kept_is_given_once_at_the_opening() {
        let now = Instant::now();
        let mut rule = ViewerSound::new(sound(37, Off), Open, now);
        assert_eq!(rule.opening(), sound(37, Off));
        // The page took five seconds to load.
        let mut bench = {
            let now = now + Duration::from_secs(5);
            rule.ready(now);
            Bench { rule, now }
        };
        // However slow the page is.
        for _ in 0..40 {
            assert_eq!(bench.shows(100, Off), None);
            assert_eq!(bench.rule.chosen(), sound(37, Off));
        }
        assert_eq!(bench.shows(37, Off), None);
        assert_eq!(bench.shows(100, Off), None);
        assert_eq!(bench.rule.chosen(), sound(100, Off), "now, it is a choice");
        // Changed before ours was ever seen.
        let mut bench = Bench {
            rule: ViewerSound::new(sound(37, Off), Open, now),
            now,
        };
        bench.shows(100, Off);
        bench.shows(80, Off);
        assert_eq!(bench.rule.chosen(), sound(80, Off));
    }

    /// F526, gesture: what is changed in the player is kept, and never
    /// overwritten.
    #[test]
    fn a_volume_changed_in_the_player_is_kept_and_left_alone() {
        let mut bench = Bench::playing(sound(50, Off));
        for percent in [55, 60, 72, 0, 30] {
            assert_eq!(bench.shows(percent, Off), None);
            assert_eq!(bench.rule.chosen(), sound(percent, Off));
        }
        assert_eq!(bench.headset(MicMuted), None);
        assert_eq!(bench.headset(Open), None);
    }

    /// F526, headset muted: the player is muted and its volume left; given
    /// back, it is heard again.
    #[test]
    fn a_muted_headset_mutes_the_player_and_no_choice_is_made_of_it() {
        let mut bench = Bench::playing(sound(62, Off));
        assert_eq!(bench.headset(Deafened), Some(PlayerOrder::Mute));
        assert_eq!(bench.headset(Deafened), None, "told once");
        assert_eq!(bench.shows(62, Off), None, "a sample left before");
        assert_eq!(bench.shows(62, On), None);
        assert_eq!(bench.rule.chosen(), sound(62, Off));
        assert_eq!(bench.headset(Open), Some(PlayerOrder::Unmute));
        assert_eq!(bench.shows(62, On), None, "a sample left before");
        assert_eq!(bench.shows(62, Off), None);
        assert_eq!(bench.rule.chosen(), sound(62, Off));
        // Muted before the opening: silent from the first sound.
        let silent = ViewerSound::new(sound(62, Off), Deafened, bench.now);
        assert_eq!(silent.opening(), sound(62, On));
        assert_eq!(silent.chosen(), sound(62, Off));
    }

    /// F526: nothing is heard under a muted headset, whatever is done in the
    /// player; what was done there holds once it is given back.
    #[test]
    fn the_player_stays_silent_under_a_muted_headset() {
        let mut bench = Bench::playing(sound(62, Off));
        bench.headset(Deafened);
        assert_eq!(bench.shows(62, On), None);
        // The slider of YouTube turns the sound on again.
        assert_eq!(bench.shows(80, Off), Some(PlayerOrder::Mute));
        assert_eq!(bench.shows(80, On), None);
        assert_eq!(bench.headset(Open), Some(PlayerOrder::Unmute));
        assert_eq!(bench.rule.chosen(), sound(80, Off));
    }

    /// F526: an order lost by the page, or slow, is given again; it is never
    /// taken for a choice, which would silence the next videos too.
    #[test]
    fn an_order_not_seen_is_given_again() {
        let mut bench = Bench::playing(sound(62, Off));
        for (headset, order, shown) in [
            (Deafened, PlayerOrder::Mute, Off),
            (Open, PlayerOrder::Unmute, On),
        ] {
            assert_eq!(bench.headset(headset), Some(order));
            let orders = (0..17).filter_map(|_| bench.shows(62, shown));
            assert_eq!(orders.collect::<Vec<_>>(), [order, order]);
            assert_eq!(bench.rule.chosen(), sound(62, Off));
            let applied = if shown == On { Off } else { On };
            assert_eq!(bench.shows(62, applied), None);
        }
    }

    /// F526: muted in YouTube, it is a choice: the headset given back does not
    /// undo it.
    #[test]
    fn a_sound_muted_in_the_player_stays_so() {
        let mut bench = Bench::playing(sound(62, Off));
        assert_eq!(bench.shows(62, On), None);
        assert_eq!(bench.rule.chosen(), sound(62, On));
        assert_eq!(bench.headset(Deafened), None, "already silent");
        assert_eq!(bench.headset(Open), None);
        assert_eq!(bench.shows(62, On), None);
        // Turned on again there.
        assert_eq!(bench.shows(62, Off), None);
        assert_eq!(bench.rule.chosen(), sound(62, Off));
    }

    /// F526, advertisement: nothing is concluded of it, but a muted headset
    /// still hears nothing.
    #[test]
    fn an_advertisement_says_nothing_of_the_choice() {
        let mut bench = Bench::playing(sound(62, Off));
        assert_eq!(bench.shows_on(OnAir::Another, 100, Off), None);
        assert_eq!(bench.shows_on(OnAir::Another, 100, On), None);
        assert_eq!(bench.rule.chosen(), sound(62, Off));
        assert_eq!(bench.shows(62, Off), None);
        bench.headset(Deafened);
        assert_eq!(bench.shows(62, On), None);
        let order = bench.shows_on(OnAir::Another, 62, Off);
        assert_eq!(order, Some(PlayerOrder::Mute));
        assert_eq!(bench.rule.chosen(), sound(62, Off));
    }

    /// F526, silent page: what it does not say changes nothing.
    #[test]
    fn a_page_that_says_nothing_changes_nothing() {
        let mut bench = Bench::playing(sound(62, On));
        let now = bench.now + Duration::from_secs(60);
        assert_eq!(bench.rule.seen(now, None, OnAir::Video), None);
        assert_eq!(bench.rule.chosen(), sound(62, On));
    }
}
